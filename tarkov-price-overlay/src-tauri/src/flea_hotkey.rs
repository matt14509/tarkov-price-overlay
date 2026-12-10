use std::os::windows::process::CommandExt;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};

use tauri::{AppHandle, Emitter};
use windows_sys::Win32::Foundation::POINT;
use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;
use windows_sys::Win32::UI::WindowsAndMessaging::GetPhysicalCursorPos;

#[derive(Default)]
pub enum Gesture {
    #[default]
    Idle,
    Armed,
    Blocked,
}

impl Gesture {
    pub fn sample(&mut self, alt: bool, shift: bool, other: bool) -> bool {
        if !alt && !shift {
            return matches!(std::mem::take(self), Self::Armed) && !other;
        }
        if other {
            *self = Self::Blocked;
        } else if alt && shift && matches!(self, Self::Idle) {
            *self = Self::Armed;
        }
        false
    }

    pub fn tracking(&self) -> bool {
        !matches!(self, Self::Idle)
    }
}

static BUSY: AtomicBool = AtomicBool::new(false);

fn run_at(point: POINT) -> Result<String, String> {
    let app = std::env::current_exe().map_err(|error| error.to_string())?;
    let helper = app.with_file_name("tarkov-flea.exe");
    let output = Command::new(&helper)
        .args(["--once", &point.x.to_string(), &point.y.to_string()])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|error| format!("Не удалось запустить продажу: {error}"))?;
    let (stream, fallback) = if output.status.success() {
        (&output.stdout, "Команда размещения отправлена.")
    } else {
        (&output.stderr, "Продажа остановлена.")
    };
    Ok(String::from_utf8_lossy(stream).lines().rev().find(|line| !line.trim().is_empty())
        .unwrap_or(fallback).to_owned())
}

pub fn start(app: &AppHandle) {
    let mut point = POINT { x: 0, y: 0 };
    if unsafe { GetPhysicalCursorPos(&mut point) } == 0 || BUSY.swap(true, Ordering::AcqRel) {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        let message = run_at(point).unwrap_or_else(|error| error);
        let _ = app.emit("flea-sale-status", message);
        BUSY.store(false, Ordering::Release);
    });
}

#[cfg(test)]
mod tests {
    use super::Gesture;

    #[test]
    fn alt_shift_fires_once_on_release_and_ignores_other_shortcuts() {
        let mut gesture = Gesture::default();
        assert!(!gesture.sample(true, false, false));
        assert!(!gesture.sample(true, true, false));
        assert!(!gesture.sample(false, true, false));
        assert!(gesture.sample(false, false, false));
        assert!(!gesture.sample(false, false, false));

        assert!(!gesture.sample(true, true, true));
        assert!(!gesture.sample(false, true, false));
        assert!(!gesture.sample(false, false, false));
    }

    #[test]
    fn ctrl_alt_cannot_arm_a_sale() {
        let mut gesture = Gesture::default();
        assert!(!gesture.sample(true, false, true));
        assert!(!gesture.sample(true, false, false));
        assert!(!gesture.sample(false, false, false));
        assert!(!gesture.sample(true, true, false));
        assert!(!gesture.sample(true, false, true));
        assert!(!gesture.sample(false, false, false));
    }
}
