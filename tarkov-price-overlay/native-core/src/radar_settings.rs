use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::{game_paths, screenshots};

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Settings {
    pub folder: Option<PathBuf>,
    pub prune_keep: Option<usize>,
}

impl Settings {
    pub fn load(directory: &Path) -> Self {
        let value = game_paths::read_json(&directory.join("radar.json")).unwrap_or_default();
        let folder = value["folder"].as_str().filter(|path| !path.is_empty()).map(PathBuf::from).filter(|path| path.is_dir());
        let prune_keep = value["prune_keep"].as_u64().and_then(|keep| usize::try_from(keep).ok()).filter(|keep| *keep > 0);
        Self { folder, prune_keep }
    }

    pub fn folder_info(&self) -> Value {
        let auto = game_paths::screenshots_dir();
        let folder = self.folder.as_ref().or(auto.as_ref());
        json!({"folder": folder, "source": if self.folder.is_some() { "manual" } else { "auto" }, "auto": auto, "ok": folder.is_some_and(|path| path.is_dir()), "prune_keep": self.prune_keep})
    }

    pub fn set_folder(&mut self, directory: &Path, path: &str) -> Result<Value, String> {
        let trimmed = path.trim();
        let folder = if trimmed.is_empty() { None } else {
            let trimmed = trimmed.trim_matches('"');
            let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"));
            Some(if let Some(home) = home.filter(|_| trimmed == "~" || trimmed.starts_with("~/") || trimmed.starts_with("~\\")) {
                PathBuf::from(home).join(trimmed.trim_start_matches('~').trim_start_matches(['/', '\\']))
            } else {
                PathBuf::from(trimmed)
            })
        };
        if folder.as_ref().is_some_and(|path| !path.is_dir()) {
            return Err(format!("screenshot folder not found: {}", folder.as_ref().unwrap().display()));
        }
        let settings = Self { folder, prune_keep: self.prune_keep };
        game_paths::save_json(&directory.join("radar.json"), &settings).map_err(|error| error.to_string())?;
        *self = settings;
        Ok(self.folder_info())
    }

    pub fn set_prune(&mut self, directory: &Path, keep: i64) -> Result<Value, String> {
        let keep = usize::try_from(keep).map_err(|_| "keep must be nonnegative")?;
        let settings = Self { folder: self.folder.clone(), prune_keep: (keep > 0).then_some(keep) };
        game_paths::save_json(&directory.join("radar.json"), &settings).map_err(|error| error.to_string())?;
        *self = settings;
        Ok(json!({"prune_keep": self.prune_keep}))
    }

    pub fn prune(&self, folder: &Path) -> usize {
        let Some(keep) = self.prune_keep.filter(|keep| *keep > 0) else {
            return 0;
        };
        let Ok(entries) = folder.read_dir() else {
            return 0;
        };
        let mut shots: Vec<_> = entries.flatten().filter_map(|entry| {
            let path = entry.path();
            if !entry.file_type().ok()?.is_file() || !screenshots::is_screenshot(&path) || screenshots::parse(entry.file_name().to_str()?).is_none() {
                return None;
            }
            Some((entry.metadata().ok()?.modified().ok()?, path))
        }).collect();
        if shots.len() <= keep {
            return 0;
        }
        shots.sort_unstable();
        let victims = shots.iter().take(shots.len() - keep).map(|(_, path)| path.clone()).collect::<Vec<_>>();
        recycle(&victims)
    }
}

#[cfg(windows)]
fn recycle(paths: &[PathBuf]) -> usize {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::Shell::{SHFileOperationW, SHFILEOPSTRUCTW, FO_DELETE, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_SILENT, FOF_NOERRORUI};
    let mut list = Vec::new();
    for path in paths {
        let Ok(absolute) = std::path::absolute(path) else {
            return 0;
        };
        list.extend(absolute.as_os_str().encode_wide());
        list.push(0);
    }
    list.push(0);
    let mut operation = SHFILEOPSTRUCTW { wFunc: FO_DELETE, pFrom: list.as_ptr(), fFlags: (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_SILENT | FOF_NOERRORUI) as u16, ..unsafe { std::mem::zeroed() } };
    if unsafe { SHFileOperationW(&mut operation) } != 0 || operation.fAnyOperationsAborted != 0 {
        return 0;
    }
    paths.iter().filter(|path| !path.exists()).count()
}

#[cfg(not(windows))]
fn recycle(_: &[PathBuf]) -> usize {
    0
}
