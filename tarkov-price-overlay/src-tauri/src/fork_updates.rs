use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{json, Value};
use tauri::Manager;

const WORKER: &str = include_str!("fork_updates.ps1");
const MARKER: &str = "fork-release.txt";
const ENTRY: &str = "Tarkov Price Overlay.exe";

fn version(tag: &str) -> Option<(u32, u32)> {
    let (build, attempt) = tag.strip_prefix("dev-")?.split_once('.')?;
    if !valid_number(build, 9) || !valid_number(attempt, 6) {
        return None;
    }
    Some((build.parse().ok()?, attempt.parse().ok()?))
}

fn valid_number(value: &str, limit: usize) -> bool {
    !value.is_empty() && value.len() <= limit && !value.starts_with('0') && value.bytes().all(|byte| byte.is_ascii_digit())
}

fn shell(script: &str) -> Command {
    use std::os::windows::process::CommandExt;
    let system = std::env::var_os("SystemRoot").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
    let mut command = Command::new(system.join(r"System32\WindowsPowerShell\v1.0\powershell.exe"));
    command.args(["-NoLogo", "-NoProfile", "-NonInteractive", "-Command", script])
        .creation_flags(0x08000000);
    command
}

fn run(command: &mut Command) -> Result<String, String> {
    let result = command.output().map_err(|err| err.to_string())?;
    if !result.status.success() {
        let details = String::from_utf8_lossy(&result.stderr);
        return Err(details.trim().chars().take(800).collect());
    }
    String::from_utf8(result.stdout).map_err(|err| err.to_string())
}

fn current_tag(directory: &Path) -> Option<String> {
    let compiled = env!("TPO_FORK_RELEASE");
    if version(compiled).is_some() {
        return Some(compiled.to_owned());
    }
    std::fs::read_to_string(directory.join(MARKER)).ok().filter(|tag| version(tag).is_some())
}

#[tauri::command]
pub async fn fork_release_list(webview: tauri::WebviewWindow) -> Result<Value, String> {
    if webview.label() != "main" {
        return Err("Release management is available in the main window.".into());
    }
    tauri::async_runtime::spawn_blocking(|| {
        let exe = std::env::current_exe().map_err(|err| err.to_string())?;
        let current = exe.parent().and_then(current_tag);
        let raw = run(shell(WORKER).env("TPO_FORK_UPDATE_ACTION", "list"))?;
        let mut releases: Vec<Value> = serde_json::from_str(&raw).map_err(|err| err.to_string())?;
        releases.retain(|row| row["tag"].as_str().and_then(version).is_some());
        releases.sort_by_key(|row| std::cmp::Reverse(row["tag"].as_str().and_then(version)));
        for release in &mut releases {
            let comparison = release["tag"].as_str().and_then(version).cmp(&current.as_deref().and_then(version));
            release["relation"] = json!(if current.is_none() { "available" } else if comparison.is_lt() { "rollback" } else if comparison.is_eq() { "current" } else { "update" });
        }
        Ok(json!({"current": current, "releases": releases}))
    }).await.map_err(|err| err.to_string())?
}

static APPLYING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[tauri::command]
pub async fn fork_release_switch(app: tauri::AppHandle, webview: tauri::WebviewWindow, tag: String) -> Result<(), String> {
    if webview.label() != "main" || version(&tag).is_none() {
        return Err("Invalid release selection.".into());
    }
    let directory = app.path().app_local_data_dir().map_err(|err| err.to_string())?.join("fork-releases");
    if APPLYING.swap(true, std::sync::atomic::Ordering::AcqRel) {
        return Err("Another release is already being prepared.".into());
    }
    let result = tauri::async_runtime::spawn_blocking(move || stage_and_restart(&directory, &tag)).await;
    match result {
        Ok(Ok(())) => crate::exit_app(app),
        error => {
            APPLYING.store(false, std::sync::atomic::Ordering::Release);
            return match error {
                Ok(result) => result,
                Err(err) => Err(err.to_string()),
            };
        }
    }
    Ok(())
}

fn stage_and_restart(directory: &Path, tag: &str) -> Result<(), String> {
    std::fs::create_dir_all(directory).map_err(|err| err.to_string())?;
    let directory = std::path::absolute(directory).map_err(|err| err.to_string())?;
    let timestamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_err(|err| err.to_string())?.as_millis();
    let stage = directory.join(format!("{tag}-{timestamp}-{}", std::process::id()));
    std::fs::create_dir(&stage).map_err(|err| err.to_string())?;
    let checked_directory = directory.canonicalize().map_err(|err| err.to_string())?;
    let checked_stage = stage.canonicalize().map_err(|err| err.to_string())?;
    if checked_stage.parent() != Some(checked_directory.as_path()) {
        return Err("Release staging directory is outside its cache.".into());
    }
    // The new process must wait for the singleton and sidecars to be released.
    let restart = r#"
        $ErrorActionPreference = 'Stop'
        $old = Get-Process -Id ([int]$env:TPO_FORK_OLD_PID) -ErrorAction SilentlyContinue
        if ($old) { Wait-Process -InputObject $old -Timeout 60 }
        Start-Process -FilePath $env:TPO_FORK_NEW_BINARY -WorkingDirectory $env:TPO_FORK_UPDATE_DIR
    "#;
    let result = run(shell(WORKER).env("TPO_FORK_UPDATE_ACTION", "download").env("TPO_FORK_UPDATE_TAG", tag).env("TPO_FORK_UPDATE_DIR", &stage))
        .and_then(|_| shell(restart).env("TPO_FORK_OLD_PID", std::process::id().to_string()).env("TPO_FORK_NEW_BINARY", stage.join(ENTRY)).env("TPO_FORK_UPDATE_DIR", &stage)
            .spawn().map(|_| ()).map_err(|err| err.to_string()));
    if result.is_err() {
        let _ = std::fs::remove_dir_all(&checked_stage);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn release_tags_are_bounded_and_sort_numerically() {
        assert!(version("dev-100.1") > version("dev-99.9"));
        assert!(version("dev-100.2") > version("dev-100.1"));
        for invalid in ["dev-0.1", "dev-1.0", "dev-01.1", "dev-1.1/..", "dev-1.+2", "v1.4.7", "dev-1234567890.1", "dev-1.1234567"] {
            assert_eq!(version(invalid), None, "{invalid}");
        }
    }
}
