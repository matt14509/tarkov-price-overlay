use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, LazyLock};

use dact_native::quest_tracker::canonical_quest_id;
use serde_json::{json, Map, Value};

use crate::documents::{id, loc, rows, Documents, MISSING_TASKS, QUEST_FALLBACKS};

pub static RULES: LazyLock<Value> = LazyLock::new(|| serde_json::from_str(include_str!("../../data/map_rules.json")).expect("map rules"));
static EXTRACTS: LazyLock<Value> = LazyLock::new(|| serde_json::from_str(include_str!("../../data/extracts_ours.json")).expect("extract list"));
pub static STORY_LOC: LazyLock<Value> = LazyLock::new(|| serde_json::from_str(include_str!("../../data/story_loc.json")).expect("story localization"));

pub type Point = [f64; 3];

pub fn base(slug: &str) -> &str {
    RULES["radar"]["MAP_BASE"][slug].as_str().unwrap_or(slug)
}

pub fn event_base(slug: &str) -> &str {
    RULES["radar"]["EVENT_MAPS"][slug].as_str().unwrap_or(slug)
}

pub fn display_map(slug: &str) -> bool {
    slug != "ground-zero-tutorial" && RULES["radar"]["EVENT_MAPS"][slug].is_null() && !rows(&RULES["radar"]["MAP_LIST_HIDE"]).any(|hidden| hidden == slug)
}

pub fn point(value: &Value) -> Option<Point> {
    let result = [value["x"].as_f64()?, value["y"].as_f64().unwrap_or(0.0), value["z"].as_f64()?];
    result.into_iter().all(f64::is_finite).then_some(result)
}

pub fn array_point(value: &Value) -> Option<Point> {
    let result = [value[0].as_f64()?, value[1].as_f64()?, value[2].as_f64()?];
    result.into_iter().all(f64::is_finite).then_some(result)
}

pub fn round(value: f64) -> f64 {
    (value * 10.0).round() / 10.0
}

pub fn distance(a: Point, b: Point) -> f64 {
    (a[0] - b[0]).hypot(a[2] - b[2])
}

pub fn relative(position: Point, target: Point, heading: Option<f64>) -> (f64, Option<f64>, f64) {
    let bearing = heading.map(|heading| ((target[0] - position[0]).atan2(target[2] - position[2]).to_degrees() - heading + 540.0).rem_euclid(360.0) - 180.0);
    (round(distance(position, target)), bearing.map(round), round(target[1] - position[1]))
}

pub fn target(kind: &str, name: &str, position: Point, origin: Point, heading: Option<f64>) -> Value {
    let (dist, rel, dy) = relative(origin, position, heading);
    json!({"kind": kind, "name": name, "dist": dist, "rel": rel, "dy": dy, "x": round(position[0]), "y": round(position[1]), "z": round(position[2])})
}

pub fn map_by_slug<'a>(maps: &'a Value, slug: &str) -> Option<(&'a str, &'a Value)> {
    maps.as_object()?.iter().find(|(_, map)| map["normalizedName"] == slug).map(|(id, map)| (id.as_str(), map))
}

pub fn map_ids<'a>(maps: &'a Value, slug: &str) -> BTreeSet<&'a str> {
    maps.as_object().into_iter().flatten().filter(|(_, map)| map["normalizedName"].as_str().is_some_and(|name| name == slug || name == base(slug))).map(|(id, _)| id.as_str()).collect()
}

pub fn localized_name<'a>(row: &'a Value, local: &'a Value, english: &'a Value) -> Option<&'a str> {
    loc(local, english, &row["name"]).or_else(|| row["name"].as_str())
}

pub struct MapData {
    pub document: Arc<Value>,
    pub local: Arc<Value>,
    pub english: Arc<Value>,
}

impl MapData {
    pub fn load(documents: &Documents, lang: &str) -> Self {
        Self { document: documents.get("regular/maps"), local: documents.get(&format!("regular/maps_{lang}")), english: documents.get("regular/maps_en") }
    }

    pub fn for_mode(documents: &Documents, lang: &str, mode: &str) -> Self {
        if crate::documents::mode(mode) != "pvp-season" {
            return Self::load(documents, lang);
        }
        Self {
            document: documents.mode("pvp-season", "maps"),
            local: documents.mode("pvp-season", &format!("maps_{lang}")),
            english: documents.mode("pvp-season", "maps_en"),
        }
    }

    pub fn maps(&self) -> &Value {
        &self.document["maps"]
    }

    pub fn map_name<'a>(&'a self, map: &'a Value) -> &'a str {
        localized_name(map, &self.local, &self.english).or_else(|| map["normalizedName"].as_str()).unwrap_or_default()
    }

    pub fn list(&self) -> Vec<Value> {
        let mut maps: Vec<_> = rows(self.maps()).filter_map(|map| {
            let slug = map["normalizedName"].as_str().filter(|slug| display_map(slug))?;
            Some(json!({"id": slug, "name": self.map_name(map)}))
        }).collect();
        if maps.is_empty() {
            maps.extend(crate::map_image::known_maps().filter(|slug| display_map(slug)).map(|slug| {
                let name = slug.replace('-', " ");
                json!({"id": slug, "name": name})
            }));
        }
        maps.sort_by(|left, right| left["name"].as_str().cmp(&right["name"].as_str()));
        maps
    }
}

pub fn task_available(task: &Value, mode: &str) -> bool {
    let mut modes = rows(&task["gameModes"]).filter_map(Value::as_str).peekable();
    modes.peek().is_none() || modes.any(|value| crate::documents::mode(value) == mode)
}

pub fn tasks(document: &Value, mode: &str) -> Map<String, Value> {
    let mut tasks = document["tasks"].as_object().cloned().unwrap_or_default();
    for chapter in rows(&document["story"]) {
        for task in rows(&chapter["tasks"]) {
            if let Some(id) = task["id"].as_str() {
                tasks.entry(id.to_owned()).or_insert_with(|| task.clone());
            }
        }
    }
    if document["tasks"].is_object() {
        for (id, fallback) in MISSING_TASKS["tasks"].as_object().into_iter().flatten() {
            tasks.entry(id.clone()).or_insert_with(|| fallback.clone());
        }
    }
    // The historical placeholders must not shadow the task's real game ID
    // or make identical quest names ambiguous during screenshot OCR import.
    tasks.retain(|id, _| canonical_quest_id(id) == id);
    for (id, rule) in RULES["radar"]["TASK_KEY_FIX"].as_object().into_iter().flatten() {
        if let Some(task) = tasks.get_mut(id) {
            fix_task(task, rule);
        }
    }
    if document["tasks"].is_object() {
        for (id, fallback) in QUEST_FALLBACKS["tasks"].as_object().into_iter().flatten() {
            if !tasks.values().any(|task| task["normalizedName"] == fallback["normalizedName"]) {
                tasks.entry(id.clone()).or_insert_with(|| fallback.clone());
            }
        }
    }
    tasks.retain(|_, task| task_available(task, mode));
    static ZONES: LazyLock<Value> = LazyLock::new(|| serde_json::from_str(include_str!("../../data/task_zones.json")).expect("release objective zones"));
    for task in tasks.values_mut() {
        for objective in task["objectives"].as_array_mut().into_iter().flatten() {
            if rows(&objective["zones"]).next().is_none() {
                if let Some(zones) = objective["id"].as_str().and_then(|id| ZONES.get(id)) {
                    objective["zones"] = zones.clone();
                }
            }
        }
    }
    tasks
}

pub fn quest_key_ids(tasks: &Map<String, Value>, active: &BTreeSet<String>) -> BTreeSet<String> {
    static OPTIONAL: LazyLock<Value> = LazyLock::new(|| serde_json::from_str(include_str!("../../data/optional_keys.json")).expect("optional keys"));
    let mut keys = BTreeSet::new();
    for (task_id, task) in active.iter().filter_map(|task_id| tasks.get(task_id).map(|task| (task_id, task))) {
        for key in rows(&task["objectives"]).filter(|objective| objective["optional"] != true).flat_map(|o| rows(&o["requiredKeys"])).flat_map(rows)
            .chain(rows(&task["neededKeys"]).flat_map(|group| rows(&group["keys"]))) {
            if let Some(key_id) = id(key) {
                if !rows(&OPTIONAL["keys"]).any(|row| row["task"] == *task_id && row["key"] == key_id) {
                    keys.insert(key_id.to_owned());
                }
            }
        }
    }
    keys
}

fn fix_task(task: &mut Value, rule: &Value) {
    let old = rule["old"].as_str();
    if let Some(old) = old {
        if let Some(groups) = task["neededKeys"].as_array_mut() {
            for group in groups.iter_mut() {
                if let Some(keys) = group["keys"].as_array_mut() {
                    keys.retain(|key| id(key) != Some(old));
                }
            }
            groups.retain(|group| rows(&group["keys"]).next().is_some());
        }
    }
    if let Some(objectives) = task["objectives"].as_array_mut() {
        for objective in objectives {
            let Some(rule) = objective["id"].as_str().and_then(|id| rule["obj"].get(id)) else {
                continue;
            };
            let have: BTreeSet<_> = rows(&objective["requiredKeys"]).flat_map(rows).filter_map(id).collect();
            if old.map_or(have.is_empty(), |old| have.contains(old)) {
                objective["requiredKeys"] = rule["keys"].clone();
                let allowed: BTreeSet<_> = rows(&rule["maps"]).filter_map(Value::as_str).collect();
                if !allowed.is_empty() {
                    for field in ["maps", "zones", "possibleLocations"] {
                        if let Some(values) = objective[field].as_array_mut() {
                            values.retain(|value| id(if field == "maps" { value } else { &value["map"] }).is_some_and(|map| allowed.contains(map)));
                        }
                    }
                }
            }
        }
    }
}

pub fn norm(value: &str) -> String {
    value.to_ascii_lowercase().chars().filter(|character| character.is_ascii_alphanumeric()).collect()
}

pub fn extract_faction(slug: &str, english: &str) -> (bool, Option<&'static str>, String) {
    let slug = base(slug);
    let Some(table) = EXTRACTS["maps"][slug].as_array().filter(|table| !table.is_empty()) else {
        return (true, None, String::new());
    };
    let key = norm(english);
    if key.is_empty() {
        return (false, None, key);
    }
    let former_name = match (slug, key.as_str()) {
        ("customs", "uncheckpoint") => "crossroads",
        ("woods", "unroadblocksouth") => "unroadblock",
        ("woods", "unroadblocknorth") => "northernunroadblock",
        ("interchange", "uncheckpoint") => "emercomcheckpoint",
        ("shoreline", "uncheckpoint") => "roadtocustoms",
        ("lighthouse", "uncheckpointnorth") => "northerncheckpoint",
        ("streets-of-tarkov", "unexpocheckpoint") => "expocheckpoint",
        ("streets-of-tarkov", "unprimorskyvex") => "primorskyavetaxivex",
        ("streets-of-tarkov", "cardinalparking") => "cardinalapartmentcomplexparking",
        _ => "",
    };
    for candidate in [former_name, key.as_str(), key.strip_prefix("the").unwrap_or_default()] {
        if let Some(row) = table.iter().find(|row| row["name"].as_str().is_some_and(|name| norm(name) == candidate)) {
            return (true, row["faction"].as_str(), candidate.to_owned());
        }
    }
    let removed = &EXTRACTS["evidence"]["removed"][slug];
    let removed = removed.as_object().into_iter().flatten().any(|(name, _)| norm(name) == key) || rows(removed).any(|name| name.as_str().is_some_and(|name| norm(name) == key));
    (!removed, None, key)
}

fn conditions(slug: &str, extract: &Value) -> BTreeSet<String> {
    let rule = format!("{}:{}", base(slug), extract["name"].as_str().unwrap_or_default());
    let mut tags: BTreeSet<_> = rows(&RULES["extract_conditions"]["FACTS"][rule]["tags"]).filter_map(Value::as_str).map(str::to_owned).collect();
    if let Some(item) = id(&extract["transferItem"]["item"]) {
        tags.insert(if RULES["extract_conditions"]["MONEY_IDS"][item].is_null() { "item" } else { "paid" }.to_owned());
    }
    tags
}

fn display_extract<'a>(data: &'a MapData, key: &'a Value) -> &'a str {
    let local = loc(&data.local, &Value::Null, key);
    let english = loc(&data.english, &Value::Null, key);
    local.or(english).or_else(|| key.as_str()).unwrap_or_default()
}

pub fn exits(data: &MapData, slug: &str, mode: &str, origin: Point, heading: Option<f64>) -> Vec<Value> {
    let map = map_by_slug(data.maps(), slug).map_or(&Value::Null, |(_, map)| map);
    let mut result: Vec<Value> = Vec::new();
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    for extract in rows(&map["extracts"]) {
        let Some(position) = point(&extract["position"]) else {
            continue;
        };
        let english = loc(&data.english, &Value::Null, &extract["name"]).or_else(|| extract["name"].as_str()).unwrap_or_default();
        let (keep, faction, key) = if data.english.is_null() { (true, None, String::new()) } else { extract_faction(slug, english) };
        if !keep {
            continue;
        }
        let mut tags = conditions(slug, extract);
        if let Some(index) = seen.get(&key) {
            tags.extend(rows(&result[*index]["cond"]).filter_map(Value::as_str).map(str::to_owned));
            result[*index]["switch"] = json!(tags.contains("lever"));
            result[*index]["paid"] = json!(tags.contains("paid"));
            result[*index]["cond"] = json!(tags);
            continue;
        }
        let mut row = target("extract", display_extract(data, &extract["name"]), position, origin, heading);
        row["en"] = json!(english);
        row["faction"] = json!(faction.or_else(|| extract["faction"].as_str()).unwrap_or("shared"));
        row["switch"] = json!(tags.contains("lever"));
        row["paid"] = json!(tags.contains("paid"));
        row["cond"] = json!(tags);
        if !key.is_empty() {
            seen.insert(key, result.len());
        }
        result.push(row);
    }
    let mode = crate::documents::mode(mode);
    for extra in rows(&EXTRACTS["maps"][base(slug)]) {
        let Some((name, position)) = extra["name"].as_str().zip(array_point(&extra["p"])) else { continue };
        let mut modes = rows(&extra["modes"]).filter_map(Value::as_str).peekable();
        if modes.peek().is_some() && !modes.any(|candidate| candidate == mode) {
            continue;
        }
        let key = norm(name);
        if result.iter().any(|row| row["en"].as_str().is_some_and(|existing| norm(existing) == key)) {
            continue;
        }
        let mut row = target("extract", display_extract(data, &extra["name"]), position, origin, heading);
        row["en"] = json!(name);
        row["faction"] = json!(extra["faction"].as_str().unwrap_or("shared"));
        row["cond"] = json!([]);
        row["switch"] = json!(false);
        row["paid"] = json!(false);
        result.push(row);
    }
    for transit in rows(&map["transits"]) {
        if let Some(position) = point(&transit["position"]) {
            let dest = id(&transit["map"]).and_then(|id| data.maps().get(id)).map(|map| data.map_name(map));
            let mut row = target("transit", loc(&data.local, &data.english, &transit["description"]).or(dest).unwrap_or("Transit"), position, origin, heading);
            row["dest"] = json!(dest);
            result.push(row);
        }
    }
    result
}

fn zone_points(zone: &Value) -> Vec<Point> {
    let Some(mut position) = point(&zone["position"]) else {
        return Vec::new();
    };
    for rule in rows(&RULES["radar"]["ZONE_SPOT_FIX"][zone["id"].as_str().unwrap_or_default()]) {
        if (position[0] - rule["old"][0].as_f64().unwrap_or(f64::MAX)).hypot(position[2] - rule["old"][1].as_f64().unwrap_or(f64::MAX)) < 1.0 {
            return rows(&rule["spots"]).filter_map(array_point).collect();
        }
    }
    let outline: Vec<_> = rows(&zone["outline"]).filter_map(point).collect();
    if outline.len() >= 3 {
        let (mut area, mut x, mut z) = (0.0, 0.0, 0.0);
        for (a, b) in outline.iter().zip(outline.iter().cycle().skip(1)) {
            let cross = a[0] * b[2] - b[0] * a[2];
            area += cross;
            x += (a[0] + b[0]) * cross;
            z += (a[2] + b[2]) * cross;
        }
        if area.abs() > 1e-6 {
            let center = [x / (3.0 * area), position[1], z / (3.0 * area)];
            if (3.0..100.0).contains(&distance(center, position)) {
                position = center;
            }
        }
    }
    vec![position]
}

fn candidates(objective: &Value, ids: &BTreeSet<&str>, origin: Point) -> Vec<Point> {
    let mut groups: Vec<Vec<Point>> = Vec::new();
    for mut position in rows(&objective["possibleLocations"]).filter(|location| id(&location["map"]).is_some_and(|map| ids.contains(map))).flat_map(|location| rows(&location["positions"])).filter_map(point) {
        for fix in rows(&RULES["radar"]["ITEM_Y_FIX"][objective["id"].as_str().unwrap_or_default()]) {
            if (position[0] - fix[0].as_f64().unwrap_or(f64::MAX)).hypot(position[2] - fix[1].as_f64().unwrap_or(f64::MAX)) < 0.6 {
                position[1] = fix[2].as_f64().unwrap_or(position[1]);
                break;
            }
        }
        if let Some(group) = groups.iter_mut().find(|group| distance(group[0], position) < 6.0 && (group[0][1] - position[1]).abs() < 2.5) {
            group.push(position);
        } else {
            groups.push(vec![position]);
        }
    }
    let mut points: Vec<_> = groups.into_iter().filter_map(|group| group.iter().min_by(|a, b| group.iter().map(|point| distance(**a, *point)).sum::<f64>().total_cmp(&group.iter().map(|point| distance(**b, *point)).sum::<f64>())).copied()).collect();
    points.sort_by(|a, b| distance(*a, origin).total_cmp(&distance(*b, origin)));
    points
}

pub struct QuestTargets<'a> {
    pub tasks: &'a Map<String, Value>,
    pub locale: (&'a Value, &'a Value),
    pub active: &'a BTreeSet<String>,
    pub key_names: &'a BTreeMap<String, String>,
}

pub fn quest_targets(data: &MapData, slug: &str, quests: QuestTargets<'_>, player: (Point, Option<f64>)) -> Vec<Value> {
    let Some((mid, map)) = map_by_slug(data.maps(), slug) else {
        return Vec::new();
    };
    let ids = map_ids(data.maps(), slug);
    let mut output = Vec::new();
    for tid in quests.active {
        let Some(task) = quests.tasks.get(tid) else {
            continue;
        };
        let name = localized_name(task, quests.locale.0, quests.locale.1).unwrap_or(tid).trim_end_matches(" [PVP ZONE]").trim_end_matches(" [PVE ZONE]");
        for objective in rows(&task["objectives"]) {
            let text = loc(quests.locale.0, quests.locale.1, &objective["description"]).unwrap_or_default();
            let keys: Vec<_> = rows(&objective["requiredKeys"]).map(|group| rows(group).filter_map(id).filter_map(|id| quests.key_names.get(id).map(String::as_str)).collect::<Vec<_>>().join(" / ")).filter(|name| !name.is_empty()).collect();
            let zones = &objective["zones"];
            let mut points: Vec<_> = rows(zones).filter(|zone| id(&zone["map"]) == Some(mid)).chain(rows(zones).filter(|zone| id(&zone["map"]).is_some_and(|map| map != mid && ids.contains(map)))).flat_map(zone_points).map(|position| (position, None, false)).collect();
            if objective["type"] == "extract" && (rows(&objective["maps"]).next().is_none() || rows(&objective["maps"]).filter_map(id).any(|map| ids.contains(map))) {
                let exit_name = objective["exitName"].as_str().unwrap_or_default().trim();
                if !exit_name.is_empty() {
                    points.extend(rows(&map["extracts"]).filter(|exit| exit["name"].as_str().is_some_and(|name| name.trim() == exit_name)).filter_map(|exit| point(&exit["position"])).map(|point| (point, None, false)));
                    if let Some((_, transit)) = exit_name.split_once("_TRANSIT_") {
                        points.extend(rows(&map["transits"]).filter(|row| row["id"].as_str() == Some(transit) || row["id"].as_u64().is_some_and(|id| id.to_string() == transit)).filter_map(|row| point(&row["position"])).map(|point| (point, None, false)));
                    }
                }
            }
            let mut possible = candidates(objective, &ids, player.0);
            let mut position2d = task["position2d"] == true;
            if points.is_empty() && possible.is_empty() {
                // Supplement empty upstream objectives without replacing their
                // IDs or any coordinates supplied by later catalog updates.
                let oid = objective["id"].as_str().unwrap_or_default();
                let fallback = &QUEST_FALLBACKS["objectiveZones2d"][tid][oid];
                points.extend(rows(fallback).filter(|zone| id(&zone["map"]).is_some_and(|map| ids.contains(map))).flat_map(zone_points).map(|position| (position, None, false)));
                possible = candidates(&QUEST_FALLBACKS["objectiveLocations2d"][tid][oid], &ids, player.0);
                position2d |= !points.is_empty() || !possible.is_empty();
            }
            let count = possible.len();
            points.extend(possible.into_iter().enumerate().map(|(index, position)| (position, (count > 1).then_some(count), index > 0)));
            let mut kept = Vec::new();
            for (position, count, alt) in points {
                if kept.iter().any(|previous: &Point| distance(position, *previous) < 3.0 && (position[1] - previous[1]).abs() < 2.0) {
                    continue;
                }
                kept.push(position);
                let mut row = target("quest", name, position, player.0, player.1);
                if position2d {
                    row["y"] = Value::Null;
                    row["dy"] = Value::Null;
                }
                row["objective"] = json!(text);
                row["optional"] = json!(objective["optional"].as_bool().unwrap_or(false));
                row["task"] = json!(tid);
                row["slug"] = task["normalizedName"].clone();
                row["keys"] = if keys.is_empty() { Value::Null } else { json!(keys) };
                row["obj"] = objective["id"].clone();
                if let Some(count) = count {
                    row["cand"] = json!(count);
                    row["alt"] = json!(alt);
                }
                output.push(row);
            }
        }
    }
    merge_targets(output)
}

pub fn unpositioned_quests(data: &MapData, slug: &str, quests: &QuestTargets<'_>, positioned: &[Value]) -> Vec<Value> {
    let ids = map_ids(data.maps(), slug);
    let covered: BTreeSet<_> = positioned.iter().flat_map(|row| row["obj"].as_str().into_iter().chain(rows(&row["objs"]).filter_map(Value::as_str))).collect();
    let mut output = Vec::new();
    for tid in quests.active {
        let Some(task) = quests.tasks.get(tid) else { continue };
        let name = localized_name(task, quests.locale.0, quests.locale.1).unwrap_or(tid);
        for objective in rows(&task["objectives"]) {
            if objective["id"].as_str().is_some_and(|id| covered.contains(id))
                || !rows(&objective["maps"]).filter_map(id).any(|map| ids.contains(map)) {
                continue;
            }
            let Some(text) = loc(quests.locale.0, quests.locale.1, &objective["description"]).filter(|text| !text.is_empty()) else { continue };
            output.push(json!({"kind": "quest", "task": tid, "name": name, "slug": task["normalizedName"], "objective": text, "optional": objective["optional"] == true, "text_only": true}));
        }
    }
    output
}

pub fn merge_targets(targets: Vec<Value>) -> Vec<Value> {
    let mut output: Vec<Value> = Vec::new();
    for row in targets {
        if let Some(existing) = output.iter_mut().find(|existing| row["task"] == existing["task"] && point(&row).zip(point(existing)).is_some_and(|(a, b)| distance(a, b) < 3.0 && (a[1] - b[1]).abs() < 2.0)) {
            let text = row["objective"].as_str().unwrap_or_default();
            let previous = existing["objective"].as_str().unwrap_or_default();
            if !text.is_empty() && !previous.contains(text) {
                existing["objective"] = json!(if previous.is_empty() { text.to_owned() } else { format!("{previous} / {text}") });
            }
            existing["optional"] = json!(existing["optional"] == true && row["optional"] == true);
            let mut ids = existing["objs"].as_array().cloned().unwrap_or_else(|| vec![existing["obj"].clone()]);
            if !ids.contains(&row["obj"]) {
                ids.push(row["obj"].clone());
            }
            existing["objs"] = json!(ids);
            if !(existing["cand"].is_number() && row["cand"].is_number()) {
                existing.as_object_mut().unwrap().remove("cand");
                existing.as_object_mut().unwrap().remove("alt");
            } else {
                existing["alt"] = json!(existing["alt"] == true && row["alt"] == true);
                existing["cand"] = json!(existing["cand"].as_u64().unwrap_or(0).max(row["cand"].as_u64().unwrap_or(0)));
            }
        } else {
            output.push(row);
        }
    }
    output
}

pub fn key_names(documents: &Documents, mode: &str, lang: &str, tasks: &Map<String, Value>) -> BTreeMap<String, String> {
    let keys: BTreeSet<_> = tasks.values().flat_map(|task| rows(&task["objectives"])).flat_map(|objective| rows(&objective["requiredKeys"])).flat_map(rows).filter_map(id).collect();
    if keys.is_empty() {
        return BTreeMap::new();
    }
    let items = documents.mode(mode, "items");
    let local = documents.mode(mode, &format!("items_{lang}"));
    let english = documents.mode(mode, "items_en");
    keys.into_iter().filter_map(|id| {
        let item = &items["items"][id];
        loc(&local, &english, &item["name"]).or_else(|| loc(&local, &english, &item["shortName"])).map(|name| (id.to_owned(), name.to_owned()))
    }).collect()
}
