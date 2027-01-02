use crate::{
    calculations::{read, write},
    identity, telemetry,
};
use gloo_timers::{
    callback::{Interval, Timeout},
    future::TimeoutFuture,
};
use js_sys::{Array, Function, Object, Reflect, Uint8Array};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    rc::Rc,
};
use wasm_bindgen::{prelude::*, JsCast};
use wasm_bindgen_futures::{spawn_local, JsFuture};
use web_sys::{AbortController, CryptoKey, RequestInit, Response, SubtleCrypto};

#[wasm_bindgen]
pub async fn compress_feedback_image(blob: web_sys::Blob) -> Result<String, JsValue> {
    let url = web_sys::Url::create_object_url_with_blob(&blob)?;
    let result = async {
        let image = web_sys::HtmlImageElement::new()?;
        image.set_src(&url);
        JsFuture::from(image.decode()).await?;
        let width = image.natural_width() as f64;
        let height = image.natural_height() as f64;
        let scale = (1280.0 / width.max(height)).min(1.0);
        let width = (width * scale).round().max(1.0);
        let height = (height * scale).round().max(1.0);
        let canvas: web_sys::HtmlCanvasElement = window()?
            .document()
            .ok_or_else(|| error("Browser document unavailable"))?
            .create_element("canvas")?
            .dyn_into()?;
        canvas.set_width(width as u32);
        canvas.set_height(height as u32);
        let context: web_sys::CanvasRenderingContext2d = canvas
            .get_context("2d")?
            .ok_or_else(|| error("No 2D context"))?
            .dyn_into()?;
        context
            .draw_image_with_html_image_element_and_dw_and_dh(&image, 0.0, 0.0, width, height)?;
        canvas.to_data_url_with_type_and_encoder_options("image/jpeg", &0.7.into())
    }
    .await;
    let _ = web_sys::Url::revoke_object_url(&url);
    result
}

fn error(message: &str) -> JsValue {
    js_sys::Error::new(message).into()
}

fn window() -> Result<web_sys::Window, JsValue> {
    web_sys::window().ok_or_else(|| error("Browser window unavailable"))
}

fn error_name(value: &JsValue) -> String {
    Reflect::get(value, &"name".into())
        .ok()
        .and_then(|name| name.as_string())
        .unwrap_or_default()
}

async fn request(url: &str, options: Option<&RequestInit>) -> Result<Response, JsValue> {
    let window = window()?;
    let pending = if let Some(options) = options {
        window.fetch_with_str_and_init(url, options)
    } else {
        window.fetch_with_str(url)
    };
    Ok(JsFuture::from(pending).await?.dyn_into::<Response>()?)
}

async fn response_json(response: Response) -> Result<JsValue, JsValue> {
    if !response.ok() {
        return Err(error(&format!("HTTP {}", response.status())));
    }
    JsFuture::from(response.json()?).await
}

fn json_options(method: &str, value: &Value) -> Result<RequestInit, JsValue> {
    let options = RequestInit::new();
    options.set_method(method);
    let headers = web_sys::Headers::new()?;
    headers.set("Content-Type", "application/json")?;
    options.set_headers_headers(&headers);
    let body = serde_json::to_string(value).map_err(|e| error(&e.to_string()))?;
    options.set_body(&body.into());
    Ok(options)
}

fn encode(value: &str) -> String {
    js_sys::encode_uri_component(value)
        .as_string()
        .unwrap_or_default()
}

const REPLIES_SEEN: &str = "tarkov.repliesSeen";

async fn sha256(crypto: &SubtleCrypto, text: &str) -> Result<Uint8Array, JsValue> {
    let result =
        JsFuture::from(crypto.digest_with_str_and_u8_array("SHA-256", text.as_bytes())?).await?;
    Ok(Uint8Array::new(&result))
}

fn decode_base64(window: &web_sys::Window, data: &str) -> Result<Vec<u8>, JsValue> {
    Ok(window
        .atob(data)?
        .encode_utf16()
        .map(|unit| unit as u8)
        .collect())
}

#[wasm_bindgen]
pub async fn open_dev_replies(list: JsValue) -> Result<JsValue, JsValue> {
    let list: Value = read(list)?;
    let Some(list) = list.as_array().filter(|list| !list.is_empty()) else {
        return write(&Vec::<Value>::new());
    };
    let window = window()?;
    let crypto = window.crypto()?.subtle();
    let iid = identity::ensure_install_id()?;
    let tag = sha256(&crypto, &format!("reply-id:{iid}"))
        .await?
        .to_vec()
        .iter()
        .take(8)
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    let mine: Vec<_> = list
        .iter()
        .filter(|reply| reply["t"] == tag && reply["i"].is_string() && reply["c"].is_string())
        .collect();
    if mine.is_empty() {
        return write(&Vec::<Value>::new());
    }
    let seen = crate::storage::local_json(REPLIES_SEEN);
    let key_data = sha256(&crypto, &format!("reply-key:{iid}")).await?;
    let usages = Array::of1(&"decrypt".into());
    let key: CryptoKey = JsFuture::from(crypto.import_key_with_str(
        "raw",
        key_data.as_ref(),
        "AES-GCM",
        false,
        usages.as_ref(),
    )?)
    .await?
    .dyn_into()?;
    let mut replies = Vec::new();
    for reply in mine {
        let n = crate::application_data::js_number(&reply["n"]);
        if seen
            .as_array()
            .is_some_and(|seen| seen.iter().any(|value| value.as_f64() == Some(n)))
        {
            continue;
        }
        let parsed = async {
            let iv = decode_base64(&window, reply["i"].as_str().unwrap_or_default())?;
            let ciphertext = decode_base64(&window, reply["c"].as_str().unwrap_or_default())?;
            let algorithm = Object::new();
            Reflect::set(&algorithm, &"name".into(), &"AES-GCM".into())?;
            Reflect::set(&algorithm, &"iv".into(), &Uint8Array::from(iv.as_slice()))?;
            let plain = JsFuture::from(crypto.decrypt_with_object_and_u8_array(
                &algorithm,
                &key,
                &ciphertext,
            )?)
            .await?;
            serde_json::from_slice::<Value>(&Uint8Array::new(&plain).to_vec())
                .map_err(|e| error(&e.to_string()))
        }
        .await;
        if let Ok(parsed) = parsed {
            if let Some(text) = parsed["text"].as_str().filter(|text| !text.is_empty()) {
                let at = crate::application_data::js_number(&parsed["at"]);
                let msg = parsed["msg"].as_str().unwrap_or_default();
                replies.push(json!({"n": n, "text": text, "at": if at.is_finite() && at != 0.0 { at } else { n }, "msg": msg}));
            }
        }
    }
    replies.sort_by(|a, b| {
        a["n"]
            .as_f64()
            .unwrap_or_default()
            .total_cmp(&b["n"].as_f64().unwrap_or_default())
    });
    write(&replies)
}

#[wasm_bindgen]
pub fn acknowledge_dev_reply(n: f64) {
    let mut seen = crate::storage::local_json(REPLIES_SEEN)
        .as_array()
        .cloned()
        .unwrap_or_default();
    seen.retain(|value| value.as_f64() != Some(n));
    seen.push(json!(n));
    if seen.len() > 50 {
        seen.drain(..seen.len() - 50);
    }
    crate::storage::local_write_json(REPLIES_SEEN, &json!(seen));
}

#[wasm_bindgen]
pub async fn system_json(
    engine: String,
    operation: String,
    args: JsValue,
) -> Result<JsValue, JsValue> {
    let args: Value = read(args)?;
    let string = |key: &str| args[key].as_str().unwrap_or_default();
    let (path, body) = match operation.as_str() {
        "clear_story" => ("/progress/story".into(), Some(json!({"v":1,"clear":true}))),
        "autoscan_status" => ("/autoscan/status".into(), None),
        "keylocks" => (
            format!(
                "/radar/keylocks?item_id={}&lang={}&game_mode={}",
                encode(string("item_id")),
                encode(string("lang")),
                encode(string("game_mode"))
            ),
            None,
        ),
        "keyspawns" => {
            let mut path = format!("/radar/keyspawns?item_id={}&lang={}&game_mode={}", encode(string("item_id")), encode(string("lang")), encode(string("game_mode")));
            if !string("map").is_empty() { path.push_str(&format!("&map={}", encode(string("map")))); }
            (path, None)
        },
        "party_mine" => (format!("/radar/partyquests/mine?game_mode={}", encode(string("game_mode"))), None),
        "party_recommend" => ("/radar/partyquests".into(), Some(args.clone())),
        "hideout_stations" => (
            format!("/hideout/stations?lang={}", encode(string("lang"))),
            None,
        ),
        "quests_status" => ("/quests/status".into(), None),
        "repeatable_list" => (format!("/quests/repeatable?game_mode={}&lang={}", encode(string("game_mode")), encode(string("lang"))), None),
        "repeatable_edit" => ("/quests/repeatable".into(), Some(args.clone())),
        "quests_enabled" => (
            "/quests/enabled".into(),
            Some(json!({"enabled":args["enabled"]})),
        ),
        "quests_path" => ("/quests/path".into(), Some(json!({"path":args["path"]}))),
        "quests_reset" => {
            let mut body = json!({"from_now":args["from_now"]});
            if let Some(mode) = args["game_mode"].as_str().filter(|mode| !mode.is_empty()) {
                body["game_mode"] = json!(mode);
            }
            ("/quests/reset".into(), Some(body))
        }
        "loot_search" => {
            let params = web_sys::UrlSearchParams::new()?;
            if let Some(ids) = args["ids"].as_array() {
                params.set(
                    "ids",
                    &ids.iter()
                        .filter_map(Value::as_str)
                        .collect::<Vec<_>>()
                        .join(","),
                );
            }
            if let Some(query) = args["query"].as_str() {
                params.set("q", query);
            }
            params.set("lang", string("lang"));
            if let Some(map) = args["map"].as_str().filter(|map| !map.is_empty()) {
                params.set("map", map);
            }
            let query = Reflect::get(params.as_ref(), &"toString".into())?
                .dyn_into::<Function>()?
                .call0(params.as_ref())?
                .as_string()
                .unwrap_or_default();
            (format!("/loot/search?{query}"), None)
        }
        "quest_candidates" => (
            format!(
                "/quests/candidates?game_mode={}&map={}&lang={}",
                encode(string("game_mode")),
                encode(string("map")),
                encode(if string("lang") == "zh" {
                    "en"
                } else {
                    string("lang")
                })
            ),
            None,
        ),
        _ => return Err(error("Unknown client operation")),
    };
    let options = body
        .as_ref()
        .map(|body| json_options("POST", body))
        .transpose()?;
    let response = request(&format!("{engine}{path}"), options.as_ref()).await?;
    response_json(response).await
}

#[wasm_bindgen]
pub async fn read_environment(engine: String) -> Result<JsValue, JsValue> {
    let (controller, _timer) = timed_abort(2000)?;
    let options = RequestInit::new();
    options.set_signal(Some(&controller.signal()));
    let response = request(&format!("{engine}/diag/env"), Some(&options)).await?;
    JsFuture::from(response.json()?).await
}

#[wasm_bindgen]
pub async fn load_radar(url: String) -> Result<JsValue, JsValue> {
    radar_json(&url, 15000).await
}

async fn radar_json(url: &str, timeout: u32) -> Result<JsValue, JsValue> {
    let (controller, _timer) = timed_abort(timeout)?;
    let options = RequestInit::new();
    options.set_signal(Some(&controller.signal()));
    response_json(request(url, Some(&options)).await?).await
}

thread_local! { static TRADER_NOTIFIED: RefCell<HashSet<String>> = RefCell::new(HashSet::new()); }

struct TraderState {
    engine: Function,
    language: String,
    mode: String,
    keys: String,
    lead: f64,
    on_rows: Function,
    on_alert: Function,
    tries: u32,
    active: bool,
    rows: Value,
    fetch_timer: Option<Timeout>,
    alert_timer: Option<Timeout>,
}

fn trader_tick(state: &Rc<RefCell<TraderState>>) -> Result<(), JsValue> {
    let (rows, lead, on_alert) = {
        let s = state.borrow();
        if !s.active {
            return Ok(());
        }
        (s.rows.clone(), s.lead, s.on_alert.clone())
    };
    let notified = TRADER_NOTIFIED.with(|ids| write(&*ids.borrow()))?;
    let plan = read::<Value>(crate::valuation::trader_plan_alerts(
        write(&rows)?,
        js_sys::Date::now() / 1000.0,
        lead,
        notified,
    )?)?;
    for row in plan["fire"].as_array().into_iter().flatten() {
        TRADER_NOTIFIED.with(|ids| {
            ids.borrow_mut().insert(format!(
                "{}:{}",
                row["key"].as_str().unwrap_or_default(),
                row["reset"].as_f64().unwrap_or_default()
            ));
        });
        telemetry::telemetry_count("rst", 1.0);
        let _ = on_alert.call1(&JsValue::UNDEFINED, &write(row)?);
    }
    let mut s = state.borrow_mut();
    if s.active {
        let weak = Rc::downgrade(state);
        s.alert_timer = plan["nextInSec"].as_f64().map(|delay| {
            Timeout::new(
                ((delay + 1.0) * 1000.0).min(u32::MAX as f64) as u32,
                move || {
                    if let Some(state) = weak.upgrade() {
                        let _ = trader_tick(&state);
                    }
                },
            )
        });
    }
    Ok(())
}

fn trader_fetch(state: &Rc<RefCell<TraderState>>, delay: u32) {
    let weak = Rc::downgrade(state);
    state.borrow_mut().fetch_timer = Some(Timeout::new(delay, move || {
        let Some(state) = weak.upgrade() else {
            return;
        };
        spawn_local(async move {
            let (engine, language, mode, keys) = {
                let s = state.borrow();
                (
                    s.engine.clone(),
                    s.language.clone(),
                    s.mode.clone(),
                    s.keys.clone(),
                )
            };
            let result = async {
                let engine = engine
                    .call0(&JsValue::UNDEFINED)?
                    .as_string()
                    .ok_or_else(|| error("Server unavailable"))?;
                let url = format!(
                    "{engine}/traders/resets?game_mode={}&lang={}&keys={}",
                    encode(&mode),
                    encode(&language),
                    encode(if keys.is_empty() { "none" } else { &keys })
                );
                read::<Value>(response_json(request(&url, None).await?).await?)
            }
            .await;
            if !state.borrow().active {
                return;
            }
            let rows = result
                .as_ref()
                .ok()
                .and_then(|result| result["traders"].as_array())
                .cloned()
                .unwrap_or_default();
            let stale = result
                .as_ref()
                .ok()
                .is_some_and(|result| result["stale"] == true);
            let callback = state.borrow().on_rows.clone();
            if let Ok(result) = result {
                let mut all = rows.clone();
                all.extend(result["others"].as_array().into_iter().flatten().cloned());
                if let Ok(all) = write(&all) {
                    let _ = callback.call1(&JsValue::UNDEFINED, &all);
                }
            }
            let tries = {
                let mut s = state.borrow_mut();
                s.tries = if stale || rows.is_empty() {
                    s.tries.saturating_add(1)
                } else {
                    0
                };
                s.rows = json!(rows);
                s.tries.saturating_sub(1)
            };
            let _ = trader_tick(&state);
            if let Ok(wait) = write(&rows).and_then(|rows| {
                crate::valuation::trader_refetch_in_sec(rows, js_sys::Date::now() / 1000.0, tries)
            }) {
                if state.borrow().active {
                    trader_fetch(&state, (wait * 1000.0).min(u32::MAX as f64) as u32);
                }
            }
        });
    }));
}

#[wasm_bindgen]
pub struct TraderSession {
    state: Rc<RefCell<TraderState>>,
}

impl Drop for TraderSession {
    fn drop(&mut self) {
        let mut state = self.state.borrow_mut();
        state.active = false;
        state.alert_timer = None;
        state.fetch_timer = None;
    }
}

#[wasm_bindgen]
pub fn start_trader_alerts(
    engine: Function,
    language: String,
    mode: String,
    keys: String,
    lead: f64,
    on_rows: Function,
    on_alert: Function,
) -> TraderSession {
    if !keys.is_empty() {
        telemetry::telemetry_count("rsto", 1.0);
    }
    let state = Rc::new(RefCell::new(TraderState {
        engine,
        language,
        mode,
        keys,
        lead,
        on_rows,
        on_alert,
        tries: 0,
        active: true,
        rows: json!([]),
        fetch_timer: None,
        alert_timer: None,
    }));
    trader_fetch(&state, 6000);
    TraderSession { state }
}

fn alarm_ids(alarms: &[Value], mode: &str) -> Vec<String> {
    alarms
        .iter()
        .filter(|alarm| alarm["mode"] == mode)
        .filter_map(|alarm| alarm["id"].as_str().map(str::to_owned))
        .collect()
}

#[wasm_bindgen]
pub fn price_alarm_ids(alarms: JsValue, mode: &str) -> Result<String, JsValue> {
    let mut ids = alarm_ids(&read::<Vec<Value>>(alarms)?, mode);
    ids.sort();
    Ok(ids.join(","))
}

#[wasm_bindgen]
pub async fn poll_price_alarms(
    engine: String,
    mode: String,
    language: String,
    current: Function,
) -> Result<JsValue, JsValue> {
    let ids = alarm_ids(
        &read::<Vec<Value>>(current.call0(&JsValue::UNDEFINED)?)?,
        &mode,
    );
    if ids.is_empty() {
        return Ok(JsValue::NULL);
    }
    let options = json_options("POST", &json!({"ids":ids,"lang":language,"game_mode":mode}))?;
    let response: Value =
        read(response_json(request(&format!("{engine}/prices"), Some(&options)).await?).await?)?;
    if response["catalog_ready"] != true {
        return Ok(JsValue::NULL);
    }
    let prices: serde_json::Map<_, _> = response["prices"]
        .as_object()
        .into_iter()
        .flatten()
        .map(|(key, value)| (key.clone(), value["flea"].clone()))
        .collect();
    crate::calculations::evaluate_price_alarms(
        current.call0(&JsValue::UNDEFINED)?,
        &mode,
        write(&prices)?,
        js_sys::Date::now(),
    )
}

#[wasm_bindgen]
pub struct RetryRequest {
    _cancel: Rc<std::cell::Cell<bool>>,
}

impl Drop for RetryRequest {
    fn drop(&mut self) {
        self._cancel.set(true);
    }
}

#[wasm_bindgen]
pub fn sync_catalog(engine: Function, language: String, mode: String) -> RetryRequest {
    let canceled = Rc::new(std::cell::Cell::new(false));
    let task = canceled.clone();
    spawn_local(async move {
        let Ok(options) = json_options("POST", &json!({"lang":language,"game_mode":mode})) else {
            return;
        };
        for _ in 0..150 {
            if task.get() {
                return;
            }
            if let Some(engine) = engine
                .call0(&JsValue::UNDEFINED)
                .ok()
                .and_then(|engine| engine.as_string())
            {
                if request(&format!("{engine}/catalog/active"), Some(&options))
                    .await
                    .is_ok_and(|response| response.ok())
                {
                    return;
                }
            }
            TimeoutFuture::new(2000).await;
        }
    });
    RetryRequest { _cancel: canceled }
}

#[wasm_bindgen]
pub fn sync_hideout(
    engine: Function,
    levels: JsValue,
    mode: String,
    faction: String,
) -> Result<RetryRequest, JsValue> {
    let options = json_options(
        "POST",
        &json!({"levels":read::<Value>(levels)?,"mode":mode,"faction":faction}),
    )?;
    let canceled = Rc::new(std::cell::Cell::new(false));
    let task = canceled.clone();
    spawn_local(async move {
        for _ in 0..4 {
            if task.get() {
                return;
            }
            if let Some(engine) = engine
                .call0(&JsValue::UNDEFINED)
                .ok()
                .and_then(|engine| engine.as_string())
            {
                if request(&format!("{engine}/sync/hideout"), Some(&options))
                    .await
                    .is_ok()
                {
                    return;
                }
            }
            TimeoutFuture::new(15000).await;
        }
    });
    Ok(RetryRequest { _cancel: canceled })
}

#[wasm_bindgen]
pub async fn game_diagnostics(engine: String) -> Result<JsValue, JsValue> {
    match request(&format!("{engine}/diagnostics"), None).await {
        Ok(response) if response.ok() => match response_json(response).await {
            Ok(data) => write(&json!({"data": read::<Value>(data)?, "error": ""})),
            Err(_) => write(&json!({"data": null, "error": "refused"})),
        },
        Ok(response) => {
            write(&json!({"data": null, "error": format!("http_{}", response.status())}))
        }
        Err(e) => write(
            &json!({"data": null, "error": if error_name(&e) == "AbortError" { "timeout" } else { "refused" }}),
        ),
    }
}

#[wasm_bindgen]
pub async fn load_ammo(engine: String, language: String) -> Result<JsValue, JsValue> {
    let result = async {
        response_json(request(&format!("{engine}/ammo?lang={}", encode(&language)), None).await?)
            .await
    }
    .await;
    Ok(result.unwrap_or(JsValue::NULL))
}

fn older_than(version: &str, required: &Value) -> bool {
    required.as_str().is_some_and(|required| {
        !required.is_empty()
            && required
                .split('.')
                .all(|part| !part.is_empty() && part.bytes().all(|ch| ch.is_ascii_digit()))
            && crate::application_data::compare_version(version, required)
                .is_ok_and(|value| value < 0.0)
    })
}

#[wasm_bindgen]
pub async fn load_announcement(version: String) -> Result<JsValue, JsValue> {
    let response = request("https://api.aquapado.com/priceoverlay/announcement", None).await?;
    let announcement: Value = read(JsFuture::from(response.json()?).await?)?;
    if announcement.is_null() {
        return Ok(JsValue::NULL);
    }
    let force = older_than(&version, &announcement["min_version"])
        .then(|| announcement["min_version"].clone());
    telemetry::telemetry_set_flush_minutes(
        announcement["stats_flush_min"].as_f64().unwrap_or_default(),
    );
    if let Some(force) = force.as_ref().and_then(Value::as_str) {
        telemetry::telemetry_report(
            "update_apply",
            Some(format!(
                "blocked:{}",
                force.chars().take(16).collect::<String>()
            )),
            None,
        );
    }
    telemetry::telemetry_sample("sfm", telemetry::telemetry_flush_minutes());
    let below = &announcement["notice_below"];
    let mut notice = serde_json::Map::new();
    if older_than(&version, &below["version"]) {
        for language in ["ko", "en", "ru", "zh"] {
            if let Some(message) = below[language]
                .as_str()
                .map(str::trim)
                .filter(|message| !message.is_empty())
            {
                notice.insert(
                    language.into(),
                    json!(String::from_utf16_lossy(
                        &message.encode_utf16().take(300).collect::<Vec<_>>()
                    )),
                );
            }
        }
    }
    let mut active = Value::Null;
    if announcement["active"] == true
        && ["ko", "en", "ru", "zh"].iter().any(|lang| {
            announcement[*lang]
                .as_str()
                .is_some_and(|message| !message.is_empty())
        })
    {
        let date = js_sys::Date::new_0();
        let today = format!(
            "{:04}-{:02}-{:02}",
            date.get_full_year(),
            date.get_month() + 1,
            date.get_date()
        );
        let seen = crate::storage::local_json("tarkov.announceSeen");
        let maintenance = ["ko", "en", "ru", "zh"].iter().any(|lang| announcement[*lang].as_str().is_some_and(|message| message.trim_start().starts_with("🛠")));
        if maintenance || seen["id"] != announcement["id"] || seen["date"] != today {
            crate::storage::local_write_json(
                "tarkov.announceSeen",
                &json!({"id":announcement["id"],"date":today}),
            );
            active = json!({"id":announcement["id"],"ko":announcement["ko"].as_str().unwrap_or_default(),"en":announcement["en"].as_str().unwrap_or_default(),"ru":announcement["ru"].as_str().unwrap_or_default(),"zh":announcement["zh"].as_str().unwrap_or_default()});
        }
    }
    let replies = open_dev_replies(write(&announcement["replies"])?)
        .await
        .ok()
        .and_then(|replies| read::<Value>(replies).ok())
        .unwrap_or_else(|| json!([]));
    write(
        &json!({"force":force,"notice":(!notice.is_empty()).then_some(notice),"announcement":active,"replies":replies,"partyOff":announcement["party_off"] == true}),
    )
}

#[wasm_bindgen]
pub async fn guide_progress_hash(engine: String, mode: String, version: String) -> String {
    let result = async {
        let response = request(&format!("{engine}/progress?game_mode={}", encode(&mode)), None).await?;
        if !response.ok() { return Ok::<_,JsValue>(format!("#sync-fail=http_{}", response.status())); }
        let p: Value = read(response_json(response).await?)?;
        let iid = identity::ensure_install_id()?;
        let proof = identity::build_proof_for(iid.clone()).await;
        let payload = json!({"iid":iid,"ver":version,"bp":proof,"mode":p["mode"],"completed":p["completed"].as_array().cloned().unwrap_or_default(),"started":p["started"].as_array().cloned().unwrap_or_default(),"hideout":p["hideout"].as_object().cloned().unwrap_or_default(),"quest_count":p["quest_count"].as_f64().unwrap_or_default(),"log_ok":p["log_ok"],"faction":p["faction"],"faction_source":p["faction_source"]});
        let binary: String = payload.to_string().bytes().map(char::from).collect();
        let encoded = window()?.btoa(&binary)?.replace('+', "-").replace('/', "_").trim_end_matches('=').to_owned();
        Ok(if encoded.len() < 30_000 { format!("#sync={}", encode(&encoded)) } else { "#sync-fail=too_long".to_owned() })
    }.await;
    result.unwrap_or_else(|_| "#sync-fail=sidecar".into())
}

#[wasm_bindgen]
pub fn apply_quest_change(kind: &str, values: JsValue) -> Result<JsValue, JsValue> {
    let values: Value = read(values)?;
    let key = if kind == "prestige" {
        "tarkov.prestigeSeen"
    } else {
        "tarkov.questResetSeen"
    };
    let mut seen = crate::storage::local_json(key)
        .as_object()
        .cloned()
        .unwrap_or_default();
    let fresh: Vec<_> = ["pvp", "pve", "season"]
        .into_iter()
        .filter(|mode| {
            values[mode].as_f64().unwrap_or_default()
                > seen.get(*mode).and_then(Value::as_f64).unwrap_or_default()
        })
        .collect();
    if !fresh.is_empty() {
        if let Some(values) = values.as_object() {
            seen.extend(values.clone());
        }
        crate::storage::local_write_json(key, &json!(seen));
        telemetry::telemetry_count(
            if kind == "prestige" { "prd" } else { "rsd" },
            fresh.len() as f64,
        );
    }
    let now = js_sys::Date::now() / 1000.0;
    let recent: Vec<_> = fresh
        .iter()
        .copied()
        .filter(|mode| now - values[mode].as_f64().unwrap_or_default() < 3.0 * 86400.0)
        .collect();
    let has_hideout = crate::storage::local_json("tarkov.hideoutLevels")
        .as_object()
        .is_some_and(|levels| !levels.is_empty());
    let ask = has_hideout
        && (if kind == "prestige" {
            !recent.is_empty()
        } else {
            recent.iter().any(|mode| *mode != "season")
        });
    let clear = if kind == "prestige" { fresh } else { recent };
    write(&json!({"clear":clear,"ask":ask}))
}

#[wasm_bindgen]
pub async fn submit_feedback(
    version: String,
    message: String,
    image: Option<String>,
) -> Result<(), JsValue> {
    let mut payload = json!({"install_id": identity::ensure_install_id()?, "version": version, "message": message});
    if let Some(image) = image.filter(|image| !image.is_empty()) {
        payload["image"] = json!(image);
    }
    let options = json_options("POST", &payload)?;
    let response = request(
        "https://api.aquapado.com/priceoverlay/feedback",
        Some(&options),
    )
    .await?;
    if response.ok() {
        Ok(())
    } else {
        Err(error(&format!("HTTP {}", response.status())))
    }
}

const BACKUP_DONE: &str = "tarkov.backup.justRestored";

#[wasm_bindgen]
pub fn take_backup_summary() -> Option<String> {
    let done = crate::storage::local_get(BACKUP_DONE);
    crate::storage::local_remove(BACKUP_DONE);
    done
}

#[wasm_bindgen]
pub struct BackupSession {
    last: Rc<RefCell<String>>,
}

#[wasm_bindgen]
impl BackupSession {
    #[wasm_bindgen(constructor)]
    pub fn new() -> Self {
        Self {
            last: Rc::new(RefCell::new(String::new())),
        }
    }

    pub fn poll(&self, engine: String, version: String) -> js_sys::Promise {
        let last = self.last.clone();
        wasm_bindgen_futures::future_to_promise(async move {
            let store = crate::storage::local().ok_or_else(|| error("Storage unavailable"))?;
            let data: Value = read(crate::application_data::backup_read(store)?)?;
            let body = json!({"app_version":version, "install_id":identity::ensure_install_id()?, "data":data});
            let encoded = body.to_string();
            let changed = *last.borrow() != encoded && encoded.encode_utf16().count() < 200 * 1024;
            let response = if changed {
                let options = json_options("POST", &body)?;
                let response =
                    request(&format!("{engine}/backup/snapshot"), Some(&options)).await?;
                if response.ok() {
                    *last.borrow_mut() = encoded;
                }
                response
            } else {
                request(&format!("{engine}/backup/pending"), None).await?
            };
            let response: Value = read(response_json(response).await?)?;
            let pending = &response["pending"];
            if pending.is_null() {
                return Ok(JsValue::NULL);
            }
            let own = if let Some(mode) = pending["progress"]["mode"].as_str() {
                let progress = async {
                    response_json(
                        request(
                            &format!("{engine}/progress?game_mode={}", encode(mode)),
                            None,
                        )
                        .await?,
                    )
                    .await
                }
                .await;
                progress.unwrap_or(JsValue::NULL)
            } else {
                JsValue::NULL
            };
            let manual = write(&crate::storage::local_json("tarkov.manualQuestDone"))?;
            let plan = crate::application_data::backup_plan_progress(
                write(&pending["progress"])?,
                own.clone(),
                manual,
            )?;
            let count = crate::application_data::backup_restorable_count(write(&pending["data"])?)?;
            let from = pending["install_id"]
                .as_str()
                .filter(|id| valid_install_id(id))
                .unwrap_or_default()
                .to_ascii_lowercase();
            let take_id =
                !from.is_empty() && from != identity::ensure_install_id()?.to_ascii_lowercase();
            write(
                &json!({"pending":pending,"own":read::<Value>(own)?,"plan":read::<Value>(plan)?,"nSet":count,"from":from,"takeId":take_id}),
            )
        })
    }
}

fn valid_install_id(id: &str) -> bool {
    id.len() == 36
        && id.bytes().enumerate().all(|(index, ch)| {
            if [8, 13, 18, 23].contains(&index) {
                ch == b'-'
            } else {
                ch.is_ascii_hexdigit()
            }
        })
}

#[wasm_bindgen]
pub async fn resolve_backup(
    engine: String,
    candidate: JsValue,
    accept: bool,
    summary: String,
) -> Result<(), JsValue> {
    let candidate: Value = read(candidate)?;
    let options = json_options("POST", &json!({"accept":accept}))?;
    let _ = request(&format!("{engine}/backup/pending/resolve"), Some(&options)).await;
    if !accept {
        telemetry::telemetry_count("bkr", 1.0);
        let _ = identity::invoke_native("log_msg", json!({"msg":"backup: restore rejected"})).await;
        return Ok(());
    }
    let pending = &candidate["pending"];
    let plan = &candidate["plan"];
    let store = crate::storage::local().ok_or_else(|| error("Storage unavailable"))?;
    let n = crate::application_data::backup_apply(store, write(&pending["data"])?)?;
    if plan["hideout"].is_object() && !pending["data"]["tarkov.hideoutLevels"].is_string() {
        crate::storage::local_write_json("tarkov.hideoutLevels", &plan["hideout"]);
    }
    if plan["faction"].is_string() {
        let mut region = crate::storage::local_json("tarkov.captureRegion");
        if region.is_object() {
            region["faction"] = plan["faction"].clone();
            crate::storage::local_write_json("tarkov.captureRegion", &region);
        }
    }
    let quests = plan["questsAdd"].as_array().cloned().unwrap_or_default();
    if let Some(mode) = plan["mode"].as_str().filter(|_| !quests.is_empty()) {
        let mut manual = crate::storage::local_json("tarkov.manualQuestDone");
        if !manual.is_object() {
            manual = json!({});
        }
        let mut current = manual[mode].as_array().cloned().unwrap_or_default();
        for quest in &quests {
            if !current.contains(quest) {
                current.push(quest.clone());
            }
        }
        manual[mode] = json!(current);
        crate::storage::local_write_json("tarkov.manualQuestDone", &manual);
    }
    let promo = plan["promoAdd"].as_array().cloned().unwrap_or_default();
    if !promo.is_empty() {
        let mut used = candidate["own"]["promo_used"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        for code in &promo {
            if !used.contains(code) {
                used.push(code.clone());
            }
        }
        if let Ok(options) = json_options("POST", &json!({"used":used})) {
            let _ = request(&format!("{engine}/progress/promo"), Some(&options)).await;
        }
    }
    telemetry::telemetry_count("bka", 1.0);
    let from = candidate["from"].as_str().unwrap_or_default();
    let previous = identity::ensure_install_id()?;
    let took = candidate["takeId"] == true
        && identity::invoke_native("adopt_install_id", json!({"id":from}))
            .await
            .ok()
            .is_some_and(|result| result.as_bool() == Some(true));
    if took {
        identity::adopt_install_id(from.to_owned());
        telemetry::telemetry_report("backup_restore", Some(format!("prev:{previous}")), None);
    } else if !from.is_empty() {
        telemetry::telemetry_report("backup_restore", Some(format!("from:{from}")), None);
    }
    let _ = identity::invoke_native("log_msg", json!({"msg":format!("backup: restored {n} keys · hideout {} · quests +{} · promo +{} — reloading", plan["hideout"].as_object().map_or(0, |h| h.len()), quests.len(), promo.len())})).await;
    crate::storage::local_set(BACKUP_DONE, &summary);
    Ok(())
}

const MAP_SHARE_STATUS: &str = "https://aquapado-mapshare.aquapado.workers.dev/status";

fn timed_abort(millis: u32) -> Result<(AbortController, Timeout), JsValue> {
    let controller = AbortController::new()?;
    let abort = controller.clone();
    let timer = Timeout::new(millis, move || abort.abort());
    Ok((controller, timer))
}

#[wasm_bindgen]
pub struct AutoLookupGate {
    last: (f64, f64),
    looked_at: (f64, f64),
    still_since: f64,
    armed: bool,
    retried: bool,
    misses: u32,
    miss_seen: f64,
}

#[wasm_bindgen]
impl AutoLookupGate {
    #[wasm_bindgen(constructor)]
    pub fn new(miss_seen: f64) -> Self {
        Self {
            last: (-1e9, -1e9),
            looked_at: (-1e9, -1e9),
            still_since: 0.0,
            armed: true,
            retried: false,
            misses: 0,
            miss_seen,
        }
    }

    pub fn reset_misses(&mut self) {
        self.misses = 0;
    }

    pub fn should_peek(
        &mut self,
        x: f64,
        y: f64,
        left: bool,
        now: f64,
        miss_at: f64,
        wall_now: f64,
    ) -> bool {
        if left {
            return false;
        }
        if (x - self.last.0).hypot(y - self.last.1) > 4.0 {
            self.last = (x, y);
            self.still_since = now;
            self.misses = 0;
            return false;
        }
        if (x - self.looked_at.0).hypot(y - self.looked_at.1) > 24.0 {
            self.armed = true;
            self.retried = false;
        }
        if !self.armed && !self.retried && miss_at > self.miss_seen && wall_now - miss_at >= 400.0 {
            self.miss_seen = miss_at;
            self.retried = true;
            self.armed = true;
        }
        if !self.armed {
            return false;
        }
        if self.misses > 8 {
            let should_peek = self.misses % 4 == 0;
            self.misses += 1;
            return should_peek;
        }
        true
    }

    pub fn peek_result(&mut self, x: f64, y: f64, now: f64, tooltip: bool) -> Option<String> {
        if !tooltip {
            self.misses += 1;
            return None;
        }
        self.armed = false;
        self.looked_at = (x, y);
        Some(if self.misses > 0 {
            format!("{}ms", (now - self.still_since).round())
        } else {
            "already".into()
        })
    }
}

#[wasm_bindgen]
pub async fn auto_lookup_peek(
    engine: String,
    region: JsValue,
    x: i32,
    y: i32,
) -> Result<bool, JsValue> {
    let r: CaptureRegion = read(region)?;
    let options = json_options(
        "POST",
        &json!({"x": x+r.offset_x, "y": y+r.offset_y, "width":r.width, "height":r.height, "mirror_x":x-r.offset_x-r.width, "cursor_x":x, "cursor_y":y}),
    )?;
    let response = request(&format!("{engine}/autoscan/peek"), Some(&options)).await?;
    let data: Value = read(JsFuture::from(response.json()?).await?)?;
    Ok(data["tooltip"] == true)
}

#[wasm_bindgen]
pub fn map_share_enabled() -> bool {
    crate::storage::local_get("tarkov.mapShare.on").as_deref() == Some("1")
}

#[wasm_bindgen]
pub fn map_share_asked() -> bool {
    crate::storage::local_get("tarkov.mapShare.asked").as_deref() == Some("1")
}

#[wasm_bindgen]
pub async fn map_share_closed() -> bool {
    let result = async {
        let (controller, _timer) = timed_abort(4000)?;
        let options = RequestInit::new();
        options.set_signal(Some(&controller.signal()));
        Reflect::set(options.as_ref(), &"cache".into(), &"no-store".into())?;
        let response = request(MAP_SHARE_STATUS, Some(&options)).await?;
        let body = JsFuture::from(response.json()?).await?;
        Ok::<_, JsValue>(read::<Value>(body)?["closed"] == true)
    }
    .await;
    result.unwrap_or(false)
}

async fn share_map(engine: &Function, closed: &Function) {
    let result = async {
        let url = engine
            .call0(&JsValue::UNDEFINED)?
            .as_string()
            .ok_or_else(|| error("Server unavailable"))?;
        let options = json_options("POST", &json!({"force": false}))?;
        let response = request(&format!("{url}/mapshare/send"), Some(&options)).await?;
        read::<Value>(JsFuture::from(response.json()?).await?)
    }
    .await;
    if let Ok(result) = result {
        if result["closed"] == true {
            let _ = closed.call2(
                &JsValue::UNDEFINED,
                &true.into(),
                &(result["closed_new"] == true).into(),
            );
            return;
        }
        if result["reopened"] == true {
            let _ = closed.call2(&JsValue::UNDEFINED, &false.into(), &false.into());
        }
        if result["skipped"] == true {
            return;
        }
        if result["ok"] == true {
            let sent = result["sent"].as_f64().unwrap_or(0.0);
            if sent > 0.0 {
                telemetry::telemetry_count("mss", 1.0);
                telemetry::telemetry_count("msl", sent);
            } else {
                telemetry::telemetry_count("ms0", 1.0);
            }
            return;
        }
    }
    telemetry::telemetry_count("msf", 1.0);
}

#[wasm_bindgen]
pub struct MapShareSession {
    _first: Timeout,
    _interval: Interval,
}

#[wasm_bindgen]
pub fn start_map_share(engine: Function, on_closed: Function) -> MapShareSession {
    telemetry::telemetry_count("msh", 1.0);
    let go = Rc::new(move || {
        let engine = engine.clone();
        let closed = on_closed.clone();
        spawn_local(async move {
            share_map(&engine, &closed).await;
        });
    });
    let first = go.clone();
    MapShareSession {
        _first: Timeout::new(90_000, move || first()),
        _interval: Interval::new(3_600_000, move || go()),
    }
}

thread_local! { static MAPS: RefCell<HashMap<String, JsValue>> = RefCell::new(HashMap::new()); }

fn map_key(slug: &str, language: &str, mode: &str) -> String {
    format!(
        "{slug}|{language}|{}",
        match mode { "pve" => "pve", "pvp-season" | "season" => "pvp-season", _ => "" }
    )
}

#[wasm_bindgen]
pub fn cached_map_document(slug: &str, language: &str, mode: &str) -> JsValue {
    let key = map_key(slug, language, mode);
    MAPS.with(|maps| maps.borrow().get(&key).cloned())
        .unwrap_or(JsValue::NULL)
}

#[wasm_bindgen]
pub async fn map_document(
    engine: String,
    slug: String,
    language: String,
    mode: String,
) -> Result<JsValue, JsValue> {
    let cached = cached_map_document(&slug, &language, &mode);
    if !cached.is_null() {
        return Ok(cached);
    }
    let url = format!(
        "{engine}/radar/map?map={}&lang={}&game_mode={}",
        encode(&slug),
        encode(&language),
        match mode.as_str() { "pve" => "pve", "pvp-season" | "season" => "pvp-season", _ => "regular" }
    );
    let document = radar_json(&url, 15000).await?;
    let key = map_key(&slug, &language, &mode);
    MAPS.with(|maps| maps.borrow_mut().insert(key, document.clone()));
    Ok(document)
}

#[wasm_bindgen]
pub async fn import_quest_screenshots(
    engine: String,
    mode: String,
    files: Array,
) -> Result<JsValue, JsValue> {
    let url = format!(
        "{engine}/quests/import-screenshot?game_mode={}",
        encode(&mode)
    );
    let mut matched = HashSet::new();
    let mut unmatched = Vec::new();
    let mut seen = HashSet::new();
    let mut added = 0u64;
    let mut failed = 0u64;
    for file in files.iter() {
        let result = async {
            let (controller, _timer) = timed_abort(60_000)?;
            let options = RequestInit::new();
            options.set_method("POST");
            options.set_body(&file);
            options.set_signal(Some(&controller.signal()));
            read::<Value>(response_json(request(&url, Some(&options)).await?).await?)
        }
        .await;
        if let Ok(data) = result {
            added += data["added"].as_f64().unwrap_or_default().max(0.0) as u64;
            if let Some(ids) = data["matched"].as_object() {
                matched.extend(ids.keys().cloned());
            }
            if let Some(values) = data["unmatched"].as_array() {
                for text in values.iter().filter_map(Value::as_str) {
                    if seen.insert(text.to_owned()) {
                        unmatched.push(text.to_owned());
                    }
                }
            }
        } else {
            failed += 1;
        }
    }
    write(
        &json!({"added": added, "failed": failed, "matched": matched.len(), "unmatched": unmatched}),
    )
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CaptureRegion {
    offset_x: i32,
    offset_y: i32,
    width: i32,
    height: i32,
    ground_offset_x: i32,
    ground_offset_y: i32,
    ground_width: i32,
    ground_height: i32,
    game_mode: String,
}

struct Lookup {
    seq: u64,
    pending: Option<(AbortController, Timeout)>,
}
thread_local! { static LOOKUP: RefCell<Lookup> = RefCell::new(Lookup { seq: js_sys::Date::now() as u64, pending: None }); }

#[wasm_bindgen]
pub fn begin_lookup(timeout: u32) -> Result<f64, JsValue> {
    let (controller, timer) = timed_abort(timeout)?;
    LOOKUP.with(|slot| {
        let mut lookup = slot.borrow_mut();
        if let Some((previous, _)) = lookup.pending.take() {
            previous.abort();
        }
        lookup.seq = lookup.seq.saturating_add(1);
        lookup.pending = Some((controller, timer));
        Ok(lookup.seq as f64)
    })
}

#[wasm_bindgen]
pub fn lookup_is_current(seq: f64) -> bool {
    LOOKUP.with(|slot| slot.borrow().seq == seq as u64)
}

#[wasm_bindgen]
pub fn lookup_in_flight() -> bool {
    LOOKUP.with(|slot| slot.borrow().pending.is_some())
}

#[wasm_bindgen]
pub fn finish_lookup(seq: f64) -> bool {
    LOOKUP.with(|slot| {
        let mut lookup = slot.borrow_mut();
        if lookup.seq != seq as u64 {
            return false;
        }
        lookup.pending = None;
        true
    })
}

#[wasm_bindgen]
pub fn lookup_capture_body(
    region: JsValue,
    x: i32,
    y: i32,
    lang: &str,
    shared: bool,
    auto: bool,
    seq: f64,
) -> Result<JsValue, JsValue> {
    let r: CaptureRegion = read(region)?;
    write(
        &json!({"x": x + r.offset_x, "y": y + r.offset_y, "width": r.width, "height": r.height,
        "lang": lang, "game_mode": r.game_mode, "mirror_x": x - r.offset_x - r.width, "cursor_x": x, "cursor_y": y,
        "ground_x": x + r.ground_offset_x, "ground_y": y + r.ground_offset_y, "ground_width": r.ground_width,
        "ground_height": r.ground_height, "client_seq": seq as u64, "shared": shared, "auto": auto}),
    )
}

#[wasm_bindgen]
pub fn lookup_manual_body(
    name: &str,
    item_id: Option<String>,
    lang: &str,
    mode: &str,
    seq: f64,
) -> Result<JsValue, JsValue> {
    write(
        &json!({"x":0,"y":0,"width":1,"height":1,"lang":lang,"game_mode":mode,"override_text":name,"item_id":item_id,"client_seq":seq as u64}),
    )
}

#[wasm_bindgen]
pub async fn perform_lookup(engine: Function, seq: f64, body: JsValue) -> Result<JsValue, JsValue> {
    let controller = LOOKUP
        .with(|slot| {
            let lookup = slot.borrow();
            (lookup.seq == seq as u64)
                .then(|| {
                    lookup
                        .pending
                        .as_ref()
                        .map(|(controller, _)| controller.clone())
                })
                .flatten()
        })
        .ok_or_else(|| error("Lookup superseded"))?;
    let value: Value = read(body)?;
    // JS numbers deserialize as f64; the wire protocol requires integer fields.
    let mut value = value;
    for key in [
        "x",
        "y",
        "width",
        "height",
        "mirror_x",
        "cursor_x",
        "cursor_y",
        "ground_x",
        "ground_y",
        "ground_width",
        "ground_height",
        "client_seq",
    ] {
        if let Some(n) = value[key].as_f64().filter(|n| n.fract() == 0.0) {
            value[key] = json!(n as i64);
        }
    }
    let options = json_options("POST", &value)?;
    options.set_signal(Some(&controller.signal()));
    let url = || -> Result<String, JsValue> {
        Ok(format!(
            "{}/lookup",
            engine
                .call0(&JsValue::UNDEFINED)?
                .as_string()
                .ok_or_else(|| error("Server unavailable"))?
        ))
    };
    let response = match request(&url()?, Some(&options)).await {
        Ok(response) => response,
        Err(error) if error_name(&error) == "AbortError" => return Err(error),
        Err(failure) => {
            let _ = identity::invoke_native(
                "log_msg",
                json!({"msg": format!("fetch failed, retrying once in 1.5s: {failure:?}")}),
            )
            .await;
            TimeoutFuture::new(1500).await;
            request(&url()?, Some(&options)).await?
        }
    };
    if !response.ok() {
        return Err(error(&format!("HTTP {}", response.status())));
    }
    Ok(response.into())
}

#[wasm_bindgen]
pub fn radar_url(
    engine: &str,
    language: &str,
    game_mode: &str,
    game_language: &str,
    key_at: f64,
    full: bool,
    map: Option<String>,
    story: Option<String>,
) -> Result<String, JsValue> {
    let params = web_sys::UrlSearchParams::new()?;
    params.set("lang", language);
    params.set("game_mode", game_mode);
    params.set("glang", game_language);
    if key_at != 0.0 {
        params.set("oat", &format!("{key_at:.1}"));
    }
    if full {
        params.set("full", "true");
    }
    if let Some(map) = map.filter(|map| !map.is_empty()) {
        params.set("map", &map);
    }
    if let Some(story) = story.filter(|story| !story.is_empty()) {
        params.set("story", &story);
    }
    let query = Reflect::get(params.as_ref(), &"toString".into())?
        .dyn_into::<Function>()?
        .call0(params.as_ref())?
        .as_string()
        .unwrap_or_default();
    Ok(format!("{engine}/radar?{query}"))
}

#[derive(Default)]
struct RadarState {
    shot: Option<Value>,
    loading: Value,
    raid: Value,
    exits: String,
    busy: bool,
}

thread_local! { static RADAR: RefCell<RadarState> = RefCell::new(RadarState::default()); }

#[wasm_bindgen]
pub fn radar_reset_shot() {
    RADAR.with(|slot| slot.borrow_mut().shot = None);
}

#[wasm_bindgen]
pub fn radar_in_raid() -> bool {
    RADAR.with(|slot| slot.borrow().raid == "raid")
}

#[wasm_bindgen]
pub fn radar_finish_poll() {
    RADAR.with(|slot| slot.borrow_mut().busy = false);
}

#[wasm_bindgen]
pub async fn poll_radar(url: String, displayed: Function) -> Result<JsValue, JsValue> {
    let start = RADAR.with(|slot| {
        let mut state = slot.borrow_mut();
        if state.busy {
            false
        } else {
            state.busy = true;
            true
        }
    });
    if !start {
        return Ok(JsValue::NULL);
    }
    let result = async {
        let data = radar_json(&url, 5000).await?;
        let value: Value = read(data.clone())?;
        let displayed: Value = read(displayed.call0(&JsValue::UNDEFINED)?)?;
        let exits = |value: &Value| value["my_exits"].as_array().into_iter().flatten().filter_map(Value::as_str).collect::<Vec<_>>().join("|");
        let events = RADAR.with(|slot| {
            let mut state = slot.borrow_mut();
            let loading = &value["loading"]["ts"];
            let new_loading = !loading.is_null() && state.loading != *loading;
            if new_loading { state.loading = loading.clone(); }
            let raid = &value["raid"]["state"];
            let ended = state.raid == "raid" && raid == "out";
            state.raid = raid.clone();
            let latest_exits = exits(&value);
            let new_exits = latest_exits != state.exits && !latest_exits.is_empty() && !displayed.is_null() && latest_exits != exits(&displayed);
            state.exits = latest_exits;
            let shot = &value["shot"]["id"];
            let new_shot = state.shot.as_ref().is_some_and(|previous| previous != shot) && !value["shot"].is_null() && value["shot"]["age"].as_f64().is_some_and(|age| age <= 60.0);
            state.shot = Some(shot.clone());
            let raid_changed = !displayed.is_null() && ((!value["raid"].is_null() && raid != &displayed["raid"]["state"]) || (!value["raid_side"].is_null() && value["raid_side"] != displayed["raid_side"]));
            json!({"newLoading":new_loading,"ended":ended,"newExits":new_exits,"newShot":new_shot,"raidChanged":raid_changed})
        });
        write(&json!({"data":value,"events":events}))
    }.await;
    if result.is_err() {
        radar_finish_poll();
    }
    result
}
