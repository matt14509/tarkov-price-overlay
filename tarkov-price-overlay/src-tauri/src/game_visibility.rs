use std::collections::{hash_map::Entry, HashMap};
use std::mem::size_of;
use std::sync::{atomic::{AtomicBool, Ordering}, Arc};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{CloseHandle, HWND, LPARAM};
use windows_sys::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_CLOAK};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcessId, OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    EnableWindow, GetAsyncKeyState, IsWindowEnabled, VK_LWIN, VK_MENU, VK_RWIN,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClassNameW, GetForegroundWindow, GetWindowThreadProcessId, IsIconic,
    IsWindowVisible, ShowWindow, SW_SHOWNOACTIVATE, SW_SHOWMINNOACTIVE,
};

static AUTO_HIDDEN: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Foreground {
    Game,
    Overlay,
    Shell,
    Desktop,
    Other,
    None,
}

fn window_process(window: HWND) -> u32 {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(window, &mut pid) };
    pid
}

fn shell_class(class: &str) -> Option<Foreground> {
    match class {
        "Progman" | "WorkerW" => Some(Foreground::Desktop),
        "#32771" | "TaskSwitcherWnd" | "MultitaskingViewFrame" | "XamlExplorerHostIslandWindow"
        | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" | "TaskListThumbnailWnd" => Some(Foreground::Shell),
        _ => None,
    }
}

fn classify_image(name: &str) -> Foreground {
    if name.eq_ignore_ascii_case("EscapeFromTarkov.exe") {
        return Foreground::Game;
    }
    if [
        "StartMenuExperienceHost.exe", "ShellExperienceHost.exe", "SearchHost.exe",
        "SearchApp.exe", "SearchUI.exe",
    ].iter().any(|process| name.eq_ignore_ascii_case(process)) {
        return Foreground::Shell;
    }
    Foreground::Other
}

fn classify(window: HWND) -> Foreground {
    if window.is_null() {
        return Foreground::None;
    }
    let pid = window_process(window);
    if pid == unsafe { GetCurrentProcessId() } {
        return Foreground::Overlay;
    }
    let mut name = [0u16; 128];
    let len = unsafe { GetClassNameW(window, name.as_mut_ptr(), name.len() as i32) };
    if let Some(shell) = shell_class(&String::from_utf16_lossy(&name[..len as usize])) {
        return shell;
    }
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if process.is_null() {
        return Foreground::Other;
    }
    let mut path = [0u16; 520];
    let mut len = path.len() as u32;
    let ok = unsafe { QueryFullProcessImageNameW(process, 0, path.as_mut_ptr(), &mut len) };
    unsafe { CloseHandle(process) };
    if ok != 0 {
        let path = String::from_utf16_lossy(&path[..len as usize]);
        classify_image(path.rsplit('\\').next().unwrap_or_default())
    } else {
        Foreground::Other
    }
}

pub fn foreground_kind() -> &'static str {
    match classify(unsafe { GetForegroundWindow() }) {
        Foreground::Game => "game",
        Foreground::Overlay => "overlay",
        Foreground::Shell | Foreground::Desktop | Foreground::Other => "other",
        Foreground::None => "none",
    }
}

fn should_hide(foreground: Foreground, running: bool, minimized: bool, hidden: bool) -> bool {
    running && match foreground {
        Foreground::Game | Foreground::Overlay => false,
        Foreground::Shell | Foreground::None => hidden,
        Foreground::Desktop => minimized || hidden,
        Foreground::Other => true,
    }
}

fn cloak(window: HWND, value: bool) -> bool {
    let value = i32::from(value);
    unsafe {
        DwmSetWindowAttribute(window, DWMWA_CLOAK as u32, (&value as *const i32).cast(), size_of::<i32>() as u32) >= 0
    }
}

pub(crate) fn suspend(window: HWND) -> Option<bool> {
    if !cloak(window, true) {
        return None;
    }
    let enabled = unsafe { IsWindowEnabled(window) != 0 };
    if enabled {
        unsafe { EnableWindow(window, 0) };
    }
    Some(enabled)
}

pub(crate) fn resume(window: HWND, enabled: bool) {
    cloak(window, false);
    if enabled {
        unsafe { EnableWindow(window, 1) };
    }
}

unsafe extern "system" fn collect_window(window: HWND, data: LPARAM) -> i32 {
    if window_process(window) == unsafe { GetCurrentProcessId() } {
        unsafe { (*(data as *mut Vec<HWND>)).push(window) };
    }
    1
}

pub fn block_passive_reveal() -> bool {
    AUTO_HIDDEN.load(Ordering::Relaxed)
}

pub(crate) fn minimize_main(window: HWND) -> bool {
    unsafe {
        if IsWindowVisible(window) == 0 || IsIconic(window) != 0 {
            return false;
        }
        ShowWindow(window, SW_SHOWMINNOACTIVE);
        IsIconic(window) != 0
    }
}

pub(crate) fn restore_main(window: HWND, auto_minimized: bool) {
    unsafe {
        if auto_minimized && IsWindowVisible(window) != 0 && IsIconic(window) != 0 {
            ShowWindow(window, SW_SHOWNOACTIVATE);
        }
    }
}

pub fn watch(main_window: isize, stop: Arc<AtomicBool>) {
    std::thread::spawn(move || {
        let main_window = main_window as HWND;
        let mut running = crate::game_running();
        let mut checked_at = Instant::now();
        let mut previous = std::ptr::null_mut();
        let mut foreground = Foreground::None;
        let mut game = std::ptr::null_mut();
        let mut hidden = false;
        let mut auto_minimized = false;
        let mut background_since = None;
        let mut windows = Vec::new();
        let mut cloaked = HashMap::new();
        while !stop.load(Ordering::Relaxed) {
            let window = unsafe { GetForegroundWindow() };
            if window != previous {
                previous = window;
                foreground = classify(window);
                background_since = None;
            }
            if foreground == Foreground::Game {
                running = true;
                game = window;
                checked_at = Instant::now();
            } else if checked_at.elapsed() >= Duration::from_secs(2) {
                running = crate::game_running();
                checked_at = Instant::now();
                if !running {
                    game = std::ptr::null_mut();
                }
            }
            let hide = should_hide(foreground, running, !game.is_null() && unsafe { IsIconic(game) != 0 }, hidden);
            if hide && !hidden {
                let switching = [VK_MENU, VK_LWIN, VK_RWIN]
                    .iter().any(|&key| unsafe { GetAsyncKeyState(i32::from(key)) } < 0);
                if switching {
                    background_since = None;
                } else {
                    let since = background_since.get_or_insert_with(Instant::now);
                    hidden = since.elapsed() >= Duration::from_millis(240);
                }
            } else {
                hidden = hide;
                background_since = None;
            }
            AUTO_HIDDEN.store(hidden, Ordering::Relaxed);
            if hidden {
                // Keep the main window selectable via Alt+Tab. Auxiliary windows preserve their show state.
                if matches!(foreground, Foreground::Other | Foreground::Desktop) && minimize_main(main_window) {
                    auto_minimized = true;
                }
                windows.clear();
                unsafe { EnumWindows(Some(collect_window), (&mut windows as *mut Vec<HWND>) as LPARAM) };
                cloaked.retain(|&window, _| window_process(window) == unsafe { GetCurrentProcessId() });
                for &window in &windows {
                    if window == main_window {
                        continue;
                    }
                    if let Entry::Vacant(slot) = cloaked.entry(window) {
                        if let Some(enabled) = suspend(window) {
                            slot.insert(enabled);
                        }
                    }
                }
            } else {
                restore_main(main_window, auto_minimized);
                auto_minimized = false;
                for (window, enabled) in cloaked.drain() {
                    if window_process(window) == unsafe { GetCurrentProcessId() } {
                        resume(window, enabled);
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(120));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::{classify_image, shell_class, should_hide, Foreground::*};

    #[test]
    fn changes_visibility_only_for_a_selected_window_or_minimized_game_on_desktop() {
        assert!(!should_hide(Game, true, false, true));
        assert!(should_hide(Other, true, false, false));
        assert!(!should_hide(None, true, false, false));
        assert!(!should_hide(Shell, true, true, false));
        assert!(should_hide(Shell, true, true, true));
        assert!(!should_hide(Overlay, true, true, false));
        assert!(!should_hide(Overlay, true, true, true));
        assert!(should_hide(Desktop, true, true, false));
        assert!(!should_hide(Desktop, true, false, false));
        assert!(!should_hide(Other, false, false, true));
    }

    #[test]
    fn distinguishes_the_windows_switcher_and_start_from_explorer_and_other_apps() {
        assert!(matches!(shell_class("MultitaskingViewFrame"), Some(Shell)));
        assert!(matches!(shell_class("XamlExplorerHostIslandWindow"), Some(Shell)));
        assert!(matches!(shell_class("CabinetWClass"), Option::None));
        assert!(matches!(classify_image("STARTMENUEXPERIENCEHOST.EXE"), Shell));
        assert!(matches!(classify_image("explorer.exe"), Other));
        assert!(matches!(classify_image("EscapeFromTarkov.exe"), Game));
    }
}
