use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::{Duration, SystemTime};

use axum::extract::State;
use axum::Json;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha1::{Digest, Sha1};

use dact_native::game_paths::{read_json, save_json};
use crate::{blocking, App};

const INTERVAL: f64 = 86400.0;
static CLIENT: LazyLock<reqwest::blocking::Client> = LazyLock::new(|| reqwest::blocking::Client::builder().timeout(Duration::from_secs(15)).user_agent("tarkov-price-overlay").build().expect("HTTP client"));

#[derive(Deserialize, Serialize)]
#[serde(default)]
struct Saved {
    anon_id: String,
    sent: BTreeSet<String>,
    last_send: f64,
    last_result: Value,
    closed: Option<f64>,
    fail_n: u32,
    retry_at: f64,
}

impl Default for Saved {
    fn default() -> Self {
        Self { anon_id: uuid::Uuid::new_v4().to_string(), sent: BTreeSet::new(), last_send: 0.0, last_result: Value::Null, closed: None, fail_n: 0, retry_at: 0.0 }
    }
}

pub struct Share {
    path: PathBuf,
    state: Saved,
}

impl Share {
    pub fn load(directory: &Path) -> Self {
        let path = directory.join("map_share.json");
        let mut state: Saved = read_json(&path).ok().and_then(|value| serde_json::from_value(value).ok()).unwrap_or_default();
        if state.anon_id.is_empty() {
            state.anon_id = uuid::Uuid::new_v4().to_string();
        }
        Self { path, state }
    }

    fn persist(&self) {
        if let Err(error) = save_json(&self.path, &self.state) {
            eprintln!("[mapshare] {error}");
        }
    }

    fn anon_id(&self) -> &str {
        self.persist();
        &self.state.anon_id
    }

    fn preview(&self, lines: BTreeSet<String>) -> Value {
        self.persist();
        let new: Vec<_> = lines.iter().filter(|line| !self.state.sent.contains(&hash(line))).collect();
        let mut maps = BTreeMap::<&str, usize>::new();
        for line in &new {
            *maps.entry(line.split_once('|').map(|(map, _)| map).unwrap_or("?")).or_default() += 1;
        }
        json!({"anon_id": self.state.anon_id, "total": lines.len(), "new": new.len(), "maps": maps, "sample": new.into_iter().take(5).collect::<Vec<_>>(), "last_send": self.state.last_send, "last_result": self.state.last_result, "closed": self.state.closed.is_some()})
    }

    fn send(&mut self, app: &App, force: bool) -> Value {
        let now = chrono::Utc::now().timestamp_millis() as f64 / 1000.0;
        if !force && now - self.state.last_send < INTERVAL {
            return json!({"ok": true, "skipped": "interval", "sent": 0});
        }
        if !force && now < self.state.retry_at {
            return json!({"ok": true, "skipped": "backoff", "sent": 0});
        }
        let url = url();
        let mut reopened = false;
        if self.state.closed.is_some() && !force {
            let status = url.join("/status").ok().map(|url| http(CLIENT.get(url)));
            if status.is_some_and(|(code, value)| code == 200 && value["closed"] == false) {
                self.state.closed = None;
                reopened = true;
            } else {
                self.state.last_send = now;
                self.persist();
                return json!({"ok": true, "skipped": "closed", "sent": 0, "closed": true});
            }
        }
        let new: Vec<_> = lines(app).into_iter().filter(|line| !self.state.sent.contains(&hash(line))).take(5000).collect();
        let mut result = if new.is_empty() {
            self.state.last_send = now;
            self.state.last_result = json!({"at": now, "ok": true, "sent": 0});
            json!({"ok": true, "sent": 0})
        } else {
            let (version, proof) = {
                let identity = app.identity.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                (identity.ver.clone(), if identity.anon == self.state.anon_id { identity.bp_anon.clone() } else { String::new() })
            };
            let (code, response) = http(CLIENT.post(url).json(&json!({"v": 2, "id": self.state.anon_id, "shots": new, "ver": version, "bp": proof})));
            let ok = code == 200 && response["ok"] == true;
            if ok && response["closed"] == true {
                let first = self.state.closed.is_none();
                self.state.closed.get_or_insert(now);
                self.state.last_send = now;
                self.state.last_result = json!({"at": now, "ok": true, "sent": 0, "closed": true});
                self.persist();
                let mut result = json!({"ok": true, "sent": 0, "closed": true});
                if first {
                    result["closed_new"] = json!(true);
                }
                return result;
            }
            let mut result = json!({"ok": ok, "sent": if ok { new.len() } else { 0 }});
            if ok {
                self.state.closed = None;
                self.state.fail_n = 0;
                self.state.retry_at = 0.0;
                self.state.sent.extend(new.iter().map(|line| hash(line)));
                self.state.last_send = now;
            } else {
                self.state.fail_n = self.state.fail_n.saturating_add(1);
                self.state.retry_at = now + (3600.0 * 2.0_f64.powi(self.state.fail_n.saturating_sub(1).min(5) as i32)).min(INTERVAL);
                result["error"] = response.get("error").cloned().unwrap_or_else(|| json!(code));
            }
            self.state.last_result = result.clone();
            self.state.last_result["at"] = json!(now);
            result
        };
        self.persist();
        if reopened {
            result["reopened"] = json!(true);
        }
        result
    }

    fn forget(&mut self) -> Value {
        let mut url = url();
        url.query_pairs_mut().append_pair("id", &self.state.anon_id);
        let (status, response) = http(CLIENT.delete(url));
        if status != 200 || response["ok"] != true {
            return json!({"ok": false, "error": response.get("error").cloned().unwrap_or_else(|| json!(status))});
        }
        self.state = Saved::default();
        self.persist();
        json!({"ok": true, "deleted": response["deleted"].as_u64().unwrap_or(0)})
    }
}

fn hash(line: &str) -> String {
    format!("{:x}", Sha1::digest(line.as_bytes()))[..16].to_owned()
}

fn url() -> reqwest::Url {
    std::env::var("TPO_MAPSHARE_URL").ok().and_then(|url| reqwest::Url::parse(&url).ok()).unwrap_or_else(|| reqwest::Url::parse("https://aquapado-mapshare.aquapado.workers.dev/mapshare").unwrap())
}

fn http(request: reqwest::blocking::RequestBuilder) -> (u16, Value) {
    match request.send() {
        Ok(response) => (response.status().as_u16(), response.json().unwrap_or_default()),
        Err(error) => (0, json!({"error": error.to_string()})),
    }
}

fn lines(app: &App) -> BTreeSet<String> {
    let Some(folder) = dact_native::game_paths::screenshots_dir() else {
        return BTreeSet::new();
    };
    let install = dact_native::game_paths::detect_install();
    let folders = install.as_deref().map(dact_native::game_paths::list_log_folders).unwrap_or_default();
    let timeline = app.raid_logs.lock().unwrap_or_else(std::sync::PoisonError::into_inner).timeline(&folders, true);
    let ends = timeline.ends();
    let Ok(shots) = folder.read_dir() else {
        return BTreeSet::new();
    };
    shots.flatten().filter_map(|entry| {
        let path = entry.path();
        if !path.extension().and_then(|extension| extension.to_str()).is_some_and(|extension| matches!(extension.to_ascii_lowercase().as_str(), "png" | "bmp" | "jpg" | "jpeg")) {
            return None;
        }
        let name = path.file_name()?.to_str()?;
        let pose = dact_native::screenshots::parse(name)?;
        if [pose.qx, pose.qy, pose.qz, pose.qw].into_iter().zip([0.41849, 0.37487, -0.19514, 0.80390]).all(|(value, expected)| (value - expected).abs() < 1e-4) {
            return None;
        }
        let ts = entry.metadata().ok()?.modified().ok()?.duration_since(SystemTime::UNIX_EPOCH).ok()?.as_secs_f64();
        let load = timeline.map_at(ts, &ends)?;
        Some(format!("{}|{}", load.preset, dact_native::screenshots::coordinates(name)?))
    }).collect()
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub struct SendRequest {
    force: bool,
}

pub async fn anon(State(app): State<App>) -> Json<Value> {
    Json(json!({"anon_id": app.map_share.lock().unwrap_or_else(std::sync::PoisonError::into_inner).anon_id()}))
}

pub async fn preview(State(app): State<App>) -> Json<Value> {
    blocking(move || app.map_share.lock().unwrap_or_else(std::sync::PoisonError::into_inner).preview(lines(&app))).await
}

pub async fn send(State(app): State<App>, Json(request): Json<SendRequest>) -> Json<Value> {
    blocking(move || app.map_share.lock().unwrap_or_else(std::sync::PoisonError::into_inner).send(&app, request.force)).await
}

pub async fn forget(State(app): State<App>) -> Json<Value> {
    blocking(move || app.map_share.lock().unwrap_or_else(std::sync::PoisonError::into_inner).forget()).await
}
