use std::io;
use std::ptr::{null, null_mut};

use serde::{Deserialize, Serialize};
use windows_sys::Win32::Graphics::Gdi::{BitBlt, CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, EnumDisplayMonitors, GdiFlush, GetDC, GetMonitorInfoW, MonitorFromPoint, ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, CAPTUREBLT, DIB_RGB_COLORS, HBITMAP, HDC, HGDIOBJ, HMONITOR, MONITORINFO, MONITOR_DEFAULTTONULL, SRCCOPY};
use windows_sys::Win32::Foundation::{LPARAM, POINT, RECT};
use windows_sys::Win32::UI::HiDpi::{SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetCursorPos, GetForegroundWindow, GetWindowRect};

struct DpiScope(DPI_AWARENESS_CONTEXT);

impl Drop for DpiScope {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { SetThreadDpiAwarenessContext(self.0) };
        }
    }
}

struct Screen(HDC);

impl Drop for Screen {
    fn drop(&mut self) {
        unsafe { ReleaseDC(null_mut(), self.0) };
    }
}

struct Memory(HDC);

impl Drop for Memory {
    fn drop(&mut self) {
        unsafe { DeleteDC(self.0) };
    }
}

struct Bitmap(HBITMAP);

impl Drop for Bitmap {
    fn drop(&mut self) {
        unsafe { DeleteObject(self.0) };
    }
}

struct Selection(HDC, HGDIOBJ);

impl Drop for Selection {
    fn drop(&mut self) {
        unsafe { SelectObject(self.0, self.1) };
    }
}

pub fn cursor() -> Option<(i32, i32)> {
    let _dpi = DpiScope(unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) });
    let mut point = POINT { x: 0, y: 0 };
    (unsafe { GetCursorPos(&mut point) } != 0).then_some((point.x, point.y))
}

pub fn monitor_at(x: i32, y: i32) -> Option<[i32; 4]> {
    let _dpi = DpiScope(unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) });
    let monitor = unsafe { MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONULL) };
    if monitor.is_null() {
        return None;
    }
    let mut info = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..unsafe { std::mem::zeroed() } };
    if unsafe { GetMonitorInfoW(monitor, &mut info) } == 0 {
        return None;
    }
    let bounds = info.rcMonitor;
    Some([bounds.left, bounds.top, bounds.right, bounds.bottom])
}

pub fn foreground_mode(cursor_x: i32, cursor_y: i32) -> Option<&'static str> {
    let _dpi = DpiScope(unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) });
    let [left, top, right, bottom] = monitor_at(cursor_x, cursor_y)?;
    let hwnd = unsafe { GetForegroundWindow() };
    let mut rect = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    if hwnd.is_null() || unsafe { GetWindowRect(hwnd, &mut rect) } == 0 {
        return None;
    }
    Some(if rect.left <= left && rect.top <= top && rect.right >= right && rect.bottom >= bottom { "full" } else { "win" })
}

#[derive(Clone, Copy, Deserialize)]
pub struct CaptureRect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl CaptureRect {
    pub fn clamp(mut self, monitor: Option<[i32; 4]>) -> Self {
        if let Some([left, top, right, bottom]) = monitor {
            self.width = self.width.clamp(0, right - left);
            self.height = self.height.clamp(0, bottom - top);
            self.x = self.x.clamp(left, right - self.width);
            self.y = self.y.clamp(top, bottom - self.height);
        }
        self
    }

    pub fn pixels(self) -> io::Result<Vec<u8>> {
        if !(1..=32768).contains(&self.width) || !(1..=32768).contains(&self.height) || i64::from(self.width) * i64::from(self.height) > 64_000_000 {
            return Err(io::Error::other("invalid screen capture dimensions"));
        }
        let mut pixels = vec![0; self.width as usize * self.height as usize * 4];
        screen(&mut pixels, self.x, self.y, self.width as u32, self.height as u32)?;
        Ok(pixels)
    }

    pub fn image(self, red_mask: bool) -> io::Result<crate::tooltip::Image> {
        Ok(crate::tooltip::Image::from_bgr(&self.pixels()?, self.width as usize, self.height as usize, 4, red_mask))
    }
}

#[derive(Serialize)]
pub struct DisplayBounds {
    left: i32,
    top: i32,
    width: i32,
    height: i32,
}

pub fn monitors() -> io::Result<Vec<DisplayBounds>> {
    unsafe extern "system" fn collect(_: HMONITOR, _: HDC, rect: *mut RECT, data: LPARAM) -> i32 {
        let monitors = unsafe { &mut *(data as *mut Vec<RECT>) };
        monitors.push(unsafe { *rect });
        1
    }
    let _dpi = DpiScope(unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) });
    let mut monitors = Vec::<RECT>::new();
    if unsafe { EnumDisplayMonitors(null_mut(), null(), Some(collect), (&mut monitors as *mut Vec<RECT>) as LPARAM) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let Some(mut virtual_screen) = monitors.first().copied() else {
        return Ok(Vec::new());
    };
    for rect in &monitors {
        virtual_screen.left = virtual_screen.left.min(rect.left);
        virtual_screen.top = virtual_screen.top.min(rect.top);
        virtual_screen.right = virtual_screen.right.max(rect.right);
        virtual_screen.bottom = virtual_screen.bottom.max(rect.bottom);
    }
    let all = std::iter::once(virtual_screen).chain(monitors).map(|rect| DisplayBounds { left: rect.left, top: rect.top, width: rect.right - rect.left, height: rect.bottom - rect.top }).collect();
    Ok(all)
}

pub fn screen(pixels: &mut [u8], x: i32, y: i32, width: u32, height: u32) -> io::Result<()> {
    let width = i32::try_from(width).map_err(io::Error::other)?;
    let height = i32::try_from(height).map_err(io::Error::other)?;
    let _dpi = DpiScope(unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) });
    let desktop = unsafe { GetDC(null_mut()) };
    if desktop.is_null() {
        return Err(io::Error::last_os_error());
    }
    let desktop = Screen(desktop);
    let target = unsafe { CreateCompatibleDC(desktop.0) };
    if target.is_null() {
        return Err(io::Error::last_os_error());
    }
    let target = Memory(target);
    let header = BITMAPINFOHEADER { biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32, biWidth: width, biHeight: -height, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB, ..unsafe { std::mem::zeroed() } };
    let info = BITMAPINFO { bmiHeader: header, bmiColors: [unsafe { std::mem::zeroed() }] };
    let mut buffer = null_mut();
    let bitmap = unsafe { CreateDIBSection(desktop.0, &info, DIB_RGB_COLORS, &mut buffer, null_mut(), 0) };
    if bitmap.is_null() {
        return Err(io::Error::last_os_error());
    }
    let bitmap = Bitmap(bitmap);
    if buffer.is_null() {
        return Err(io::Error::other("empty capture bitmap"));
    }
    let previous = unsafe { SelectObject(target.0, bitmap.0) };
    if previous.is_null() {
        return Err(io::Error::last_os_error());
    }
    let _selection = Selection(target.0, previous);
    if unsafe { BitBlt(target.0, 0, 0, width, height, desktop.0, x, y, SRCCOPY | CAPTUREBLT) } == 0 {
        return Err(io::Error::last_os_error());
    }
    if unsafe { GdiFlush() } == 0 {
        return Err(io::Error::last_os_error());
    }
    pixels.copy_from_slice(unsafe { std::slice::from_raw_parts(buffer.cast(), pixels.len()) });
    Ok(())
}
