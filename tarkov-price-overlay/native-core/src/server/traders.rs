use std::collections::{HashMap, HashSet};
use std::time::{SystemTime, UNIX_EPOCH};

use chrono::DateTime;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::upstream;

const DEFAULT_KEYS: [&str; 7] = ["prapor", "therapist", "skier", "peacekeeper", "mechanic", "ragman", "jaeger"];
const MIN_REFETCH_SEC: u64 = 120;
const STALE_AFTER_SEC: u64 = 60;
const MAX_AGE_SEC: u64 = 6 * 3600;

#[derive(Deserialize)]
pub struct Query {
    #[serde(default)]
    pub game_mode: String,
    #[serde(default)]
    pub lang: String,
    #[serde(default)]
    pub keys: String,
}

#[derive(Serialize)]
struct Trader<'a> {
    key: &'a str,
    name: &'a str,
    reset: u64,
}

struct Times {
    fetched_at: u64,
    data: Value,
}

#[derive(Default)]
pub struct Resets {
    cache: HashMap<&'static str, Times>,
    names: HashMap<(&'static str, &'static str), Value>,
}

impl Resets {
    pub fn get(&mut self, query: Query) -> Value {
        let mode = crate::catalog::CatalogKey::new("en", &query.game_mode).mode;
        let lang = match query.lang.as_str() { "ko" => "ko", "ru" => "ru", "zh" => "zh", _ => "en" };
        let mut keys: HashSet<_> = query.keys.split(',').filter(|key| (1..=40).contains(&key.len()) && key.bytes().all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')).collect();
        if keys.is_empty() {
            keys.extend(DEFAULT_KEYS);
        }
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
        let mut error = None;
        if self.cache.get(mode).is_none_or(|cache| should_refresh(cache, now, &keys)) {
            match upstream::trader_resets(mode, now / MIN_REFETCH_SEC) {
                Ok(data) if raw_rows(&data).next().is_some() => {
                    self.cache.insert(mode, Times { fetched_at: now, data });
                }
                result => {
                    error = result.err().map(|message| message.chars().take(200).collect::<String>());
                    if let Some(cache) = self.cache.get_mut(mode) {
                        cache.fetched_at = now;
                    }
                }
            }
        }
        let Some(cache) = self.cache.get(mode) else {
            return json!({"traders": [], "others": [], "fetched_at": null, "stale": false, "error": error});
        };
        let names = self.names.entry((mode, lang)).or_insert_with(|| upstream::trader_names(mode, lang));
        let mut rows: Vec<_> = raw_rows(&cache.data).filter(|(key, _, _)| DEFAULT_KEYS.contains(key) || *key == "fence").map(|(key, reset, name)| {
            let name = name.and_then(|name| names[name].as_str()).filter(|name| !name.is_empty()).unwrap_or(key).trim();
            Trader { key, name, reset }
        }).collect();
        rows.sort_by(|first, second| (first.reset, first.key).cmp(&(second.reset, second.key)));
        let (traders, others): (Vec<_>, Vec<_>) = rows.into_iter().partition(|row| keys.contains(row.key));
        json!({"stale": traders.iter().any(|row| row.reset <= now), "traders": traders, "others": others, "fetched_at": cache.fetched_at, "error": error})
    }
}

fn raw_rows(data: &Value) -> impl Iterator<Item = (&str, u64, Option<&str>)> {
    data.as_object().into_iter().flat_map(|data| data.values()).filter_map(|row| {
        let reset = DateTime::parse_from_rfc3339(row["resetTime"].as_str()?).ok()?.timestamp_millis();
        let reset = u64::try_from((reset as f64 / 1000.0).round_ties_even() as i64).ok()?;
        let key = row["normalizedName"].as_str().filter(|key| !key.is_empty())?;
        Some((key, reset, row["name"].as_str()))
    })
}

fn should_refresh(cache: &Times, now: u64, keys: &HashSet<&str>) -> bool {
    let age = now.saturating_sub(cache.fetched_at);
    raw_rows(&cache.data).next().is_none() || age > MAX_AGE_SEC || age >= MIN_REFETCH_SEC && raw_rows(&cache.data).any(|(key, reset, _)| keys.contains(key) && reset <= now.saturating_sub(STALE_AFTER_SEC))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refreshes_only_after_the_watched_trader_resets() {
        let cache = Times { fetched_at: 20, data: json!({"pr": {"normalizedName": "prapor", "resetTime": "1970-01-01T00:02:00Z"}, "ja": {"normalizedName": "jaeger", "resetTime": "1970-01-01T00:08:00Z"}}) };
        assert!(!should_refresh(&cache, 139, &HashSet::from(["prapor"])));
        assert!(!should_refresh(&cache, 179, &HashSet::from(["prapor"])));
        assert!(should_refresh(&cache, 180, &HashSet::from(["prapor"])));
        assert!(!should_refresh(&cache, 180, &HashSet::from(["jaeger"])));
        assert!(should_refresh(&cache, 22000, &HashSet::from(["unknown"])));
    }
}
