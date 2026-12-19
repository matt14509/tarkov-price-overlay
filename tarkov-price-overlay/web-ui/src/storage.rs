use js_sys::{Function, Reflect};
use serde_json::Value;
use wasm_bindgen::{JsCast, JsValue};

pub(crate) fn local() -> Option<JsValue> {
    web_sys::window()?
        .local_storage()
        .ok()
        .flatten()
        .map(Into::into)
}

fn method(store: &JsValue, name: &str) -> Option<Function> {
    Reflect::get(store, &JsValue::from_str(name))
        .ok()?
        .dyn_into()
        .ok()
}

pub(crate) fn get(store: &JsValue, key: &str) -> Option<String> {
    method(store, "getItem")?
        .call1(store, &JsValue::from_str(key))
        .ok()?
        .as_string()
}

pub(crate) fn set(store: &JsValue, key: &str, value: &str) -> bool {
    method(store, "setItem").is_some_and(|f| {
        f.call2(store, &JsValue::from_str(key), &JsValue::from_str(value))
            .is_ok()
    })
}

pub(crate) fn remove(store: &JsValue, key: &str) {
    if let Some(method) = method(store, "removeItem") {
        let _ = method.call1(store, &JsValue::from_str(key));
    }
}

pub(crate) fn read_json(store: &JsValue, key: &str) -> Value {
    get(store, key)
        .and_then(|value| serde_json::from_str(&value).ok())
        .unwrap_or_default()
}

pub(crate) fn write_json(store: &JsValue, key: &str, value: &Value) -> bool {
    serde_json::to_string(value)
        .ok()
        .is_some_and(|value| set(store, key, &value))
}

pub(crate) fn local_get(key: &str) -> Option<String> {
    local().and_then(|store| get(&store, key))
}
pub(crate) fn local_set(key: &str, value: &str) {
    if let Some(store) = local() {
        set(&store, key, value);
    }
}
pub(crate) fn local_remove(key: &str) {
    if let Some(store) = local() {
        remove(&store, key);
    }
}
pub(crate) fn local_json(key: &str) -> Value {
    local()
        .map(|store| read_json(&store, key))
        .unwrap_or_default()
}
pub(crate) fn local_write_json(key: &str, value: &Value) {
    if let Some(store) = local() {
        write_json(&store, key, value);
    }
}
