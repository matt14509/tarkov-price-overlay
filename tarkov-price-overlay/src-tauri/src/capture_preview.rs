use std::cell::RefCell;
use std::io;
use std::mem::{size_of, zeroed};
use std::ptr::{null_mut, write_bytes};
use std::slice;

use windows_sys::w;
use windows_sys::Win32::Foundation::{ERROR_CLASS_ALREADY_EXISTS, HWND, POINT, SIZE};
use windows_sys::Win32::Graphics::Gdi::{CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, SelectObject, AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::{CreateWindowExW, DefWindowProcW, DestroyWindow, IsWindowVisible, RegisterClassW, SetWindowPos, ShowWindow, UpdateLayeredWindow, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW, SW_HIDE, ULW_ALPHA, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT, WS_POPUP};

const WINDOW_CLASS: *const u16 = w!("TarkovPriceOverlay.CapturePreview");
const MAX_PIXELS: u64 = 3840 * 2160;

thread_local! {
    // HWNDs belong to the GUI thread. Tauri dispatches the commands there before calling this module.
    static WINDOWS: RefCell<[Option<PreviewWindow>; 3]> = const { RefCell::new([None, None, None]) };
}

#[derive(Clone, Copy)]
pub enum Kind {
    Primary,
    Ground,
    Anchor,
}

impl Kind {
    pub fn from_label(label: &str) -> Option<Self> {
        match label {
            "preview-primary" => Some(Self::Primary),
            "preview-ground" => Some(Self::Ground),
            "preview-anchor" => Some(Self::Anchor),
            _ => None,
        }
    }

    fn draw(self, pixels: &mut [u32], width: u32, height: u32) {
        if matches!(self, Self::Anchor) {
            for (index, pixel) in pixels.iter_mut().enumerate() {
                let dx = (2 * (index % width as usize) as i32 + 1 - width as i32).abs();
                let dy = (2 * (index / width as usize) as i32 + 1 - height as i32).abs();
                let alpha = if dx <= 2 || dy <= 2 || dx * dx + dy * dy <= 36 { 255 } else { 60_u32.saturating_sub(dx.min(dy) as u32 * 8) };
                *pixel = color(0, 229, 255, alpha);
            }
            return;
        }
        let (red, green, blue) = if matches!(self, Self::Primary) { (255, 64, 64) } else { (255, 192, 64) };
        let border = color(red, green, blue, 255);
        let fill = color(red, green, blue, 26);
        for (y, row) in pixels.chunks_exact_mut(width as usize).enumerate() {
            row.fill(border);
            if y >= 2 && y + 2 < height as usize && width > 4 {
                row[2..width as usize - 2].fill(fill);
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Bounds {
    x: i32,
    y: i32,
    width: u32,
    height: u32,
}

impl Bounds {
    pub fn new(x: i32, y: i32, width: u32, height: u32) -> io::Result<Self> {
        if width == 0 || height == 0 || width > 8192 || height > 8192 || u64::from(width) * u64::from(height) > MAX_PIXELS {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "invalid preview size"));
        }
        Ok(Self { x, y, width, height })
    }
}

pub fn show(kind: Kind, bounds: Bounds) -> io::Result<()> {
    WINDOWS.with_borrow_mut(|windows| {
        let slot = &mut windows[kind as usize];
        if slot.is_none() {
            *slot = Some(PreviewWindow::create()?);
        }
        slot.as_mut().expect("preview window initialized").show(kind, bounds)
    })
}

pub fn hide(kind: Kind) {
    WINDOWS.with_borrow(|windows| {
        if let Some(window) = &windows[kind as usize] {
            window.hide();
        }
    });
}

pub fn hide_all() {
    WINDOWS.with_borrow(|windows| windows.iter().flatten().for_each(PreviewWindow::hide));
}

pub fn destroy_all() {
    WINDOWS.with_borrow_mut(|windows| *windows = [None, None, None]);
}

struct PreviewWindow {
    handle: HWND,
    bounds: Option<Bounds>,
}

impl PreviewWindow {
    fn create() -> io::Result<Self> {
        unsafe {
            let instance = GetModuleHandleW(null_mut());
            if instance.is_null() {
                return Err(io::Error::last_os_error());
            }
            let class = WNDCLASSW { lpfnWndProc: Some(DefWindowProcW), hInstance: instance, lpszClassName: WINDOW_CLASS, ..zeroed() };
            if RegisterClassW(&class) == 0 {
                let error = io::Error::last_os_error();
                if error.raw_os_error() != Some(ERROR_CLASS_ALREADY_EXISTS as i32) {
                    return Err(error);
                }
            }
            let handle = CreateWindowExW(WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TRANSPARENT, WINDOW_CLASS, null_mut(), WS_POPUP, 0, 0, 1, 1, null_mut(), null_mut(), instance, null_mut());
            if handle.is_null() {
                return Err(io::Error::last_os_error());
            }
            Ok(Self { handle, bounds: None })
        }
    }

    fn show(&mut self, kind: Kind, bounds: Bounds) -> io::Result<()> {
        unsafe {
            if self.bounds.is_none_or(|old| old.width != bounds.width || old.height != bounds.height) {
                self.paint(kind, bounds)?;
                self.bounds = Some(bounds);
            } else if self.bounds != Some(bounds) {
                if SetWindowPos(self.handle, null_mut(), bounds.x, bounds.y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE) == 0 {
                    return Err(io::Error::last_os_error());
                }
                self.bounds = Some(bounds);
            }
            if IsWindowVisible(self.handle) == 0 && SetWindowPos(self.handle, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW) == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        }
    }

    fn paint(&self, kind: Kind, bounds: Bounds) -> io::Result<()> {
        let size = SIZE { cx: bounds.width as i32, cy: bounds.height as i32 };
        let position = POINT { x: bounds.x, y: bounds.y };
        let origin = POINT { x: 0, y: 0 };
        let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
        unsafe {
            let dc = CreateCompatibleDC(null_mut());
            if dc.is_null() {
                return Err(io::Error::last_os_error());
            }
            let mut info: BITMAPINFO = zeroed();
            info.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: size.cx, biHeight: -size.cy, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB, ..zeroed() };
            let mut bits = null_mut();
            let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            let result = if bitmap.is_null() || bits.is_null() {
                Err(io::Error::last_os_error())
            } else {
                let previous = SelectObject(dc, bitmap);
                if previous.is_null() {
                    Err(io::Error::last_os_error())
                } else {
                    // The 32-bit top-down DIB has exactly four bytes per pixel. ULW_ALPHA uses premultiplied BGRA.
                    let count = bounds.width as usize * bounds.height as usize;
                    write_bytes(bits.cast::<u32>(), 0, count);
                    kind.draw(slice::from_raw_parts_mut(bits.cast(), count), bounds.width, bounds.height);
                    let updated = UpdateLayeredWindow(self.handle, null_mut(), &position, &size, dc, &origin, 0, &blend, ULW_ALPHA);
                    let result = if updated == 0 { Err(io::Error::last_os_error()) } else { Ok(()) };
                    SelectObject(dc, previous);
                    result
                }
            };
            if !bitmap.is_null() {
                DeleteObject(bitmap);
            }
            DeleteDC(dc);
            result
        }
    }

    fn hide(&self) {
        unsafe {
            ShowWindow(self.handle, SW_HIDE);
        }
    }
}

impl Drop for PreviewWindow {
    fn drop(&mut self) {
        unsafe {
            DestroyWindow(self.handle);
        }
    }
}

fn color(red: u32, green: u32, blue: u32, alpha: u32) -> u32 {
    let premultiply = |channel: u32| (channel * alpha + 127) / 255;
    (alpha << 24) | (premultiply(red) << 16) | (premultiply(green) << 8) | premultiply(blue)
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowLongW, GetWindowRect, IsIconic, GWL_EXSTYLE};

    #[test]
    fn minimizes_and_restores_only_the_window_minimized_by_the_overlay() {
        use crate::game_visibility::{minimize_main, restore_main};

        let mut window = PreviewWindow::create().unwrap();
        assert!(!minimize_main(window.handle));
        window.show(Kind::Primary, Bounds::new(-30000, -30000, 50, 20).unwrap()).unwrap();
        assert!(minimize_main(window.handle));
        assert_ne!(unsafe { IsWindowVisible(window.handle) }, 0);
        assert_ne!(unsafe { IsIconic(window.handle) }, 0);
        assert!(!minimize_main(window.handle));
        restore_main(window.handle, false);
        assert_ne!(unsafe { IsIconic(window.handle) }, 0);
        restore_main(window.handle, true);
        assert_eq!(unsafe { IsIconic(window.handle) }, 0);
        assert_ne!(unsafe { GetForegroundWindow() }, window.handle);
        assert!(minimize_main(window.handle));
        window.hide();
        restore_main(window.handle, true);
        assert_eq!(unsafe { IsWindowVisible(window.handle) }, 0);
    }

    #[test]
    fn paints_marker_and_frames_with_premultiplied_alpha() {
        let mut pixels = [0; 24 * 24];
        Kind::Primary.draw(&mut pixels, 24, 24);
        assert_eq!(pixels[0], 0xffff4040);
        assert_eq!(pixels[12 * 24 + 12], 0x1a1a0707);
        Kind::Ground.draw(&mut pixels, 24, 24);
        assert_eq!(pixels[0], 0xffffc040);
        Kind::Anchor.draw(&mut pixels, 24, 24);
        assert_eq!(pixels[0], 0);
        assert_eq!(pixels[12 * 24 + 12], 0xff00e5ff);
    }

    #[test]
    fn shows_moves_and_hides_a_native_preview_without_taking_focus() {
        // Keep the Win32 smoke test off-screen so it can't cover the desktop.
        let mut window = PreviewWindow::create().unwrap();
        window.show(Kind::Primary, Bounds::new(-30000, -30000, 50, 20).unwrap()).unwrap();
        window.show(Kind::Primary, Bounds::new(-30100, -29900, 50, 20).unwrap()).unwrap();
        window.show(Kind::Primary, Bounds::new(-30100, -29900, 60, 25).unwrap()).unwrap();
        unsafe {
            let mut rect: RECT = zeroed();
            assert_ne!(GetWindowRect(window.handle, &mut rect), 0);
            assert_eq!((rect.left, rect.top, rect.right - rect.left, rect.bottom - rect.top), (-30100, -29900, 60, 25));
            let styles = WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_LAYERED;
            assert_eq!(GetWindowLongW(window.handle, GWL_EXSTYLE) as u32 & styles, styles);
            assert_ne!(IsWindowVisible(window.handle), 0);
            assert_ne!(GetForegroundWindow(), window.handle);
        }
        use windows_sys::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;
        let cloak_flags = || {
            let mut flags = 0u32;
            let result = unsafe {
                DwmGetWindowAttribute(window.handle, DWMWA_CLOAKED as u32, (&mut flags as *mut u32).cast(), std::mem::size_of::<u32>() as u32)
            };
            assert!(result >= 0);
            flags
        };
        let enabled = crate::game_visibility::suspend(window.handle).unwrap();
        assert!(enabled);
        assert_ne!(cloak_flags(), 0);
        assert_ne!(unsafe { IsWindowVisible(window.handle) }, 0);
        assert_eq!(unsafe { IsWindowEnabled(window.handle) }, 0);
        window.hide();
        crate::game_visibility::resume(window.handle, enabled);
        assert_eq!(cloak_flags(), 0);
        assert_ne!(unsafe { IsWindowEnabled(window.handle) }, 0);
        assert_eq!(unsafe { IsWindowVisible(window.handle) }, 0);
    }
}
