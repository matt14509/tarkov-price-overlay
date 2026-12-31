use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, LazyLock};

use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Map, Value};

use crate::documents::{id, language, loc, mode, rows, Documents};
use crate::maps::{self, MapData};
use crate::{error, App, HttpResult};
use dact_native::quest_tracker::{canonical_quest_id, Mode};

static ALIASES: LazyLock<Value> = LazyLock::new(|| serde_json::from_str(include_str!("../../data/item_alias.json")).expect("item aliases"));

struct Catalog {
    mode: &'static str,
    lang: &'static str,
    tasks: Map<String, Value>,
    item_document: Arc<Value>,
    task_local: Arc<Value>,
    task_en: Arc<Value>,
    item_local: Arc<Value>,
    item_en: Arc<Value>,
}

fn name<'a>(row: &'a Value, local: &'a Value, english: &'a Value, field: &str) -> Option<&'a str> {
    let key = &row[field];
    loc(local, english, key).or_else(|| key.as_str().filter(|key| row["id"].as_str().is_none_or(|id| *key != id && !key.starts_with(&format!("{id} ")))))
}

fn wiki(value: &Value, entry: &Value) -> String {
    if let Some(url) = value.as_str().and_then(|value| reqwest::Url::parse(value).ok()).filter(|url| url.scheme() == "https" && url.host_str() == Some("escapefromtarkov.fandom.com") && url.path().starts_with("/wiki/")) {
        return url.to_string();
    }
    let mut url = reqwest::Url::parse("https://escapefromtarkov.fandom.com/wiki/Special:Search").unwrap();
    url.query_pairs_mut().append_pair("query", entry["english"].as_str().or_else(|| entry["name"].as_str()).unwrap_or_default());
    url.to_string()
}

fn item_ids(objective: &Value) -> BTreeSet<&str> {
    rows(&objective["items"]).chain([&objective["questItem"], &objective["markerItem"]]).filter_map(id).collect()
}

fn objective_maps(objective: &Value) -> BTreeSet<&str> {
    rows(&objective["maps"]).chain(rows(&objective["zones"]).chain(rows(&objective["possibleLocations"])).map(|zone| &zone["map"])).filter_map(id).collect()
}

fn key_groups(task: &Value) -> BTreeSet<Vec<&str>> {
    rows(&task["objectives"]).flat_map(|objective| rows(&objective["requiredKeys"])).chain(rows(&task["neededKeys"]).map(|row| &row["keys"])).map(|group| rows(group).filter_map(id).collect()).collect()
}

fn quantity(objective: &Value) -> bool {
    matches!(objective["type"].as_str(), Some("giveItem" | "findItem" | "plantItem" | "findQuestItem" | "giveQuestItem"))
}

fn location(target: &Value, slug: &str, name: &str, text: &Value) -> Option<Value> {
    Some(json!({"map": slug, "map_name": name, "name": text, "p": maps::point(target)?}))
}

impl Catalog {
    fn load(documents: &Documents, lang: &str, game_mode: &str) -> Self {
        let lang = language(lang);
        let mode = mode(game_mode);
        Self { mode, lang, tasks: maps::tasks(&documents.mode(mode, "tasks"), mode), item_document: documents.mode(mode, "items"), task_local: documents.task_locale(mode, lang), task_en: documents.mode(mode, "tasks_en"), item_local: documents.mode(mode, &format!("items_{lang}")), item_en: documents.mode(mode, "items_en") }
    }

    fn items(&self) -> &Value {
        &self.item_document["items"]
    }

    fn item(&self, id: &str) -> Option<Value> {
        let row = self.items().get(id)?;
        let name = name(row, &self.item_local, &self.item_en, "name").or_else(|| name(row, &self.item_local, &self.item_en, "shortName"))?;
        Some(json!({"id": id, "kind": if rows(&row["types"]).any(|kind| kind == "keys") { "key" } else { "item" }, "name": name, "english": self.english_item(row)}))
    }

    fn english_item<'a>(&'a self, row: &'a Value) -> Option<&'a str> {
        name(row, &self.item_en, &self.item_en, "name")
    }

    fn task(&self, id: &str) -> Option<Value> {
        let row = self.tasks.get(id)?;
        Some(json!({"id": id, "kind": "quest", "name": name(row, &self.task_local, &self.task_en, "name")?, "english": name(row, &self.task_en, &self.task_en, "name")}))
    }

    fn index(&self) -> Value {
        let mut entries: Vec<_> = self.tasks.keys().filter_map(|id| self.task(id)).collect();
        for (id, item) in self.items().as_object().into_iter().flatten() {
            if let Some(mut entry) = self.item(id) {
                let aliases: BTreeSet<_> = [name(item, &self.item_local, &self.item_en, "shortName"), name(item, &self.item_en, &self.item_en, "shortName")].into_iter().flatten().chain(["en", self.lang].into_iter().flat_map(|lang| ALIASES[lang].as_object().into_iter().flatten().filter(move |(_, value)| *value == id).map(|(name, _)| name.as_str()))).filter(|alias| entry["name"] != *alias).collect();
                entry["aliases"] = json!(aliases);
                entries.push(entry);
            }
        }
        json!({"entries": entries, "partial": self.tasks.is_empty() || self.items().as_object().is_none_or(Map::is_empty)})
    }

    fn quest_locations(&self, documents: &Documents, task: &Value, entry: &Value) -> Vec<Value> {
        let data = MapData::for_mode(documents, self.lang, self.mode);
        let ids: BTreeSet<_> = rows(&task["objectives"]).flat_map(objective_maps).chain(id(&task["map"])).collect();
        let slugs: BTreeSet<_> = ids.iter().filter_map(|id| data.maps()[*id]["normalizedName"].as_str()).map(maps::base).collect();
        let active = BTreeSet::from([entry["id"].as_str().unwrap_or_default().to_owned()]);
        let mut output = Vec::new();
        for slug in slugs {
            if let Some((_, map)) = maps::map_by_slug(data.maps(), slug) {
                for target in maps::quest_targets(&data, slug, maps::QuestTargets { tasks: &self.tasks, locale: (&self.task_local, &self.task_en), active: &active, key_names: &BTreeMap::new() }, ([0.0; 3], None)) {
                    if let Some(point) = location(&target, slug, data.map_name(map), if target["objective"].as_str().is_some_and(|text| !text.is_empty()) { &target["objective"] } else { &entry["name"] }) {
                        output.push(point);
                    }
                }
            }
        }
        output
    }

    fn key_locations(&self, documents: &Documents, entry: &Value) -> Vec<Value> {
        let data = MapData::for_mode(documents, self.lang, self.mode);
        let mut output = Vec::new();
        for map in rows(data.maps()) {
            let Some(slug) = map["normalizedName"].as_str().filter(|slug| maps::display_map(slug)) else {
                continue;
            };
            for lock in rows(&map["locks"]).filter(|lock| id(&lock["key"]) == entry["id"].as_str()) {
                if let Some(point) = location(&lock["position"], slug, data.map_name(map), &entry["name"]) {
                    output.push(point);
                }
            }
        }
        output
    }

    fn entry(&self, documents: &Documents, kind: &str, iid: &str, progress: &BTreeMap<String, String>) -> Option<Value> {
        let iid = if kind == "quest" { canonical_quest_id(iid) } else { iid };
        let mut entry = if kind == "quest" { self.task(iid)? } else { self.item(iid)? };
        entry["mode"] = json!(self.mode);
        if kind == "quest" {
            let task = &self.tasks[iid];
            entry["wiki"] = json!(wiki(&task["wikiLink"], &entry));
            entry["fetched"] = json!(documents.date(&format!("{}/tasks", self.mode)));
            entry["level"] = task["minPlayerLevel"].clone();
            entry["experience"] = task["experience"].clone();
            entry["progress"] = json!(progress.get(iid));
            entry["locations"] = json!(self.quest_locations(documents, task, &entry));
            if let Some(trader) = trader_name_from(
                &documents.mode(self.mode, "traders"),
                &documents.mode(self.mode, &format!("traders_{}", self.lang)),
                &documents.mode(self.mode, "traders_en"),
                task,
            ) {
                entry["trader"] = json!(trader);
            }
            entry["objectives"] = json!(rows(&task["objectives"]).filter_map(|objective| Some(json!({"name": loc(&self.task_local, &self.task_en, &objective["description"])?, "optional": objective["optional"] == true}))).collect::<Vec<_>>());
            entry["requirements"] = json!(rows(&task["taskRequirements"]).filter_map(|requirement| self.task(id(&requirement["task"])?)).collect::<Vec<_>>());
            entry["unlocks"] = json!(self.tasks.iter().filter(|(_, other)| rows(&other["taskRequirements"]).any(|requirement| id(&requirement["task"]) == Some(iid) && rows(&requirement["status"]).any(|status| status == "complete"))).filter_map(|(id, _)| self.task(id)).collect::<Vec<_>>());
            entry["keys"] = json!(key_groups(task).into_iter().map(|group| group.into_iter().filter_map(|id| self.item(id)).collect::<Vec<_>>()).filter(|group| !group.is_empty()).collect::<Vec<_>>());
            let mut items: BTreeMap<String, Value> = BTreeMap::new();
            for objective in rows(&task["objectives"]).filter(|objective| quantity(objective)) {
                for id in item_ids(objective) {
                    if let Some(item) = self.item(id) {
                        let previous = items.get(id).unwrap_or(&Value::Null);
                        let count = previous["count"].as_i64().unwrap_or(0).max(objective["count"].as_i64().unwrap_or(0));
                        let fir = previous["fir"] == true || objective["foundInRaid"] == true;
                        items.insert(id.to_owned(), json!({"entry": item, "count": (count > 0).then_some(count), "fir": fir}));
                    }
                }
            }
            entry["items"] = json!(items.into_values().collect::<Vec<_>>());
        } else {
            let item = &self.items()[iid];
            entry["wiki"] = json!(wiki(&item["wikiLink"], &entry));
            entry["fetched"] = json!(documents.date(&format!("{}/items", self.mode)));
            let is_key = entry["kind"] == "key";
            entry["key_uses"] = if is_key { item["properties"]["uses"].clone() } else { Value::Null };
            entry["locations"] = json!(if is_key { self.key_locations(documents, &entry) } else { Vec::new() });
            let mut tasks = Vec::new();
            for (id, task) in &self.tasks {
                let matching: Vec<_> = rows(&task["objectives"]).filter(|objective| item_ids(objective).contains(iid)).collect();
                if matching.is_empty() && !(is_key && key_groups(task).iter().any(|group| group.contains(&iid))) {
                    continue;
                }
                if let Some(quest) = self.task(id) {
                    let count = matching.iter().filter(|objective| quantity(objective)).filter_map(|objective| objective["count"].as_i64()).max().filter(|count| *count > 0);
                    let fir = matching.iter().any(|objective| quantity(objective) && objective["foundInRaid"] == true);
                    tasks.push(json!({"entry": quest, "count": count, "fir": fir, "progress": progress.get(id)}));
                }
            }
            tasks.sort_by(|a, b| (a["progress"] != "started", a["progress"] == "completed", a["entry"]["name"].as_str()).cmp(&(b["progress"] != "started", b["progress"] == "completed", b["entry"]["name"].as_str())));
            entry["items"] = json!(tasks);
        }
        Some(entry)
    }

    fn raid(&self, app: &App, slug: &str, active: &BTreeSet<String>) -> Value {
        let data = MapData::load(&app.documents, self.lang);
        let mut choices: Vec<_> = data.list().into_iter().map(|row| json!({"slug": row["id"], "name": row["name"]})).collect();
        choices.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
        let slug = maps::base(slug);
        let Some((_, map)) = maps::map_by_slug(data.maps(), slug).filter(|_| maps::display_map(slug)) else {
            return json!({"maps": choices, "plan": null});
        };
        let ids = maps::map_ids(data.maps(), slug);
        let map_name = data.map_name(map);
        let targets = maps::quest_targets(&data, slug, maps::QuestTargets { tasks: &self.tasks, locale: (&self.task_local, &self.task_en), active, key_names: &BTreeMap::new() }, ([0.0; 3], None));
        let traders = app.documents.mode(self.mode, "traders");
        let trader_local = app.documents.mode(self.mode, &format!("traders_{}", self.lang));
        let trader_en = app.documents.mode(self.mode, "traders_en");
        let mut quests = Vec::new();
        for tid in active {
            let Some(entry) = self.task(tid) else {
                continue;
            };
            let task = &self.tasks[tid];
            let trader = trader_name_from(&traders, &trader_local, &trader_en, task);
            let points: Vec<_> = targets.iter().filter(|target| target["task"] == *tid).collect();
            let marked: BTreeSet<_> = points.iter().flat_map(|target| rows(&target["objs"]).chain([&target["obj"]])).filter_map(Value::as_str).collect();
            let here = id(&task["map"]).is_some_and(|id| ids.contains(id));
            let objectives: Vec<_> = rows(&task["objectives"]).filter(|objective| objective["id"].as_str().is_some_and(|id| marked.contains(id)) || !ids.is_disjoint(&objective_maps(objective)) || here && objective_maps(objective).is_empty()).collect();
            if !here && objectives.is_empty() && points.is_empty() {
                continue;
            }
            let mut keys: BTreeSet<Vec<&str>> = objectives.iter().filter(|objective| objective["optional"] != true).flat_map(|objective| rows(&objective["requiredKeys"])).map(|group| rows(group).filter_map(id).collect::<BTreeSet<_>>().into_iter().collect()).collect();
            let covered: BTreeSet<_> = objectives.iter().flat_map(|objective| rows(&objective["requiredKeys"])).flat_map(rows).filter_map(id).collect();
            for group in rows(&task["neededKeys"]).filter(|group| id(&group["map"]).is_some_and(|map| ids.contains(map))) {
                keys.extend(rows(&group["keys"]).filter_map(id).filter(|id| !covered.contains(id)).map(|id| vec![id]));
            }
            let mut supplies: BTreeMap<Vec<&str>, i64> = BTreeMap::new();
            for objective in &objectives {
                if matches!(objective["type"].as_str(), Some("mark" | "plantItem")) && objective["optional"] != true && objective["foundInRaid"] != true {
                    let items: Vec<_> = item_ids(objective).into_iter().filter(|id| self.item(id).is_some()).collect();
                    if !items.is_empty() {
                        *supplies.entry(items).or_default() += objective["count"].as_i64().filter(|count| *count > 0).unwrap_or(1);
                    }
                }
            }
            quests.push(json!({"entry": entry, "trader": trader, "locations": points.into_iter().filter_map(|target| location(target, slug, map_name, &target["objective"])).collect::<Vec<_>>(), "keys": keys.into_iter().map(|group| group.into_iter().filter_map(|key| self.item(key)).collect::<Vec<_>>()).filter(|group| !group.is_empty()).collect::<Vec<_>>(), "supplies": supplies.into_iter().map(|(ids, count)| json!({"choices": ids.into_iter().filter_map(|id| self.item(id)).collect::<Vec<_>>(), "count": count})).collect::<Vec<_>>(), "objectives": objectives.into_iter().filter_map(|objective| Some(json!({"name": loc(&self.task_local, &self.task_en, &objective["description"])?, "optional": objective["optional"] == true}))).collect::<Vec<_>>()}));
        }
        quests.sort_by(|a, b| a["entry"]["name"].as_str().cmp(&b["entry"]["name"].as_str()));
        let mut exits: Vec<_> = maps::exits(&data, slug, self.mode, [0.0; 3], None).into_iter().filter(|target| target["kind"] == "extract").filter_map(|mut target| { target["location"] = location(&target, slug, map_name, &target["name"])?; Some(target) }).collect();
        exits.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
        let features = app.map_features.get(&app.documents, slug, self.lang, self.mode).unwrap_or_else(|| Arc::new(Value::Null));
        json!({"maps": choices, "plan": {"slug": slug, "raid_min": map["raidDuration"], "quests": quests, "exits": exits, "bosses": features["bosses"].as_array().cloned().unwrap_or_default(), "mines": rows(&features["hazards"]).filter(|row| row["type"] == "minefield" && row["nomark"] != true).count(), "snipers": rows(&features["hazards"]).filter(|row| row["type"] == "sniper").count(), "partial": self.tasks.is_empty() || self.items().as_object().is_none_or(Map::is_empty)}})
    }
}

fn trader_name_from(traders: &Value, local: &Value, english: &Value, task: &Value) -> Option<String> {
    let trader = id(&task["trader"])?;
    let entry = traders.get("traders").and_then(|map| map.get(trader)).unwrap_or(&traders[trader]);
    name(entry, local, english, "name").map(str::to_owned)
}

#[derive(Deserialize)]
pub struct QueryParams {
    #[serde(default = "super::default_mode")]
    game_mode: String,
    #[serde(default = "default_lang")]
    lang: String,
    #[serde(default)]
    id: String,
    #[serde(default)]
    kind: String,
    #[serde(default)]
    map: String,
}

fn default_lang() -> String { "ru".into() }

pub async fn index(State(app): State<App>, Query(query): Query<QueryParams>) -> HttpResult {
    let result = tokio::task::spawn_blocking(move || Catalog::load(&app.documents, &query.lang, &query.game_mode).index()).await.map_err(|_| error(StatusCode::INTERNAL_SERVER_ERROR, "reference_failed"))?;
    if rows(&result["entries"]).next().is_none() {
        return Err(error(StatusCode::SERVICE_UNAVAILABLE, "reference_unavailable"));
    }
    Ok(Json(result))
}

pub async fn entry(State(app): State<App>, Query(query): Query<QueryParams>) -> HttpResult {
    if !matches!(query.kind.as_str(), "quest" | "item" | "key") || query.id.is_empty() || query.id.chars().count() > 80 {
        return Err(error(StatusCode::BAD_REQUEST, "invalid_reference"));
    }
    let result = tokio::task::spawn_blocking(move || {
        let catalog = Catalog::load(&app.documents, &query.lang, &query.game_mode);
        let progress = app.quests.lock().unwrap_or_else(std::sync::PoisonError::into_inner).all_status(Mode::request(catalog.mode));
        catalog.entry(&app.documents, &query.kind, &query.id, &progress)
    }).await.map_err(|_| error(StatusCode::INTERNAL_SERVER_ERROR, "reference_failed"))?;
    result.map(Json).ok_or_else(|| error(StatusCode::NOT_FOUND, "unknown_reference"))
}

pub async fn raid(State(app): State<App>, Query(query): Query<QueryParams>) -> HttpResult {
    let result = tokio::task::spawn_blocking(move || {
        let catalog = Catalog::load(&app.documents, &query.lang, &query.game_mode);
        let mode = Mode::request(catalog.mode);
        let progress = app.quests.lock().unwrap_or_else(std::sync::PoisonError::into_inner).all_status(mode);
        let manual = app.progress.lock().unwrap_or_else(std::sync::PoisonError::into_inner).manual(mode);
        let active = progress.iter().filter(|(_, status)| *status == "started").map(|(id, _)| id.clone()).chain(manual.into_iter().filter(|id| !progress.contains_key(id))).collect();
        catalog.raid(&app, &query.map, &active)
    }).await.map_err(|_| error(StatusCode::INTERNAL_SERVER_ERROR, "reference_failed"))?;
    if rows(&result["maps"]).next().is_none() {
        return Err(error(StatusCode::SERVICE_UNAVAILABLE, "reference_unavailable"));
    }
    Ok(Json(result))
}
