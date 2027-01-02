use std::collections::HashMap;
use std::fs::File;
use std::io::{BufReader, Read};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, Weak};
use std::time::{Duration, Instant};

use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use flate2::Compression;
use serde_json::Value;

const TTL: Duration = Duration::from_secs(6 * 3600);
const MAX_SIZE: u64 = 128 * 1024 * 1024;
const MAX_DOCUMENTS: usize = 32;
static QUEST_KO: LazyLock<Value> = LazyLock::new(|| serde_json::from_str(include_str!("../../data/quest_ko.json")).expect("quest locale"));
pub(crate) static QUEST_FALLBACKS: LazyLock<Value> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../data/quest_fallbacks.json")).expect("quest fallback data")
});

pub(crate) static MISSING_TASKS: LazyLock<Value> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../data/missing_tasks.json")).expect("missing task data")
});

#[derive(Default)]
struct Entry {
    value: Option<Arc<Value>>,
    loaded: Option<Instant>,
    refreshing: bool,
    used: Option<Instant>,
}

type Cache = HashMap<String, Arc<Mutex<Entry>>>;

struct SeasonalDocument {
    base: Weak<Value>,
    season: Weak<Value>,
    merged: Arc<Value>,
}

pub struct Documents {
    directory: PathBuf,
    bundled: PathBuf,
    entries: Mutex<Cache>,
    seasonal: Mutex<HashMap<String, SeasonalDocument>>,
}

impl Documents {
    pub fn new(state_directory: &Path, assets: &Path) -> Self {
        Self { directory: state_directory.join("mapdata"), bundled: assets.join("mapdata"), entries: Mutex::default(), seasonal: Mutex::default() }
    }

    pub fn disk_path(&self, path: &str) -> PathBuf {
        self.directory.join(format!("{}.json.gz", path.replace('/', "__")))
    }

    pub fn date(&self, path: &str) -> Option<String> {
        let stamp = self.disk_path(path).metadata().ok()?.modified().ok()?;
        Some(chrono::DateTime::<chrono::Utc>::from(stamp).format("%Y-%m-%d").to_string())
    }

    // Progress is also read on the item lookup path. Never trigger a network
    // fetch or wait for a catalog refresh while reading the quest tracker.
    pub fn cached(&self, path: &str) -> Option<Arc<Value>> {
        let entry = self.entries.lock().unwrap_or_else(std::sync::PoisonError::into_inner).get(path)?.clone();
        let cached = entry.try_lock().ok()?;
        cached.value.clone()
    }

    pub fn get(&self, path: &str) -> Arc<Value> {
        if !path.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'/')) {
            return Arc::new(Value::Null);
        }
        let entry = {
            let mut entries = self.entries.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            if entries.len() >= MAX_DOCUMENTS && !entries.contains_key(path) {
                let oldest = entries.iter().filter_map(|(key, entry)| entry.try_lock().ok().filter(|entry| !entry.refreshing).map(|entry| (key.clone(), entry.used))).min_by_key(|(_, used)| *used).map(|(key, _)| key);
                if let Some(oldest) = oldest {
                    entries.remove(&oldest);
                }
            }
            entries.entry(path.to_owned()).or_default().clone()
        };
        let mut cached = entry.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        cached.used = Some(Instant::now());
        if cached.loaded.is_some_and(|loaded| loaded.elapsed() < TTL) {
            return cached.value.clone().unwrap_or_else(|| Arc::new(Value::Null));
        }
        let disk = self.disk_path(path);
        let mut age = disk.metadata().ok().and_then(|metadata| metadata.modified().ok()).and_then(|modified| modified.elapsed().ok());
        if cached.value.is_none() {
            let value = read_disk(&disk).ok().filter(|value| !value.is_null()).or_else(|| {
                age = None;
                read_disk(&self.bundled.join(disk.file_name()?)).ok().filter(|value| !value.is_null())
            });
            if let Some(value) = value {
                cached.value = Some(Arc::new(with_quest_locale_fallbacks(path, value)));
            }
        }
        if let Some(value) = cached.value.clone() {
            if age.is_none_or(|age| age >= TTL) && !cached.refreshing {
                cached.refreshing = true;
                let entry = Arc::clone(&entry);
                let path = path.to_owned();
                std::thread::spawn(move || {
                    let fetched = fetch(&path, &disk);
                    let mut cached = entry.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                    if let Ok(value) = fetched {
                        cached.value = Some(Arc::new(with_quest_locale_fallbacks(&path, value)));
                    }
                    cached.loaded = Some(Instant::now());
                    cached.refreshing = false;
                });
            }
            cached.loaded = Some(Instant::now());
            return value;
        }
        if let Ok(value) = fetch(path, &disk) {
            cached.value = Some(Arc::new(with_quest_locale_fallbacks(path, value)));
        }
        if cached.value.is_some() {
            cached.loaded = Some(Instant::now());
        }
        cached.value.clone().unwrap_or_else(|| Arc::new(Value::Null))
    }

    pub fn mode(&self, mode: &str, suffix: &str) -> Arc<Value> {
        if mode != "pvp-season" {
            return self.get(&format!("{mode}/{suffix}"));
        }
        let base = self.get(&format!("regular/{suffix}"));
        let season = self.get(&format!("pvp-season/{suffix}"));
        let Some(overrides) = season.as_object().filter(|value| !value.is_empty()) else {
            return base;
        };
        // Refresh replaces the source Arcs, including when data changes in the background.
        let base_ref = Arc::downgrade(&base);
        let season_ref = Arc::downgrade(&season);
        let mut cache = self.seasonal.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(doc) = cache.get(suffix) {
            if doc.base.ptr_eq(&base_ref) && doc.season.ptr_eq(&season_ref) {
                return doc.merged.clone();
            }
        }
        cache.retain(|_, doc| doc.base.strong_count() > 0 && doc.season.strong_count() > 0);
        let mut merged = base.as_object().cloned().unwrap_or_default();
        for (key, value) in overrides {
            if let (Some(base), Some(season)) = (merged.get_mut(key).and_then(Value::as_object_mut), value.as_object()) {
                base.extend(season.clone());
            } else {
                merged.insert(key.clone(), value.clone());
            }
        }
        let merged = Arc::new(Value::Object(merged));
        cache.insert(suffix.to_owned(), SeasonalDocument { base: base_ref, season: season_ref, merged: merged.clone() });
        merged
    }

    pub fn task_locale(&self, mode: &str, lang: &str) -> Arc<Value> {
        let document = self.mode(mode, &format!("tasks_{lang}"));
        if lang == "ko" {
            Arc::new(korean_quests(&document))
        } else {
            document
        }
    }
}

fn with_quest_locale_fallbacks(path: &str, mut document: Value) -> Value {
    let Some(lang) = path.split_once("/tasks_").map(|(_, lang)| lang) else {
        return document;
    };
    if let Some(names) = document.as_object_mut() {
        let locales = &QUEST_FALLBACKS["locales"];
        for language in [lang, "en"] {
            for (key, value) in MISSING_TASKS["loc"][language].as_object().into_iter().flatten() {
                names.entry(key.clone()).or_insert_with(|| value.clone());
            }
        }
        for language in [lang, "en"] {
            for (key, value) in locales[language].as_object().into_iter().flatten() {
                let translation = names.entry(key.clone()).or_insert_with(|| value.clone());
                // Tarkov.dev sometimes ships English objective text in other
                // locales. Use the local fallback until a translation arrives.
                if language == lang && lang != "en" && locales["en"].get(key).is_some_and(|english| english == translation) {
                    *translation = value.clone();
                }
            }
        }
    }
    document
}

pub fn korean_quests(document: &Value) -> Value {
    let mut result = document.as_object().cloned().unwrap_or_default();
    for (key, translation) in ["names", "objectives"].into_iter().flat_map(|field| QUEST_KO[field].as_object().into_iter().flatten()) {
        let translated = result.get(key).and_then(Value::as_str).is_some_and(|text| text.chars().any(|ch| ('\u{ac00}'..='\u{d7a3}').contains(&ch)));
        if !translated {
            result.insert(key.clone(), translation.clone());
        }
    }
    Value::Object(result)
}

pub fn mode(value: &str) -> &'static str {
    match value {
        "pve" => "pve",
        "season" | "pvp-season" => "pvp-season",
        _ => "regular",
    }
}

pub fn language(value: &str) -> &'static str {
    match value {
        "ru" => "ru",
        "ko" => "ko",
        "zh" => "zh",
        _ => "en",
    }
}

pub fn rows(value: &Value) -> impl Iterator<Item = &Value> {
    value.as_array().into_iter().flatten().chain(value.as_object().into_iter().flat_map(|object| object.values()))
}

pub fn loc<'a>(local: &'a Value, english: &'a Value, key: &'a Value) -> Option<&'a str> {
    let key = key.as_str()?;
    local[key].as_str().filter(|value| !value.trim().is_empty()).or_else(|| english[key].as_str().filter(|value| !value.trim().is_empty())).map(str::trim)
}

pub fn id(value: &Value) -> Option<&str> {
    value.as_str().or_else(|| value["id"].as_str())
}

fn read_disk(path: &Path) -> std::io::Result<Value> {
    serde_json::from_reader(GzDecoder::new(BufReader::new(File::open(path)?)).take(MAX_SIZE)).map_err(std::io::Error::other)
}

fn fetch(path: &str, disk: &Path) -> Result<Value, String> {
    let value = crate::upstream::document(path)?;
    if value.is_null() {
        return Err("empty document".to_owned());
    }
    if let Err(error) = write_disk(disk, &value) {
        eprintln!("[mapdata] cache {path}: {error}");
    }
    Ok(value)
}

fn write_disk(path: &Path, value: &Value) -> std::io::Result<()> {
    let parent = path.parent().ok_or_else(|| std::io::Error::other("missing mapdata directory"))?;
    std::fs::create_dir_all(parent)?;
    let mut temporary = tempfile::NamedTempFile::new_in(parent)?;
    let mut encoder = GzEncoder::new(temporary.as_file_mut(), Compression::new(5));
    serde_json::to_writer(&mut encoder, value).map_err(std::io::Error::other)?;
    encoder.finish()?.sync_all()?;
    temporary.persist(path).map_err(|error| error.error)?;
    Ok(())
}
