mod catalog;
mod lookup;
mod traders;
mod upstream;

use std::collections::HashMap;
use std::net::{Ipv4Addr, SocketAddrV4};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::extract::{Query, Request, State};
use axum::http::header::{ACCESS_CONTROL_ALLOW_HEADERS, ACCESS_CONTROL_ALLOW_METHODS, ACCESS_CONTROL_ALLOW_ORIGIN, HOST, ORIGIN, VARY};
use axum::http::{HeaderName, HeaderValue, Method, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use catalog::{CatalogKey, Catalogs};
use lookup::{CaptureRequest, Lookup};
use serde::Deserialize;
use serde_json::{json, Map, Value};

#[derive(Clone)]
struct App {
    catalogs: Arc<Catalogs>,
    lookup: Arc<Lookup>,
    assets: Arc<PathBuf>,
    ammo: Arc<Mutex<AmmoCache>>,
    resets: Arc<Mutex<traders::Resets>>,
}

type AmmoCache = HashMap<&'static str, (Instant, Value)>;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let port = std::env::var("TPO_ENGINE_PORT").ok().and_then(|value| value.parse::<u16>().ok()).filter(|&value| value >= 1024).unwrap_or(18766);
    let catalog_dir = std::env::var_os("TPO_CATALOG_DIR").map(PathBuf::from).unwrap_or_else(|| state_dir().join("catalog"));
    let assets = std::env::var_os("DACT_NATIVE_MODELS").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("models"));
    let listener = tokio::net::TcpListener::bind(SocketAddrV4::new(Ipv4Addr::LOCALHOST, port)).await?;
    println!("[startup] listening on http://{}", listener.local_addr()?);
    axum::serve(listener, routes(catalog_dir, assets)).await?;
    Ok(())
}

fn state_dir() -> PathBuf {
    std::env::var_os("LOCALAPPDATA").map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share"))).unwrap_or_else(std::env::temp_dir).join("TarkovPriceOverlay")
}

fn routes(catalog_dir: PathBuf, assets: PathBuf) -> Router {
    let state = App { catalogs: Arc::new(Catalogs::new(catalog_dir)), lookup: Arc::new(Lookup::new()), assets: Arc::new(assets), ammo: Arc::default(), resets: Arc::default() };
    Router::new()
        .route("/health", get(health))
        .route("/catalog/active", post(catalog_active))
        .route("/catalog/status", get(catalog_status))
        .route("/hideout/stations", get(stations))
        .route("/ammo", get(ammo))
        .route("/prices", post(prices))
        .route("/traders/resets", get(trader_resets))
        .route("/lookup", post(lookup))
        .with_state(state)
        .layer(middleware::from_fn(local_access))
}

async fn health() -> Json<Value> {
    Json(json!({"status": "ok", "app": "tarkov-price-overlay", "features": []}))
}

#[derive(Deserialize)]
struct CatalogQuery {
    #[serde(default = "default_lang")]
    lang: String,
    #[serde(default = "default_mode")]
    game_mode: String,
}

fn default_lang() -> String {
    "ko".to_owned()
}

fn default_mode() -> String {
    "regular".to_owned()
}

async fn catalog_active(State(state): State<App>, Json(query): Json<CatalogQuery>) -> Json<Value> {
    let key = CatalogKey::new(&query.lang, &query.game_mode);
    tokio::task::spawn_blocking(move || state.catalogs.refresh(key));
    Json(json!({"ok": true}))
}

async fn catalog_status(State(state): State<App>) -> Json<Value> {
    Json(state.catalogs.status())
}

#[derive(Deserialize, Default)]
struct DataQuery {
    #[serde(default)]
    lang: String,
    #[serde(default)]
    game_mode: String,
}

async fn stations(State(state): State<App>, Query(query): Query<DataQuery>) -> Json<Value> {
    let key = CatalogKey::new(if query.lang.is_empty() { "en" } else { &query.lang }, &query.game_mode);
    blocking(move || state.catalogs.load(key).map(|catalog| catalog.stations()).unwrap_or_else(|| json!([]))).await
}

async fn ammo(State(state): State<App>, Query(query): Query<DataQuery>) -> Json<Value> {
    let lang = match query.lang.as_str() { "ru" => "ru", "ko" => "ko", "zh" => "zh", _ => "en" };
    blocking(move || {
        let mut cache = state.ammo.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some((expires, value)) = cache.get(lang) {
            if Instant::now() < *expires {
                return value.clone();
            }
        }
        let (value, seconds) = match upstream::ammo(lang) {
            Ok(value) => (value, 600),
            Err(error) => {
                eprintln!("[ammo] {error}");
                (cache.get(lang).map(|(_, value)| value.clone()).unwrap_or_else(|| json!({"calibers": {}})), 30)
            }
        };
        cache.insert(lang, (Instant::now() + Duration::from_secs(seconds), value.clone()));
        value
    }).await
}

async fn trader_resets(State(state): State<App>, Query(query): Query<traders::Query>) -> Json<Value> {
    blocking(move || state.resets.lock().unwrap_or_else(std::sync::PoisonError::into_inner).get(query)).await
}

#[derive(Deserialize)]
struct PricesRequest {
    #[serde(flatten)]
    catalog: CatalogQuery,
    ids: Vec<String>,
}

async fn prices(State(state): State<App>, Json(req): Json<PricesRequest>) -> Json<Value> {
    let key = CatalogKey::new(&req.catalog.lang, &req.catalog.game_mode);
    blocking(move || {
        let Some(catalog) = state.catalogs.load(key) else {
            return json!({"prices": {}, "catalog_ready": false});
        };
        let prices: Map<String, Value> = req.ids.into_iter().take(200).filter_map(|id| {
            let entry = catalog.entry_by_id(&id)?;
            let trader = entry["sell_for"].as_array().into_iter().flatten().filter_map(|offer| offer["price"].as_i64()).max().filter(|&price| price > 0);
            Some((id, json!({"name": entry["name"], "flea": entry["flea"], "low": entry["flea_last_low"], "trader": trader})))
        }).collect();
        json!({"prices": prices, "catalog_ready": true})
    }).await
}

async fn lookup(State(state): State<App>, Json(req): Json<CaptureRequest>) -> Response {
    match tokio::task::spawn_blocking(move || state.lookup.get(req, &state.catalogs, &state.assets)).await {
        Ok(Ok(response)) => Json(response).into_response(),
        Ok(Err(error)) => {
            eprintln!("[lookup] {error}");
            (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({"detail": "lookup_failed"}))).into_response()
        }
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

async fn blocking(operation: impl FnOnce() -> Value + Send + 'static) -> Json<Value> {
    Json(tokio::task::spawn_blocking(operation).await.unwrap_or(Value::Null))
}

async fn local_access(request: Request, next: Next) -> Response {
    let allowed_host = request.headers().get(HOST).is_none_or(|value| {
        value.to_str().ok().and_then(|host| host.parse::<axum::http::uri::Authority>().ok()).is_some_and(|authority| matches!(authority.host().to_ascii_lowercase().as_str(), "127.0.0.1" | "localhost" | "[::1]" | "::1"))
    });
    if !allowed_host {
        return (StatusCode::BAD_REQUEST, "bad host").into_response();
    }
    let origin = request.headers().get(ORIGIN).cloned();
    let official_site = request.uri().path() == "/health" && origin.as_ref().and_then(|origin| origin.to_str().ok()).is_some_and(|origin| matches!(origin, "https://tarkov.aquapado.com" | "http://127.0.0.1:8099" | "http://localhost:8099"));
    let app_origin = origin.as_ref().and_then(|origin| origin.to_str().ok()).is_some_and(is_app_origin);
    let allowed = app_origin || official_site;
    let preflight = request.method() == Method::OPTIONS;
    if origin.is_some() && (!app_origin && request.method() == Method::POST || !allowed && preflight) {
        return (StatusCode::FORBIDDEN, Json(json!({"detail": "forbidden_origin"}))).into_response();
    }
    let mut response = if preflight { StatusCode::NO_CONTENT.into_response() } else { next.run(request).await };
    if let Some(origin) = origin.filter(|_| allowed) {
        response.headers_mut().insert(ACCESS_CONTROL_ALLOW_ORIGIN, origin);
        response.headers_mut().insert(ACCESS_CONTROL_ALLOW_METHODS, HeaderValue::from_static("GET, POST, OPTIONS"));
        response.headers_mut().insert(ACCESS_CONTROL_ALLOW_HEADERS, HeaderValue::from_static("*"));
        response.headers_mut().append(VARY, HeaderValue::from_static("Origin"));
        if official_site {
            response.headers_mut().insert(HeaderName::from_static("access-control-allow-private-network"), HeaderValue::from_static("true"));
        }
    }
    response
}

fn is_app_origin(origin: &str) -> bool {
    if origin == "tauri://localhost" {
        return true;
    }
    let Some(host) = origin.strip_prefix("https://").or_else(|| origin.strip_prefix("http://")) else {
        return false;
    };
    let (name, port) = host.split_once(':').map_or((host, None), |(name, port)| (name, Some(port)));
    matches!(name, "tauri.localhost" | "localhost") && port.is_none_or(|port| !port.is_empty() && port.bytes().all(|byte| byte.is_ascii_digit()))
}

#[cfg(test)]
mod tests;
