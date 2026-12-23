use std::os::windows::process::CommandExt;
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_notification::NotificationExt;
use windows_sys::Win32::Foundation::POINT;
use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{VK_CONTROL, VK_LSHIFT, VK_LWIN, VK_MENU, VK_RMENU, VK_RWIN, VK_SHIFT};
use windows_sys::Win32::UI::WindowsAndMessaging::GetPhysicalCursorPos;

use crate::{async_key, get_foreground_kind, parse_poll_key};

const CTRL: u8 = 1;
const SHIFT: u8 = 2;
const ALT: u8 = 4;
const META: u8 = 8;

fn is_modifier(vk: u16) -> bool {
    matches!(vk, VK_CONTROL | VK_SHIFT | VK_MENU | VK_LWIN | VK_RWIN | VK_LSHIFT..=VK_RMENU)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Binding {
    modifiers: u8,
    key: Option<u16>,
}

impl Binding {
    pub fn parse(accelerator: &str) -> Option<Self> {
        let mut binding = Self { modifiers: 0, key: None };
        for token in accelerator.split('+') {
            let modifier = match token.to_ascii_lowercase().as_str() {
                "ctrl" => CTRL,
                "shift" => SHIFT,
                "alt" => ALT,
                "meta" => META,
                _ => {
                    if binding.key.is_some() {
                        return None;
                    }
                    binding.key = Some(parse_poll_key(token)?.vk);
                    continue;
                }
            };
            if binding.modifiers & modifier != 0 {
                return None;
            }
            binding.modifiers |= modifier;
        }
        (binding.key.is_some() || binding.modifiers.count_ones() >= 2).then_some(binding)
    }

    pub fn poll(self, gesture: &mut Gesture, mouse_down: bool) -> bool {
        let mut held_modifiers = 0;
        for (vk, modifier) in [(VK_CONTROL, CTRL), (VK_SHIFT, SHIFT), (VK_MENU, ALT), (VK_LWIN, META), (VK_RWIN, META)] {
            if held(vk) {
                held_modifiers |= modifier;
            }
        }
        let key_down = self.key.is_some_and(held);
        let any_down = key_down || held_modifiers & self.modifiers != 0;
        let all_down = (self.key.is_none() || key_down) && held_modifiers & self.modifiers == self.modifiers;
        if !all_down && !gesture.tracking() {
            return false;
        }
        let other = mouse_down || held_modifiers & !self.modifiers != 0 || get_foreground_kind() != "game" || (0x08..=0xfe).any(|vk| Some(vk) != self.key && !is_modifier(vk) && held(vk));
        gesture.sample(any_down, all_down, other)
    }
}

fn held(vk: u16) -> bool {
    async_key(vk) & 0x8000 != 0
}

#[derive(Default)]
pub enum Gesture {
    #[default]
    Idle,
    Armed,
    Blocked,
}

impl Gesture {
    fn sample(&mut self, any_down: bool, all_down: bool, other: bool) -> bool {
        if !any_down {
            return matches!(std::mem::take(self), Self::Armed) && !other;
        }
        if other {
            *self = Self::Blocked;
        } else if all_down && matches!(self, Self::Idle) {
            *self = Self::Armed;
        }
        false
    }

    fn tracking(&self) -> bool {
        !matches!(self, Self::Idle)
    }
}

static BUSY: AtomicBool = AtomicBool::new(false);
static PRICE_GAP: AtomicU8 = AtomicU8::new(20);

pub fn set_price_gap(percent: u8) -> Result<(), String> {
    if percent > 100 {
        return Err("Порог разницы цены должен быть от 0 до 100%.".into());
    }
    PRICE_GAP.store(percent, Ordering::Relaxed);
    Ok(())
}

#[derive(Clone, Serialize)]
struct SaleStatus {
    message: String,
    finished: bool,
}

fn report(app: &AppHandle, message: String, finished: bool) {
    println!("[flea] {message}");
    let hidden = app.get_webview_window("main").is_none_or(|window| !window.is_visible().unwrap_or(false) || window.is_minimized().unwrap_or(false));
    if finished && hidden {
        let _ = app.notification().builder().title("Tarkov Price Overlay").body(&message).show();
    }
    let _ = app.emit("flea-sale-status", SaleStatus { message, finished });
}

fn run_at(point: POINT, gap_percent: u8) -> Result<String, String> {
    let app = std::env::current_exe().map_err(|error| error.to_string())?;
    let helper = app.with_file_name("tarkov-flea.exe");
    let output = Command::new(&helper)
        .args(["--once", &point.x.to_string(), &point.y.to_string(), &gap_percent.to_string()])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|error| format!("Не удалось запустить продажу: {error}"))?;
    let (stream, fallback) = if output.status.success() {
        (&output.stdout, "Команда размещения отправлена.".to_owned())
    } else {
        (&output.stderr, format!("Помощник барахолки завершился с ошибкой ({}). Лот мог не разместиться.", output.status))
    };
    Ok(String::from_utf8_lossy(stream).lines().rev().find(|line| !line.trim().is_empty()).map(str::to_owned).unwrap_or(fallback))
}

pub fn start(app: &AppHandle) {
    if BUSY.swap(true, Ordering::AcqRel) {
        return;
    }
    let mut point = POINT { x: 0, y: 0 };
    let have_cursor = unsafe { GetPhysicalCursorPos(&mut point) } != 0;
    let app = app.clone();
    let gap_percent = PRICE_GAP.load(Ordering::Relaxed);
    std::thread::spawn(move || {
        let message = if have_cursor {
            report(&app, "Готовлю лот для барахолки…".into(), false);
            run_at(point, gap_percent).unwrap_or_else(|error| error)
        } else {
            "Не удалось определить положение курсора. Лот не размещён.".into()
        };
        report(&app, message, true);
        BUSY.store(false, Ordering::Release);
    });
}

#[cfg(test)]
mod tests {
    use super::{is_modifier, Binding, Gesture};
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{VK_LMENU, VK_LSHIFT, VK_RSHIFT, VK_SHIFT, VK_SPACE};

    #[test]
    fn both_physical_shift_keys_are_excluded_from_extra_input() {
        assert!(is_modifier(VK_SHIFT));
        assert!(is_modifier(VK_LSHIFT));
        assert!(is_modifier(VK_RSHIFT));
        assert!(is_modifier(VK_LMENU));
        assert!(!is_modifier(VK_SPACE));
    }

    #[test]
    fn binding_parses_modifier_chords_and_regular_keys() {
        assert_eq!(Binding::parse("Alt+Shift"), Some(Binding { modifiers: super::ALT | super::SHIFT, key: None }));
        assert_eq!(Binding::parse("Shift+Alt"), Binding::parse("Alt+Shift"));
        assert_eq!(Binding::parse("Ctrl+F8"), Some(Binding { modifiers: super::CTRL, key: Some(0x77) }));
        assert_eq!(Binding::parse("F8"), Some(Binding { modifiers: 0, key: Some(0x77) }));
        for invalid in ["", "Alt", "Alt+Alt", "Ctrl+F8+F9", "Alt++Shift", "MouseX1"] {
            assert_eq!(Binding::parse(invalid), None);
        }
    }

    #[test]
    fn chord_fires_once_after_all_keys_are_released() {
        let mut gesture = Gesture::default();
        assert!(!gesture.sample(true, false, false));
        assert!(!gesture.sample(true, true, false));
        assert!(!gesture.sample(true, false, false));
        assert!(gesture.sample(false, false, false));
        assert!(!gesture.sample(false, false, false));

        assert!(!gesture.sample(true, true, true));
        assert!(!gesture.sample(true, false, false));
        assert!(!gesture.sample(false, false, false));
    }

    #[test]
    fn interfering_input_cancels_the_gesture() {
        let mut gesture = Gesture::default();
        assert!(!gesture.sample(true, false, true));
        assert!(!gesture.sample(true, false, false));
        assert!(!gesture.sample(false, false, false));
        assert!(!gesture.sample(true, true, false));
        assert!(!gesture.sample(true, false, true));
        assert!(!gesture.sample(false, false, false));
    }

    #[test]
    fn rebind_while_keys_are_held_requires_a_fresh_press() {
        let mut gesture = Gesture::Blocked;
        assert!(!gesture.sample(true, true, false));
        assert!(!gesture.sample(false, false, false));
        assert!(!gesture.sample(true, true, false));
        assert!(gesture.sample(false, false, false));
    }
}
