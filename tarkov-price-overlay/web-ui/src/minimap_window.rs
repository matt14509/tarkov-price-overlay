use std::{cell::Cell, rc::Rc};

use gloo_timers::{callback::Interval, future::TimeoutFuture};
use js_sys::{Date, Promise, JSON};
use serde::{de::DeserializeOwned, Deserialize};
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::{spawn_local, JsFuture};

use crate::minimap_geometry::{snap_to_work_area, Bounds, Monitor, Point};

const POSITION_KEY: &str = "tarkov.radar.pipPos";

#[wasm_bindgen]
extern "C" {
    pub type MinimapHost;

    #[wasm_bindgen(method, catch)]
    fn cursor(this: &MinimapHost) -> Result<Promise, JsValue>;

    #[wasm_bindgen(method, catch)]
    fn bounds(this: &MinimapHost) -> Result<Promise, JsValue>;

    #[wasm_bindgen(method, catch)]
    fn monitors(this: &MinimapHost) -> Result<Promise, JsValue>;

    #[wasm_bindgen(method, catch, js_name = setPosition)]
    fn set_position(this: &MinimapHost, p: JsValue) -> Result<Promise, JsValue>;

    #[wasm_bindgen(method, catch, js_name = setClickThrough)]
    fn set_click_through(this: &MinimapHost, ignore: bool) -> Result<Promise, JsValue>;

    #[wasm_bindgen(method, catch, js_name = reportSnap)]
    fn report_snap(this: &MinimapHost) -> Result<Promise, JsValue>;
}

#[derive(Deserialize)]
struct Cursor {
    x: f64,
    y: f64,
    #[serde(default)]
    left: bool,
}

async fn read<T: DeserializeOwned>(request: Result<Promise, JsValue>) -> Result<T, JsValue> {
    Ok(serde_wasm_bindgen::from_value(JsFuture::from(request?).await?)?)
}

async fn send(request: Result<Promise, JsValue>) -> Result<(), JsValue> {
    JsFuture::from(request?).await.map(|_| ())
}

struct State {
    host: MinimapHost,
    active: Cell<bool>,
    snap: Cell<bool>,
    generation: Cell<u64>,
    ignore_move_until: Cell<f64>,
    polling: Cell<bool>,
    last_ignore: Cell<Option<bool>>,
    cursor_checks: Cell<u8>,
}

impl State {
    fn current_move(&self, generation: u64) -> bool {
        self.active.get() && self.generation.get() == generation
    }

    async fn poll_cursor(&self) -> Result<(), JsValue> {
        let cursor = self.host.cursor()?;
        let bounds = self.host.bounds()?;
        let queries = js_sys::Array::of2(&cursor, &bounds);
        let values: js_sys::Array = JsFuture::from(Promise::all(&queries)).await?.into();
        let cursor: Cursor = serde_wasm_bindgen::from_value(values.get(0))?;
        let bounds: Bounds = serde_wasm_bindgen::from_value(values.get(1))?;
        if !self.active.get() {
            return Ok(());
        }
        let ignore = !bounds.contains(Point { x: cursor.x, y: cursor.y });
        self.cursor_checks.set(self.cursor_checks.get() + 1);
        if self.last_ignore.get() != Some(ignore) || self.cursor_checks.get() >= 5 {
            self.last_ignore.set(Some(ignore));
            self.cursor_checks.set(0);
            send(self.host.set_click_through(ignore)).await?;
        }
        Ok(())
    }

    async fn save_position(&self, generation: u64) -> Result<(), JsValue> {
        loop {
            TimeoutFuture::new(250).await;
            if !self.current_move(generation) {
                return Ok(());
            }
            if !read::<Cursor>(self.host.cursor()).await.is_ok_and(|cursor| cursor.left) {
                break;
            }
        }
        if !self.current_move(generation) {
            return Ok(());
        }
        let bounds: Bounds = read(self.host.bounds()).await?;
        let position = if self.snap.get() {
            let monitors: Vec<Monitor> = read(self.host.monitors()).await?;
            snap_to_work_area(bounds, &monitors)
        } else {
            bounds.position
        };
        if !self.current_move(generation) {
            return Ok(());
        }
        let position_js = serde_wasm_bindgen::to_value(&position)?;
        if position != bounds.position {
            self.ignore_move_until.set(Date::now() + 400.0);
            send(self.host.set_position(position_js.clone())).await?;
            if self.current_move(generation) {
                let _ = send(self.host.report_snap()).await;
            }
        }
        if self.current_move(generation) {
            if let Some(storage) = web_sys::window().and_then(|window| window.local_storage().ok().flatten()) {
                if let Some(value) = JSON::stringify(&position_js)?.as_string() {
                    storage.set_item(POSITION_KEY, &value)?;
                }
            }
        }
        Ok(())
    }
}

#[wasm_bindgen]
pub struct MinimapWindow {
    state: Rc<State>,
    _poll: Interval,
}

#[wasm_bindgen]
impl MinimapWindow {
    pub fn set_snap(&self, snap: bool) {
        self.state.snap.set(snap);
    }

    pub fn moved(&self) {
        if Date::now() < self.state.ignore_move_until.get() {
            return;
        }
        let generation = self.state.generation.get().wrapping_add(1);
        self.state.generation.set(generation);
        let state = Rc::clone(&self.state);
        spawn_local(async move {
            let _ = state.save_position(generation).await;
        });
    }
}

impl Drop for MinimapWindow {
    fn drop(&mut self) {
        self.state.active.set(false);
    }
}

#[wasm_bindgen]
pub fn start_minimap_window(host: MinimapHost, snap: bool) -> MinimapWindow {
    let state = Rc::new(State {
        host,
        active: Cell::new(true),
        snap: Cell::new(snap),
        generation: Cell::new(0),
        ignore_move_until: Cell::new(0.0),
        polling: Cell::new(false),
        last_ignore: Cell::new(None),
        cursor_checks: Cell::new(0),
    });
    let cursor_state = Rc::clone(&state);
    let poll = Interval::new(100, move || {
        if !cursor_state.polling.replace(true) {
            let state = Rc::clone(&cursor_state);
            spawn_local(async move {
                let _ = state.poll_cursor().await;
                state.polling.set(false);
            });
        }
    });
    MinimapWindow { state, _poll: poll }
}

#[wasm_bindgen]
pub fn snap_minimap(bounds: JsValue, monitors: JsValue) -> Result<JsValue, JsValue> {
    let bounds: Bounds = serde_wasm_bindgen::from_value(bounds)?;
    let monitors: Vec<Monitor> = serde_wasm_bindgen::from_value(monitors)?;
    Ok(serde_wasm_bindgen::to_value(&snap_to_work_area(bounds, &monitors))?)
}
