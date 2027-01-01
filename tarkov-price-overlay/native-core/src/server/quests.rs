use std::io;
use std::collections::BTreeMap;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use dact_native::quest_tracker::{faction, Mode, Tracker};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::App;

const MODES: [Mode; 3] = [Mode::Pvp, Mode::Pve, Mode::Season];
type Factions = BTreeMap<String, String>;
type FactionCache = Option<(Instant, Factions)>;
static FACTIONS: LazyLock<Mutex<FactionCache>> = LazyLock::new(|| Mutex::new(None));

#[derive(Deserialize)]
pub struct PathRequest {
    #[serde(default)]
    path: String,
}

#[derive(Deserialize)]
pub struct EnabledRequest {
    enabled: bool,
}

#[derive(Default, Deserialize)]
pub struct ResetRequest {
    game_mode: Option<String>,
    #[serde(default)]
    from_now: bool,
}

async fn run(state: App, operation: impl FnOnce(&mut Tracker) -> io::Result<Value> + Send + 'static) -> Response {
    match tokio::task::spawn_blocking(move || operation(&mut state.quests.lock().unwrap_or_else(std::sync::PoisonError::into_inner))).await {
        Ok(Ok(value)) => Json(value).into_response(),
        Ok(Err(error)) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({"detail": error.to_string()}))).into_response(),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

pub async fn status(State(state): State<App>) -> Response {
    match tokio::task::spawn_blocking(move || {
        let (mut status, progress) = {
            let mut tracker = state.quests.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            (tracker.status(), progress_by_mode(&tracker, &state.documents))
        };
        let factions = if progress.values().any(|statuses| !statuses.is_empty()) { quest_factions() } else { Factions::new() };
        status["faction_by_mode"] = factions_by_mode(&progress, &factions);
        status
    }).await {
        Ok(status) => Json(status).into_response(),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

pub async fn set_path(State(state): State<App>, Json(request): Json<PathRequest>) -> Response {
    run(state, move |tracker| tracker.set_path(&request.path)).await
}

pub async fn set_enabled(State(state): State<App>, Json(request): Json<EnabledRequest>) -> Response {
    run(state, move |tracker| tracker.set_enabled(request.enabled)).await
}

pub async fn reset(State(state): State<App>, request: Option<Json<ResetRequest>>) -> Response {
    let request = request.map(|Json(request)| request).unwrap_or_default();
    run(state, move |tracker| tracker.reset(request.game_mode.as_deref().map(Mode::request), request.from_now)).await
}

pub fn enrich(response: &mut Value, mode: Mode, app: &App) {
    let mut progress = progress_by_mode(&app.quests.lock().unwrap_or_else(std::sync::PoisonError::into_inner), &app.documents);
    let inferred = progress.values().any(|statuses| !statuses.is_empty());
    {
        let settings = app.progress.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        for (mode, statuses) in &mut progress {
            for id in settings.manual(*mode) {
                statuses.entry(id).or_insert_with(|| "started".to_owned());
            }
        }
    }
    let has_tasks = response["used_in_tasks"].as_array().is_some_and(|tasks| !tasks.is_empty());
    let factions = if has_tasks || inferred { quest_factions() } else { Factions::new() };
    response["faction_by_mode"] = factions_by_mode(&progress, &factions);
    if let Some(tasks) = response["used_in_tasks"].as_array_mut() {
        for task in tasks {
            let Some(id) = task["task_id"].as_str().or_else(|| task["id"].as_str()) else {
                continue;
            };
            let statuses = MODES.into_iter().map(|mode| (mode.key().to_owned(), json!(progress[&mode].get(id)))).collect::<serde_json::Map<_, _>>();
            let faction = factions.get(id).cloned();
            task["task_status"] = json!(progress[&mode].get(id));
            task["task_status_by_mode"] = Value::Object(statuses);
            task["faction"] = json!(faction);
        }
    }
}

pub fn quest_factions() -> Factions {
    let mut cache = FACTIONS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some((expires, factions)) = cache.as_ref() {
        if Instant::now() < *expires {
            return factions.clone();
        }
    }
    let (factions, seconds) = match crate::upstream::quest_factions() {
        Ok(factions) if !factions.is_empty() => (factions, 6 * 3600),
        _ => (cache.as_ref().map(|(_, factions)| factions.clone()).unwrap_or_default(), 30),
    };
    *cache = Some((Instant::now() + Duration::from_secs(seconds), factions.clone()));
    factions
}

pub fn statuses(app: &App, mode: Mode) -> BTreeMap<String, String> {
    let tracker = app.quests.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    resolved(&tracker, mode, &app.documents)
}

pub fn resolved(tracker: &Tracker, mode: Mode, documents: &crate::documents::Documents) -> BTreeMap<String, String> {
    let game_mode = crate::documents::mode(mode.key());
    let catalog = documents.cached(&format!("{game_mode}/tasks"));
    let base = (mode == Mode::Season).then(|| documents.cached("regular/tasks")).flatten();
    tracker.resolved_status(mode, |id| {
        catalog.as_ref().and_then(|doc| doc["tasks"].get(id))
            .or_else(|| base.as_ref().and_then(|doc| doc["tasks"].get(id)))
            .or_else(|| crate::documents::MISSING_TASKS["tasks"].get(id))
            .or_else(|| crate::documents::QUEST_FALLBACKS["tasks"].get(id))
            .filter(|task| crate::maps::task_available(task, game_mode))
    })
}

fn progress_by_mode(tracker: &Tracker, documents: &crate::documents::Documents) -> BTreeMap<Mode, BTreeMap<String, String>> {
    MODES.into_iter().map(|mode| (mode, if tracker.enabled() { resolved(tracker, mode, documents) } else { BTreeMap::new() })).collect()
}

fn factions_by_mode(progress: &BTreeMap<Mode, BTreeMap<String, String>>, factions: &Factions) -> Value {
    Value::Object(progress.iter().map(|(mode, statuses)| (mode.key().to_owned(), json!(faction(statuses, factions)))).collect())
}
