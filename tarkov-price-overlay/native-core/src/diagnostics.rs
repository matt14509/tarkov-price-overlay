use std::io;
use std::path::{Path, PathBuf};

use chrono::Utc;
use serde_json::{json, Value};

use crate::{game_paths, screenshots};

pub fn elevation() -> Value {
    #[cfg(windows)]
    return json!({"is_admin": unsafe { windows_sys::Win32::UI::Shell::IsUserAnAdmin() } != 0, "platform": "win32"});
    #[cfg(not(windows))]
    return json!({"is_admin": null, "platform": std::env::consts::OS});
}

fn graphics_path() -> PathBuf {
    std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_default().join("Battlestate Games/Escape from Tarkov/Settings/Graphics.ini")
}

#[cfg(windows)]
fn platform() -> String {
    use windows_sys::Win32::System::Registry::HKEY_LOCAL_MACHINE;
    let key = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
    let build = game_paths::registry::string(HKEY_LOCAL_MACHINE, key, "CurrentBuildNumber").unwrap_or_default();
    format!("Windows-10.0.{build}-{}", std::env::consts::ARCH)
}

#[cfg(not(windows))]
fn platform() -> String {
    format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH)
}

pub fn environment() -> Value {
    let mut result = json!({"os": platform()});
    match game_paths::read_json(&graphics_path()) {
        Ok(data) => {
            let display = &data["DisplaySettings"];
            result["eft_display"] = json!({"display": display["Display"], "fullscreen_mode": display["FullScreenMode"], "resolution": display["Resolution"]});
        }
        Err(error) => {
            result["eft_display_error"] = json!(match error.kind() {
                io::ErrorKind::NotFound => "FileNotFoundError",
                io::ErrorKind::PermissionDenied => "PermissionError",
                io::ErrorKind::Other => "JSONDecodeError",
                _ => "OSError",
            });
        }
    }
    result
}

pub fn setup(folder: Option<&Path>, now: Option<f64>) -> Value {
    let now = now.unwrap_or_else(|| Utc::now().timestamp_millis() as f64 / 1000.0);
    let folder_ok = folder.is_some_and(Path::is_dir);
    let (named, other, last_named, last_other) = folder.filter(|path| path.is_dir()).and_then(|path| screenshots::summary(path).ok()).unwrap_or_default();
    let install = game_paths::detect_install();
    let logs = install.as_deref().map(|path| game_paths::list_log_folders(path).len()).unwrap_or(0);
    let graphics = game_paths::read_json(&graphics_path()).unwrap_or_default();
    let mode = graphics["DisplaySettings"]["FullScreenMode"].as_i64();
    json!([
        {"id": "shots_folder", "ok": folder_ok},
        {"id": "shots_named", "ok": named > 0, "n": named,
         "wrong_tool": named == 0 && other > 0 && last_other.is_some_and(|time| now - time < 86400.0),
         "age_min": last_named.map(|time| ((now - time) / 60.0) as i64)},
        {"id": "install", "ok": install.is_some(), "steam": install.as_ref().is_some_and(|path| path.to_string_lossy().to_lowercase().contains("steamapps"))},
        {"id": "logs", "ok": logs > 0, "n": logs},
        {"id": "display", "ok": mode.map(|mode| mode != 0), "mode": mode}
    ])
}

pub fn screen() -> Value {
    #[cfg(windows)]
    return json!({"dpi_status": "per-monitor-aware (capture thread)", "monitors": crate::capture::monitors().unwrap_or_default()});
    #[cfg(not(windows))]
    return json!({"dpi_status": "not-windows", "monitors": []});
}
