use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use chrono::NaiveDateTime;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use dact_native::game_paths::{log_files, read_json, save_json};

static WARNING: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(\d{4}-\d{2}-\d{2} \d{2}:\d{2}:\d{2})\.\d+\|.*Can't find condition for target ([0-9a-f]{24}) quest id: ([0-9a-f]{24})").unwrap());
static FOLDER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^log_(\d{4})\.(\d{2})\.(\d{2})_(\d{1,2})-(\d{1,2})-(\d{1,2})_(\S+)").unwrap());
pub static DOCUMENT: LazyLock<Value> = LazyLock::new(|| serde_json::from_str(include_str!("../../data/story_marks.json")).expect("story marks"));

type Targets = BTreeMap<String, BTreeSet<String>>;
type Blocks = Vec<(String, Targets)>;

#[derive(Deserialize, Serialize)]
struct FolderCache {
    size: u64,
    blocks: Blocks,
}

pub struct Story {
    path: PathBuf,
    cache: BTreeMap<String, FolderCache>,
}

fn parse(reader: impl BufRead) -> std::io::Result<Blocks> {
    let mut blocks: Blocks = Vec::new();
    let mut previous = None;
    for line in reader.split(b'\n') {
        let line = line?;
        let line = String::from_utf8_lossy(&line);
        let Some(groups) = WARNING.captures(&line) else {
            continue;
        };
        let stamp = NaiveDateTime::parse_from_str(&groups[1], "%Y-%m-%d %H:%M:%S").ok().map(|value| value.and_utc().timestamp()).unwrap_or_default();
        if previous.is_none_or(|value| stamp - value > 1) {
            blocks.push((groups[1].to_owned(), BTreeMap::new()));
        }
        previous = Some(stamp);
        blocks.last_mut().unwrap().1.entry(groups[3].to_owned()).or_default().insert(groups[2].to_owned());
    }
    Ok(blocks)
}

fn folder_meta(name: &str) -> (String, String) {
    let Some(groups) = FOLDER.captures(name) else {
        return (name.to_owned(), String::new());
    };
    (format!("{}-{}-{} {:0>2}:{:0>2}:{:0>2}", &groups[1], &groups[2], &groups[3], &groups[4], &groups[5], &groups[6]), groups[7].to_owned())
}

pub fn game_update_hours(folders: &[PathBuf], now: i64) -> Option<i64> {
    let versions: Vec<_> = folders.iter().filter_map(|path| {
        let (_, version) = folder_meta(path.file_name()?.to_str()?);
        if version.is_empty() {
            return None;
        }
        Some((path, version.split('.').take(3).collect::<Vec<_>>().join(".")))
    }).collect();
    let (_, latest) = versions.last()?;
    let previous = versions.iter().rposition(|(_, version)| version != latest)?;
    let elapsed = now - dact_native::game_paths::folder_start(versions[previous + 1].0)?;
    (0..=48 * 3600).contains(&elapsed).then_some(elapsed / 3600)
}

#[derive(Default)]
struct Chapter {
    missing: BTreeSet<String>,
    entered: BTreeMap<String, String>,
    last_seen: String,
    version: String,
    received_all: bool,
    inferred: BTreeSet<String>,
}

impl Chapter {
    fn record(&mut self, time: &str, version: &str, missing: &BTreeSet<String>) {
        let new_missing = missing.difference(&self.missing);
        if self.version != version && new_missing.clone().next().is_some() {
            self.missing.clear();
            self.entered.clear();
        } else if new_missing.clone().any(|id| self.entered.contains_key(id)) {
            self.entered.clear();
        }
        for id in self.missing.difference(missing) {
            self.entered.entry(id.clone()).or_insert_with(|| time.to_owned());
        }
        self.missing.clone_from(missing);
        self.last_seen = time.to_owned();
        self.version = version.to_owned();
    }
}

impl Story {
    pub fn load(directory: &Path) -> Self {
        let path = directory.join("story_progress.json");
        let value = read_json(&path).unwrap_or_default();
        let cache = if value["v"] == 2 { serde_json::from_value(value["folders"].clone()).unwrap_or_default() } else { BTreeMap::new() };
        Self { path, cache }
    }

    fn scan(&mut self, folders: &[PathBuf]) {
        let mut changed = false;
        for folder in folders.iter().skip(folders.len().saturating_sub(60)) {
            let Some(name) = folder.file_name().and_then(|name| name.to_str()) else {
                continue;
            };
            let files = log_files(folder, "output_");
            if files.is_empty() {
                continue;
            }
            let size: u64 = files.iter().filter_map(|path| path.metadata().ok()).map(|metadata| metadata.len()).sum();
            if self.cache.get(name).is_some_and(|entry| entry.size == size) {
                continue;
            }
            let mut blocks = Vec::new();
            let mut complete = true;
            for path in files {
                match File::open(path).and_then(|file| parse(BufReader::new(file))) {
                    Ok(mut entries) => blocks.append(&mut entries),
                    Err(error) => {
                        eprintln!("[story] {error}");
                        complete = false;
                    }
                }
            }
            if complete {
                self.cache.insert(name.to_owned(), FolderCache { size, blocks });
                changed = true;
            }
        }
        if changed {
            if let Err(error) = save_json(&self.path, &json!({"v": 2, "folders": self.cache})) {
                eprintln!("[story] cache: {error}");
            }
        }
    }

    fn chapters(&self, ids: &BTreeMap<&str, &str>) -> BTreeMap<String, Chapter> {
        let mut chapters: BTreeMap<String, Chapter> = BTreeMap::new();
        let mut latest_version = String::new();
        let mut blocks = Vec::new();
        let mut folders: Vec<_> = self.cache.iter().collect();
        folders.sort_by_cached_key(|(name, _)| folder_meta(name).0);
        for (name, entry) in folders {
            let (_, version) = folder_meta(name);
            for (time, targets) in &entry.blocks {
                if targets.keys().any(|id| ids.contains_key(id.as_str())) {
                    blocks.push(time);
                    latest_version.clone_from(&version);
                }
                for (id, missing) in targets {
                    if let Some(slug) = ids.get(id.as_str()) {
                        chapters.entry((*slug).to_owned()).or_default().record(time, &version, missing);
                    }
                }
            }
        }
        chapters.retain(|_, chapter| {
            if chapter.version == latest_version {
                return true;
            }
            if chapter.missing.len() > 1 {
                return false;
            }
            let Some(after) = blocks.iter().find(|time| time.as_str() > chapter.last_seen.as_str()) else {
                return false;
            };
            for id in std::mem::take(&mut chapter.missing) {
                if !chapter.entered.contains_key(&id) {
                    chapter.inferred.insert(id.clone());
                    chapter.entered.insert(id, (*after).to_string());
                }
            }
            chapter.received_all = true;
            true
        });
        chapters
    }

    pub fn automatic(&mut self, folders: &[PathBuf]) -> (BTreeMap<String, Vec<String>>, BTreeSet<String>) {
        if folders.is_empty() {
            return (BTreeMap::new(), BTreeSet::new());
        }
        self.scan(folders);
        let ids = DOCUMENT["chapters"].as_array().into_iter().flatten().filter_map(|chapter| Some((chapter["questId"].as_str()?, chapter["id"].as_str()?))).collect();
        let marked: BTreeSet<_> = DOCUMENT["marks"].as_array().into_iter().flatten().filter_map(|mark| mark["quest"].as_str()).collect();
        let mut auto = BTreeMap::new();
        let mut stale = BTreeSet::new();
        for (slug, chapter) in self.chapters(&ids) {
            if chapter.missing.is_empty() && !chapter.received_all {
                continue;
            }
            let mut entered: Vec<_> = chapter.entered.iter().collect();
            entered.sort_by(|(left_id, left_time), (right_id, right_time)| left_time.cmp(right_time).then(left_id.cmp(right_id)));
            let mut marked_entered = entered.iter().filter(|(id, _)| marked.contains(id.as_str()));
            let latest_marked = marked_entered.next_back();
            if !chapter.received_all {
                if let Some((_, time)) = latest_marked {
                    if entered.iter().any(|(id, candidate)| !chapter.inferred.contains(*id) && !marked.contains(id.as_str()) && candidate > time) {
                        stale.insert(slug.clone());
                    }
                }
            }
            auto.insert(slug, latest_marked.map(|(id, _)| vec![(*id).clone()]).unwrap_or_default());
        }
        (auto, stale)
    }

    pub fn started(&mut self, folders: &[PathBuf]) -> Vec<String> {
        self.automatic(folders).0.into_keys().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_warnings_across_second_boundaries_and_restores_cache() {
        let directory = tempfile::tempdir().unwrap();
        let folder = directory.path().join("log_2026.12.17_1-00-00_1.3.8.0.50000");
        std::fs::create_dir(&folder).unwrap();
        let chapter = DOCUMENT["chapters"][0]["questId"].as_str().unwrap();
        let slug = DOCUMENT["chapters"][0]["id"].as_str().unwrap();
        let line = |time: &str, id: &str| format!("2026-12-17 01:00:{time}.001|output|Can't find condition for target {id} quest id: {chapter}\n");
        let log = format!("{}{}", line("00", "000000000000000000000001"), line("01", "000000000000000000000002"));
        std::fs::write(folder.join("output_1.log"), log).unwrap();
        let mut story = Story::load(directory.path());
        assert_eq!(story.started(std::slice::from_ref(&folder)), [slug]);
        assert_eq!(story.cache.values().next().unwrap().blocks.len(), 1);
        let mut restored = Story::load(directory.path());
        assert_eq!(restored.started(&[folder]), [slug]);
    }
}
