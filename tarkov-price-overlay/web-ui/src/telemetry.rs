use crate::{
    calculations::{js_round, read, write},
    identity, storage,
};
use gloo_timers::callback::Timeout;
use js_sys::{Date, Math};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    cell::RefCell,
    collections::{BTreeMap, HashSet, VecDeque},
};
use wasm_bindgen::{prelude::*, JsCast};
use wasm_bindgen_futures::{spawn_local, JsFuture};

const ENDPOINT: &str = "https://api.aquapado.com/priceoverlay/events";
const CONSENT: &str = "tarkov.statsConsent";
const QUEUE: &str = "tarkov.stats.queue";
const DAILY: &str = "tarkov.stats.daily";
const FIRST_RUN: &str = "tarkov.stats.firstRun";
const FIRST_DONE: &str = "tarkov.stats.fokDone";
const FIRST_FAILURES: &str = "tarkov.stats.preFokFails";
const WINDOW: f64 = 30.0 * 60_000.0;
const MAX_BATCH: usize = 100;
const MAX_QUEUE: usize = 500;
const MAX_SAMPLES: usize = 500;

fn kst_day() -> String {
    Date::new(&JsValue::from_f64(Date::now() + 9.0 * 3_600_000.0))
        .to_iso_string()
        .as_string()
        .unwrap_or_default()
        .get(..10)
        .unwrap_or("")
        .to_owned()
}

#[derive(Deserialize, Serialize)]
struct Daily {
    d: String,
    c: BTreeMap<String, f64>,
    lat: Vec<f64>,
    #[serde(default)]
    st: BTreeMap<String, Vec<f64>>,
}
impl Daily {
    fn new(day: String) -> Self {
        Self {
            d: day,
            c: BTreeMap::new(),
            lat: Vec::new(),
            st: BTreeMap::new(),
        }
    }
    fn median(samples: &[f64]) -> Option<f64> {
        if samples.is_empty() {
            return None;
        }
        let mut samples = samples.to_vec();
        samples.sort_by(f64::total_cmp);
        Some(samples[samples.len() / 2])
    }
    fn details(&self) -> Vec<String> {
        let mut parts: Vec<_> = self
            .c
            .iter()
            .filter(|(_, value)| **value > 0.0)
            .map(|(key, value)| format!("{key}={value}"))
            .collect();
        if let Some(lat) = Self::median(&self.lat) {
            parts.push(format!("lat={lat}"));
            parts.push(format!("n={}", self.lat.len()));
        }
        for (key, samples) in &self.st {
            if let Some(median) = Self::median(samples) {
                parts.push(format!("{key}={median}"));
            }
        }
        let mut details = Vec::new();
        let mut current = String::new();
        for part in parts {
            if part.len() > 64 {
                continue;
            }
            if !current.is_empty() && current.len() + 1 + part.len() > 64 {
                details.push(std::mem::take(&mut current));
            }
            if !current.is_empty() {
                current.push(';');
            }
            current.push_str(&part);
        }
        if !current.is_empty() {
            details.push(current);
        }
        details
    }
}

struct Queued {
    sequence: u64,
    event: Value,
}
struct State {
    main: bool,
    version: String,
    daily: Daily,
    queue: VecDeque<Queued>,
    sequence: u64,
    window_ms: f64,
    timer: Option<Timeout>,
    daily_timer: Option<Timeout>,
    flushing: bool,
    last_game_build: f64,
}

impl State {
    fn new(main: bool, version: String) -> Self {
        let daily = serde_json::from_value(storage::local_json(DAILY))
            .unwrap_or_else(|_| Daily::new(kst_day()));
        let mut state = Self {
            main,
            version,
            daily,
            queue: VecDeque::new(),
            sequence: 0,
            window_ms: WINDOW,
            timer: None,
            daily_timer: None,
            flushing: false,
            last_game_build: 0.0,
        };
        if main {
            if let Some(events) = storage::local_json(QUEUE).as_array() {
                for event in events
                    .iter()
                    .filter(|e| e["install_id"].is_string() && e["event_type"].is_string())
                {
                    state.push(event.clone());
                }
            }
        }
        state
    }
    fn push(&mut self, event: Value) {
        self.sequence = self.sequence.wrapping_add(1);
        self.queue.push_back(Queued {
            sequence: self.sequence,
            event,
        });
        while self.queue.len() > MAX_QUEUE {
            self.queue.pop_front();
        }
    }
    fn persist_queue(&self) {
        if !self.main {
            return;
        }
        if self.queue.is_empty() {
            storage::local_remove(QUEUE);
        } else {
            storage::local_write_json(
                QUEUE,
                &json!(self.queue.iter().map(|row| &row.event).collect::<Vec<_>>()),
            );
        }
    }
    fn persist_daily(&self) {
        if self.main {
            if let Ok(value) = serde_json::to_string(&self.daily) {
                storage::local_set(DAILY, &value);
            }
        }
    }

    fn schedule_daily_save(&mut self) {
        if !self.main || self.daily_timer.is_some() {
            return;
        }
        // A single lookup updates several counters and timing samples in one
        // browser turn. Serialize and store the accumulated data just once.
        self.daily_timer = Some(Timeout::new(0, || {
            with_state(|state| {
                state.daily_timer = None;
                state.persist_daily();
            });
        }));
    }
    fn report(&mut self, event_type: &str, detail: Option<&str>, ts: Option<f64>) {
        if !self.main || storage::local_get(CONSENT).as_deref() == Some("false") {
            return;
        }
        let Ok(id) = identity::ensure_install_id() else {
            return;
        };
        let mut event = json!({"install_id": id, "event_type": event_type, "version": self.version, "ts": ts.unwrap_or_else(Date::now)});
        if let Some(detail) = detail.filter(|d| !d.is_empty()) {
            event["detail"] = json!(detail);
        }
        self.push(event);
        self.persist_queue();
    }
    fn rollover(&mut self) {
        if !self.main {
            return;
        }
        let today = kst_day();
        if self.daily.d == today {
            return;
        }
        let old = std::mem::replace(&mut self.daily, Daily::new(today));
        let ts = Date::parse(&format!("{}T23:59:00+09:00", old.d));
        if old.d.len() == 10 && ts.is_finite() {
            for detail in old.details() {
                self.report("daily", Some(&detail), Some(ts));
            }
        }
        self.persist_daily();
    }
    fn count(&mut self, key: &str, n: f64) {
        if !self.main {
            return;
        }
        self.rollover();
        *self.daily.c.entry(key.to_owned()).or_default() += n;
        self.schedule_daily_save();
    }
    fn sample(&mut self, key: Option<&str>, value: f64) {
        if !self.main || !value.is_finite() || value < 0.0 {
            return;
        }
        self.rollover();
        let samples = if let Some(key) = key {
            self.daily.st.entry(key.to_owned()).or_default()
        } else {
            &mut self.daily.lat
        };
        if samples.len() < MAX_SAMPLES {
            samples.push(js_round(value));
            self.schedule_daily_save();
        }
    }
}

thread_local! { static STATE: RefCell<Option<State>> = const { RefCell::new(None) }; }

fn with_state(f: impl FnOnce(&mut State)) {
    STATE.with(|slot| {
        if let Some(state) = slot.borrow_mut().as_mut() {
            f(state);
        }
    });
}

fn schedule() {
    with_state(|state| {
        if !state.main || state.timer.is_some() || state.queue.is_empty() {
            return;
        }
        let now = Date::now();
        let next = (now / state.window_ms).ceil() * state.window_ms;
        let delay = (next - now + (Math::random() * 20_000.0).floor()).max(0.0) as u32;
        state.timer = Some(Timeout::new(delay, || {
            with_state(|state| {
                state.timer = None;
                state.rollover();
            });
            spawn_local(async {
                flush().await;
                schedule();
            });
        }));
    });
}

async fn post(events: Vec<Value>) -> bool {
    let proof = match identity::ensure_install_id() {
        Ok(id) => identity::build_proof_for(id).await,
        Err(_) => String::new(),
    };
    let body = if proof.is_empty() {
        json!({"events": events})
    } else {
        json!({"events": events, "bp": proof})
    };
    let init = web_sys::RequestInit::new();
    init.set_method("POST");
    let _ = js_sys::Reflect::set(init.as_ref(), &"keepalive".into(), &true.into());
    init.set_body(&JsValue::from_str(&body.to_string()));
    let Ok(request) = web_sys::Request::new_with_str_and_init(ENDPOINT, &init) else {
        return false;
    };
    if request
        .headers()
        .set("Content-Type", "text/plain;charset=UTF-8")
        .is_err()
    {
        return false;
    }
    let Some(window) = web_sys::window() else {
        return false;
    };
    JsFuture::from(window.fetch_with_request(&request))
        .await
        .ok()
        .and_then(|value| value.dyn_into::<web_sys::Response>().ok())
        .is_some_and(|response| response.ok())
}

async fn flush() {
    let rounds = STATE.with(|slot| {
        let mut slot = slot.borrow_mut();
        let state = slot.as_mut()?;
        if state.flushing || state.queue.is_empty() {
            return None;
        }
        state.flushing = true;
        Some((state.window_ms / WINDOW).round().max(1.0) as usize)
    });
    let Some(rounds) = rounds else {
        return;
    };
    for _ in 0..rounds {
        let batch = STATE.with(|slot| {
            slot.borrow()
                .as_ref()
                .map(|state| {
                    state
                        .queue
                        .iter()
                        .take(MAX_BATCH)
                        .map(|row| (row.sequence, row.event.clone()))
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default()
        });
        if batch.is_empty() || !post(batch.iter().map(|(_, event)| event.clone()).collect()).await {
            break;
        }
        let delivered: HashSet<_> = batch.into_iter().map(|(sequence, _)| sequence).collect();
        with_state(|state| {
            state.queue.retain(|row| !delivered.contains(&row.sequence));
            state.persist_queue();
        });
    }
    with_state(|state| state.flushing = false);
}

#[wasm_bindgen]
pub fn telemetry_start(version: String, main: bool) {
    STATE.with(|slot| {
        if slot.borrow().is_none() {
            slot.replace(Some(State::new(main, version)));
        }
    });
    with_state(State::rollover);
    schedule();
}

#[wasm_bindgen]
pub fn telemetry_enabled() -> bool {
    storage::local_get(CONSENT).as_deref() != Some("false")
}

#[wasm_bindgen]
pub fn telemetry_set_enabled(enabled: bool) {
    storage::local_set(CONSENT, if enabled { "true" } else { "false" });
}

#[wasm_bindgen]
pub fn telemetry_set_flush_minutes(minutes: f64) {
    with_state(|state| {
        let next = if minutes == 60.0 || minutes == 120.0 {
            minutes * 60_000.0
        } else {
            WINDOW
        };
        if next != state.window_ms {
            state.window_ms = next;
            state.timer = None;
        }
    });
    schedule();
}

#[wasm_bindgen]
pub fn telemetry_flush_minutes() -> f64 {
    STATE.with(|slot| {
        slot.borrow()
            .as_ref()
            .map(|state| state.window_ms / 60_000.0)
            .unwrap_or(30.0)
    })
}

#[wasm_bindgen]
pub fn telemetry_report(event_type: &str, detail: Option<String>, ts: Option<f64>) {
    with_state(|state| state.report(event_type, detail.as_deref(), ts));
    schedule();
}

#[wasm_bindgen]
pub fn telemetry_count(key: &str, count: f64) {
    with_state(|state| state.count(key, count));
    schedule();
}

#[wasm_bindgen]
pub fn telemetry_latency(ms: f64) {
    with_state(|state| state.sample(None, ms));
    schedule();
}

#[wasm_bindgen]
pub fn telemetry_sample(key: &str, ms: f64) {
    with_state(|state| state.sample(Some(key), ms));
    schedule();
}

#[wasm_bindgen]
pub fn telemetry_stages(timing: JsValue) -> Result<(), JsValue> {
    let timing: Value = read(timing)?;
    with_state(|state| {
        if !state.main || timing.is_null() {
            return;
        }
        state.rollover();
        for (key, input) in [
            ("lw", "w"),
            ("lc", "c"),
            ("lo", "o"),
            ("lm", "m"),
            ("la", "a"),
        ] {
            if let Some(value) = timing[input]
                .as_f64()
                .filter(|value| value.is_finite() && *value >= 0.0)
            {
                let samples = state.daily.st.entry(key.into()).or_default();
                if samples.len() < MAX_SAMPLES {
                    samples.push(js_round(value));
                }
            }
        }
        state.schedule_daily_save();
    });
    schedule();
    Ok(())
}

#[wasm_bindgen]
pub fn telemetry_lookup(result: JsValue) -> Result<(), JsValue> {
    #[derive(Deserialize)]
    struct LookupMeta {
        match_kind: Option<String>,
        price_age_sec: Option<f64>,
        price_source: Option<String>,
        catalog_ready: Option<bool>,
    }
    let result: LookupMeta = read(result)?;
    with_state(|state| {
        let kind = match result.match_kind.as_deref() {
            Some("c") => Some("mqc"),
            Some("f") => Some("mqf"),
            Some("p") => Some("mqp"),
            Some("k") => Some("mqk"),
            _ => None,
        };
        if let Some(kind) = kind {
            state.count(kind, 1.0);
        }
        if result.price_age_sec
            .is_some_and(|age| age >= 10_800.0)
        {
            state.count("pst", 1.0);
        }
        if result.price_source.as_deref() == Some("disk") {
            state.count("pdk", 1.0);
        }
        if result.catalog_ready == Some(false) {
            state.count("nct", 1.0);
        }
    });
    schedule();
    Ok(())
}

#[wasm_bindgen]
pub fn telemetry_site_counts(counts: JsValue) -> Result<(), JsValue> {
    let counts: Value = read(counts)?;
    with_state(|state| {
        for key in ["syh", "syc", "syw", "bkx", "bki"] {
            if let Some(n) = counts[key]
                .as_f64()
                .filter(|value| *value > 0.0 && *value < 100_000.0)
            {
                state.count(key, js_round(n));
            }
        }
    });
    schedule();
    Ok(())
}

#[wasm_bindgen]
pub fn telemetry_error() {
    with_state(|state| {
        if state.daily.c.get("err").copied().unwrap_or(0.0) < 50.0 {
            state.count("err", 1.0);
        }
    });
    schedule();
}

#[wasm_bindgen]
pub fn telemetry_game_build(build: f64) {
    with_state(|state| {
        if build > 0.0 && build < 10_000_000.0 && state.last_game_build != build {
            state.last_game_build = build;
            state.sample(Some("gvb"), build);
        }
    });
    schedule();
}

#[wasm_bindgen]
pub fn telemetry_mark_first_run() {
    if storage::local_get(FIRST_RUN).is_none() {
        storage::local_set(FIRST_RUN, &Date::now().to_string());
    }
}

#[wasm_bindgen]
pub fn telemetry_first_outcome(ok: bool) {
    with_state(|state| {
        if !state.main {
            return;
        }
        let first = storage::local_get(FIRST_RUN)
            .and_then(|value| value.parse::<f64>().ok())
            .unwrap_or(0.0);
        if first == 0.0 || storage::local_get(FIRST_DONE).as_deref() == Some("1") {
            return;
        }
        let failures = storage::local_get(FIRST_FAILURES)
            .and_then(|value| value.parse::<f64>().ok())
            .unwrap_or(0.0);
        if !ok {
            storage::local_set(FIRST_FAILURES, &(failures + 1.0).to_string());
            return;
        }
        storage::local_set(FIRST_DONE, "1");
        state.count(
            "fok",
            js_round((Date::now() - first) / 1000.0).clamp(1.0, 30.0 * 86400.0),
        );
        if failures > 0.0 {
            state.count("fokf", failures);
        }
    });
    schedule();
}

#[wasm_bindgen]
pub fn telemetry_persist() {
    with_state(|state| {
        state.daily_timer = None;
        state.persist_daily();
        state.persist_queue();
    });
}

#[derive(Default)]
struct DiagnosticLog {
    started: Option<f64>,
    rows: VecDeque<String>,
    last: String,
    repeat: usize,
}
thread_local! { static DIAG: RefCell<DiagnosticLog> = RefCell::new(DiagnosticLog::default()); }

#[wasm_bindgen]
pub fn diagnostic_add(event: &str) {
    DIAG.with(|slot| {
        let mut log = slot.borrow_mut();
        let now = Date::now();
        let started = *log.started.get_or_insert(now);
        if !log.rows.is_empty() && log.last == event {
            log.repeat += 1;
            let repeat = log.repeat;
            if let Some(row) = log.rows.back_mut() {
                let base = row
                    .rsplit_once(" (x")
                    .filter(|(_, end)| {
                        end.ends_with(')')
                            && end[..end.len() - 1].bytes().all(|b| b.is_ascii_digit())
                    })
                    .map_or(row.as_str(), |(prefix, _)| prefix);
                *row = format!("{base} (x{repeat})");
            }
            return;
        }
        log.last = event.to_owned();
        log.repeat = 1;
        log.rows
            .push_back(format!("+{:.1}s {event}", (now - started) / 1000.0));
        while log.rows.len() > 80 {
            log.rows.pop_front();
        }
    });
}

#[wasm_bindgen]
pub fn diagnostic_lines() -> Result<JsValue, JsValue> {
    DIAG.with(|slot| write(&slot.borrow().rows))
}

#[wasm_bindgen]
pub fn diagnostic_block(head: JsValue, room: usize) -> Result<String, JsValue> {
    let head: Vec<String> = read(head)?;
    let top = std::iter::once("--- 진단 ---")
        .chain(head.iter().map(String::as_str))
        .chain(std::iter::once("사건(최근):"))
        .collect::<Vec<_>>()
        .join("\n");
    let mut lines = DIAG.with(|slot| slot.borrow().rows.clone());
    loop {
        let body = lines
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>()
            .join("\n");
        let text = format!("{top}\n{body}");
        if lines.is_empty() || text.encode_utf16().count() <= room {
            return Ok(String::from_utf16_lossy(
                &text.encode_utf16().take(room).collect::<Vec<_>>(),
            ));
        }
        lines.pop_front();
    }
}
