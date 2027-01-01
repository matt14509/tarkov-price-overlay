use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::Json;
use dact_native::game_paths::{read_json, save_json};
use dact_native::quest_tracker::{canonical_quest_id, faction, Mode};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{blocking, error, App, HttpResult};

const MODES: [Mode; 3] = [Mode::Pvp, Mode::Pve, Mode::Season];

#[derive(Default)]
pub struct Settings {
    levels: BTreeMap<String, i64>,
    mode: Option<Mode>,
    faction: Option<String>,
    promo: BTreeMap<String, i64>,
    manual: BTreeMap<Mode, BTreeSet<String>>,
}

fn code(value: &str) -> bool {
    (3..=24).contains(&value.len()) && value.bytes().all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit() || matches!(byte, b'_' | b'-'))
}

fn quest_id(value: &str) -> bool {
    (1..=64).contains(&value.len()) && value.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
}

fn integers(value: Value) -> BTreeMap<String, i64> {
    value.as_object().into_iter().flatten().filter_map(|(key, value)| value.as_i64().or_else(|| value.as_str().and_then(|value| value.parse().ok())).map(|number| (key.clone(), number))).collect()
}

impl Settings {
    pub fn load(directory: &Path) -> Self {
        Self {
            levels: integers(read_json(&directory.join("hideout_levels.json")).unwrap_or_default()),
            mode: read_json(&directory.join("app_quest_mode.json")).ok().and_then(|value| value["mode"].as_str().filter(|mode| matches!(*mode, "pvp" | "pve" | "season")).map(Mode::request)),
            faction: read_json(&directory.join("app_faction.json")).ok().and_then(|value| value["faction"].as_str().filter(|faction| matches!(*faction, "BEAR" | "USEC")).map(str::to_owned)),
            promo: integers(read_json(&directory.join("promo_used.json")).unwrap_or_default()).into_iter().filter(|(key, _)| code(key)).collect(),
            manual: BTreeMap::new(),
        }
    }

    pub fn manual(&self, mode: Mode) -> BTreeSet<String> {
        self.manual.get(&mode).cloned().unwrap_or_default()
    }

    pub fn set_manual(&mut self, data: &Value) {
        self.manual = MODES.into_iter().map(|mode| {
            let ids: BTreeSet<_> = data[mode.key()].as_array().into_iter().flatten().filter_map(Value::as_str).filter(|id| quest_id(id)).map(canonical_quest_id).map(str::to_owned).collect();
            (mode, ids.into_iter().take(400).collect())
        }).collect();
    }

    pub fn sync(&mut self, directory: &Path, request: HideoutSync) -> std::io::Result<Value> {
        let levels: BTreeMap<_, _> = request.levels.into_iter().filter(|(_, value)| *value > 0).collect();
        save_json(&directory.join("hideout_levels.json"), &levels)?;
        self.levels = levels;
        if let Some(mode) = request.mode.as_deref().filter(|mode| !mode.is_empty()).map(Mode::request) {
            if self.mode != Some(mode) {
                save_json(&directory.join("app_quest_mode.json"), &json!({"mode": mode.key()}))?;
                self.mode = Some(mode);
            }
        }
        if let Some(faction) = request.faction {
            let selected = matches!(faction.as_str(), "BEAR" | "USEC").then_some(faction);
            if selected != self.faction {
                save_json(&directory.join("app_faction.json"), &json!({"faction": selected.as_deref().unwrap_or("auto")}))?;
                self.faction = selected;
            }
        }
        Ok(json!({"ok": true, "count": self.levels.len(), "mode": self.mode, "faction": self.faction}))
    }

    fn set_promo(&mut self, directory: &Path, used: Vec<String>) -> std::io::Result<Value> {
        let now = chrono::Utc::now().timestamp_millis();
        let promo = used.into_iter().take(200).map(|value| value.trim().to_ascii_uppercase()).filter(|value| code(value)).map(|value| {
            let stamp = self.promo.get(&value).copied().filter(|stamp| *stamp != 0).unwrap_or(now);
            (value, stamp)
        }).collect::<BTreeMap<_, _>>();
        save_json(&directory.join("promo_used.json"), &promo)?;
        self.promo = promo;
        Ok(json!({"ok": true, "promo_used": self.promo.keys().collect::<Vec<_>>()}))
    }
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub struct HideoutSync {
    levels: BTreeMap<String, i64>,
    mode: Option<String>,
    faction: Option<String>,
}

pub async fn sync(State(app): State<App>, Json(request): Json<HideoutSync>) -> HttpResult {
    app.progress.lock().unwrap_or_else(std::sync::PoisonError::into_inner).sync(&app.state_directory, request).map(Json).map_err(|error_value| error(StatusCode::INTERNAL_SERVER_ERROR, error_value.to_string()))
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub struct ManualStarted {
    by_mode: Value,
}

pub async fn manual_started(State(app): State<App>, Json(request): Json<ManualStarted>) -> Json<Value> {
    app.progress.lock().unwrap_or_else(std::sync::PoisonError::into_inner).set_manual(&request.by_mode);
    Json(json!({"ok": true}))
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub struct PromoRequest {
    used: Vec<String>,
}

pub async fn promo(State(app): State<App>, headers: HeaderMap, Json(request): Json<PromoRequest>) -> HttpResult {
    app.count_site(&headers, "syw");
    app.progress.lock().unwrap_or_else(std::sync::PoisonError::into_inner).set_promo(&app.state_directory, request.used).map(Json).map_err(|error_value| error(StatusCode::INTERNAL_SERVER_ERROR, error_value.to_string()))
}

#[derive(Deserialize)]
pub struct ProgressQuery {
    game_mode: Option<String>,
}

pub async fn get(State(app): State<App>, headers: HeaderMap, Query(query): Query<ProgressQuery>) -> Json<Value> {
    app.count_site(&headers, "syc");
    blocking(move || {
        let (mode, source, app_mode, manual, levels, selected_faction, promo) = {
            let settings = app.progress.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            let (mode, source) = match query.game_mode.as_deref() {
                None | Some("" | "auto") => (settings.mode.unwrap_or(Mode::Pvp), "app"),
                Some(mode) => (Mode::request(mode), "request"),
            };
            (mode, source, settings.mode, settings.manual(mode), settings.levels.clone(), settings.faction.clone(), settings.promo.keys().cloned().collect::<Vec<_>>())
        };
        let (mut statuses, enabled, install) = {
            let mut tracker = app.quests.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            (crate::quests::resolved(&tracker, mode, &app.documents), tracker.enabled(), tracker.effective_install())
        };
        let manual_live: Vec<_> = manual.into_iter().filter(|id| !statuses.contains_key(id)).collect();
        for id in &manual_live {
            statuses.insert(id.clone(), "started".to_owned());
        }
        let inferred = if selected_faction.is_none() && !statuses.is_empty() { faction(&statuses, &crate::quests::quest_factions()) } else { None };
        let faction_source = if selected_faction.is_some() { Some("manual") } else { inferred.map(|_| "auto") };
        let ids = |status| statuses.iter().filter(|(_, value)| value.as_str() == status).map(|(id, _)| id.clone()).collect::<Vec<_>>();
        let folders = install.as_deref().map(dact_native::game_paths::list_log_folders).unwrap_or_default();
        let story = app.story.lock().unwrap_or_else(std::sync::PoisonError::into_inner).started(&folders);
        let gunsmith = read_json(&app.state_directory.join("gunsmith.json")).unwrap_or_default();
        json!({"ok": true, "log_ok": !folders.is_empty(), "mode": mode, "mode_source": source, "app_mode": app_mode, "started_manual": manual_live, "faction": selected_faction.as_deref().or(inferred), "faction_source": faction_source, "enabled": enabled, "quest_count": statuses.len(), "completed": ids("completed"), "started": ids("started"), "failed": ids("failed"), "hideout": levels, "gunsmith": gunsmith["updated"].as_str().filter(|value| !value.is_empty()), "promo_used": promo, "story": {"started": story}})
    }).await
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub struct StoryRequest {
    clear: bool,
}

pub async fn story(State(app): State<App>, headers: HeaderMap, Json(request): Json<StoryRequest>) -> HttpResult {
    app.count_site(&headers, "syw");
    if !request.clear {
        return Err(error(StatusCode::FORBIDDEN, "story_sync_off"));
    }
    match std::fs::remove_file(app.state_directory.join("story_site.json")) {
        Ok(()) => {},
        Err(error_value) if error_value.kind() == std::io::ErrorKind::NotFound => {},
        Err(error_value) => return Err(error(StatusCode::INTERNAL_SERVER_ERROR, error_value.to_string())),
    }
    Ok(Json(json!({"ok": true, "done": 0, "hidden": 0})))
}
