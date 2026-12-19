use crate::{calculations::write, storage};
use js_sys::{Date, Function, Promise};
use serde_json::{json, Value};
use std::{cell::RefCell, collections::HashMap};
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;

const INSTALL_ID: &str = "tarkov.installId";
thread_local! {
    static INVOKE: RefCell<Option<Function>> = const { RefCell::new(None) };
    static INSTALL: RefCell<Option<String>> = const { RefCell::new(None) };
    static PROOFS: RefCell<HashMap<String, (String, String)>> = RefCell::new(HashMap::new());
    static PARTY: RefCell<String> = const { RefCell::new(String::new()) };
}

#[wasm_bindgen]
pub fn initialize_native_bridge(invoke: Function) {
    INVOKE.with(|slot| slot.replace(Some(invoke)));
}

pub(crate) async fn invoke_native(command: &str, args: Value) -> Result<JsValue, JsValue> {
    let invoke = INVOKE
        .with(|slot| slot.borrow().clone())
        .ok_or_else(|| JsValue::from_str("Native bridge unavailable"))?;
    let result = invoke.call2(&JsValue::UNDEFINED, &command.into(), &write(&args)?)?;
    JsFuture::from(Promise::resolve(&result)).await
}

#[wasm_bindgen]
pub fn ensure_install_id() -> Result<String, JsValue> {
    if let Some(id) = INSTALL.with(|slot| slot.borrow().clone()) {
        return Ok(id);
    }
    if let Some(id) = storage::local_get(INSTALL_ID).filter(|id| !id.is_empty()) {
        return Ok(id);
    }
    let crypto = web_sys::window()
        .ok_or_else(|| JsValue::from_str("No browser window"))?
        .crypto()?;
    let mut bytes = [0u8; 16];
    crypto.get_random_values_with_u8_array(&mut bytes)?;
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let id = bytes
        .iter()
        .enumerate()
        .fold(String::new(), |mut id, (i, byte)| {
            if matches!(i, 4 | 6 | 8 | 10) {
                id.push('-');
            }
            id.push_str(&format!("{byte:02x}"));
            id
        });
    storage::local_set(INSTALL_ID, &id);
    Ok(id)
}

#[wasm_bindgen]
pub fn adopt_install_id(id: String) {
    storage::local_set(INSTALL_ID, &id);
    INSTALL.with(|slot| slot.replace(Some(id)));
}

#[wasm_bindgen]
pub async fn init_install_id() -> Result<(), JsValue> {
    let seed = ensure_install_id()?;
    let id = invoke_native("resolve_install_id", json!({"candidate": seed}))
        .await
        .ok()
        .and_then(|value| value.as_string())
        .filter(|id| id.len() >= 8)
        .unwrap_or(seed);
    adopt_install_id(id);
    Ok(())
}

#[wasm_bindgen]
pub async fn build_proof_for(id: String) -> String {
    if id.is_empty() {
        return String::new();
    }
    let date = Date::new_0()
        .to_iso_string()
        .as_string()
        .unwrap_or_default();
    let day = date.get(..10).unwrap_or("").to_owned();
    if let Some(proof) = PROOFS.with(|cache| {
        cache
            .borrow()
            .get(&id)
            .filter(|(cached, _)| cached == &day)
            .map(|(_, proof)| proof.clone())
    }) {
        return proof;
    }
    let Ok(result) = invoke_native("build_proof", json!({"installId": id})).await else {
        return String::new();
    };
    let proof = result.as_string().unwrap_or_default();
    PROOFS.with(|cache| cache.borrow_mut().insert(id, (day, proof.clone())));
    proof
}

#[wasm_bindgen]
pub fn set_party_ident(iid: &str, version: &str, proof: &str) {
    let encode = |s: &str| {
        js_sys::encode_uri_component(s)
            .as_string()
            .unwrap_or_default()
    };
    PARTY.with(|slot| {
        slot.replace(format!(
            "&iid={}&ver={}&bp={}",
            encode(iid),
            encode(version),
            encode(proof)
        ))
    });
}

#[wasm_bindgen]
pub fn party_ident_query() -> String {
    PARTY.with(|slot| slot.borrow().clone())
}

#[wasm_bindgen]
pub async fn refresh_identity(engine: String, version: String, main: bool) -> Result<(), JsValue> {
    let iid = ensure_install_id()?;
    let proof = build_proof_for(iid.clone()).await;
    set_party_ident(&iid, &version, &proof);
    if !main {
        return Ok(());
    }
    if let Ok(response) = gloo_net::http::Request::get(&format!("{engine}/mapshare/anon"))
        .send()
        .await
    {
        if let Ok(data) = response.json::<Value>().await {
            let anon = data["anon_id"].as_str().unwrap_or_default();
            let anon_proof = build_proof_for(anon.to_owned()).await;
            if let Ok(request) = gloo_net::http::Request::post(&format!("{engine}/app/ident")).json(&json!({"iid": iid, "ver": version, "bp": proof, "anon": anon, "bp_anon": anon_proof})) { let _ = request.send().await; }
        }
    }
    Ok(())
}
