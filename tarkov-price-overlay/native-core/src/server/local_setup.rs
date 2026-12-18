use std::path::PathBuf;

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{blocking, App};
use dact_native::diagnostics as native;

pub async fn diagnostics() -> Json<Value> {
    Json(native::elevation())
}

pub async fn screen() -> Json<Value> {
    blocking(native::screen).await
}

pub async fn environment() -> Json<Value> {
    blocking(native::environment).await
}

pub async fn setup(State(state): State<App>) -> Json<Value> {
    blocking(move || {
        let path = state.radar_settings.lock().unwrap_or_else(std::sync::PoisonError::into_inner).folder_info()["folder"].as_str().map(PathBuf::from);
        json!({"items": native::setup(path.as_deref(), None)})
    }).await
}

pub async fn folder(State(state): State<App>) -> Json<Value> {
    blocking(move || state.radar_settings.lock().unwrap_or_else(std::sync::PoisonError::into_inner).folder_info()).await
}

#[derive(Deserialize)]
pub struct FolderRequest {
    #[serde(default)]
    path: String,
}

#[derive(Deserialize)]
pub struct PruneRequest {
    #[serde(default)]
    keep: i64,
}

async fn setting(operation: impl FnOnce() -> Result<Value, String> + Send + 'static) -> Response {
    match tokio::task::spawn_blocking(operation).await {
        Ok(Ok(value)) => Json(value).into_response(),
        Ok(Err(message)) => (StatusCode::BAD_REQUEST, Json(json!({"detail": message}))).into_response(),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

pub async fn set_folder(State(state): State<App>, Json(request): Json<FolderRequest>) -> Response {
    setting(move || state.radar_settings.lock().unwrap_or_else(std::sync::PoisonError::into_inner).set_folder(&state.state_directory, &request.path)).await
}

pub async fn set_prune(State(state): State<App>, Json(request): Json<PruneRequest>) -> Response {
    setting(move || state.radar_settings.lock().unwrap_or_else(std::sync::PoisonError::into_inner).set_prune(&state.state_directory, request.keep)).await
}

pub async fn open_folder(State(state): State<App>) -> Response {
    let path = state.radar_settings.lock().unwrap_or_else(std::sync::PoisonError::into_inner).folder_info()["folder"].as_str().map(PathBuf::from);
    let Some(path) = path.filter(|path| path.is_dir()) else {
        return (StatusCode::NOT_FOUND, Json(json!({"detail": "screenshot folder not found"}))).into_response();
    };
    #[cfg(windows)]
    match std::process::Command::new("explorer.exe").arg(&path).spawn() {
        Ok(_) => Json(json!({"ok": true, "folder": path})).into_response(),
        Err(error) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({"detail": error.to_string()}))).into_response(),
    }
    #[cfg(not(windows))]
    return (StatusCode::NOT_IMPLEMENTED, Json(json!({"detail": "Windows is required"}))).into_response();
}
