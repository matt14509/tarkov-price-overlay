use axum::body::to_bytes;
use axum::extract::{Request, State};
use axum::http::{HeaderMap, StatusCode};
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Map, Value};

use crate::{error, App, HttpResult};

const MAX_BYTES: usize = 200 * 1024;
const MAX_KEYS: usize = 400;

#[derive(Default)]
pub struct Backup {
    snapshot: Option<Value>,
    pending: Option<Value>,
    resolution: Option<&'static str>,
}

fn data(raw: &Value) -> Option<Value> {
    let data = raw.as_object()?;
    if data.len() > MAX_KEYS || data.iter().any(|(key, value)| key.chars().count() > 80 || !value.is_string()) {
        return None;
    }
    Some(raw.clone())
}

fn selection(raw: &Value, options: &[&str]) -> Value {
    raw.as_str().filter(|value| options.contains(value)).map_or(Value::Null, |value| json!(value))
}

fn strings(raw: &Value, count: usize) -> Vec<&str> {
    raw.as_array().into_iter().flatten().filter_map(Value::as_str).filter(|value| !value.is_empty() && value.chars().count() <= 64).take(count).collect()
}

fn progress(raw: &Value) -> Option<Value> {
    raw.as_object()?;
    let hideout: Map<String, Value> = raw["hideout"].as_object().into_iter().flatten().filter(|(_, value)| value.is_i64() || value.is_u64()).map(|(key, value)| (key.chars().take(64).collect(), value.clone())).collect();
    Some(json!({"mode": selection(&raw["mode"], &["pvp", "pve", "season"]), "completed": strings(&raw["completed"], 3000), "hideout": hideout, "faction": selection(&raw["faction"], &["BEAR", "USEC"]), "faction_source": selection(&raw["faction_source"], &["manual", "auto"]), "promo_used": strings(&raw["promo_used"], 200)}))
}

fn version(value: &Value) -> String {
    value.as_str().unwrap_or_default().chars().take(16).collect()
}

async fn capped_json(request: Request) -> Result<Value, crate::HttpError> {
    if request.headers().get("content-length").and_then(|value| value.to_str().ok()).and_then(|value| value.parse::<usize>().ok()).is_some_and(|size| size > MAX_BYTES) {
        return Err(error(StatusCode::PAYLOAD_TOO_LARGE, "too_large"));
    }
    let body = to_bytes(request.into_body(), MAX_BYTES).await.map_err(|_| error(StatusCode::PAYLOAD_TOO_LARGE, "too_large"))?;
    if body.is_empty() {
        return Ok(Value::Null);
    }
    serde_json::from_slice(&body).map_err(|_| error(StatusCode::BAD_REQUEST, "bad_json"))
}

pub async fn export(State(app): State<App>, headers: HeaderMap) -> Json<Value> {
    let snapshot = app.backup.lock().unwrap_or_else(std::sync::PoisonError::into_inner).snapshot.clone();
    let Some(mut snapshot) = snapshot else {
        return Json(json!({"ok": false, "reason": "not_ready"}));
    };
    app.count_site(&headers, "bkx");
    let identity = app.identity.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    snapshot["bp"] = json!(if !identity.iid.is_empty() && snapshot["install_id"] == identity.iid { &identity.bp } else { "" });
    snapshot["ok"] = json!(true);
    snapshot["v"] = json!(1);
    Json(snapshot)
}

pub async fn import(State(app): State<App>, request: Request) -> HttpResult {
    let headers = request.headers().clone();
    let raw = capped_json(request).await?;
    let data = data(&raw["data"]);
    let progress = progress(&raw["progress"]);
    if raw["v"] != 1 || (!raw["data"].is_null() && data.is_none()) || (data.is_none() && progress.is_none()) {
        return Err(error(StatusCode::BAD_REQUEST, "bad_backup"));
    }
    let install_id = raw["install_id"].as_str().filter(|id| id.len() == 36 && id.bytes().all(|byte| byte.is_ascii_hexdigit() || byte == b'-'));
    let mut backup = app.backup.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    backup.pending = Some(json!({"saved_at": raw["saved_at"].as_f64(), "app_version": version(&raw["app_version"]), "install_id": install_id, "data": data, "progress": progress}));
    backup.resolution = Some("pending");
    drop(backup);
    app.count_site(&headers, "bki");
    Ok(Json(json!({"ok": true, "pending": true})))
}

pub async fn import_status(State(app): State<App>) -> Json<Value> {
    Json(json!({"state": app.backup.lock().unwrap_or_else(std::sync::PoisonError::into_inner).resolution.unwrap_or("none")}))
}

pub async fn snapshot(State(app): State<App>, request: Request) -> HttpResult {
    let raw = capped_json(request).await?;
    let Some(data) = data(&raw["data"]) else {
        return Err(error(StatusCode::BAD_REQUEST, "bad_snapshot"));
    };
    let mut backup = app.backup.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    backup.snapshot = Some(json!({"app_version": version(&raw["app_version"]), "install_id": raw["install_id"].as_str().filter(|id| id.chars().count() <= 64), "at": chrono::Utc::now().timestamp_millis(), "data": data}));
    Ok(Json(json!({"ok": true, "pending": backup.pending})))
}

pub async fn pending(State(app): State<App>) -> Json<Value> {
    Json(json!({"pending": app.backup.lock().unwrap_or_else(std::sync::PoisonError::into_inner).pending}))
}

#[derive(Deserialize)]
pub struct Resolve {
    accept: bool,
}

pub async fn resolve(State(app): State<App>, Json(request): Json<Resolve>) -> Json<Value> {
    let mut backup = app.backup.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if backup.pending.take().is_none() {
        return Json(json!({"ok": false, "reason": "none"}));
    }
    backup.resolution = Some(if request.accept { "applied" } else { "rejected" });
    Json(json!({"ok": true, "state": backup.resolution}))
}
