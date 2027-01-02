mod auto_shot;
mod backup;
mod catalog;
mod documents;
mod guide;
mod lookup;
mod loot;
mod map_image;
mod map_features;
mod map_share;
mod maps;
mod local_setup;
mod progress;
mod quest_import;
mod quests;
mod radar;
mod raid_logs;
mod reference;
mod repeatable;
mod story;
mod traders;
mod upstream;

use std::collections::HashMap;
use std::net::{Ipv4Addr, SocketAddrV4};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::extract::{DefaultBodyLimit, Query, Request, State};
use axum::http::header::{ACCESS_CONTROL_ALLOW_HEADERS, ACCESS_CONTROL_ALLOW_METHODS, ACCESS_CONTROL_ALLOW_ORIGIN, HOST, ORIGIN, VARY};
use axum::http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use catalog::{CatalogKey, Catalogs};
use dact_native::quest_tracker::Tracker;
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
    quests: Arc<Mutex<Tracker>>,
    radar_settings: Arc<Mutex<dact_native::radar_settings::Settings>>,
    state_directory: Arc<PathBuf>,
    backup: Arc<Mutex<backup::Backup>>,
    identity: Arc<Mutex<Identity>>,
    site_counts: Arc<Mutex<HashMap<&'static str, u64>>>,
    progress: Arc<Mutex<progress::Settings>>,
    repeatable: Arc<Mutex<repeatable::Store>>,
    story: Arc<Mutex<story::Story>>,
    auto_shot: Arc<Mutex<auto_shot::Controller>>,
    raid_logs: Arc<Mutex<raid_logs::Logs>>,
    documents: Arc<documents::Documents>,
    map_features: Arc<map_features::Cache>,
    radar: Arc<Mutex<radar::Radar>>,
    map_share: Arc<Mutex<map_share::Share>>,
}

type HttpError = (StatusCode, Json<Value>);
type HttpResult = Result<Json<Value>, HttpError>;

fn error(status: StatusCode, detail: impl Into<String>) -> HttpError {
    (status, Json(json!({"detail": detail.into()})))
}

impl App {
    fn count_site(&self, headers: &HeaderMap, key: &'static str) {
        if headers.get(ORIGIN).is_some_and(|origin| origin == "https://tarkov.aquapado.com") {
            *self.site_counts.lock().unwrap_or_else(std::sync::PoisonError::into_inner).entry(key).or_default() += 1;
        }
    }

    fn take_site_counts(&self, headers: &HeaderMap) -> Option<Value> {
        if headers.get(ORIGIN).is_some_and(|origin| origin.to_str().ok().is_none_or(|origin| is_site_origin(origin) || !is_app_origin(origin))) {
            return None;
        }
        let mut counts = self.site_counts.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        (!counts.is_empty()).then(|| json!(std::mem::take(&mut *counts)))
    }
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Identity {
    iid: String,
    ver: String,
    bp: String,
    anon: String,
    bp_anon: String,
}

impl Identity {
    fn bounded(mut self) -> Self {
        for value in [&mut self.iid, &mut self.ver, &mut self.bp, &mut self.anon, &mut self.bp_anon] {
            *value = value.chars().take(64).collect();
        }
        self
    }
}

type AmmoCache = HashMap<&'static str, (Instant, Value)>;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    #[cfg(windows)]
    if std::env::var("TPO_NORMAL_PRIORITY").as_deref() != Ok("1") {
        use windows_sys::Win32::System::Threading::{GetCurrentProcess, SetPriorityClass, BELOW_NORMAL_PRIORITY_CLASS};
        unsafe { SetPriorityClass(GetCurrentProcess(), BELOW_NORMAL_PRIORITY_CLASS) };
    }
    let port = std::env::var("TPO_ENGINE_PORT").ok().and_then(|value| value.parse::<u16>().ok()).filter(|&value| value >= 1024).unwrap_or(18766);
    let catalog_dir = std::env::var_os("TPO_CATALOG_DIR").map(PathBuf::from).unwrap_or_else(|| state_dir().join("catalog"));
    let assets = std::env::var_os("DACT_NATIVE_MODELS").map(PathBuf::from).or_else(|| std::env::current_exe().ok().and_then(|path| path.parent().map(|directory| directory.join("native"))).filter(|directory| directory.is_dir())).unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("models"));
    let listener = match tokio::net::TcpListener::bind(SocketAddrV4::new(Ipv4Addr::LOCALHOST, port)).await {
        Ok(listener) => listener,
        Err(error) => {
            eprintln!("ERROR: [Errno {}] bind", error.raw_os_error().unwrap_or_default());
            return Err(error.into());
        }
    };
    println!("[startup] listening on http://{}", listener.local_addr()?);
    let tracker = Arc::new(Mutex::new(Tracker::new(&dact_native::game_paths::state_dir())));
    let watcher = Arc::clone(&tracker);
    std::thread::spawn(move || loop {
        if let Err(error) = watcher.lock().unwrap_or_else(std::sync::PoisonError::into_inner).scan() {
            eprintln!("[quest] {error}");
        }
        std::thread::sleep(Duration::from_millis(2500));
    });
    let app = app_state(catalog_dir, assets, state_dir(), tracker);
    let guide_directory = app.state_directory.clone();
    std::thread::spawn(move || guide::refresh(&guide_directory));
    let catalogs = app.catalogs.clone();
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_secs(60));
        catalogs.refresh_active();
    });
    let shots = app.clone();
    std::thread::spawn(move || {
        shots.auto_shot.lock().unwrap_or_else(std::sync::PoisonError::into_inner).initialize();
        loop {
            std::thread::sleep(Duration::from_millis(40));
            shots.auto_shot.lock().unwrap_or_else(std::sync::PoisonError::into_inner).tick(|| {
                let install = shots.quests.lock().unwrap_or_else(std::sync::PoisonError::into_inner).effective_install();
                shots.raid_logs.lock().unwrap_or_else(std::sync::PoisonError::into_inner).screenshot_phase(install.as_deref(), chrono::Utc::now().timestamp())
            });
        }
    });
    axum::serve(listener, router(app)).await?;
    Ok(())
}

fn state_dir() -> PathBuf {
    dact_native::game_paths::state_dir()
}

#[cfg(test)]
fn routes(catalog_dir: PathBuf, assets: PathBuf, state_directory: PathBuf, tracker: Arc<Mutex<Tracker>>) -> Router {
    router(app_state(catalog_dir, assets, state_directory, tracker))
}

fn app_state(catalog_dir: PathBuf, assets: PathBuf, state_directory: PathBuf, tracker: Arc<Mutex<Tracker>>) -> App {
    let radar_settings = dact_native::radar_settings::Settings::load(&state_directory);
    let progress = progress::Settings::load(&state_directory);
    let story = story::Story::load(&state_directory);
    let auto_shot = auto_shot::Controller::load(&state_directory);
    let documents = documents::Documents::new(&state_directory, &assets);
    let map_share = map_share::Share::load(&state_directory);
    let repeatable = Arc::new(Mutex::new(repeatable::Store::load(&state_directory)));
    App { catalogs: Arc::new(Catalogs::new(catalog_dir)), lookup: Arc::new(Lookup::new(&state_directory)), assets: Arc::new(assets), ammo: Arc::default(), resets: Arc::default(), quests: tracker, radar_settings: Arc::new(Mutex::new(radar_settings)), state_directory: Arc::new(state_directory), backup: Arc::default(), identity: Arc::default(), site_counts: Arc::default(), progress: Arc::new(Mutex::new(progress)), repeatable, story: Arc::new(Mutex::new(story)), auto_shot: Arc::new(Mutex::new(auto_shot)), raid_logs: Arc::default(), documents: Arc::new(documents), map_features: Arc::default(), radar: Arc::default(), map_share: Arc::new(Mutex::new(map_share)) }
}

fn router(state: App) -> Router {
    Router::new()
        .route("/health", get(health))
        .route("/catalog/active", post(catalog_active))
        .route("/catalog/status", get(catalog_status))
        .route("/hideout/stations", get(stations))
        .route("/ammo", get(ammo))
        .route("/prices", post(prices))
        .route("/traders/resets", get(trader_resets))
        .route("/lookup", post(lookup))
        .route("/autoscan/peek", post(autoscan_peek))
        .route("/autoscan/status", get(autoscan_status))
        .route("/quests/status", get(quests::status))
        .route("/quests/path", post(quests::set_path))
        .route("/quests/enabled", post(quests::set_enabled))
        .route("/quests/reset", post(quests::reset))
        .route("/quests/import-screenshot", post(quest_import::import).layer(DefaultBodyLimit::max(16 * 1024 * 1024)))
        .route("/diagnostics", get(local_setup::diagnostics))
        .route("/debug/screen", get(local_setup::screen))
        .route("/diag/env", get(local_setup::environment))
        .route("/diag/setup", get(local_setup::setup))
        .route("/radar/folder", get(local_setup::folder).post(local_setup::set_folder))
        .route("/radar/folder/open", post(local_setup::open_folder))
        .route("/radar/prune", post(local_setup::set_prune))
        .route("/radar/mapimg", get(map_image::get))
        .route("/radar/map", get(map_features::get))
        .route("/radar", get(radar::get))
        .route("/radar/keylocks", get(radar::locks))
        .route("/radar/keyspawns", get(radar::key_spawns))
        .route("/radar/partyquests/mine", get(radar::party_mine))
        .route("/radar/partyquests", post(radar::party_recommend))
        .route("/quests/candidates", get(radar::candidates))
        .route("/quests/repeatable", get(repeatable::get).post(repeatable::edit))
        .route("/reference/index", get(reference::index))
        .route("/reference/entry", get(reference::entry))
        .route("/reference/raid", get(reference::raid))
        .route("/mapshare/preview", get(map_share::preview))
        .route("/mapshare/anon", get(map_share::anon))
        .route("/mapshare/send", post(map_share::send))
        .route("/mapshare/forget", post(map_share::forget))
        .route("/loot/search", get(loot::get))
        .route("/radar/auto_shot", get(auto_shot::status).post(auto_shot::enable))
        .route("/radar/auto_shot/keys", axum::routing::put(auto_shot::keys))
        .route("/sync/hideout", post(progress::sync))
        .route("/progress", get(progress::get))
        .route("/progress/promo", post(progress::promo))
        .route("/progress/story", post(progress::story))
        .route("/quests/manual-started", post(progress::manual_started))
        .route("/app/ident", post(app_ident))
        .route("/backup/export", get(backup::export))
        .route("/backup/import", post(backup::import))
        .route("/backup/import/status", get(backup::import_status))
        .route("/backup/snapshot", post(backup::snapshot))
        .route("/backup/pending", get(backup::pending))
        .route("/backup/pending/resolve", post(backup::resolve))
        .route("/site/id", get(site_id))
        .with_state(state)
        .layer(middleware::from_fn(local_access))
}

async fn health(State(app): State<App>, headers: HeaderMap) -> Json<Value> {
    app.count_site(&headers, "syh");
    let mut result = json!({"status": "ok", "app": "tarkov-price-overlay", "features": ["story_progress"]});
    if headers.get(ORIGIN).and_then(|origin| origin.to_str().ok()).is_some_and(is_site_origin) {
        let identity = app.identity.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        result["iid"] = json!(identity.iid);
        result["ver"] = json!(identity.ver);
        result["bp"] = json!(identity.bp);
    }
    Json(result)
}

async fn app_ident(State(app): State<App>, Json(identity): Json<Identity>) -> Json<Value> {
    *app.identity.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = identity.bounded();
    Json(json!({"ok": true}))
}

async fn site_id() -> HttpError {
    error(StatusCode::NOT_FOUND, "Not Found")
}

async fn autoscan_peek(Json(request): Json<dact_native::autoscan::PeekRequest>) -> Json<Value> {
    blocking(move || dact_native::autoscan::peek(request)).await
}

async fn autoscan_status(State(state): State<App>) -> Json<Value> {
    Json(json!({"tooltip_off": state.lookup.tooltip_off()}))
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

async fn lookup(State(state): State<App>, headers: HeaderMap, Json(mut req): Json<CaptureRequest>) -> Response {
    match tokio::task::spawn_blocking(move || {
        let install = state.quests.lock().unwrap_or_else(std::sync::PoisonError::into_inner).effective_install();
        let folders = install.as_deref().map(dact_native::game_paths::list_log_folders).unwrap_or_default();
        let live_mode = folders.last().and_then(|folder| state.radar.lock().unwrap_or_else(std::sync::PoisonError::into_inner).live_mode(folder)).map(|mode| documents::mode(mode.key()));
        let followed_from = live_mode.and_then(|mode| req.follow_mode(mode, &state.catalogs));
        let mode = req.quest_mode();
        let lang = req.language().to_owned();
        let mut response = state.lookup.get(req, &state.catalogs, &state.assets)?;
        let enrich_start = std::time::Instant::now();
        quests::enrich(&mut response, mode, &state);
        repeatable::enrich(&state, &mut response);
        guide::enrich(&state.state_directory, &mut response, &lang);
        response["live_game_mode"] = json!(live_mode);
        response["mode_followed_from"] = json!(followed_from);
        response["game_updated_hours"] = json!(story::game_update_hours(&folders, chrono::Utc::now().timestamp()));
        if let Some(counts) = state.take_site_counts(&headers) {
            response["site"] = counts;
        }
        if response["timing"].is_object() {
            response["timing"]["e"] = json!(enrich_start.elapsed().as_millis());
        }
        Ok::<_, String>(response)
    }).await {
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
    let site_origin = origin.as_ref().and_then(|origin| origin.to_str().ok()).is_some_and(is_site_origin);
    let app_origin = origin.as_ref().and_then(|origin| origin.to_str().ok()).is_some_and(is_app_origin) && !site_origin;
    let path = request.uri().path();
    let site_only = matches!(path, "/backup/export" | "/backup/import" | "/backup/import/status" | "/site/id");
    let site_shared = matches!(path, "/health" | "/progress" | "/progress/promo" | "/progress/story");
    let app_only = matches!(path, "/backup/snapshot" | "/backup/pending" | "/backup/pending/resolve" | "/app/ident" | "/mapshare/anon" | "/quests/manual-started" | "/quests/candidates" | "/quests/repeatable" | "/reference/index" | "/reference/entry" | "/reference/raid");
    let allowed = (site_only || site_shared) && site_origin || !site_only && app_origin;
    let preflight = request.method() == Method::OPTIONS;
    let mutation = !matches!(*request.method(), Method::GET | Method::HEAD | Method::OPTIONS);
    if site_only && !site_origin || origin.is_some() && !allowed && (mutation || preflight || app_only) {
        return (StatusCode::FORBIDDEN, Json(json!({"detail": "forbidden_origin"}))).into_response();
    }
    let mut response = if preflight { StatusCode::NO_CONTENT.into_response() } else { next.run(request).await };
    if let Some(origin) = origin.filter(|_| allowed) {
        response.headers_mut().insert(ACCESS_CONTROL_ALLOW_ORIGIN, origin);
        response.headers_mut().insert(ACCESS_CONTROL_ALLOW_METHODS, HeaderValue::from_static("GET, POST, PUT, OPTIONS"));
        response.headers_mut().insert(ACCESS_CONTROL_ALLOW_HEADERS, HeaderValue::from_static("*"));
        response.headers_mut().append(VARY, HeaderValue::from_static("Origin"));
        if site_origin {
            response.headers_mut().insert(HeaderName::from_static("access-control-allow-private-network"), HeaderValue::from_static("true"));
        }
    }
    response
}

fn is_site_origin(origin: &str) -> bool {
    matches!(origin, "https://tarkov.aquapado.com" | "http://127.0.0.1:8099" | "http://localhost:8099")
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
