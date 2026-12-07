use serde::Serialize;
use wasm_bindgen::prelude::*;

use crate::map_scene::Viewport;

#[derive(Serialize)]
struct View {
    cx: f64,
    cz: f64,
    s: f64,
}

#[derive(Serialize)]
struct Zoom {
    view: View,
    span: f64,
}

#[wasm_bindgen]
pub fn map_zoom(data: JsValue, x: f64, y: f64, inward: bool, min_span: f64, max_span: f64) -> Result<JsValue, JsValue> {
    let viewport: Viewport = serde_wasm_bindgen::from_value(data)?;
    let short = viewport.width.min(viewport.height);
    let scale = (viewport.scale * if inward { 1.25 } else { 0.8 }).clamp(short / max_span, short / min_span);
    let projection = viewport.projection();
    let [world_x, world_z] = projection.world(x, y);
    let [dx, dz] = projection.world_delta(x - viewport.width / 2.0, y - viewport.height / 2.0, scale);
    Ok(serde_wasm_bindgen::to_value(&Zoom { view: View { cx: world_x - dx, cz: world_z - dz, s: scale }, span: (short / scale).round() })?)
}

#[wasm_bindgen]
pub fn map_pan(data: JsValue, start_x: f64, start_z: f64, dx: f64, dy: f64) -> Result<JsValue, JsValue> {
    let viewport: Viewport = serde_wasm_bindgen::from_value(data)?;
    let [dx, dz] = viewport.projection().world_delta(-dx, -dy, viewport.scale);
    Ok(serde_wasm_bindgen::to_value(&View { cx: start_x + dx, cz: start_z + dz, s: viewport.scale })?)
}

#[wasm_bindgen]
pub fn map_label_position(data: JsValue, x: f64, y: f64) -> Result<JsValue, JsValue> {
    let viewport: Viewport = serde_wasm_bindgen::from_value(data)?;
    let point = viewport.projection().world(x, y);
    Ok(serde_wasm_bindgen::to_value(&point.map(|coordinate| (coordinate * 10.0 + 0.5).floor() / 10.0))?)
}
