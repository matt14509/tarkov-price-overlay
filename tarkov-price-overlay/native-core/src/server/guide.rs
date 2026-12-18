use std::collections::BTreeSet;
use std::path::Path;
use std::sync::LazyLock;
use std::time::Duration;

use serde_json::{json, Value};

use crate::documents::rows;
use dact_native::game_paths::{read_json, save_json};

static USAGE: LazyLock<Value> = LazyLock::new(|| serde_json::from_str(include_str!("../../data/item_usage.json")).expect("item usage"));

pub fn refresh(directory: &Path) {
    let client = match reqwest::blocking::Client::builder().timeout(Duration::from_secs(10)).user_agent("tarkov-price-overlay").build() {
        Ok(client) => client,
        Err(_) => return,
    };
    for (variable, fallback, filename) in [("TPO_GUNSMITH_URL", "https://tarkov.aquapado.com/guide/gunsmith.json", "gunsmith.json"), ("TPO_GUIDE_INDEX_URL", "https://tarkov.aquapado.com/guide/item-pages.json", "item-pages.json")] {
        let path = directory.join(filename);
        let existing = read_json(&path).unwrap_or_default();
        let now = chrono::Utc::now().timestamp_millis() as f64 / 1000.0;
        if existing["_fetched_at"].as_f64().is_some_and(|at| now - at < 86400.0) {
            continue;
        }
        let url = std::env::var(variable).unwrap_or_else(|_| fallback.to_owned());
        if let Ok(mut document) = client.get(url).send().and_then(reqwest::blocking::Response::error_for_status).and_then(|response| response.json::<Value>()) {
            if document["items"].is_object() || document["items"].is_array() {
                document["_fetched_at"] = json!(now);
                if let Err(error) = save_json(&path, &document) {
                    eprintln!("[guide] {error}");
                }
            }
        }
    }
}

pub fn enrich(directory: &Path, response: &mut Value, lang: &str) {
    let Some(id) = response["item_id"].as_str().map(str::to_owned) else {
        return;
    };
    let entry = &USAGE["items"][&id];
    let mut usage: Vec<_> = rows(&entry["uses"]).filter(|row| row["en"].as_str().is_some_and(|text| !text.is_empty())).map(|row| json!({"ko": row["ko"].as_str().or_else(|| row["en"].as_str()), "en": row["en"], "ru": row["ru"].as_str().or_else(|| row["en"].as_str()), "zh": row["zh"].as_str().or_else(|| row["en"].as_str())})).collect();
    if usage.is_empty() && entry.is_null() && response["poster"] == true {
        usage.push(json!({"ko": "은신처에 걸어 꾸미는 장식품", "en": "A decoration to hang in your Hideout", "ru": "Украшение для убежища", "zh": "可挂在藏身处的装饰品"}));
    }
    response["usage"] = json!(usage);
    response["is_event"] = json!(entry["event"] == true);
    let index = read_json(&directory.join("item-pages.json")).unwrap_or_default();
    response["guide_page"] = json!(["keys", "items", "usage"].into_iter().find(|field| rows(&index[*field]).any(|item| item.as_str() == Some(id.as_str()))).or_else(|| (response["is_key"] == true).then_some("keys")).or_else(|| (!entry.is_null()).then_some("usage")));
    let gunsmith = read_json(&directory.join("gunsmith.json")).unwrap_or_default();
    let mut seen = BTreeSet::new();
    let mut results = Vec::new();
    for row in rows(&gunsmith["items"][id]) {
        let name = (lang == "ko").then(|| row["k"].as_str()).flatten().filter(|name| !name.is_empty()).or_else(|| row["q"].as_str()).unwrap_or_default();
        let kind = if row["t"] == "req" { "req" } else { "ex" };
        let weapon = row["w"].as_str();
        if !name.is_empty() && seen.insert((name, kind, weapon)) {
            results.push(json!({"quest": name, "kind": kind, "weapon": weapon}));
        }
    }
    results.sort_by(|a, b| (a["kind"] != "req", a["quest"].as_str()).cmp(&(b["kind"] != "req", b["quest"].as_str())));
    response["gunsmith"] = json!(results);
    response.as_object_mut().unwrap().remove("poster");
}
