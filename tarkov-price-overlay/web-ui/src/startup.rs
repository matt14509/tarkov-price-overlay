use std::{cell::Cell, rc::Rc};

use gloo_timers::future::TimeoutFuture;
use js_sys::{Array, Function, Promise};
use wasm_bindgen::{prelude::*, JsCast};
use wasm_bindgen_futures::{future_to_promise, JsFuture};
use web_sys::{KeyboardEvent, UrlSearchParams};

const ENGINE_TIMEOUT_MS: u32 = 1500;

fn engine_port(value: &JsValue) -> Option<u16> {
    let port = value.as_f64()?;
    ((1.0..=f64::from(u16::MAX)).contains(&port) && port.fract() == 0.0).then_some(port as u16)
}

async fn wait_for_engine(pending: Promise) {
    let timeout = future_to_promise(async {
        TimeoutFuture::new(ENGINE_TIMEOUT_MS).await;
        Ok(JsValue::UNDEFINED)
    });
    let _ = JsFuture::from(Promise::race(&Array::of2(&pending, &timeout))).await;
}

fn block_browser_refresh(window: &web_sys::Window) -> Result<(), JsValue> {
    let handler = Closure::<dyn FnMut(KeyboardEvent)>::new(|event: KeyboardEvent| {
        let key = event.key();
        if key == "F5" || ((event.ctrl_key() || event.meta_key()) && key.eq_ignore_ascii_case("r")) {
            event.prevent_default();
        }
    });
    window.add_event_listener_with_callback_and_bool(
        "keydown",
        handler.into_js_value().unchecked_ref(),
        true,
    )
}

#[wasm_bindgen]
pub async fn initialize_frontend(
    listen_port: Function,
    read_port: Function,
    update_port: Function,
) -> Result<bool, JsValue> {
    let window = web_sys::window().ok_or_else(|| JsValue::from_str("WebView window unavailable"))?;
    block_browser_refresh(&window)?;
    let minimap = UrlSearchParams::new_with_str(&window.location().search()?)?
        .get("window")
        .as_deref() == Some("minimap");

    let notified = Rc::new(Cell::new(false));
    let listener = {
        let notified = Rc::clone(&notified);
        let update_port = update_port.clone();
        Closure::<dyn FnMut(JsValue)>::new(move |payload: JsValue| {
            if let Some(port) = engine_port(&payload) {
                notified.set(true);
                let _ = update_port.call1(&JsValue::UNDEFINED, &JsValue::from(port));
            }
        })
    };
    if let Ok(listening) = listen_port.call1(&JsValue::UNDEFINED, &listener.into_js_value()) {
        wait_for_engine(Promise::resolve(&listening)).await;
    }
    if let Ok(reading) = read_port.call0(&JsValue::UNDEFINED) {
        let pending = future_to_promise(async move {
            if let Ok(result) = JsFuture::from(Promise::resolve(&reading)).await {
                if let Some(port) = engine_port(&result).filter(|_| !notified.get()) {
                    let _ = update_port.call1(&JsValue::UNDEFINED, &JsValue::from(port));
                }
            }
            Ok(JsValue::UNDEFINED)
        });
        wait_for_engine(pending).await;
    }
    Ok(minimap)
}
