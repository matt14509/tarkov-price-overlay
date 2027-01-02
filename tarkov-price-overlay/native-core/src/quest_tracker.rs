use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs::File;
use std::io::{self, BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::{Duration, Instant};

use chrono::{Local, NaiveDateTime, TimeZone, Utc};
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::{game_paths, quest_log};

const MODES: [Mode; 3] = [Mode::Pvp, Mode::Pve, Mode::Season];
const PENDING_SECONDS: i64 = 30 * 60;
const FINISHED_SECONDS: i64 = 12 * 3600;
const RESTART_WINDOW: i64 = 6 * 3600;
const RESTART_SLACK: i64 = 300;
const RESTART_MIN: usize = 3;

mod quest_ids;
pub use quest_ids::canonical_quest_id;
#[cfg(test)]
use quest_ids::{HONEST_REVIEW_ID, LEGACY_HONEST_REVIEW_ID, TEMP_HONEST_REVIEW_ID};

static MODE_WORD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)Session mode:\s*([^\s|]+)").unwrap());
static MODE_LINE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)^(\d{4}-\d{2}-\d{2} \d{2}:\d{2}:\d{2})(?:\.\d+)?\|[^\r\n]*?Session mode:\s*([^\s|]+)").unwrap());
static BACKEND_HOST: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)https://gw-([a-z0-9_-]+)\.escapefromtarkov\.com/client/game/start").unwrap());
static PRESTIGE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(\d{4}-\d{2}-\d{2} \d{2}:\d{2}:\d{2})(?:\.\d+)?\|[^\r\n]*?<--- Response HTTPS[^\r\n]*?https://gw-([a-z0-9_-]+)\.escapefromtarkov\.com/client/prestige/obtain").unwrap());
static GATEWAY_SUFFIX: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"-\d+$").unwrap());
static BUILD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"_\d+\.\d+\.\d+\.\d+\.(\d{3,7})$").unwrap());

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Pvp,
    Pve,
    Season,
    Unknown,
    Mixed,
}

impl Mode {
    pub fn request(mode: &str) -> Self {
        match mode {
            "pve" => Self::Pve,
            "season" | "pvp-season" => Self::Season,
            _ => Self::Pvp,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Pvp => "pvp",
            Self::Pve => "pve",
            Self::Season => "season",
            Self::Unknown => "unknown",
            Self::Mixed => "mixed",
        }
    }
}

pub fn classify(word: &str, unknown: &mut BTreeSet<String>) -> Mode {
    let lower = word.to_lowercase();
    let word_lower = GATEWAY_SUFFIX.replace(&lower, "");
    match word_lower.as_ref() {
        "pvp" | "regular" => Mode::Pvp,
        "pve" => Mode::Pve,
        "pvpseason" | "pvp-season" | "seasonal" | "szn" => Mode::Season,
        other if other.contains("season") && !other.contains("pve") => Mode::Season,
        _ => {
            if unknown.len() < 8 {
                unknown.insert(word.chars().filter(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_')).take(24).collect());
            }
            Mode::Unknown
        }
    }
}

pub fn faction(status: &BTreeMap<String, String>, factions: &BTreeMap<String, String>) -> Option<&'static str> {
    let mut bear = 0;
    let mut usec = 0;
    for (id, value) in status {
        if matches!(value.as_str(), "started" | "completed" | "failed") {
            match factions.get(id).map(String::as_str) {
                Some("BEAR") => bear += 1,
                Some("USEC") => usec += 1,
                _ => {}
            }
        }
    }
    match bear.cmp(&usec) {
        std::cmp::Ordering::Greater => Some("BEAR"),
        std::cmp::Ordering::Less => Some("USEC"),
        std::cmp::Ordering::Equal => None,
    }
}

fn timestamp(text: &str) -> Option<i64> {
    let time = NaiveDateTime::parse_from_str(text, "%Y-%m-%d %H:%M:%S").ok()?;
    Local.from_local_datetime(&time).earliest().map(|value| value.timestamp())
}

fn read_prefix(path: &Path, max: u64) -> io::Result<String> {
    let mut bytes = Vec::new();
    File::open(path)?.take(max).read_to_end(&mut bytes)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

type Segments = Vec<(i64, Mode)>;

pub fn mode_segments(folder: &Path, unknown: &mut BTreeSet<String>) -> Option<Segments> {
    for path in game_paths::log_files(folder, "application_") {
        let Ok(text) = read_prefix(&path, 8 * 1024 * 1024) else {
            continue;
        };
        let mut segments: Segments = Vec::new();
        for groups in MODE_LINE.captures_iter(&text) {
            let Some(ts) = timestamp(&groups[1]) else {
                continue;
            };
            let mode = classify(&groups[2], unknown);
            if segments.last().is_none_or(|(_, previous)| *previous != mode) {
                segments.push((ts, mode));
            }
        }
        if !segments.is_empty() {
            return Some(segments);
        }
        let head = text.get(..text.floor_char_boundary(text.len().min(64 * 1024))).unwrap_or(&text);
        let modes: BTreeSet<_> = MODE_WORD.captures_iter(head).map(|groups| classify(&groups[1], unknown)).collect();
        if modes.len() > 1 {
            return Some(vec![(0, Mode::Mixed)]);
        }
        if let Some(mode) = modes.first() {
            return Some(vec![(0, *mode)]);
        }
        break;
    }
    for path in game_paths::log_files(folder, "backend_") {
        let Ok(text) = read_prefix(&path, 64 * 1024) else {
            continue;
        };
        if let Some(groups) = BACKEND_HOST.captures(&text) {
            return Some(vec![(0, classify(&groups[1], unknown))]);
        }
        break;
    }
    None
}

fn mode_at(segments: &Segments, ts: i64) -> Mode {
    segments.iter().take_while(|(start, _)| *start <= ts).last().unwrap_or(&segments[0]).1
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Entry {
    status: String,
    ts: i64,
}

type Statuses = BTreeMap<Mode, BTreeMap<String, Entry>>;
type Times = BTreeMap<Mode, i64>;
type RestartHits = BTreeMap<Mode, HashMap<String, (i64, i64)>>;
const SEASON_STARTS: &[i64] = &[1_798_268_400]; // Season 2, 2026-12-26 07:00 UTC.

fn per_mode<T: Default>() -> BTreeMap<Mode, T> {
    MODES.into_iter().map(|mode| (mode, T::default())).collect()
}

#[derive(Serialize)]
struct Saved {
    status_by_mode: Statuses,
    ignore_before: Times,
    prestige_by_mode: Times,
    reset_by_mode: Times,
    install_path: Option<PathBuf>,
    enabled: bool,
}

fn integer(value: &Value) -> i64 {
    value.as_i64().or_else(|| value.as_str().and_then(|text| text.parse().ok())).unwrap_or(0)
}

fn load_entries(value: &Value) -> BTreeMap<String, Entry> {
    value.as_object().into_iter().flatten().filter_map(|(id, entry)| {
        let status = if entry.is_object() { entry["status"].as_str().unwrap_or("started") } else { entry.as_str()? };
        Some((id.clone(), Entry { status: status.to_owned(), ts: integer(&entry["ts"]) }))
    }).collect()
}

fn load_times(value: &Value) -> Times {
    MODES.into_iter().map(|mode| (mode, integer(&value[mode.key()]).max(0))).collect()
}

impl Saved {
    fn load(path: &Path) -> Self {
        let value = game_paths::read_json(path).unwrap_or_default();
        let mut status_by_mode = per_mode();
        if value["status_by_mode"].is_object() {
            for mode in MODES {
                status_by_mode.insert(mode, load_entries(&value["status_by_mode"][mode.key()]));
            }
        } else {
            for mode in [Mode::Pvp, Mode::Pve] {
                status_by_mode.insert(mode, load_entries(&value["status"]));
            }
        }
        Self {
            status_by_mode,
            ignore_before: load_times(&value["ignore_before"]),
            prestige_by_mode: load_times(&value["prestige_by_mode"]),
            reset_by_mode: load_times(&value["reset_by_mode"]),
            install_path: value["install_path"].as_str().filter(|path| !path.is_empty()).map(PathBuf::from),
            enabled: value["enabled"].as_bool().unwrap_or(true),
        }
    }
}

pub struct Tracker {
    path: PathBuf,
    saved: Saved,
    dirty: bool,
    offsets: HashMap<PathBuf, u64>,
    backend_offsets: HashMap<PathBuf, u64>,
    backend_done: HashSet<PathBuf>,
    segments: HashMap<PathBuf, (Option<u64>, Segments)>,
    folder_modes: HashMap<PathBuf, Mode>,
    unknown: BTreeSet<String>,
    restart_hits: RestartHits,
    detected: Option<(Instant, Option<PathBuf>)>,
}

impl Tracker {
    pub fn new(directory: &Path) -> Self {
        let path = directory.join("quest_state.json");
        let mut saved = Saved::load(&path);
        let mut dirty = false;
        for statuses in saved.status_by_mode.values_mut() {
            for &(alias, current) in quest_ids::QUEST_ALIASES {
                if let Some(imported) = statuses.remove(alias) {
                    statuses.entry(current.to_owned()).or_insert(imported);
                    dirty = true;
                }
            }
        }
        Self {
            saved, path, dirty,
            offsets: HashMap::new(), backend_offsets: HashMap::new(), backend_done: HashSet::new(),
            segments: HashMap::new(), folder_modes: HashMap::new(), unknown: BTreeSet::new(), restart_hits: per_mode(), detected: None,
        }
    }

    fn save(&mut self) -> io::Result<()> {
        self.dirty = true;
        game_paths::save_json(&self.path, &self.saved)?;
        self.dirty = false;
        Ok(())
    }

    fn pre_wipe(&self) -> io::Result<()> {
        game_paths::save_json(&self.path.with_file_name("quest_state.pre-wipe.json"), &self.saved)
    }

    fn auto_install(&mut self) -> Option<PathBuf> {
        if let Some((at, path)) = &self.detected {
            if at.elapsed() < Duration::from_secs(30) {
                return path.clone();
            }
        }
        self.detected = Some((Instant::now(), game_paths::detect_install()));
        self.detected.as_ref().and_then(|(_, path)| path.clone())
    }

    pub fn effective_install(&mut self) -> Option<PathBuf> {
        self.saved.install_path.clone().or_else(|| self.auto_install())
    }

    pub fn enabled(&self) -> bool {
        self.saved.enabled
    }

    pub fn all_status(&self, mode: Mode) -> BTreeMap<String, String> {
        self.saved.status_by_mode.get(&mode).into_iter().flatten().map(|(id, entry)| (id.clone(), entry.status.clone())).collect()
    }

    /// A later quest can prove a missing turn-in. Keep the original log entries
    /// intact so that a restart, reset or corrected catalog takes precedence.
    pub fn resolved_status<'a>(&self, mode: Mode, task: impl Fn(&str) -> Option<&'a Value>) -> BTreeMap<String, String> {
        let mut result = self.all_status(mode);
        let Some(entries) = self.saved.status_by_mode.get(&mode) else { return result };
        for (id, event) in entries {
            if event.ts <= 0 || !matches!(event.status.as_str(), "started" | "completed") {
                continue;
            }
            let Some(quest) = task(id) else { continue };
            for requirement in quest["taskRequirements"].as_array().into_iter().flatten() {
                // Some branches also allow an active or failed prerequisite.
                if requirement["status"].as_array().is_none_or(|states| states.len() != 1 || states[0] != "complete") {
                    continue;
                }
                let Some(parent) = requirement["task"].as_str().filter(|parent| *parent != id.as_str()) else { continue };
                if entries.get(parent).is_some_and(|prior| prior.status == "started" && prior.ts < event.ts) {
                    result.insert(parent.to_owned(), "completed".to_owned());
                }
            }
        }
        result
    }

    pub fn import_started(&mut self, mode: Mode, ids: impl IntoIterator<Item = String>) -> io::Result<usize> {
        let Some(current) = self.saved.status_by_mode.get(&mode) else {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "invalid quest mode"));
        };
        let mut updated = current.clone();
        for id in ids {
            // A dated event from the log always takes precedence over an imported status.
            updated.entry(canonical_quest_id(&id).to_owned()).or_insert_with(|| Entry { status: "started".to_owned(), ts: 0 });
        }
        let added = updated.len() - current.len();
        if added > 0 {
            let previous = self.saved.status_by_mode.insert(mode, updated).unwrap();
            if let Err(error) = self.save() {
                self.saved.status_by_mode.insert(mode, previous);
                return Err(error);
            }
        }
        Ok(added)
    }

    pub fn quest_status(&self, mode: Mode, id: &str) -> Option<&str> {
        if !self.enabled() {
            return None;
        }
        self.saved.status_by_mode.get(&mode)?.get(canonical_quest_id(id)).map(|entry| entry.status.as_str())
    }

    pub fn status(&mut self) -> Value {
        let counts: BTreeMap<_, _> = MODES.into_iter().map(|mode| {
            let mut counts = BTreeMap::from([("started", 0), ("failed", 0), ("completed", 0)]);
            for entry in self.saved.status_by_mode[&mode].values() {
                if let Some(count) = counts.get_mut(entry.status.as_str()) {
                    *count += 1;
                }
            }
            (mode, counts)
        }).collect();
        let auto = self.auto_install();
        let effective = self.saved.install_path.clone().or_else(|| auto.clone());
        let folders = effective.as_deref().map(game_paths::list_log_folders).unwrap_or_default();
        let game_build = folders.last().and_then(|folder| folder.file_name()?.to_str()).and_then(|name| BUILD.captures(name)).and_then(|groups| groups[1].parse::<u32>().ok());
        let pvp = &counts[&Mode::Pvp];
        json!({
            "enabled": self.saved.enabled, "install_path": self.saved.install_path, "auto_detected_path": auto, "effective_path": effective,
            "effective_path_valid": !folders.is_empty(), "quest_count": pvp.values().sum::<u64>(), "completed_count": pvp["completed"],
            "started_count": pvp["started"], "failed_count": pvp["failed"], "counts_by_mode": counts, "ignore_before_by_mode": self.saved.ignore_before,
            "prestige_by_mode": self.saved.prestige_by_mode, "reset_by_mode": self.saved.reset_by_mode,
            "unknown_mode_folders": self.folder_modes.values().filter(|&&mode| mode == Mode::Unknown).count(),
            "mixed_mode_folders": self.folder_modes.values().filter(|&&mode| mode == Mode::Mixed).count(),
            "unknown_mode_words": self.unknown.iter().filter(|word| !word.is_empty()).take(4).collect::<Vec<_>>(), "game_build": game_build
        })
    }

    pub fn set_path(&mut self, path: &str) -> io::Result<Value> {
        self.saved.install_path = (!path.trim().is_empty()).then(|| PathBuf::from(path.trim()));
        self.offsets.clear();
        self.folder_modes.clear();
        self.segments.clear();
        self.backend_offsets.clear();
        self.backend_done.clear();
        self.detected = None;
        self.save()?;
        self.scan()?;
        Ok(self.status())
    }

    pub fn set_enabled(&mut self, enabled: bool) -> io::Result<Value> {
        let scan = enabled && !self.saved.enabled;
        self.saved.enabled = enabled;
        self.save()?;
        if scan {
            self.scan()?;
        }
        Ok(self.status())
    }

    pub fn reset(&mut self, mode: Option<Mode>, from_now: bool) -> io::Result<Value> {
        if from_now {
            self.pre_wipe()?;
        }
        for mode in MODES.into_iter().filter(|candidate| mode.is_none_or(|mode| mode == *candidate)) {
            self.saved.status_by_mode.get_mut(&mode).unwrap().clear();
            // Replaying logs must not bring back tasks from the previous character or season.
            let cutoff = if from_now { Utc::now().timestamp() } else {
                self.saved.reset_by_mode[&mode].max(self.saved.prestige_by_mode[&mode])
            };
            self.saved.ignore_before.insert(mode, cutoff);
            self.restart_hits.get_mut(&mode).unwrap().clear();
        }
        self.offsets.clear();
        self.folder_modes.clear();
        self.segments.clear();
        self.backend_offsets.clear();
        self.backend_done.clear();
        self.save()?;
        self.scan()?;
        Ok(self.status())
    }

    fn segments_for(&mut self, folder: &Path, now: i64) -> Option<Segments> {
        let age = game_paths::folder_start(folder).map_or(i64::MAX, |start| now - start);
        let size = game_paths::log_files(folder, "application_").first().and_then(|path| game_paths::live_len(path).ok());
        if let Some((previous, segments)) = self.segments.get(folder) {
            if age > FINISHED_SECONDS || *previous == size {
                return Some(segments.clone());
            }
        }
        let segments = match mode_segments(folder, &mut self.unknown) {
            Some(segments) => segments,
            None if age < PENDING_SECONDS => return None,
            None => vec![(0, Mode::Pvp)],
        };
        let modes: HashSet<_> = segments.iter().map(|(_, mode)| *mode).collect();
        self.folder_modes.insert(folder.to_owned(), if modes.len() == 1 { segments[0].1 } else { Mode::Mixed });
        self.segments.insert(folder.to_owned(), (size, segments.clone()));
        Some(segments)
    }

    fn scan_prestige(&mut self, folders: &[PathBuf], now: i64) -> io::Result<()> {
        let mut found = Times::new();
        for folder in folders {
            if self.backend_done.contains(folder) {
                continue;
            }
            let mut complete = true;
            for path in game_paths::log_files(folder, "backend_") {
                let result = read_backend(&path, self.backend_offsets.get(&path).copied().unwrap_or(0), &mut self.unknown, &mut found);
                match result {
                    Ok((offset, finished)) => {
                        self.backend_offsets.insert(path, offset);
                        complete &= finished;
                    }
                    Err(_) => complete = false,
                }
            }
            if complete && game_paths::folder_start(folder).is_some_and(|start| now - start > FINISHED_SECONDS) {
                self.backend_done.insert(folder.clone());
            }
        }
        for (mode, ts) in found {
            if ts > self.saved.ignore_before[&mode] {
                if let Err(error) = self.pre_wipe() {
                    self.backend_offsets.clear();
                    self.backend_done.clear();
                    return Err(error);
                }
                self.saved.status_by_mode.get_mut(&mode).unwrap().clear();
                self.saved.ignore_before.insert(mode, ts);
                self.restart_hits.get_mut(&mode).unwrap().clear();
                self.offsets.clear();
                self.dirty = true;
            }
            if ts > self.saved.prestige_by_mode[&mode] {
                self.saved.prestige_by_mode.insert(mode, ts);
                self.dirty = true;
            }
        }
        Ok(())
    }

    fn apply_restart(&mut self) -> io::Result<()> {
        for mode in MODES {
            let mut hits: Vec<_> = self.restart_hits[&mode].values().copied().collect();
            hits.sort_unstable();
            if let Some(window) = hits.windows(RESTART_MIN).find(|window| window[RESTART_MIN - 1].0 - window[0].0 <= RESTART_WINDOW) {
                let (first, folder) = window[0];
                let ts = if 0 < folder && folder <= first { folder.min(first - RESTART_SLACK) } else { first - RESTART_SLACK };
                if ts > self.saved.ignore_before[&mode] && ts > self.saved.reset_by_mode[&mode] {
                    self.pre_wipe()?;
                    self.saved.status_by_mode.get_mut(&mode).unwrap().clear();
                    self.saved.ignore_before.insert(mode, ts);
                    self.saved.reset_by_mode.insert(mode, ts);
                    self.offsets.clear();
                    self.dirty = true;
                }
                self.restart_hits.get_mut(&mode).unwrap().clear();
            }
        }
        Ok(())
    }

    fn apply_season_start(&mut self, now: i64) -> io::Result<()> {
        let mode = Mode::Season;
        let Some(start) = SEASON_STARTS.iter().copied().filter(|start| *start <= now).max() else { return Ok(()) };
        if start <= self.saved.ignore_before[&mode] || start <= self.saved.reset_by_mode[&mode] {
            return Ok(());
        }
        if !self.saved.status_by_mode[&mode].is_empty() {
            self.pre_wipe()?;
        }
        self.saved.status_by_mode.get_mut(&mode).unwrap().retain(|_, event| event.ts >= start);
        self.saved.ignore_before.insert(mode, start);
        self.saved.reset_by_mode.insert(mode, start);
        self.restart_hits.get_mut(&mode).unwrap().clear();
        self.offsets.clear();
        self.save()
    }

    pub fn scan(&mut self) -> io::Result<usize> {
        if self.dirty {
            self.save()?;
        }
        if !self.saved.enabled {
            return Ok(0);
        }
        let now = Utc::now().timestamp();
        self.apply_season_start(now)?;
        let Some(install) = self.effective_install() else {
            return Ok(0);
        };
        let folders = game_paths::list_log_folders(&install);
        self.scan_prestige(&folders, now)?;
        let mut count = 0;
        for folder in folders {
            let Some(segments) = self.segments_for(&folder, now) else {
                continue;
            };
            if !segments.iter().any(|(_, mode)| MODES.contains(mode)) {
                continue;
            }
            for path in game_paths::log_files(&folder, "push-notifications") {
                let offset = self.offsets.get(&path).copied().unwrap_or(0);
                if game_paths::live_len(&path).is_ok_and(|len| offset == len) {
                    continue;
                }
                let Ok(scan) = quest_log::read(&path, offset) else {
                    continue;
                };
                self.offsets.insert(path, scan.offset);
                for event in scan.events {
                    let mode = mode_at(&segments, event.ts);
                    if !MODES.contains(&mode) || event.ts < self.saved.ignore_before[&mode] {
                        continue;
                    }
                    let status = self.saved.status_by_mode.get_mut(&mode).unwrap();
                    let previous = status.get(&event.quest_id);
                    if previous.is_some_and(|entry| entry.status == "completed" && event.status == "started" && event.ts > entry.ts) {
                        let hit = self.restart_hits.get_mut(&mode).unwrap().entry(event.quest_id.clone()).or_insert((event.ts, game_paths::folder_start(&folder).unwrap_or(0)));
                        if event.ts < hit.0 {
                            *hit = (event.ts, game_paths::folder_start(&folder).unwrap_or(0));
                        }
                    }
                    if previous.is_none_or(|entry| event.ts >= entry.ts) {
                        status.insert(event.quest_id, Entry { status: event.status.to_owned(), ts: event.ts });
                        count += 1;
                        self.dirty = true;
                    }
                }
            }
        }
        self.apply_restart()?;
        if self.dirty {
            self.save()?;
        }
        Ok(count)
    }
}

fn read_backend(path: &Path, offset: u64, unknown: &mut BTreeSet<String>, found: &mut Times) -> io::Result<(u64, bool)> {
    let mut file = File::open(path)?;
    let size = file.seek(SeekFrom::End(0))?;
    let mut position = if offset > size { 0 } else { offset };
    file.seek(SeekFrom::Start(position))?;
    let mut lines = BufReader::new(file);
    let mut line = Vec::new();
    loop {
        line.clear();
        if lines.read_until(b'\n', &mut line)? == 0 {
            break;
        }
        if line.last() != Some(&b'\n') {
            break;
        }
        position += line.len() as u64;
        if let Some(groups) = PRESTIGE.captures(&String::from_utf8_lossy(&line)) {
            let mode = classify(&groups[2], unknown);
            if MODES.contains(&mode) {
                if let Some(ts) = timestamp(&groups[1]).filter(|ts| *ts > 0) {
                    let latest = found.entry(mode).or_default();
                    *latest = (*latest).max(ts);
                }
            }
        }
    }
    Ok((position, position >= size))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn event(id: &str, kind: u32, ts: i64) -> String {
        json!({"type": "new_message", "message": {"type": kind, "templateId": format!("{id} name"), "dt": ts}}).to_string()
    }

    fn stamp(ts: i64) -> String {
        Local.timestamp_opt(ts, 0).unwrap().format("%Y-%m-%d %H:%M:%S").to_string()
    }

    #[test]
    fn mode_labels_and_gateway_suffixes() {
        let mut unknown = BTreeSet::new();
        for word in ["PvpSeason", "pvp-season", "PvpSeason2", "pvp-season-2", "szn"] {
            assert_eq!(classify(word, &mut unknown), Mode::Season);
        }
        assert_eq!(classify("pve-02", &mut unknown), Mode::Pve);
        assert_eq!(classify("pvp-01", &mut unknown), Mode::Pvp);
        assert_eq!(classify("Regular", &mut unknown), Mode::Pvp);
        assert_eq!(classify("PveSeason", &mut unknown), Mode::Unknown);
        unknown.clear();
        assert_eq!(classify("Arena|x", &mut unknown), Mode::Unknown);
        assert_eq!(unknown, BTreeSet::from(["Arenax".to_owned()]));
    }

    #[test]
    fn season_rollover_keeps_current_events_and_other_modes() {
        let directory = tempfile::tempdir().unwrap();
        let mut tracker = Tracker::new(directory.path());
        let start = SEASON_STARTS[0];
        let entry = |ts| Entry { status: "completed".into(), ts };
        tracker.saved.status_by_mode.get_mut(&Mode::Season).unwrap()
            .extend([("old".to_owned(), entry(start - 1)), ("current".to_owned(), entry(start))]);
        tracker.saved.status_by_mode.get_mut(&Mode::Pvp).unwrap().insert("old".into(), entry(start - 1));
        tracker.apply_season_start(start - 1).unwrap();
        assert!(tracker.all_status(Mode::Season).contains_key("old"));
        tracker.apply_season_start(start).unwrap();
        assert_eq!(tracker.all_status(Mode::Season).keys().collect::<Vec<_>>(), vec!["current"]);
        assert!(tracker.all_status(Mode::Pvp).contains_key("old"));
        let mut restored = Tracker::new(directory.path());
        restored.import_started(Mode::Season, ["imported".into()]).unwrap();
        restored.apply_season_start(start + 1).unwrap();
        assert!(restored.all_status(Mode::Season).contains_key("imported"));
    }

    #[test]
    fn migrates_existing_state_and_preserves_mode_separation() {
        let directory = tempfile::tempdir().unwrap();
        game_paths::save_json(&directory.path().join("quest_state.json"), &json!({"status":{"old":"completed"}, "enabled":true})).unwrap();
        let mut tracker = Tracker::new(directory.path());
        assert_eq!(tracker.quest_status(Mode::Pvp, "old"), Some("completed"));
        assert_eq!(tracker.quest_status(Mode::Pve, "old"), Some("completed"));
        assert_eq!(tracker.quest_status(Mode::Season, "old"), None);
        tracker.set_enabled(false).unwrap();
        assert_eq!(tracker.quest_status(Mode::Pvp, "old"), None);
        assert_eq!(tracker.all_status(Mode::Pvp)["old"], "completed");
        assert!(!Tracker::new(directory.path()).enabled());
    }

    #[test]
    fn screenshot_import_adds_only_missing_quests_and_log_events_take_precedence() {
        let directory = tempfile::tempdir().unwrap();
        let state = directory.path().join("state");
        let now = Utc::now().timestamp();
        let folder_name = Local.timestamp_opt(now, 0).unwrap().format("log_%Y.%m.%d_%H-%M-%S_1.3.8.0.50000").to_string();
        let folder = directory.path().join("Logs").join(folder_name);
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("application_000.log"), format!("{}|Info|application|Session mode: Pvp\n", stamp(now))).unwrap();
        let log = folder.join("push-notifications_000.log");
        fs::write(&log, event("completed", 12, now)).unwrap();

        let mut tracker = Tracker::new(&state);
        tracker.set_path(directory.path().to_str().unwrap()).unwrap();
        let imported = || ["completed".into(), "imported".into()];
        assert_eq!(tracker.import_started(Mode::Pvp, imported()).unwrap(), 1);
        assert_eq!(tracker.import_started(Mode::Pvp, imported()).unwrap(), 0);
        assert_eq!(tracker.quest_status(Mode::Pvp, "completed"), Some("completed"));
        assert_eq!(tracker.quest_status(Mode::Pve, "imported"), None);
        assert_eq!(Tracker::new(&state).quest_status(Mode::Pvp, "imported"), Some("started"));

        use std::io::Write;
        writeln!(fs::OpenOptions::new().append(true).open(log).unwrap(), "{}", event("imported", 12, now + 1)).unwrap();
        tracker.scan().unwrap();
        assert_eq!(Tracker::new(&state).quest_status(Mode::Pvp, "imported"), Some("completed"));
    }

    #[test]
    fn honest_review_migrates_the_imported_status_and_tracks_turn_in_by_game_id() {
        let directory = tempfile::tempdir().unwrap();
        let state = directory.path().join("quest_state.json");
        let now = Utc::now().timestamp();
        let name = Local.timestamp_opt(now, 0).unwrap().format("log_%Y.%m.%d_%H-%M-%S_1.3.8.0.50000").to_string();
        let folder = directory.path().join("Logs").join(name);
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("application_000.log"), format!("{}|Info|application|Session mode: Pvp\n", stamp(now))).unwrap();
        game_paths::save_json(&state, &json!({
            "install_path": directory.path(),
            "status_by_mode": {
                "pvp": {
                    (LEGACY_HONEST_REVIEW_ID): {"status": "started", "ts": 0},
                    "ffffffff0000000000000429": {"status": "started", "ts": 0}
                },
                "pve": {
                    (LEGACY_HONEST_REVIEW_ID): {"status": "started", "ts": 0},
                    (TEMP_HONEST_REVIEW_ID): {"status": "started", "ts": 0},
                    (HONEST_REVIEW_ID): {"status": "completed", "ts": now}
                },
                "season": { (TEMP_HONEST_REVIEW_ID): {"status": "started", "ts": 0} }
            }
        })).unwrap();

        let mut tracker = Tracker::new(directory.path());
        assert_eq!(tracker.quest_status(Mode::Pvp, HONEST_REVIEW_ID), Some("started"));
        assert_eq!(tracker.quest_status(Mode::Pvp, "6a88255e8636c03a2d09ba37"), Some("started"));
        assert_eq!(tracker.quest_status(Mode::Pve, HONEST_REVIEW_ID), Some("completed"));
        assert_eq!(tracker.quest_status(Mode::Season, HONEST_REVIEW_ID), Some("started"));
        assert_eq!(tracker.import_started(Mode::Pve, [TEMP_HONEST_REVIEW_ID.to_owned()]).unwrap(), 0);
        tracker.scan().unwrap();
        assert!(game_paths::read_json(&state).unwrap()["status_by_mode"]["pvp"][LEGACY_HONEST_REVIEW_ID].is_null());
        assert!(game_paths::read_json(&state).unwrap()["status_by_mode"]["season"][TEMP_HONEST_REVIEW_ID].is_null());

        fs::write(folder.join("push-notifications_000.log"), event(HONEST_REVIEW_ID, 12, now)).unwrap();
        tracker.scan().unwrap();
        assert_eq!(Tracker::new(directory.path()).quest_status(Mode::Pvp, HONEST_REVIEW_ID), Some("completed"));
    }

    #[test]
    fn tracks_mixed_sessions_prestige_and_incremental_updates() {
        let directory = tempfile::tempdir().unwrap();
        let state = directory.path().join("state");
        let base = Utc::now().timestamp() - 3 * 86400;
        let name = Local.timestamp_opt(base, 0).unwrap().format("log_%Y.%m.%d_%H-%M-%S_1.3.8.0.50000").to_string();
        let folder = directory.path().join("Logs").join(name);
        fs::create_dir_all(&folder).unwrap();
        let prestige = base + 3600;
        let app = format!("{}|Info|application|Session mode: Pve\n{}|Info|application|Session mode: PvpSeason2\n", stamp(base + 5), stamp(prestige + 900));
        fs::write(folder.join("application_000.log"), app).unwrap();
        fs::write(folder.join("backend_000.log"), format!("{}|Info|backend|<--- Response HTTPS URL: https://gw-pve-02.escapefromtarkov.com/client/prestige/obtain\n", stamp(prestige))).unwrap();
        let log = folder.join("push-notifications_000.log");
        fs::write(&log, [event("old", 12, base + 60), event("fresh", 10, prestige + 600), event("season", 12, prestige + 1000)].join("\n")).unwrap();
        let mut tracker = Tracker::new(&state);
        tracker.set_path(directory.path().to_str().unwrap()).unwrap();
        assert_eq!(tracker.quest_status(Mode::Pve, "old"), None);
        assert_eq!(tracker.quest_status(Mode::Pve, "fresh"), Some("started"));
        assert_eq!(tracker.quest_status(Mode::Season, "season"), Some("completed"));
        assert_eq!(tracker.status()["prestige_by_mode"]["pve"], prestige);
        assert_eq!(tracker.status()["mixed_mode_folders"], 1);
        assert_eq!(tracker.scan().unwrap(), 0);
        use std::io::Write;
        writeln!(fs::OpenOptions::new().append(true).open(log).unwrap(), "{}", event("fresh", 12, prestige + 800)).unwrap();
        assert_eq!(tracker.scan().unwrap(), 1);
        assert_eq!(Tracker::new(&state).quest_status(Mode::Pve, "fresh"), Some("completed"));
    }

    #[test]
    fn restart_threshold_and_repeated_wipe() {
        let directory = tempfile::tempdir().unwrap();
        let mut tracker = Tracker::new(directory.path());
        let base = 1_800_000_000;
        let mode = Mode::Season;
        let entries = [("a", (base, base - 600)), ("b", (base + 60, base - 600)), ("c", (base + 120, base - 600))];
        tracker.restart_hits.insert(mode, entries[..2].iter().map(|(id, hit)| (id.to_string(), *hit)).collect());
        tracker.apply_restart().unwrap();
        assert_eq!(tracker.saved.reset_by_mode[&mode], 0);
        tracker.restart_hits.insert(mode, HashMap::from([("a".into(), (base, 0)), ("b".into(), (base + 60, 0)), ("c".into(), (base + 7 * 3600, 0))]));
        tracker.apply_restart().unwrap();
        assert_eq!(tracker.saved.reset_by_mode[&mode], 0);
        tracker.restart_hits.insert(mode, entries.iter().map(|(id, hit)| (id.to_string(), *hit)).collect());
        tracker.apply_restart().unwrap();
        assert_eq!(tracker.saved.reset_by_mode[&mode], base - 600);
        assert_eq!(tracker.saved.ignore_before[&Mode::Pve], 0);
        tracker.saved.ignore_before.insert(mode, 0);
        tracker.restart_hits.insert(mode, entries.iter().map(|(id, hit)| (id.to_string(), *hit)).collect());
        tracker.apply_restart().unwrap();
        assert_eq!(tracker.saved.ignore_before[&mode], 0);
        tracker.restart_hits.insert(mode, entries.iter().map(|(id, (ts, _))| (id.to_string(), (ts + 90 * 86400, 0))).collect());
        tracker.apply_restart().unwrap();
        assert_eq!(tracker.saved.ignore_before[&mode], base + 90 * 86400 - RESTART_SLACK);
    }

    #[test]
    fn replay_respects_character_reset_and_reads_current_log_entries() {
        let directory = tempfile::tempdir().unwrap();
        let now = Utc::now().timestamp();
        let name = Local.timestamp_opt(now - 60, 0).unwrap().format("log_%Y.%m.%d_%H-%M-%S_1.3.5.1.49322").to_string();
        let folder = directory.path().join("Logs").join(name);
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("application_000.log"), format!("{}|Info|application|Session mode: Regular\n", stamp(now - 60))).unwrap();
        fs::write(folder.join("push-notifications_000.log"), format!("{}\n{}\n", event("old_quest", 12, now - 30), event("new_quest", 12, now))).unwrap();
        let mut tracker = Tracker::new(&directory.path().join("state"));
        tracker.set_path(directory.path().to_str().unwrap()).unwrap();
        assert_eq!(tracker.quest_status(Mode::Pvp, "old_quest"), Some("completed"));
        tracker.saved.reset_by_mode.insert(Mode::Pvp, now);
        tracker.reset(Some(Mode::Pvp), false).unwrap();
        assert_eq!(tracker.quest_status(Mode::Pvp, "old_quest"), None);
        assert_eq!(tracker.quest_status(Mode::Pvp, "new_quest"), Some("completed"));
    }

    #[test]
    fn segments_refresh_after_application_log_grows_from_zero() {
        let directory = tempfile::tempdir().unwrap();
        let state = directory.path().join("state");
        let now = Utc::now().timestamp();
        let name = Local.timestamp_opt(now, 0).unwrap().format("log_%Y.%m.%d_%H-%M-%S_1.3.5.1.49322").to_string();
        let folder = directory.path().join("Logs").join(name);
        fs::create_dir_all(&folder).unwrap();
        let app = folder.join("application_000.log");
        let push = folder.join("push-notifications_000.log");
        fs::write(&app, b"").unwrap();
        fs::write(&push, event("done_quest", 12, now)).unwrap();
        let mut tracker = Tracker::new(&state);
        tracker.set_path(directory.path().to_str().unwrap()).unwrap();
        assert_eq!(tracker.quest_status(Mode::Pvp, "done_quest"), None);
        fs::write(&app, format!("{}|Info|application|Session mode: Regular\n", stamp(now))).unwrap();
        tracker.scan().unwrap();
        assert_eq!(tracker.quest_status(Mode::Pvp, "done_quest"), Some("completed"));
    }
}
