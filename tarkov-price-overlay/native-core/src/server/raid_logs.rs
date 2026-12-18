use std::collections::{BTreeMap, HashMap};
use std::fs::File;
use std::io::{BufRead, BufReader};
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
        if !(line.contains("scene preset path") || line.contains("GameStarted") || line.contains("PrepareSelectedProfileLocally") || line.contains("/client/match/local/end") || line.contains("ProfileId:") || line.contains("profileStatus")) {
            continue;
        }
        let Some(ts) = line.get(..19).and_then(|value| NaiveDateTime::parse_from_str(value, "%Y-%m-%d %H:%M:%S").ok()).and_then(|value| Local.from_local_datetime(&value).earliest()).map(|value| value.timestamp()) else {
            continue;
        };
        if let Some(groups) = PRESET.captures(&line) {
            result.loads.push(Load { ts, preset: groups[1].to_owned(), map: map_from_preset(&groups[1]) });
        }
        let mark = if line.contains("GameStarted") { Some(Mark::Started) } else if line.contains("PrepareSelectedProfileLocally") { Some(Mark::Menu) } else if line.contains("/client/match/local/end") { Some(Mark::End) } else { None };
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

impl Logs {
    pub fn timeline(&mut self, folders: &[PathBuf], include_backend: bool) -> Timeline {
        let mut timeline = Timeline::default();
        for folder in folders {
            for path in dact_native::game_paths::log_files(folder, "application").into_iter().chain(if include_backend { dact_native::game_paths::log_files(folder, "backend") } else { Vec::new() }) {
                let Ok(size) = path.metadata().map(|metadata| metadata.len()) else {
                    continue;
                };
                if self.files.get(&path).is_none_or(|(previous, _)| *previous != size) {
                    if let Ok(parsed) = File::open(&path).and_then(|file| parse(BufReader::new(file))) {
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

    pub fn active(&mut self, install: Option<&Path>, now: i64) -> bool {
        let folders = install.map(dact_native::game_paths::list_log_folders).unwrap_or_default();
        let latest = &folders[folders.len().saturating_sub(1)..];
        self.timeline(latest, true).active(now)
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

    pub fn state(&self) -> RaidState {
        let mut result = RaidState { state: "menu", ts: None };
        for (ts, mark) in self.sequence() {
            if matches!(mark, Mark::Load | Mark::Started) && result.state != "raid" {
                result = RaidState { state: "raid", ts: Some(ts) };
            } else if mark == Mark::Menu && result.state == "raid" {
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
                break;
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
    fn excludes_screenshots_taken_after_raid_end_and_detects_next_load() {
        let parsed = parse(b"2026-12-17 01:00:00.001|application|scene preset path:maps/customs_preset.bundle\n2026-12-17 01:00:20.001|application|GameStarted\n2026-12-17 01:03:00.001|backend|/client/match/local/end\n2026-12-17 01:03:10.001|application|PrepareSelectedProfileLocally\n2026-12-17 01:07:00.001|application|scene preset path:maps/factory_night_preset.bundle\n".as_slice()).unwrap();
        let timeline = Timeline { loads: parsed.loads, marks: parsed.marks, profiles: parsed.profiles };
        let first = timeline.loads[0].ts;
        assert!(timeline.map_at(first as f64 + 180.0, &timeline.ends()).is_some());
        assert!(timeline.map_at(first as f64 + 184.0, &timeline.ends()).is_none());
        assert!(!timeline.active(first + 400));
        assert_eq!(timeline.loading_after(Some(first as f64 + 30.0), first + 420).unwrap().map, Some("night-factory"));
    }
}
