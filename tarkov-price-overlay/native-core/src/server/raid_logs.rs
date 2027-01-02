use std::collections::{BTreeMap, HashMap};
use std::fs::File;
use std::io::{BufRead, BufReader, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use chrono::{Local, NaiveDateTime, TimeZone};
use regex::Regex;
use serde::Serialize;

const MAX_AGE: i64 = 7200;
static PRESET: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\d{4}-\d{2}-\d{2} \d{2}:\d{2}:\d{2}\.\d+\|.*scene preset path:maps/([A-Za-z0-9_]+)\.bundle").unwrap());
static PROFILE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?:PrepareSelectedProfileLocally|CompleteSelectedProfile|SelectProfile) ProfileId:([0-9a-f]{24})").unwrap());
static RAID_PROFILE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"NetworkGameCreate profileStatus: 'Profileid: ([0-9a-f]{24})").unwrap());

pub fn map_from_preset(preset: &str) -> Option<&'static str> {
    let preset = preset.to_ascii_lowercase();
    match preset.as_str() {
        "end_of_line" | "end_of_line_preset" => Some("end-of-the-line"),
        "bigmap" => Some("customs"),
        "interchange" => Some("interchange"),
        "tarkovstreets" => Some("streets-of-tarkov"),
        "factory_night_preset" | "factory4_night" => Some("night-factory"),
        "sandbox_high_preset" | "sandbox_high" => Some("ground-zero-21"),
        _ => [("labyrinth", "the-labyrinth"), ("terminal", "terminal"), ("icebreaker", "icebreaker"), ("laboratory", "the-lab"), ("lighthouse", "lighthouse"), ("shoreline", "shoreline"), ("rezerv", "reserve"), ("woods", "woods"), ("customs", "customs"), ("city", "streets-of-tarkov"), ("shopping", "interchange"), ("factory", "factory"), ("sandbox", "ground-zero")].into_iter().find(|(word, _)| preset.contains(word)).map(|(_, slug)| slug),
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Load {
    pub ts: i64,
    pub preset: String,
    pub map: Option<&'static str>,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Mark {
    End,
    Load,
    Menu,
    Deploying,
    Started,
}

#[derive(Default)]
struct Parsed {
    loads: Vec<Load>,
    marks: Vec<(i64, Mark)>,
    profiles: Vec<(i64, bool, String)>,
}

fn parse(reader: impl BufRead) -> std::io::Result<Parsed> {
    let mut result = Parsed::default();
    for line in reader.split(b'\n') {
        let line = line?;
        let line = String::from_utf8_lossy(&line);
        if !(line.contains("scene preset path") || line.contains("GameStarted") || line.contains("|GameStarting:") || line.contains("PrepareSelectedProfileLocally") || line.contains("/client/match/local/end") || line.contains("ProfileId:") || line.contains("profileStatus")) {
            continue;
        }
        let Some(ts) = line.get(..19).and_then(|value| NaiveDateTime::parse_from_str(value, "%Y-%m-%d %H:%M:%S").ok()).and_then(|value| Local.from_local_datetime(&value).earliest()).map(|value| value.timestamp()) else {
            continue;
        };
        if let Some(groups) = PRESET.captures(&line) {
            result.loads.push(Load { ts, preset: groups[1].to_owned(), map: map_from_preset(&groups[1]) });
        }
        let mark = if line.contains("GameStarted") {
            Some(Mark::Started)
        } else if line.contains("|GameStarting:") {
            Some(Mark::Deploying)
        } else if line.contains("PrepareSelectedProfileLocally") {
            Some(Mark::Menu)
        } else if line.contains("/client/match/local/end") {
            Some(Mark::End)
        } else {
            None
        };
        if let Some(mark) = mark {
            result.marks.push((ts, mark));
        }
        if let Some(groups) = PROFILE.captures(&line) {
            result.profiles.push((ts, false, groups[1].to_owned()));
        } else if let Some(groups) = RAID_PROFILE.captures(&line) {
            result.profiles.push((ts, true, groups[1].to_owned()));
        }
    }
    Ok(result)
}

#[derive(Default)]
pub struct Logs {
    files: HashMap<PathBuf, (u64, Parsed)>,
    clocks: HashMap<PathBuf, ClockFile>,
}

#[derive(Default)]
pub struct Timeline {
    pub loads: Vec<Load>,
    marks: Vec<(i64, Mark)>,
    profiles: Vec<(i64, bool, String)>,
}

#[derive(Serialize)]
pub struct RaidState {
    pub state: &'static str,
    pub ts: Option<i64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScreenshotPhase {
    Idle,
    Deploying(i64),
    RaidStart(i64),
    Raid,
}

#[derive(Clone, Copy)]
struct Clock {
    ts: i64,
    end: i64,
    total: Option<i64>,
}

#[derive(Default)]
struct ClockFile {
    pos: u64,
    clock: Option<Clock>,
    base: Option<(i64, i64, &'static str)>,
    departure: Vec<i64>,
    tail: Option<i64>,
}

static GAME_TIMER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"GameTimer utcNow:(\S+ \S+) start:\S+ \S+ escape:(\S+ \S+) PastTime:([\d:.]+).*?sessionTime:([\d:.]*)\)").unwrap());
static ESCAPE_UPDATE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"Escape dateTime update to:(\S+ \S+) from:").unwrap());
const CLOCK_FORMATS: [&str; 5] = ["%m/%d/%Y %H:%M:%S", "%d.%m.%Y %H:%M:%S", "%d/%m/%Y %H:%M:%S", "%Y-%m-%d %H:%M:%S", "%Y/%m/%d %H:%M:%S"];

fn utc_date(value: &str, fmt: &str) -> Option<i64> {
    NaiveDateTime::parse_from_str(value, fmt).ok().map(|v| v.and_utc().timestamp())
}

fn timespan(value: &str) -> Option<i64> {
    let values: Vec<_> = value.split(':').collect();
    let [hours, minutes, seconds] = values.as_slice() else { return None; };
    let seconds = seconds.parse::<f64>().ok()?;
    Some(hours.parse::<i64>().ok()? * 3600 + minutes.parse::<i64>().ok()? * 60 + seconds.round() as i64)
}

impl ClockFile {
    fn refresh(&mut self, path: &Path) -> std::io::Result<()> {
        let mut file = File::open(path)?;
        let size = file.seek(SeekFrom::End(0))?;
        if size < self.pos { *self = Self::default(); }
        if size == self.pos { return Ok(()); }
        file.seek(SeekFrom::Start(self.pos))?;
        let mut reader = BufReader::new(file);
        let mut bytes = Vec::new();
        while reader.read_until(b'\n', &mut bytes)? > 0 {
            if bytes.last() != Some(&b'\n') { break; }
            self.pos += bytes.len() as u64;
            let line = String::from_utf8_lossy(&bytes);
            if let Some(ts) = line.get(..19).and_then(|v| NaiveDateTime::parse_from_str(v, "%Y-%m-%d %H:%M:%S").ok()).and_then(|v| Local.from_local_datetime(&v).earliest()).map(|v| v.timestamp()) {
                self.tail = Some(ts);
            }
            if let Some(ts) = self.tail {
                if let Some(c) = GAME_TIMER.captures(&line) {
                    let total = timespan(&c[4]).filter(|v| *v > 0 && *v <= 10800);
                    let mut left = None;
                    self.base = None;
                    for fmt in CLOCK_FORMATS {
                        if let Some((now, end)) = utc_date(&c[1], fmt).zip(utc_date(&c[2], fmt)) {
                            if (1..=10800).contains(&(end - now)) {
                                left = Some(end - now);
                                self.base = Some((ts, now, fmt));
                                break;
                            }
                        }
                    }
                    if left.is_none() {
                        left = total.zip(timespan(&c[3])).map(|(total, past)| total - past).filter(|v| (1..=10800).contains(v));
                    }
                    if let Some(left) = left {
                        self.clock = Some(Clock { ts, end: ts + left, total });
                    }
                } else if let (Some(c), Some((base_ts, base_now, fmt)), Some(clock)) = (ESCAPE_UPDATE.captures(&line), self.base, self.clock) {
                    if let Some(end) = utc_date(&c[1], fmt) {
                        let left = end - (base_now + ts - base_ts);
                        if ts >= base_ts && (1..=10800).contains(&left) {
                            self.clock = Some(Clock { ts, end: ts + left, total: clock.total });
                        }
                    }
                }
                if line.contains("OnReadyToDeparture") && self.departure.last().is_none_or(|previous| ts - previous > 2) {
                    self.departure.push(ts);
                    if self.departure.len() > 300 { self.departure.remove(0); }
                }
            }
            bytes.clear();
        }
        Ok(())
    }
}

impl Logs {
    pub fn clock(&mut self, folder: Option<&Path>, raid: &RaidState, now: i64) -> Option<serde_json::Value> {
        if raid.state != "raid" { return None; }
        let anchor = raid.ts?;
        let folder = folder?;
        let files = dact_native::game_paths::log_files(folder, "output");
        self.clocks.retain(|path, _| files.contains(path));
        for path in files {
            let _ = self.clocks.entry(path.clone()).or_default().refresh(&path);
        }
        let state = self.clocks.values().filter(|state| state.clock.is_some()).max_by_key(|state| state.clock.map(|clock| clock.ts))?;
        let clock = state.clock?;
        if clock.ts < anchor - 2 || clock.end <= now { return None; }
        let mut deps: Vec<_> = self.clocks.values().flat_map(|state| state.departure.iter().copied()).filter(|ts| *ts >= anchor - 2 && *ts <= now + 5).collect();
        deps.sort_unstable();
        deps.dedup();
        Some(serde_json::json!({"end": clock.end, "total": clock.total, "btr_dep": deps}))
    }

    pub fn timeline(&mut self, folders: &[PathBuf], include_backend: bool) -> Timeline {
        let mut timeline = Timeline::default();
        for folder in folders {
            for path in dact_native::game_paths::log_files(folder, "application").into_iter().chain(if include_backend { dact_native::game_paths::log_files(folder, "backend") } else { Vec::new() }) {
                let Ok(mut file) = File::open(&path) else {
                    continue;
                };
                let Ok(size) = file.seek(SeekFrom::End(0)) else {
                    continue;
                };
                if self.files.get(&path).is_none_or(|(previous, _)| *previous != size) && file.seek(SeekFrom::Start(0)).is_ok() {
                    if let Ok(parsed) = parse(BufReader::new(file)) {
                        self.files.insert(path.clone(), (size, parsed));
                    }
                }
                if let Some((_, parsed)) = self.files.get(&path) {
                    timeline.loads.extend_from_slice(&parsed.loads);
                    timeline.marks.extend_from_slice(&parsed.marks);
                    timeline.profiles.extend_from_slice(&parsed.profiles);
                }
            }
        }
        timeline.loads.sort();
        timeline.marks.sort();
        timeline.profiles.sort();
        timeline
    }

    pub fn screenshot_phase(&mut self, install: Option<&Path>, now: i64) -> ScreenshotPhase {
        let folders = install.map(dact_native::game_paths::list_log_folders).unwrap_or_default();
        let latest = &folders[folders.len().saturating_sub(1)..];
        self.timeline(latest, true).screenshot_phase(now)
    }
}

impl Timeline {
    fn sequence(&self) -> Vec<(i64, Mark)> {
        let mut events: Vec<_> = self.loads.iter().map(|load| (load.ts, Mark::Load)).chain(self.marks.iter().copied()).collect();
        events.sort_unstable();
        events
    }

    pub fn active(&self, now: i64) -> bool {
        let Some(start) = self.marks.iter().rev().find(|(_, mark)| *mark == Mark::Started).map(|(ts, _)| *ts) else {
            return false;
        };
        now - start <= MAX_AGE && !self.loads.iter().any(|load| load.ts > start) && !self.marks.iter().any(|(ts, mark)| *ts >= start && matches!(mark, Mark::Menu | Mark::End))
    }

    fn screenshot_phase(&self, now: i64) -> ScreenshotPhase {
        if self.active(now) {
            if let Some(start) = self.raid_started_at(None).filter(|start| (4..=12).contains(&(now - start))) {
                return ScreenshotPhase::RaidStart(start);
            }
            return ScreenshotPhase::Raid;
        }
        let Some(load) = self.loads.last() else {
            return ScreenshotPhase::Idle;
        };
        let mut countdown = None;
        for &(ts, mark) in self.marks.iter().filter(|(ts, _)| *ts >= load.ts) {
            match mark {
                Mark::Deploying => { countdown.get_or_insert(ts); }
                Mark::Menu | Mark::End | Mark::Started => countdown = None,
                Mark::Load => {}
            }
        }
        if countdown.is_some_and(|ts| (0..=30).contains(&(now - ts))) {
            ScreenshotPhase::Deploying(load.ts)
        } else {
            ScreenshotPhase::Idle
        }
    }

    pub fn state(&self) -> RaidState {
        let mut result = RaidState { state: "menu", ts: None };
        for (ts, mark) in self.sequence() {
            if mark == Mark::Load || mark == Mark::Started && result.state != "raid" {
                result = RaidState { state: "raid", ts: Some(ts) };
            } else if matches!(mark, Mark::Menu | Mark::End) && result.state == "raid" {
                result = RaidState { state: "out", ts: Some(ts) };
            }
        }
        result
    }

    pub fn ends(&self) -> BTreeMap<i64, i64> {
        let mut ends = BTreeMap::new();
        let mut active = None;
        let mut started = false;
        for (ts, mark) in self.sequence() {
            if let Some(load) = active {
                if ts > load && (mark == Mark::Load || mark == Mark::End || mark == Mark::Menu && started) {
                    ends.insert(load, ts.min(load + MAX_AGE));
                    active = None;
                }
            }
            if mark == Mark::Load {
                active = Some(ts);
                started = false;
            } else if mark == Mark::Started {
                started = true;
            }
        }
        if let Some(load) = active {
            ends.insert(load, load + MAX_AGE);
        }
        ends
    }

    pub fn map_at(&self, ts: f64, ends: &BTreeMap<i64, i64>) -> Option<&Load> {
        let load = self.loads.iter().rev().find(|load| load.ts as f64 <= ts + 5.0)?;
        (ts - load.ts as f64 <= MAX_AGE as f64 && ts <= (ends.get(&load.ts).copied().unwrap_or(load.ts + MAX_AGE) + 3) as f64).then_some(load)
    }

    pub fn loading_after(&self, shot: Option<f64>, now: i64) -> Option<&Load> {
        self.loads.last().filter(|load| load.map.is_some() && now - load.ts <= MAX_AGE && shot.is_none_or(|shot| load.ts as f64 > shot + 5.0))
    }

    pub fn raid_started_at(&self, since: Option<i64>) -> Option<i64> {
        let anchor = since.or_else(|| self.loads.last().map(|load| load.ts))?;
        let mut started = None;
        for (ts, mark) in self.sequence().into_iter().filter(|(ts, _)| *ts >= anchor) {
            if ts > anchor && matches!(mark, Mark::Load | Mark::End) {
                return None;
            }
            if mark == Mark::Started {
                started.get_or_insert(ts);
            } else if mark == Mark::Menu && started.is_some() {
                return None;
            }
        }
        started
    }

    pub fn side_at(&self, ts: i64, since: Option<i64>) -> Option<&'static str> {
        let (raid_ts, _, raid) = self.profiles.iter().rev().find(|(time, raid, _)| *raid && *time <= ts + 5 && since.is_none_or(|since| *time >= since))?;
        if ts - raid_ts > MAX_AGE {
            return None;
        }
        let (_, _, selected) = self.profiles.iter().rev().find(|(time, raid, _)| !*raid && time <= raid_ts)?;
        Some(if selected == raid { "pmc" } else { "scav" })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deployment_phase_requires_a_current_countdown() {
        let parsed = parse(b"2026-12-27 01:00:00.000|application|scene preset path:maps/shoreline_preset.bundle\n2026-12-27 01:01:04.900|application|GameStarting:71.23\n2026-12-27 01:01:16.900|application|GameStarted:82.81\n2026-12-27 01:02:00.000|backend|/client/match/local/end\n".as_slice()).unwrap();
        let mut timeline = Timeline { loads: parsed.loads, marks: parsed.marks, profiles: parsed.profiles };
        let load = timeline.loads[0].ts;
        let mut later = timeline.marks.split_off(1).into_iter();
        assert_eq!(timeline.screenshot_phase(load + 62), ScreenshotPhase::Idle);
        assert_eq!(timeline.screenshot_phase(load + 64), ScreenshotPhase::Deploying(load));
        assert_eq!(timeline.screenshot_phase(load + 95), ScreenshotPhase::Idle);
        timeline.marks.extend(later.next());
        assert_eq!(timeline.screenshot_phase(load + 76), ScreenshotPhase::Raid);
        assert_eq!(timeline.screenshot_phase(load + 78), ScreenshotPhase::Raid);
        assert_eq!(timeline.screenshot_phase(load + 80), ScreenshotPhase::RaidStart(load + 76));
        assert_eq!(timeline.screenshot_phase(load + 89), ScreenshotPhase::Raid);
        timeline.marks.extend(later);
        assert_eq!(timeline.screenshot_phase(load + 120), ScreenshotPhase::Idle);
    }

    #[test]
    fn excludes_screenshots_taken_after_raid_end_and_detects_next_load() {
        let parsed = parse(b"2026-12-17 01:00:00.001|application|scene preset path:maps/customs_preset.bundle\n2026-12-17 01:00:20.001|application|GameStarted\n2026-12-17 01:03:00.001|backend|/client/match/local/end\n2026-12-17 01:03:10.001|application|PrepareSelectedProfileLocally\n2026-12-17 01:07:00.001|application|scene preset path:maps/factory_night_preset.bundle\n".as_slice()).unwrap();
        let timeline = Timeline { loads: parsed.loads, marks: parsed.marks, profiles: parsed.profiles };
        let first = timeline.loads[0].ts;
        assert!(timeline.map_at(first as f64 + 180.0, &timeline.ends()).is_some());
        assert!(timeline.map_at(first as f64 + 184.0, &timeline.ends()).is_none());
        assert!(!timeline.active(first + 400));
        assert_eq!(timeline.loading_after(Some(first as f64 + 30.0), first + 420).unwrap().map, Some("night-factory"));
    }

    #[test]
    fn clock_reads_scav_remaining_time_and_retries_a_partial_departure() {
        use std::io::Write;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("output_000.log");
        std::fs::write(&path, "2026-12-17 01:00:00.001|output|GameTimer utcNow:12/17/2026 01:00:00 start:12/17/2026 00:40:00 escape:12/17/2026 01:20:00 PastTime:00:20:00 (sessionTime:00:40:00)\n2026-12-17 01:01:00.001|output|warning\nAudio.BTR:OnReadyToDeparture").unwrap();
        let mut state = ClockFile::default();
        state.refresh(&path).unwrap();
        let clock = state.clock.unwrap();
        assert_eq!(clock.end - clock.ts, 1200);
        assert_eq!(clock.total, Some(2400));
        assert!(state.departure.is_empty());
        writeln!(std::fs::OpenOptions::new().append(true).open(&path).unwrap(), "(event)").unwrap();
        state.refresh(&path).unwrap();
        assert_eq!(state.departure, vec![clock.ts + 60]);
        state.refresh(&path).unwrap();
        assert_eq!(state.departure.len(), 1);
    }

    #[test]
    fn timeline_tracks_appended_city_load_and_raid_start() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("log_2026.12.19_21-03-50_1.3.5.1.49322");
        std::fs::create_dir_all(&folder).unwrap();
        let app = folder.join("2026.12.19_21-03-50_1.3.5.1.49322 application_000.log");
        std::fs::write(&app, "2026-12-19 21:05:25.721|1.3.5.1.49322|Info|application|PrepareSelectedProfileLocally ProfileId:5fe1536ef7b2e92b862f4a2f AccountId:5463476\n").unwrap();
        let mut logs = Logs::default();
        let now = NaiveDateTime::parse_from_str("2026-12-19 21:40:00", "%Y-%m-%d %H:%M:%S").unwrap().and_local_timezone(Local).earliest().unwrap().timestamp();
        let first = logs.timeline(std::slice::from_ref(&folder), true);
        assert!(first.loading_after(None, now).is_none());
        assert!(!first.active(now));
        use std::io::Write;
        writeln!(std::fs::OpenOptions::new().append(true).open(&app).unwrap(), "2026-12-19 21:28:52.254|1.3.5.1.49322|Info|application|scene preset path:maps/city_preset.bundle rcid:city.scenespreset.asset\n2026-12-19 21:31:48.959|1.3.5.1.49322|Info|application|GameStarted:159.17(10.77) real:178.1(12.02) diff:18.93").unwrap();
        let updated = logs.timeline(std::slice::from_ref(&folder), true);
        assert_eq!(updated.loading_after(None, now).and_then(|load| load.map), Some("streets-of-tarkov"));
        assert!(updated.active(now));
    }
}
