use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};
use std::time::SystemTime;

use chrono::{Local, NaiveDate, TimeZone};
use regex::Regex;

static FOLDER_NAME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^log_(\d{4})\.(\d{2})\.(\d{2})_(\d{1,2})-(\d{1,2})-(\d{1,2})").unwrap());
type FolderCache = HashMap<PathBuf, (SystemTime, Vec<PathBuf>)>;
static FOLDERS: LazyLock<Mutex<FolderCache>> = LazyLock::new(|| Mutex::new(HashMap::new()));

fn folder_key(folder: &Path) -> Option<[u32; 6]> {
    let groups = FOLDER_NAME.captures(folder.file_name()?.to_str()?)?;
    let mut stamp = [0; 6];
    for (index, value) in stamp.iter_mut().enumerate() {
        *value = groups.get(index + 1)?.as_str().parse().ok()?;
    }
    Some(stamp)
}

pub fn folder_start(folder: &Path) -> Option<i64> {
    if let Some([year, month, day, hour, minute, second]) = folder_key(folder) {
        if let Some(stamp) = NaiveDate::from_ymd_opt(year as i32, month, day).and_then(|date| date.and_hms_opt(hour, minute, second)).and_then(|stamp| Local.from_local_datetime(&stamp).earliest()) {
            return Some(stamp.timestamp());
        }
    }
    folder.metadata().ok()?.created().ok()?.duration_since(SystemTime::UNIX_EPOCH).ok().map(|value| value.as_secs() as i64)
}

pub fn list_log_folders(install: &Path) -> Vec<PathBuf> {
    for root in [install.join("Logs"), install.join("build/Logs"), install.to_owned()] {
        let Ok(modified) = root.metadata().and_then(|meta| meta.modified()) else {
            continue;
        };
        let mut cache = FOLDERS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some((stamp, folders)) = cache.get(&root) {
            if *stamp == modified {
                if folders.is_empty() {
                    continue;
                }
                return folders.clone();
            }
        }
        let Ok(entries) = root.read_dir() else {
            continue;
        };
        let mut folders: Vec<_> = entries.flatten().filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir() || kind.is_symlink() && entry.path().is_dir())).map(|entry| entry.path()).filter(|path| folder_key(path).is_some()).collect();
        folders.sort_by_cached_key(|path| (folder_key(path), path.clone()));
        cache.insert(root, (modified, folders.clone()));
        if !folders.is_empty() {
            return folders;
        }
    }
    Vec::new()
}

pub fn log_files(folder: &Path, marker: &str) -> Vec<PathBuf> {
    let Ok(entries) = folder.read_dir() else {
        return Vec::new();
    };
    let mut logs: Vec<_> = entries.flatten().filter(|entry| entry.file_name().to_str().is_some_and(|name| name.contains(marker) && name.ends_with(".log"))).map(|entry| entry.path()).collect();
    logs.sort();
    logs
}

pub fn state_dir() -> PathBuf {
    if let Some(path) = std::env::var_os("TPO_STATE_DIR") {
        return PathBuf::from(path);
    }
    let base = if cfg!(windows) { std::env::var_os("LOCALAPPDATA").or_else(|| std::env::var_os("USERPROFILE")).map(PathBuf::from) } else { std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share")) };
    base.unwrap_or_else(std::env::temp_dir).join("TarkovPriceOverlay")
}

pub fn read_json(path: &Path) -> std::io::Result<serde_json::Value> {
    let bytes = fs::read(path)?;
    serde_json::from_slice(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes)).map_err(std::io::Error::other)
}

pub fn save_json(path: &Path, value: &impl serde::Serialize) -> std::io::Result<()> {
    let parent = path.parent().ok_or_else(|| std::io::Error::other("missing state directory"))?;
    fs::create_dir_all(parent)?;
    let mut temp = tempfile::NamedTempFile::new_in(parent)?;
    serde_json::to_writer(&mut temp, value).map_err(std::io::Error::other)?;
    temp.as_file().sync_all()?;
    temp.persist(path).map_err(|error| error.error)?;
    Ok(())
}

pub fn detect_install() -> Option<PathBuf> {
    let candidate = registry_install();
    if candidate.as_ref().is_some_and(|path| !list_log_folders(path).is_empty()) {
        return candidate;
    }
    let paths = [
        r"C:\Battlestate Games\EFT", r"C:\Battlestate Games\EscapeFromTarkov", r"C:\Program Files\Battlestate Games\EFT",
        r"C:\Program Files (x86)\Battlestate Games\EFT", r"C:\Program Files (x86)\Steam\steamapps\common\Escape from Tarkov",
        r"D:\Battlestate Games\EFT", r"D:\Games\Escape from Tarkov", r"E:\Battlestate Games\EFT", r"E:\Games\Escape from Tarkov",
        r"F:\Battlestate Games\EFT", r"F:\Games\Escape from Tarkov", r"G:\Battlestate Games\EFT", r"G:\Games\Escape from Tarkov",
    ];
    paths.iter().map(PathBuf::from).find(|path| !list_log_folders(path).is_empty()).or(candidate)
}

#[cfg(not(windows))]
fn registry_install() -> Option<PathBuf> {
    None
}

#[cfg(windows)]
pub(crate) mod registry {
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::System::Registry::*;

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(Some(0)).collect()
    }

    pub fn string(root: HKEY, path: &str, name: &str) -> Option<String> {
        let path = wide(path);
        let name = wide(name);
        let mut size = 0;
        let flags = RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ;
        if unsafe { RegGetValueW(root, path.as_ptr(), name.as_ptr(), flags, null_mut(), null_mut(), &mut size) } != 0 || size == 0 || size > 65536 {
            return None;
        }
        let mut buf = vec![0u16; size.div_ceil(2) as usize];
        if unsafe { RegGetValueW(root, path.as_ptr(), name.as_ptr(), flags, null_mut(), buf.as_mut_ptr().cast(), &mut size) } != 0 {
            return None;
        }
        Some(String::from_utf16_lossy(&buf[..(size as usize / 2).min(buf.len())]).trim_end_matches('\0').to_owned())
    }

    struct Key(HKEY);

    impl Drop for Key {
        fn drop(&mut self) {
            unsafe { RegCloseKey(self.0); }
        }
    }

    pub fn subkeys(root: HKEY, path: &str) -> Vec<String> {
        let mut key = null_mut();
        if unsafe { RegOpenKeyExW(root, wide(path).as_ptr(), 0, KEY_READ, &mut key) } != 0 {
            return Vec::new();
        }
        let key = Key(key);
        let mut out = Vec::new();
        for index in 0.. {
            let mut buf = [0u16; 256];
            let mut size = buf.len() as u32;
            if unsafe { RegEnumKeyExW(key.0, index, buf.as_mut_ptr(), &mut size, null(), null_mut(), null_mut(), null_mut()) } != 0 {
                break;
            }
            out.push(String::from_utf16_lossy(&buf[..size as usize]));
        }
        out
    }
}

#[cfg(windows)]
fn registry_install() -> Option<PathBuf> {
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
    for (root, path) in [
        (HKEY_LOCAL_MACHINE, r"SOFTWARE\Battlestate Games\EscapeFromTarkov"),
        (HKEY_LOCAL_MACHINE, r"SOFTWARE\WOW6432Node\Battlestate Games\EscapeFromTarkov"),
        (HKEY_CURRENT_USER, r"SOFTWARE\Battlestate Games\EscapeFromTarkov"),
    ] {
        if let Some(path) = ["InstallLocation", "Path", "InstallPath"].iter().filter_map(|name| registry::string(root, path, name)).map(PathBuf::from).find(|path| path.is_dir()) {
            return Some(path);
        }
    }
    for (root, key) in [
        (HKEY_LOCAL_MACHINE, r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall"),
        (HKEY_LOCAL_MACHINE, r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall"),
        (HKEY_CURRENT_USER, r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall"),
    ] {
        for name in registry::subkeys(root, key) {
            let path = format!("{key}\\{name}");
            if registry::string(root, &path, "DisplayName").is_some_and(|name| name.contains("Escape from Tarkov") && !name.contains("Arena")) {
                if let Some(path) = registry::string(root, &path, "InstallLocation").map(PathBuf::from).filter(|path| path.is_dir()) {
                    return Some(path);
                }
            }
        }
    }
    None
}

pub fn screenshots_dir() -> Option<PathBuf> {
    let mut candidates = Vec::new();
    #[cfg(windows)]
    if let Some(path) = registry::string(windows_sys::Win32::System::Registry::HKEY_CURRENT_USER, r"Software\Microsoft\Windows\CurrentVersion\Explorer\User Shell Folders", "Personal") {
        candidates.push(PathBuf::from(path));
    }
    if let Some(home) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) {
        candidates.push(PathBuf::from(home).join("Documents"));
    }
    if let Some(home) = std::env::var_os("OneDrive") {
        candidates.push(PathBuf::from(home).join("Documents"));
    }
    candidates.into_iter().map(|path| path.join("Escape from Tarkov/Screenshots")).find(|path| path.is_dir())
}
