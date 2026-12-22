use crate::{
    calculations::{read, write},
    storage,
};
use js_sys::{Function, Promise};
use serde_json::{json, Map, Value};
use std::{
    cell::{Cell, RefCell},
    collections::HashSet,
};
use wasm_bindgen::prelude::*;

const STARTED: &str = "tarkov.manualQuestStarted";
const DONE: &str = "tarkov.manualQuestDone";
const FOCUS: &str = "tarkov.radar.arrowFocusQuests";
const EVENT: &str = "tarkov-manual-started";

#[wasm_bindgen]
pub fn quest_mode_key(mode: Option<String>) -> String {
    match mode.as_deref() {
        Some("pve") => "pve",
        Some("pvp-season" | "season") => "season",
        _ => "pvp",
    }
    .to_owned()
}

fn object(value: Value) -> Map<String, Value> {
    value.as_object().cloned().unwrap_or_default()
}

fn canonical_quest_id(id: &str) -> &str {
    match id {
        "honest-review" | "ffffffff0000000000000416" => "6a764077161e4b45b101566e",
        _ => id,
    }
}

fn normalize_manual_ids(all: &mut Map<String, Value>) -> bool {
    let mut changed = false;
    for mode in ["pvp", "pve", "season"] {
        if let Some(ids) = all.get_mut(mode).and_then(Value::as_array_mut) {
            let mut migrated = false;
            for id in ids.iter_mut() {
                if let Some(old) = id.as_str() {
                    let canonical = canonical_quest_id(old);
                    if canonical != old {
                        *id = json!(canonical);
                        migrated = true;
                    }
                }
            }
            if migrated {
                let mut seen = HashSet::new();
                ids.retain(|id| seen.insert(id.to_string()));
                changed = true;
            }
        }
    }
    changed
}

fn manual_quests(key: &str) -> Map<String, Value> {
    let mut all = object(storage::local_json(key));
    if normalize_manual_ids(&mut all) {
        storage::local_write_json(key, &Value::Object(all.clone()));
    }
    all
}

fn manual_started() -> Map<String, Value> {
    manual_quests(STARTED)
}

fn save_started(value: Map<String, Value>) {
    storage::local_write_json(STARTED, &Value::Object(value));
    if let Some(window) = web_sys::window() {
        if let Ok(event) = web_sys::Event::new(EVENT) {
            let _ = window.dispatch_event(&event);
        }
    }
}

#[wasm_bindgen]
pub fn load_manual_started() -> Result<JsValue, JsValue> {
    write(&manual_started())
}

#[wasm_bindgen]
pub fn load_manual_done() -> Result<JsValue, JsValue> {
    write(&manual_quests(DONE))
}

fn toggle_ids(all: &mut Map<String, Value>, mode: &str, id: &str) -> bool {
    let id = canonical_quest_id(id);
    let mut ids = all
        .get(mode)
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let existed = ids.iter().any(|old| old == id);
    if existed {
        ids.retain(|old| old != id);
    } else {
        ids.push(json!(id));
    }
    all.insert(mode.to_owned(), json!(ids));
    !existed
}

#[wasm_bindgen]
pub fn toggle_manual_started(mode: &str, id: &str) -> bool {
    let mut all = manual_started();
    let started = toggle_ids(&mut all, mode, id);
    save_started(all);
    started
}

#[wasm_bindgen]
pub fn prune_manual_started(resolved: JsValue) -> Result<(), JsValue> {
    let resolved: Value = read(resolved)?;
    let Some(resolved) = resolved.as_object() else {
        return Ok(());
    };
    let mut all = manual_started();
    let mut changed = false;
    for (mode, ids) in resolved {
        let Some(ids) = ids.as_array() else { continue };
        if let Some(current) = all.get_mut(mode).and_then(Value::as_array_mut) {
            let before = current.len();
            current.retain(|id| !ids.contains(id));
            changed |= before != current.len();
        }
    }
    if changed {
        save_started(all);
    }
    Ok(())
}

#[wasm_bindgen]
pub fn clear_manual_started(mode: Option<String>) {
    let mut all = manual_started();
    if let Some(mode) = mode {
        if !all
            .get(&mode)
            .and_then(Value::as_array)
            .is_some_and(|ids| !ids.is_empty())
        {
            return;
        }
        all.insert(mode, json!([]));
    } else {
        if !all
            .values()
            .any(|value| value.as_array().is_some_and(|ids| !ids.is_empty()))
        {
            return;
        }
        all.clear();
    }
    save_started(all);
}

thread_local! {
    static SYNC: RefCell<Option<Promise>> = const { RefCell::new(None) };
    static AGAIN: Cell<bool> = const { Cell::new(false) };
}

#[wasm_bindgen]
pub fn sync_manual_started(engine_url: Function) -> Promise {
    if let Some(pending) = SYNC.with(|slot| slot.borrow().clone()) {
        AGAIN.with(|again| again.set(true));
        return pending;
    }
    let pending = wasm_bindgen_futures::future_to_promise(async move {
        loop {
            AGAIN.with(|again| again.set(false));
            if let Some(engine) = engine_url
                .call0(&JsValue::UNDEFINED)
                .ok()
                .and_then(|value| value.as_string())
            {
                if let Ok(request) =
                    gloo_net::http::Request::post(&format!("{engine}/quests/manual-started"))
                        .json(&json!({"by_mode": manual_started()}))
                {
                    let _ = request.send().await;
                }
            }
            if !AGAIN.with(Cell::get) {
                break;
            }
        }
        SYNC.with(|slot| slot.replace(None));
        Ok(JsValue::UNDEFINED)
    });
    SYNC.with(|slot| slot.replace(Some(pending.clone())));
    pending
}

#[wasm_bindgen]
pub fn toggle_manual_done(all: JsValue, mode: &str, id: &str) -> Result<JsValue, JsValue> {
    let mut all = object(read(all)?);
    normalize_manual_ids(&mut all);
    let done = toggle_ids(&mut all, mode, id);
    storage::local_write_json(DONE, &Value::Object(all.clone()));
    write(&json!({"all": all, "done": done}))
}

#[wasm_bindgen]
pub fn clear_manual_done(all: JsValue, mode: Option<String>) -> Result<JsValue, JsValue> {
    let mut all = object(read(all)?);
    normalize_manual_ids(&mut all);
    if let Some(mode) = mode {
        all.insert(mode, json!([]));
    } else {
        all.clear();
    }
    storage::local_write_json(DONE, &Value::Object(all.clone()));
    write(&all)
}

fn arrow_id(quest: &Value) -> Option<&str> {
    quest["task"].as_str().or_else(|| quest["name"].as_str())
}

#[wasm_bindgen]
pub fn quest_arrow_id(quest: JsValue) -> Result<Option<String>, JsValue> {
    Ok(arrow_id(&read(quest)?).map(str::to_owned))
}

#[wasm_bindgen]
pub fn unique_arrow_quests(quests: JsValue) -> Result<JsValue, JsValue> {
    let quests: Vec<Value> = read(quests)?;
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for quest in &quests {
        if let Some(id) = arrow_id(quest).filter(|id| !id.is_empty() && seen.insert(*id)) {
            let story = quest["story"]
                .as_str()
                .is_some_and(|story| !story.is_empty())
                || quest["story"].as_bool() == Some(true);
            out.push(json!({"id": id, "name": quest["name"], "story": story}));
        }
    }
    write(&out)
}

#[wasm_bindgen]
pub fn active_arrow_ids(quests: JsValue, saved: JsValue) -> Result<JsValue, JsValue> {
    let quests: Vec<Value> = read(quests)?;
    let saved: Vec<String> = read(saved)?;
    let available: HashSet<_> = quests.iter().filter_map(arrow_id).collect();
    let mut seen = HashSet::new();
    let active: Vec<_> = saved
        .iter()
        .filter(|id| available.contains(id.as_str()) && seen.insert(id.as_str()))
        .collect();
    write(&active)
}

#[wasm_bindgen]
pub fn arrow_filter_indices(quests: JsValue, focused: JsValue) -> Result<JsValue, JsValue> {
    let quests: Vec<Value> = read(quests)?;
    let focused: HashSet<String> = read(focused)?;
    let matches: Vec<_> = quests
        .iter()
        .enumerate()
        .filter(|(_, q)| arrow_id(q).is_some_and(|id| focused.contains(id)))
        .map(|(index, _)| index)
        .collect();
    if matches.is_empty() {
        return Ok(JsValue::NULL);
    }
    write(&matches)
}

#[wasm_bindgen]
pub fn toggle_arrow_ids(ids: JsValue, id: Option<String>) -> Result<JsValue, JsValue> {
    let mut ids: Vec<String> = read(ids)?;
    if let Some(id) = id.filter(|id| !id.is_empty()) {
        if ids.contains(&id) {
            ids.retain(|previous| previous != &id);
        } else {
            ids.push(id);
        }
    }
    write(&ids)
}

#[wasm_bindgen]
pub fn load_arrow_focus(store: JsValue) -> Result<JsValue, JsValue> {
    let mut value = object(storage::read_json(&store, FOCUS));
    value.retain(|_, ids| {
        if let Some(ids) = ids.as_array_mut() {
            ids.retain(|id| id.as_str().is_some_and(|id| !id.is_empty()));
            !ids.is_empty()
        } else {
            false
        }
    });
    write(&value)
}

#[wasm_bindgen]
pub fn save_arrow_focus(store: JsValue, value: JsValue) -> Result<(), JsValue> {
    storage::write_json(&store, FOCUS, &read(value)?);
    Ok(())
}
