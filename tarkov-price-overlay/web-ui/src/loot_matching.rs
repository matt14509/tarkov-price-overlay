use crate::calculations::{read, write};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use wasm_bindgen::prelude::*;

#[derive(Deserialize)]
struct Container {
    key: String,
    pct: f64,
}

fn visible(
    container: &Container,
    map_kinds: &HashSet<String>,
    excluded: &HashSet<String>,
    minimum: f64,
) -> bool {
    !excluded.contains(&container.key)
        && (minimum <= 0.0 || container.pct >= minimum)
        && (map_kinds.is_empty() || map_kinds.contains(&container.key))
}

#[wasm_bindgen]
pub fn filter_loot_containers(
    containers: JsValue,
    kinds: JsValue,
    excluded: JsValue,
    minimum: f64,
) -> Result<JsValue, JsValue> {
    let containers: Vec<Container> = read(containers)?;
    let kinds: HashSet<String> = read(kinds)?;
    let excluded: HashSet<String> = read(excluded)?;
    let indices: Vec<_> = containers
        .iter()
        .enumerate()
        .filter(|(_, row)| visible(row, &kinds, &excluded, minimum))
        .map(|(index, _)| index)
        .collect();
    write(&indices)
}

#[derive(Deserialize)]
struct LootItem {
    id: String,
    name: String,
    short_name: Option<String>,
    containers: Vec<Container>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Hit<'a> {
    item_id: &'a str,
    name: &'a str,
    pct: f64,
}

#[wasm_bindgen]
pub fn match_loot_containers(
    items: JsValue,
    excluded: JsValue,
    minimum: f64,
) -> Result<JsValue, JsValue> {
    let items: Vec<LootItem> = read(items)?;
    let excluded: HashSet<String> = read(excluded)?;
    let mut hits: IndexMap<&str, Vec<Hit>> = IndexMap::new();
    for item in &items {
        for container in &item.containers {
            if excluded.contains(&container.key) || (minimum > 0.0 && container.pct < minimum) {
                continue;
            }
            hits.entry(&container.key).or_default().push(Hit {
                item_id: &item.id,
                name: item
                    .short_name
                    .as_deref()
                    .filter(|name| !name.is_empty())
                    .unwrap_or(&item.name),
                pct: container.pct,
            });
        }
    }
    for list in hits.values_mut() {
        list.sort_by(|a, b| b.pct.total_cmp(&a.pct));
    }
    write(&hits.into_iter().collect::<Vec<_>>())
}

#[derive(Deserialize)]
struct FactionQuest {
    faction: Option<String>,
    name: String,
    count: Option<f64>,
    fir: Option<bool>,
}

fn known_faction(faction: Option<&str>) -> bool {
    matches!(faction, Some("BEAR" | "USEC"))
}

#[wasm_bindgen]
pub fn effective_faction(setting: Option<String>, detected: Option<String>) -> Option<String> {
    setting
        .filter(|faction| known_faction(Some(faction)))
        .or_else(|| detected.filter(|faction| known_faction(Some(faction))))
}

#[wasm_bindgen]
pub fn faction_quest_indices(rows: JsValue, selected: Option<String>) -> Result<JsValue, JsValue> {
    let rows: Vec<FactionQuest> = read(rows)?;
    let mut selected_rows: Vec<(usize, Option<&str>)> = Vec::new();
    let mut merged = HashSet::new();
    for (index, row) in rows.iter().enumerate() {
        let faction = row.faction.as_deref();
        if let Some(selected) = selected.as_deref() {
            if !known_faction(faction) || faction == Some(selected) {
                selected_rows.push((index, None));
            }
        } else if !merged.contains(&index) {
            if !known_faction(faction) {
                selected_rows.push((index, None));
                continue;
            }
            let twin = rows.iter().enumerate().find(|(candidate, other)| {
                *candidate != index
                    && !merged.contains(candidate)
                    && known_faction(other.faction.as_deref())
                    && other.faction.as_deref() != faction
                    && other.name == row.name
            });
            if let Some((candidate, _)) = twin.filter(|(_, other)| {
                other.count == row.count && other.fir.unwrap_or(false) == row.fir.unwrap_or(false)
            }) {
                merged.insert(candidate);
                selected_rows.push((index, Some("both")));
            } else {
                selected_rows.push((index, faction));
            }
        }
    }
    write(&selected_rows)
}
