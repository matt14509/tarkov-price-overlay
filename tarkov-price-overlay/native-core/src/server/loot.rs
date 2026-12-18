use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

use axum::extract::{Query, State};
use axum::Json;
use flate2::read::GzDecoder;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::documents::{language, loc, rows, Documents};
use crate::{blocking, maps, App};

static INDEX: LazyLock<Value> = LazyLock::new(|| serde_json::from_reader(GzDecoder::new(include_bytes!("../../data/item_containers.json.gz").as_slice())).expect("loot container index"));

fn fold(value: &str) -> String {
    value.to_lowercase().replace('ё', "е").trim().to_owned()
}

fn containers(item: &str, slug: Option<&str>, names: &BTreeMap<&str, &str>) -> Vec<Value> {
    let map = slug.map(maps::event_base).and_then(|slug| INDEX["maps"].get(slug));
    let raw = map.unwrap_or(&INDEX["global"]);
    rows(&raw[item]).filter_map(|pair| {
        let index = pair[0].as_u64()? as usize;
        let chance = pair[1].as_f64()?;
        let key = INDEX["kinds"].get(index)?.as_str()?;
        Some(json!({"key": key, "name": names.get(key).copied().unwrap_or(key), "pct": chance / 1000.0}))
    }).collect()
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Search {
    q: String,
    ids: String,
    map: Option<String>,
    lang: String,
}

fn search(documents: &Documents, query: Search) -> Value {
    let needle = fold(&query.q);
    let tokens: Vec<_> = needle.split_whitespace().collect();
    let requested: Vec<_> = query.ids.split(',').map(str::trim).filter(|id| !id.is_empty()).collect();
    if requested.is_empty() && tokens.is_empty() {
        return json!({"items": []});
    }
    let lang = language(if query.lang.is_empty() { "ru" } else { &query.lang });
    let items = documents.get("regular/items");
    let local = documents.get(&format!("regular/items_{lang}"));
    let english = documents.get("regular/items_en");
    let maps = maps::MapData::load(documents, lang);
    let names = rows(&maps.document["lootContainers"]).filter_map(|container| {
        let kind = container["normalizedName"].as_str()?;
        Some((kind, loc(&maps.local, &maps.english, &container["name"]).unwrap_or(kind)))
    }).collect::<BTreeMap<_, _>>();
    let requested_set: BTreeSet<_> = requested.iter().copied().collect();
    let mut matched = Vec::new();
    for item in rows(&items["items"]) {
        let Some(id) = item["id"].as_str().filter(|id| INDEX["global"].get(id).is_some()) else {
            continue;
        };
        if !requested.is_empty() && !requested_set.contains(id) {
            continue;
        }
        let name = loc(&local, &english, &item["name"]).or_else(|| item["name"].as_str()).unwrap_or(id);
        let short = loc(&local, &english, &item["shortName"]).or_else(|| item["shortName"].as_str()).unwrap_or(name);
        let normalized_name = fold(name);
        let normalized_short = fold(short);
        let blob = fold(&format!("{name} {short} {} {}", loc(&english, &Value::Null, &item["name"]).unwrap_or(name), loc(&english, &Value::Null, &item["shortName"]).unwrap_or_default()));
        if requested.is_empty() && !tokens.iter().all(|token| blob.contains(token)) {
            continue;
        }
        let rank = if normalized_name == needle || normalized_short == needle { 0 } else if normalized_name.starts_with(&needle) || normalized_short.starts_with(&needle) { 1 } else if normalized_name.contains(&needle) || normalized_short.contains(&needle) { 2 } else { 3 };
        matched.push(((rank, name.chars().count(), name.to_owned()), json!({"id": id, "name": name, "short_name": short, "icon": item["iconLink"].as_str().unwrap_or_default(), "containers": containers(id, query.map.as_deref(), &names)})));
    }
    let rows = if requested.is_empty() {
        matched.sort_by(|(left, _), (right, _)| left.cmp(right));
        matched.into_iter().take(20).map(|(_, row)| row).collect::<Vec<_>>()
    } else {
        let mut by_id: BTreeMap<_, _> = matched.into_iter().filter_map(|(_, row)| Some((row["id"].as_str()?.to_owned(), row))).collect();
        requested.into_iter().filter_map(|id| by_id.remove(id)).collect()
    };
    json!({"items": rows})
}

pub async fn get(State(app): State<App>, Query(query): Query<Search>) -> Json<Value> {
    blocking(move || search(&app.documents, query)).await
}
