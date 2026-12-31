use std::collections::BTreeMap;
use std::path::Path;

use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::Json;
use dact_native::game_paths::{read_json, save_json};
use dact_native::quest_tracker::Mode;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::{error, maps, App, HttpResult};

const FILE: &str = "repeatable_tasks.json";

#[derive(Clone, Deserialize, Serialize)]
struct Requirement {
    name: String,
    #[serde(default)]
    item_id: String,
    count: u32,
    #[serde(default)]
    fir: bool,
}

#[derive(Clone, Deserialize, Serialize)]
pub(super) struct Task {
    #[serde(default)]
    id: u64,
    title: String,
    kind: String,
    #[serde(default)]
    objective: String,
    #[serde(default)]
    map: String,
    #[serde(default)]
    game_id: String,
    #[serde(default)]
    items: Vec<Requirement>,
    #[serde(default)]
    expires: i64,
}

#[derive(Clone, Default, Deserialize, Serialize)]
pub(super) struct Store(BTreeMap<String, Vec<Task>>);

impl Store {
    pub(super) fn load(directory: &Path) -> Self {
        read_json(&directory.join(FILE)).ok().and_then(|value| serde_json::from_value(value).ok()).unwrap_or_default()
    }

    pub(super) fn active(&mut self, directory: &Path, mode: Mode, statuses: &BTreeMap<String, String>) -> Vec<Task> {
        let Some(tasks) = self.0.get(mode.key()) else {
            return Vec::new();
        };
        let now = chrono::Utc::now().timestamp();
        let active: Vec<_> = tasks.iter().filter(|task| {
            task.expires > now && !statuses.get(&task.game_id).is_some_and(|status| matches!(status.as_str(), "completed" | "failed"))
        }).cloned().collect();
        if active.len() != tasks.len() {
            let mut next = self.clone();
            next.0.insert(mode.key().into(), active.clone());
            if save_json(&directory.join(FILE), &next).is_ok() {
                *self = next;
            }
        }
        active
    }
}

fn active(app: &App, mode: Mode, statuses: &BTreeMap<String, String>) -> Vec<Task> {
    app.repeatable.lock().unwrap_or_else(std::sync::PoisonError::into_inner).active(&app.state_directory, mode, statuses)
}

fn statuses(app: &App, mode: Mode) -> BTreeMap<String, String> {
    app.quests.lock().unwrap_or_else(std::sync::PoisonError::into_inner).all_status(mode)
}

fn identifier(value: &str) -> bool {
    (1..=64).contains(&value.len()) && value.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
}

fn candidates(app: &App, mode: Mode, statuses: &BTreeMap<String, String>, existing: &[Task]) -> Vec<String> {
    let game_mode = crate::documents::mode(mode.key());
    let document = app.documents.mode(game_mode, "tasks");
    if !document["tasks"].is_object() {
        return Vec::new();
    }
    let known = maps::tasks(&document, game_mode);
    statuses.iter().filter(|(id, status)| {
        *status == "started" && !known.contains_key(*id) && !existing.iter().any(|task| task.game_id == **id)
    }).map(|(id, _)| id.clone()).collect()
}

#[derive(Deserialize)]
pub(super) struct GameMode {
    game_mode: String,
    #[serde(default)]
    lang: String,
}

pub(super) async fn get(State(app): State<App>, Query(query): Query<GameMode>) -> HttpResult {
    tokio::task::spawn_blocking(move || {
        let mode = Mode::request(&query.game_mode);
        let statuses = statuses(&app, mode);
        let tasks = active(&app, mode, &statuses);
        let maps = maps::MapData::for_mode(&app.documents, crate::documents::language(&query.lang), crate::documents::mode(mode.key())).list();
        Ok(Json(json!({"candidates": candidates(&app, mode, &statuses, &tasks), "tasks": tasks, "maps": maps})))
    }).await.map_err(|err| error(StatusCode::INTERNAL_SERVER_ERROR, err.to_string()))?
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
enum Change {
    Save { task: Task },
    Remove { id: u64 },
}

#[derive(Deserialize)]
pub(super) struct Edit {
    game_mode: String,
    #[serde(flatten)]
    change: Change,
}

pub(super) async fn edit(State(app): State<App>, Json(edit): Json<Edit>) -> HttpResult {
    tokio::task::spawn_blocking(move || edit_task(app, edit))
        .await.map_err(|err| error(StatusCode::INTERNAL_SERVER_ERROR, err.to_string()))?
}

fn edit_task(app: App, edit: Edit) -> HttpResult {
    let mode = Mode::request(&edit.game_mode);
    let statuses = statuses(&app, mode);
    let mut store = app.repeatable.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let current = store.active(&app.state_directory, mode, &statuses);
    let mut next = store.clone();
    let tasks = next.0.entry(mode.key().to_owned()).or_default();
    match edit.change {
        Change::Save { mut task } => {
            let invalid = || error(StatusCode::BAD_REQUEST, "invalid_repeatable_task");
            task.title = task.title.trim().to_owned();
            task.objective = task.objective.trim().to_owned();
            let seconds = match task.kind.as_str() {
                "daily" => 86_400,
                "weekly" => 7 * 86_400,
                _ => return Err(invalid()),
            };
            if task.title.is_empty() || task.title.chars().count() > 120 || task.objective.chars().count() > 500 || task.items.len() > 12
                || (!task.map.is_empty() && !identifier(&task.map))
                || task.items.iter().any(|item| item.name.trim().is_empty() || item.name.chars().count() > 180 || !(1..=999).contains(&item.count)
                    || (!item.item_id.is_empty() && !identifier(&item.item_id))) {
                return Err(invalid());
            }
            let previous = current.iter().find(|previous| previous.id == task.id);
            if !task.game_id.is_empty() && !previous.is_some_and(|previous| previous.game_id == task.game_id)
                && !candidates(&app, mode, &statuses, &current).contains(&task.game_id) {
                return Err(invalid());
            }
            if let Some(previous) = previous {
                task.expires = previous.expires;
            } else {
                if task.id != 0 || tasks.len() >= 30 {
                    return Err(invalid());
                }
                let now = chrono::Utc::now();
                task.id = (now.timestamp_millis() as u64).max(tasks.iter().map(|task| task.id + 1).max().unwrap_or(0));
                task.expires = now.timestamp() + seconds;
            }
            tasks.retain(|old| old.id != task.id);
            tasks.push(task);
        }
        Change::Remove { id } => tasks.retain(|task| task.id != id),
    }
    let result = json!({"candidates": candidates(&app, mode, &statuses, tasks), "tasks": tasks});
    save_json(&app.state_directory.join(FILE), &next).map_err(|err| error(StatusCode::INTERNAL_SERVER_ERROR, err.to_string()))?;
    *store = next;
    Ok(Json(result))
}

pub(super) fn radar(app: &App, mode: Mode, statuses: &BTreeMap<String, String>, slug: &str) -> Vec<Value> {
    active(app, mode, statuses).into_iter().filter(|task| task.map.is_empty() || maps::base(&task.map) == maps::base(slug)).map(|task| {
        let text = std::iter::once(task.objective).filter(|text| !text.is_empty())
            .chain(task.items.iter().map(|item| format!("{} ×{}{}", item.name, item.count, if item.fir { " · FiR" } else { "" })))
            .collect::<Vec<_>>().join(" · ");
        json!({"kind": "quest", "task": format!("repeatable-{}", task.id), "name": task.title, "objective": text, "text_only": true})
    }).collect()
}

pub(super) fn enrich(app: &App, response: &mut Value) {
    let Some(name) = response["item_name"].as_str() else { return };
    let id = response["item_id"].as_str().unwrap_or_default();
    let key = name.trim().to_lowercase();
    let mut matches = serde_json::Map::new();
    for mode in [Mode::Pvp, Mode::Pve, Mode::Season] {
        let tasks = active(app, mode, &statuses(app, mode));
        let items = tasks.into_iter().flat_map(|task| {
            task.items.into_iter().filter(|item| {
                if item.item_id.is_empty() { item.name.trim().to_lowercase() == key } else { item.item_id == id }
            }).map(move |item| json!({"name": task.title, "count": item.count, "fir": item.fir, "task_status": "started"}))
        }).collect::<Vec<_>>();
        if !items.is_empty() {
            matches.insert(mode.key().to_owned(), json!(items));
        }
    }
    if !matches.is_empty() {
        response["repeatable_tasks_by_mode"] = Value::Object(matches);
    }
}
