use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::{File, Metadata};
use std::io::{BufReader, Read};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use flate2::Compression;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::upstream;

const MAX_SNAPSHOT_BYTES: u64 = 64 * 1024 * 1024;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct CatalogKey {
    pub lang: &'static str,
    pub mode: &'static str,
}

impl CatalogKey {
    pub fn new(lang: &str, mode: &str) -> Self {
        Self {
            lang: match lang { "en" => "en", "ru" => "ru", _ => "ko" },
            mode: match mode { "pve" => "pve", "pvp-season" => "pvp-season", _ => "regular" },
        }
    }
}

#[derive(Deserialize, Serialize)]
pub(crate) struct Snapshot {
    pub v: u32,
    pub ts: f64,
    pub mts: Option<f64>,
    pub lang: String,
    pub mode: String,
    pub entries: Vec<Value>,
    pub names: BTreeMap<String, usize>,
    #[serde(default)]
    pub hideout: Vec<Value>,
    #[serde(default)]
    pub flea_fee_rates: Option<[f64; 2]>,
}

pub struct Catalog {
    snapshot: Snapshot,
    pub source: &'static str,
    by_id: HashMap<String, usize>,
    canonical: HashMap<String, Option<usize>>,
    tokens: HashMap<String, Option<usize>>,
}

type Loaded = (Option<SystemTime>, u64, Arc<Catalog>);

pub struct Catalogs {
    directory: PathBuf,
    current: Mutex<HashMap<CatalogKey, Loaded>>,
    requests: Mutex<HashMap<CatalogKey, Option<Instant>>>,
    active: Mutex<HashSet<CatalogKey>>,
}

impl Catalogs {
    pub fn new(directory: PathBuf) -> Self {
        Self { directory, current: Mutex::new(HashMap::new()), requests: Mutex::new(HashMap::new()), active: Mutex::default() }
    }

    pub fn load(&self, key: CatalogKey) -> Option<Arc<Catalog>> {
        let path = self.directory.join(format!("{}_{}.json.gz", key.lang, key.mode));
        let metadata = path.metadata().ok();
        let mut current = self.current.lock().ok()?;
        if let Some((mtime, bytes, catalog)) = current.get(&key) {
            if catalog.source != "disk" || metadata.as_ref().is_none_or(|metadata| *mtime == modified(metadata) && *bytes == metadata.len()) {
                return Some(Arc::clone(catalog));
            }
        }
        let metadata = metadata?;
        match Catalog::open(&path, key) {
            Ok(catalog) => {
                let catalog = Arc::new(catalog);
                current.insert(key, (modified(&metadata), metadata.len(), Arc::clone(&catalog)));
                Some(catalog)
            }
            Err(error) => {
                eprintln!("[catalog] {}: {error}", path.display());
                current.get(&key).map(|(_, _, catalog)| Arc::clone(catalog))
            }
        }
    }

    pub fn refresh(&self, key: CatalogKey) {
        self.active.lock().unwrap_or_else(std::sync::PoisonError::into_inner).insert(key);
        if self.load(key).is_some_and(|catalog| catalog.age() < 600) {
            return;
        }
        let Ok(mut requests) = self.requests.lock() else {
            return;
        };
        if requests.get(&key).is_some_and(|retry_after| retry_after.is_none_or(|retry_after| Instant::now() < retry_after)) {
            return;
        }
        requests.insert(key, None);
        drop(requests);
        match upstream::fetch(key).and_then(|snapshot| Catalog::from_snapshot(snapshot, key, "json").map_err(str::to_owned)) {
            Ok(catalog) => {
                if let Err(error) = self.save(key, &catalog.snapshot) {
                    eprintln!("[catalog] snapshot save: {error}");
                }
                if let Ok(mut current) = self.current.lock() {
                    current.insert(key, (None, 0, Arc::new(catalog)));
                }
            }
            Err(error) => eprintln!("[catalog] {:?}: {error}", (key.lang, key.mode)),
        }
        if let Ok(mut requests) = self.requests.lock() {
            requests.insert(key, Some(Instant::now() + Duration::from_secs(30)));
        }
    }

    pub fn refresh_active(&self) {
        let keys: Vec<_> = self.active.lock().unwrap_or_else(std::sync::PoisonError::into_inner).iter().copied().collect();
        for key in keys {
            self.refresh(key);
        }
    }

    pub fn mark_active(&self, key: CatalogKey) {
        self.active.lock().unwrap_or_else(std::sync::PoisonError::into_inner).insert(key);
    }

    pub fn refreshing(&self, key: CatalogKey) -> bool {
        self.requests.lock().unwrap_or_else(std::sync::PoisonError::into_inner).get(&key).is_some_and(Option::is_none)
    }

    fn save(&self, key: CatalogKey, snapshot: &Snapshot) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.directory)?;
        let mut file = tempfile::NamedTempFile::new_in(&self.directory)?;
        let mut encoder = GzEncoder::new(file.as_file_mut(), Compression::new(5));
        serde_json::to_writer(&mut encoder, snapshot).map_err(std::io::Error::other)?;
        encoder.finish()?.sync_all()?;
        file.persist(self.directory.join(format!("{}_{}.json.gz", key.lang, key.mode))).map_err(|error| error.error)?;
        Ok(())
    }

    pub fn status(&self) -> Value {
        let active = self.current.lock().map(|current| {
            current.iter().map(|(key, (_, _, catalog))| (format!("{}/{}", key.lang, key.mode), json!({"items": catalog.snapshot.entries.len(), "age_sec": catalog.age(), "source": catalog.source}))).collect::<BTreeMap<_, _>>()
        }).unwrap_or_default();
        json!({"catalogs": active, "snapshot_dir": self.directory, "source_order": ["json"]})
    }
}

fn modified(metadata: &Metadata) -> Option<SystemTime> {
    metadata.modified().ok()
}

impl Catalog {
    fn open(path: &Path, key: CatalogKey) -> Result<Self, Box<dyn std::error::Error>> {
        let reader = GzDecoder::new(BufReader::new(File::open(path)?)).take(MAX_SNAPSHOT_BYTES);
        let snapshot = serde_json::from_reader(reader)?;
        Ok(Self::from_snapshot(snapshot, key, "disk")?)
    }

    fn from_snapshot(snapshot: Snapshot, key: CatalogKey, source: &'static str) -> Result<Self, &'static str> {
        if snapshot.v != 2 || snapshot.lang != key.lang || snapshot.mode != key.mode || snapshot.entries.is_empty() || snapshot.names.values().any(|&index| index >= snapshot.entries.len()) {
            return Err("incompatible catalog snapshot");
        }
        let mut by_id = HashMap::new();
        for (index, entry) in snapshot.entries.iter().enumerate() {
            if let Some(id) = entry["id"].as_str() {
                by_id.insert(id.to_owned(), index);
            }
        }
        let mut canonical = HashMap::new();
        let mut tokens = HashMap::new();
        for (name, &index) in &snapshot.names {
            insert_unique(&mut canonical, canonical_key(name), index);
            insert_unique(&mut tokens, token_key(name), index);
        }
        Ok(Self { snapshot, source, by_id, canonical, tokens })
    }

    pub fn entry_by_id(&self, id: &str) -> Option<&Value> {
        self.by_id.get(id).map(|&index| &self.snapshot.entries[index])
    }

    pub fn stations(&self) -> Value {
        self.snapshot.hideout.get(1).filter(|stations| stations.is_array()).cloned().unwrap_or_else(|| json!([]))
    }

    pub fn age(&self) -> u64 {
        age(self.snapshot.ts)
    }

    pub fn market_age(&self) -> Option<u64> {
        self.snapshot.mts.map(age)
    }

    pub fn fee_rates(&self) -> Option<[f64; 2]> {
        self.snapshot.flea_fee_rates
    }

    pub fn match_item(&self, text: &str) -> Option<(&Value, &'static str)> {
        let text = text.trim();
        let length = text.chars().count();
        if length == 0 || length > 160 {
            return None;
        }
        if let Some(&index) = self.snapshot.names.get(text) {
            return Some((&self.snapshot.entries[index], "c"));
        }
        if length >= 3 {
            if let Some(Some(index)) = self.canonical.get(&canonical_key(text)) {
                return Some((&self.snapshot.entries[*index], "f"));
            }
        }
        let tokenize = length >= 8 && text.split_whitespace().count() > 1;
        if tokenize {
            if let Some(Some(index)) = self.tokens.get(&token_key(text)) {
                return Some((&self.snapshot.entries[*index], "f"));
            }
        }
        if length >= 4 {
            let threshold = match length { 0..=5 => 0.75, 6..=8 => 0.7, _ => 0.6 };
            if let Some((index, _)) = self.closest(text, threshold, false) {
                return Some((&self.snapshot.entries[index], "p"));
            }
        }
        if tokenize {
            if let Some((index, delta)) = self.closest(&token_key(text), 0.8, true) {
                if delta >= 0.05 {
                    return Some((&self.snapshot.entries[index], "p"));
                }
            }
        }
        if length >= 6 {
            let prefix = text.to_lowercase();
            let match_name = self.snapshot.names.iter().filter(|(candidate, _)| candidate.to_lowercase().starts_with(&prefix) && length as f64 >= 0.3 * candidate.chars().count() as f64).min_by_key(|(candidate, _)| candidate.chars().count());
            if let Some((_, &index)) = match_name {
                return Some((&self.snapshot.entries[index], "k"));
            }
        }
        None
    }

    fn closest(&self, text: &str, threshold: f64, tokens: bool) -> Option<(usize, f64)> {
        let text: Vec<char> = text.chars().collect();
        let mut best = None;
        let mut second: f64 = 0.0;
        for (name, &index) in &self.snapshot.names {
            let normalized;
            let candidate = if tokens { normalized = token_key(name); &normalized } else { name };
            let candidate: Vec<_> = candidate.chars().collect();
            let length = text.len() + candidate.len();
            if length == 0 || 2.0 * text.len().min(candidate.len()) as f64 / (length as f64) < threshold {
                continue;
            }
            let score = 2.0 * matching_characters(&candidate, &text) as f64 / length as f64;
            if score < threshold {
                continue;
            }
            if best.is_none_or(|(best_score, _, _)| score >= best_score) {
                if let Some((previous, _, previous_index)) = best {
                    if previous_index != index {
                        second = second.max(previous);
                    }
                }
                best = Some((score, name, index));
            } else if best.is_some_and(|(_, _, best_index)| best_index != index) {
                second = second.max(score);
            }
        }
        best.map(|(score, _, index)| (index, score - second))
    }
}

fn age(epoch: f64) -> u64 {
    let timestamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs_f64();
    (timestamp - epoch).max(0.0) as u64
}

fn insert_unique(index: &mut HashMap<String, Option<usize>>, key: String, value: usize) {
    let reference = index.entry(key).or_insert(Some(value));
    if *reference != Some(value) {
        *reference = None;
    }
}

fn canonical_key(text: &str) -> String {
    text.chars().filter(|character| !character.is_whitespace()).flat_map(char::to_lowercase).map(|character| match character {
        '0' | 'о' => 'o', '1' | 'i' | 'і' | '|' => 'l', '5' | 'ѕ' => 's', '8' | 'в' => 'b', '6' => 'g', '2' => 'z',
        'а' => 'a', 'е' => 'e', 'к' => 'k', 'м' => 'm', 'н' => 'h', 'р' => 'p', 'с' => 'c', 'т' => 't', 'х' => 'x', 'у' => 'y', 'ј' => 'j',
        other => other,
    }).collect()
}

fn token_key(text: &str) -> String {
    let lower = text.to_lowercase();
    let mut tokens: Vec<_> = lower.split(|character: char| character.is_whitespace() || "()[],".contains(character)).filter(|token| !token.is_empty()).collect();
    tokens.sort_unstable();
    tokens.join(" ")
}

fn matching_characters(first: &[char], second: &[char]) -> usize {
    let mut best = (0, 0, 0);
    let mut previous = vec![0; second.len() + 1];
    for (a, character) in first.iter().enumerate() {
        let mut diagonal = 0;
        for (b, other) in second.iter().enumerate() {
            let length = if character == other { diagonal + 1 } else { 0 };
            diagonal = std::mem::replace(&mut previous[b + 1], length);
            if length > best.2 {
                best = (a + 1 - length, b + 1 - length, length);
            }
        }
    }
    let (a, b, length) = best;
    if length == 0 {
        0
    } else {
        length + matching_characters(&first[..a], &second[..b]) + matching_characters(&first[a + length..], &second[b + length..])
    }
}
