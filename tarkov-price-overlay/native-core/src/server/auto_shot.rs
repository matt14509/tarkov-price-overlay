use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use axum::extract::State;
use axum::http::StatusCode;
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};

use dact_native::game_paths::{read_json, save_json};
use crate::raid_logs::ScreenshotPhase;
use crate::{error, App, HttpResult};

const PAUSE: u16 = 0x13;
const PRINT: u16 = 0x2c;
const EXIT_LIST_DELAY: f64 = 2.2;
const MODIFIERS: [u16; 5] = [0x10, 0x11, 0x12, 0x5b, 0x5c];

fn key(name: &str) -> Option<u16> {
    match name {
        "Pause" => Some(PAUSE), "PrintScreen" => Some(PRINT), "Insert" => Some(0x2d), "Delete" => Some(0x2e), "Home" => Some(0x24), "End" => Some(0x23), "PageUp" => Some(0x21), "PageDown" => Some(0x22), "Space" => Some(0x20), "ScrollLock" => Some(0x91),
        value if value.len() == 1 && (value.as_bytes()[0].is_ascii_uppercase() || value.as_bytes()[0].is_ascii_digit()) => Some(u16::from(value.as_bytes()[0])),
        value if value.starts_with('F') => value[1..].parse::<u16>().ok().filter(|value| (1..=12).contains(value)).map(|value| 0x6f + value),
        _ => None,
    }
}

fn name(vk: u16) -> String {
    match vk {
        PAUSE => "Pause".into(), PRINT => "PrintScreen".into(), 0x2d => "Insert".into(), 0x2e => "Delete".into(), 0x24 => "Home".into(), 0x23 => "End".into(), 0x21 => "PageUp".into(), 0x22 => "PageDown".into(), 0x20 => "Space".into(), 0x91 => "ScrollLock".into(),
        0x70..=0x7b => format!("F{}", vk - 0x6f),
        value => char::from_u32(u32::from(value)).unwrap_or('?').to_string(),
    }
}

fn game_key(document: &Value) -> u16 {
    let rows = document["keyBindings"].as_array().or_else(|| document["allKeyBindings"].as_array());
    for row in rows.into_iter().flatten().filter(|row| row["keyName"] == "MakeScreenshot") {
        for variant in row["variants"].as_array().into_iter().flatten() {
            let Some(codes) = variant["keyCode"].as_array().filter(|codes| codes.len() == 1) else {
                continue;
            };
            let name = codes[0].as_str().unwrap_or_default();
            if matches!(name, "Print" | "SysReq") {
                return PRINT;
            }
            if let Some(vk) = key(name.strip_prefix("Alpha").unwrap_or(name)) {
                return vk;
            }
        }
    }
    PRINT
}

fn exit_binding(document: &Value) -> Option<(u16, bool)> {
    let rows = document["keyBindings"].as_array().or_else(|| document["allKeyBindings"].as_array())?;
    let row = rows.iter().find(|row| row["keyName"] == "WatchTimerAndExits")?;
    let double = match row["pressType"].as_str()? {
        "Press" | "Release" => false,
        "DoubleClick" => true,
        _ => return None,
    };
    row["variants"].as_array()?.iter().find_map(|variant| {
        let [code] = variant["keyCode"].as_array()?.as_slice() else { return None };
        let code = code.as_str()?;
        key(code.strip_prefix("Alpha").unwrap_or(code)).map(|vk| (vk, double))
    })
}

#[derive(Default)]
struct ExitCapture {
    binding: Option<(u16, bool)>,
    start: Option<i64>,
    opened: Option<i64>,
    pending: Option<(f64, Option<u16>)>,
    captured_at: Option<f64>,
}

pub struct Controller {
    exits: ExitCapture,
    path: PathBuf,
    at: Instant,
    game_key_at: Option<Instant>,
    game_key: u16,
    toggle: u16,
    manual: Option<u16>,
    enabled: bool,
    in_game: bool,
    in_raid: bool,
    deploying: Option<i64>,
    deployment_captured: Option<i64>,
    next_raid_check: f64,
    previous_down: bool,
    manual_down: bool,
    next_shot: f64,
    suppress_until: f64,
    count: u64,
    error: Option<&'static str>,
}

impl Controller {
    pub fn load(directory: &Path) -> Self {
        let path = directory.join("screenshot-keys.json");
        let value = read_json(&path).unwrap_or_default();
        let (toggle, manual) = parse_keys(value["key"].as_str().unwrap_or("Pause"), value["manual_key"].as_str()).unwrap_or((PAUSE, None));
        Self { exits: ExitCapture::default(), path, at: Instant::now(), game_key_at: None, game_key: PRINT, toggle, manual, enabled: false, in_game: false, in_raid: false, deploying: None, deployment_captured: None, next_raid_check: 0.0, previous_down: false, manual_down: false, next_shot: 0.0, suppress_until: 0.0, count: 0, error: None }
    }

    fn refresh_game_key(&mut self) {
        if self.game_key_at.is_some_and(|at| at.elapsed() < Duration::from_secs(5)) {
            return;
        }
        self.game_key_at = Some(Instant::now());
        if let Some(path) = std::env::var_os("APPDATA").map(PathBuf::from).map(|path| path.join("Battlestate Games/Escape from Tarkov/Settings/Control.ini")) {
            if let Ok(value) = read_json(&path) {
                self.game_key = game_key(&value);
                self.exits.binding = exit_binding(&value);
            }
        }
    }

    pub fn status(&mut self) -> Value {
        self.refresh_game_key();
        json!({"enabled": self.enabled, "in_game": self.in_game, "in_raid": self.enabled && self.in_raid, "interval_ms": 3000, "count": self.count, "error": self.error, "key": name(self.toggle), "manual_key": self.manual.map(name), "game_key": name(self.game_key)})
    }

    fn enable(&mut self, enabled: bool) {
        if enabled == self.enabled {
            return;
        }
        self.enabled = enabled;
        self.error = None;
        if enabled {
            self.next_shot = 0.0;
            self.next_raid_check = 0.0;
        } else {
            self.in_game = false;
            self.suppress_until = 0.0;
        }
    }

    fn set_keys(&mut self, request: Keys) -> Result<Value, &'static str> {
        self.refresh_game_key();
        let (toggle, manual) = parse_keys(&request.key, request.manual_key.as_deref())?;
        if manual.is_none() && toggle == self.game_key {
            return Err("duplicate_screenshot_key");
        }
        save_json(&self.path, &json!({"key": request.key, "manual_key": request.manual_key})).map_err(|_| "settings_save_failed")?;
        if toggle != self.toggle {
            self.previous_down = key_state(toggle) & 0x8000 != 0;
            self.suppress_until = 0.0;
        }
        if manual != self.manual {
            self.manual_down = manual.is_some_and(|vk| key_state(vk) & 0x8000 != 0);
        }
        self.toggle = toggle;
        self.manual = manual;
        Ok(self.status())
    }

    fn step(&mut self, now: f64, key_state: impl Fn(u16) -> u16, focused: impl Fn() -> bool, phase: impl FnOnce() -> ScreenshotPhase, send: impl FnOnce(u16) -> bool) {
        let toggle = key_state(self.toggle);
        let manual = self.manual.map(&key_state).unwrap_or(0);
        let mut toggle_pressed = !self.previous_down && toggle & 0x8001 != 0;
        let mut manual_pressed = !self.manual_down && manual & 0x8001 != 0;
        self.previous_down = toggle & 0x8000 != 0;
        self.manual_down = manual & 0x8000 != 0;
        if (toggle_pressed || manual_pressed) && MODIFIERS.into_iter().any(|key| key_state(key) & 0x8000 != 0) {
            toggle_pressed = false;
            manual_pressed = false;
        }
        if toggle_pressed && now >= self.suppress_until && (self.manual.is_some() || self.toggle != self.game_key) {
            self.enable(!self.enabled);
        }
        let due = self.in_game && now >= self.next_shot;
        if now >= self.next_raid_check || due && self.in_raid {
            self.next_raid_check = now + 0.5;
            let phase = phase();
            let in_raid = matches!(phase, ScreenshotPhase::Raid | ScreenshotPhase::RaidStart(_));
            let start = match phase {
                ScreenshotPhase::RaidStart(ts) => Some(ts),
                _ => None,
            };
            if !in_raid || start.is_some() && start != self.exits.start {
                self.exits.pending = None;
            }
            self.exits.start = start;
            let deploying = match phase {
                ScreenshotPhase::Deploying(id) => Some(id),
                _ => None,
            };
            if (self.in_raid, self.deploying) != (in_raid, deploying) {
                self.next_shot = 0.0;
            }
            self.in_raid = in_raid;
            self.deploying = deploying;
        }
        let deployment = self.deploying.filter(|id| Some(*id) != self.deployment_captured);
        let open = self.exits.binding.filter(|(vk, _)| self.exits.start.is_some()
            && self.exits.start != self.exits.opened && *vk != self.game_key
            && *vk != self.toggle && Some(*vk) != self.manual);
        let game_focused = (self.enabled || manual_pressed || deployment.is_some() || open.is_some() || self.exits.pending.is_some()) && focused();
        self.in_game = self.enabled && game_focused;
        if !game_focused {
            self.exits.pending = None;
            return;
        }
        let mut exit_due = false;
        if !manual_pressed {
            if let Some((vk, double)) = open {
                if key_state(vk) & 0x8000 == 0 && !MODIFIERS.iter().any(|&key| key_state(key) & 0x8000 != 0) {
                    self.exits.opened = self.exits.start;
                    if send(vk) {
                        self.exits.pending = Some(if double { (now + 0.10, Some(vk)) } else { (now + EXIT_LIST_DELAY, None) });
                    } else {
                        self.error = Some("uipi");
                    }
                    return;
                }
            }
            if let Some((due, second)) = self.exits.pending {
                if now < due { return; }
                self.exits.pending = None;
                if now - due > 1.0 { return; }
                if let Some(vk) = second {
                    if now - due < 0.15 && send(vk) {
                        self.exits.pending = Some((now + EXIT_LIST_DELAY, None));
                    }
                    return;
                }
                exit_due = true;
            }
        }
        let timed = self.enabled && self.in_raid && now >= self.next_shot;
        let deployment_due = deployment.is_some() && now >= self.next_shot;
        if !timed && !deployment_due && !manual_pressed && !exit_due {
            return;
        }
        if self.in_raid || deployment.is_some() {
            self.next_shot = now + 3.0;
        }
        if manual_pressed && self.manual == Some(self.game_key) {
            if deployment.is_some() {
                self.deployment_captured = deployment;
            }
            return;
        }
        let ok = send(self.game_key);
        if exit_due && ok {
            self.exits.captured_at = Some(chrono::Utc::now().timestamp_millis() as f64 / 1000.0);
        }
        if self.game_key == self.toggle {
            self.previous_down = key_state(self.game_key) & 0x8000 != 0;
            self.suppress_until = now + 0.23;
        }
        if self.manual == Some(self.game_key) {
            self.manual_down = key_state(self.game_key) & 0x8000 != 0;
        }
        if self.enabled || deployment.is_some() || exit_due {
            if ok {
                if deployment.is_some() {
                    self.deployment_captured = deployment;
                }
                self.count += u64::from(timed || deployment.is_some() || exit_due);
                self.error = None;
            } else {
                self.error = Some("uipi");
            }
        }
    }

    pub fn exit_shot(&self, ts: f64) -> bool {
        self.exits.captured_at.is_some_and(|at| (-1.0..=2.0).contains(&(ts - at)))
    }

    pub fn tick(&mut self, phase: impl FnOnce() -> ScreenshotPhase) {
        self.refresh_game_key();
        self.step(self.at.elapsed().as_secs_f64(), key_state, game_focused, phase, send_key);
    }

    pub fn initialize(&mut self) {
        self.previous_down = key_state(self.toggle) & 0x8000 != 0;
        self.manual_down = self.manual.is_some_and(|vk| key_state(vk) & 0x8000 != 0);
    }
}

fn parse_keys(toggle: &str, manual: Option<&str>) -> Result<(u16, Option<u16>), &'static str> {
    let toggle = key(toggle).ok_or("unsupported_screenshot_key")?;
    let manual = manual.map(|name| key(name).ok_or("unsupported_screenshot_key")).transpose()?;
    if Some(toggle) == manual {
        return Err("duplicate_screenshot_key");
    }
    Ok((toggle, manual))
}

#[derive(Default, Deserialize)]
pub struct Enable {
    enabled: Option<bool>,
}

#[derive(Deserialize)]
pub struct Keys {
    key: String,
    manual_key: Option<String>,
}

pub async fn status(State(app): State<App>) -> Json<Value> {
    Json(app.auto_shot.lock().unwrap_or_else(std::sync::PoisonError::into_inner).status())
}

pub async fn enable(State(app): State<App>, request: Option<Json<Enable>>) -> Json<Value> {
    let mut controller = app.auto_shot.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let enabled = request.and_then(|Json(request)| request.enabled).unwrap_or(!controller.enabled);
    controller.enable(enabled);
    Json(controller.status())
}

pub async fn keys(State(app): State<App>, Json(request): Json<Keys>) -> HttpResult {
    app.auto_shot.lock().unwrap_or_else(std::sync::PoisonError::into_inner).set_keys(request).map(Json).map_err(|message| error(StatusCode::BAD_REQUEST, message))
}

#[cfg(windows)]
fn key_state(vk: u16) -> u16 {
    unsafe { windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState(i32::from(vk)) as u16 }
}

#[cfg(windows)]
fn game_focused() -> bool {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION};
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowTextW, GetWindowThreadProcessId};
    let window = unsafe { GetForegroundWindow() };
    if window.is_null() {
        return false;
    }
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(window, &mut pid) };
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if !process.is_null() {
        let mut path = [0u16; 520];
        let mut size = path.len() as u32;
        let result = unsafe { QueryFullProcessImageNameW(process, 0, path.as_mut_ptr(), &mut size) };
        unsafe { CloseHandle(process) };
        if result != 0 && String::from_utf16_lossy(&path[..size as usize]).rsplit('\\').next().is_some_and(|name| name.to_ascii_lowercase().starts_with("escapefromtarkov")) {
            return true;
        }
    }
    let mut title = [0u16; 128];
    let length = unsafe { GetWindowTextW(window, title.as_mut_ptr(), title.len() as i32) };
    length > 0 && String::from_utf16_lossy(&title[..length as usize]).trim().eq_ignore_ascii_case("EscapeFromTarkov")
}

#[cfg(windows)]
fn send_key(vk: u16) -> bool {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{MapVirtualKeyW, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP};
    if !game_focused() {
        return false;
    }
    let scan = if vk == PRINT { 0x37 } else { unsafe { MapVirtualKeyW(u32::from(vk), 0) as u16 } };
    let flags = if matches!(vk, PRINT | 0x21..=0x24 | 0x2d | 0x2e) { KEYEVENTF_EXTENDEDKEY } else { 0 };
    let input = |flags| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: 0 } } };
    if unsafe { SendInput(1, &input(flags), std::mem::size_of::<INPUT>() as i32) } != 1 {
        return false;
    }
    std::thread::sleep(Duration::from_millis(30));
    unsafe { SendInput(1, &input(flags | KEYEVENTF_KEYUP), std::mem::size_of::<INPUT>() as i32) == 1 }
}

#[cfg(not(windows))]
fn key_state(_: u16) -> u16 { 0 }
#[cfg(not(windows))]
fn game_focused() -> bool { false }
#[cfg(not(windows))]
fn send_key(_: u16) -> bool { false }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn captures_only_in_a_focused_raid_and_keeps_native_manual_key() {
        let directory = tempfile::tempdir().unwrap();
        let mut controller = Controller::load(directory.path());
        let game = json!({"allKeyBindings": [{"keyName": "MakeScreenshot", "variants": [{"keyCode": ["F11"]}]}]});
        controller.game_key = game_key(&game);
        assert_eq!(controller.game_key, 0x7a);
        controller.manual = Some(controller.game_key);
        let mut sent = Vec::new();
        controller.step(0.0, |key| if key == PAUSE { 0x8000 } else { 0 }, || true, || ScreenshotPhase::Idle, |key| { sent.push(key); true });
        assert!(controller.enabled);
        assert!(sent.is_empty());
        controller.step(1.0, |_| 0, || false, || ScreenshotPhase::Raid, |key| { sent.push(key); true });
        assert!(sent.is_empty());
        controller.step(2.0, |_| 0, || true, || ScreenshotPhase::Raid, |key| { sent.push(key); true });
        assert_eq!(sent, [0x7a]);
        controller.step(2.1, |key| if key == 0x7a { 0x8000 } else { 0 }, || true, || ScreenshotPhase::Raid, |key| { sent.push(key); true });
        assert_eq!(sent, [0x7a]);
        assert_eq!(controller.count, 1);
    }

    #[test]
    fn opens_configured_exits_and_captures_once_per_raid() {
        let directory = tempfile::tempdir().unwrap();
        let mut controller = Controller::load(directory.path());
        for (press, expected) in [("Press", vec![79, PRINT]), ("DoubleClick", vec![79, 79, PRINT])] {
            controller.exits.binding = exit_binding(&json!({"keyBindings": [{"keyName": "WatchTimerAndExits", "pressType": press, "variants": [{"keyCode": ["O"]}]}]}));
            let mut sent = Vec::new();
            let start = if press == "Press" { 100 } else { 200 };
            for t in [0.0, 0.12, 0.7, 1.15, 1.7, 2.15, 2.35, 5.0] {
                controller.step(start as f64 + t, |_| 0, || true, || ScreenshotPhase::RaidStart(start), |key| { sent.push(key); true });
                if t < EXIT_LIST_DELAY { assert!(!sent.contains(&PRINT)); }
            }
            assert_eq!(sent, expected);
            assert!(controller.exit_shot(chrono::Utc::now().timestamp() as f64));
        }
        assert!(!controller.enabled);
    }

    #[test]
    fn cancels_exit_capture_on_focus_loss_or_raid_end() {
        let directory = tempfile::tempdir().unwrap();
        let mut controller = Controller::load(directory.path());
        controller.exits.binding = Some((79, false));
        let mut sent = Vec::new();
        for (time, focus, phase) in [
            (0.0, true, ScreenshotPhase::RaidStart(100)),
            (0.2, false, ScreenshotPhase::RaidStart(100)),
            (1.1, true, ScreenshotPhase::RaidStart(100)),
            (10.0, true, ScreenshotPhase::RaidStart(200)),
            (11.1, true, ScreenshotPhase::Idle),
            (20.0, true, ScreenshotPhase::Raid),
        ] {
            controller.step(time, |_| 0, || focus, || phase, |key| { sent.push(key); true });
        }
        assert_eq!(sent, [79, 79]);
    }

    #[test]
    fn captures_each_deployment_once_even_with_autoshot_disabled() {
        let directory = tempfile::tempdir().unwrap();
        let mut controller = Controller::load(directory.path());
        let mut sent = Vec::new();
        for (time, focused, phase) in [
            (0.0, true, ScreenshotPhase::Idle),
            (1.0, false, ScreenshotPhase::Deploying(100)),
            (2.0, true, ScreenshotPhase::Deploying(100)),
            (7.0, true, ScreenshotPhase::Deploying(100)),
            (8.0, true, ScreenshotPhase::Raid),
            (9.0, true, ScreenshotPhase::Deploying(200)),
        ] {
            controller.step(time, |_| 0, || focused, || phase, |key| { sent.push((time, key)); true });
        }
        assert_eq!(sent, [(2.0, PRINT), (9.0, PRINT)]);
        assert!(!controller.enabled);
    }
}
