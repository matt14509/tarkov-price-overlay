use crate::calculations::{js_round, read, write};
use serde::{Deserialize, Serialize};
use wasm_bindgen::prelude::*;

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct Geometry {
    offset_x: f64,
    offset_y: f64,
    width: f64,
    height: f64,
    ground_offset_x: f64,
    ground_offset_y: f64,
    ground_width: f64,
    ground_height: f64,
}

impl Geometry {
    fn primary(self) -> [f64; 4] {
        [self.offset_x, self.offset_y, self.width, self.height]
    }
    fn ground(self) -> [f64; 4] {
        [
            self.ground_offset_x,
            self.ground_offset_y,
            self.ground_width,
            self.ground_height,
        ]
    }
    fn from_parts(primary: [f64; 4], ground: [f64; 4]) -> Self {
        Self {
            offset_x: primary[0],
            offset_y: primary[1],
            width: primary[2],
            height: primary[3],
            ground_offset_x: ground[0],
            ground_offset_y: ground[1],
            ground_width: ground[2],
            ground_height: ground[3],
        }
    }
    fn scaled(self, scale: f64) -> Self {
        Self::from_parts(
            self.primary().map(|value| js_round(value * scale)),
            self.ground().map(|value| js_round(value * scale)),
        )
    }
    fn default_scale(self, base: Self) -> Option<f64> {
        if self.width <= 0.0 || base.width <= 0.0 {
            return None;
        }
        let scale = self.width / base.width;
        (scale >= 0.999
            && is_scaled(self.primary(), base.primary(), scale)
            && is_scaled(self.ground(), base.ground(), scale))
        .then_some(scale)
    }
}

fn is_scaled(values: [f64; 4], base: [f64; 4], scale: f64) -> bool {
    values
        .iter()
        .zip(base)
        .all(|(value, original)| (value - original * scale).abs() <= 1.0)
}

fn part_is_default(values: [f64; 4], base: [f64; 4]) -> bool {
    let scale = values[2] / base[2];
    scale >= 0.999 && is_scaled(values, base, scale)
}

#[wasm_bindgen]
pub fn capture_help_mode(
    ever_ok: bool,
    session_ok: u32,
    failures: JsValue,
    actions: u32,
) -> Result<String, JsValue> {
    let failures: Vec<String> = read(failures)?;
    let empty_share = if failures.is_empty() {
        0.0
    } else {
        failures.iter().filter(|kind| *kind == "empty").count() as f64 / failures.len() as f64
    };
    Ok(
        if actions >= 3 || (ever_ok && session_ok >= 5 && empty_share >= 0.7) {
            "tip"
        } else {
            "capture"
        }
        .to_owned(),
    )
}

#[wasm_bindgen]
pub fn capture_scale(width: f64, height: Option<f64>) -> f64 {
    let by_width = width / 1920.0;
    let by_height = height
        .filter(|value| *value != 0.0)
        .map(|value| value / 1080.0)
        .unwrap_or(by_width);
    by_width.min(by_height).max(1.0)
}

#[wasm_bindgen]
pub fn capture_box_mismatch(box_height: f64, width: f64, height: f64, base_height: f64) -> bool {
    if box_height <= 0.0 || width <= 0.0 || height <= 0.0 {
        return false;
    }
    let expected = base_height * capture_scale(width, Some(height));
    (box_height - expected).abs() / expected > 0.2
}

#[wasm_bindgen]
pub fn capture_scale_geo(base: JsValue, scale: f64) -> Result<JsValue, JsValue> {
    write(&read::<Geometry>(base)?.scaled(scale))
}

#[wasm_bindgen]
pub fn capture_default_scale(geometry: JsValue, base: JsValue) -> Result<Option<f64>, JsValue> {
    Ok(read::<Geometry>(geometry)?.default_scale(read(base)?))
}

#[wasm_bindgen]
pub fn capture_refit_box(
    geometry: JsValue,
    base: JsValue,
    width: f64,
    height: f64,
) -> Result<JsValue, JsValue> {
    let geometry: Geometry = read(geometry)?;
    let base: Geometry = read(base)?;
    let wanted = capture_scale(width, Some(height));
    let result = geometry
        .default_scale(base)
        .filter(|current| width > 0.0 && height > 0.0 && (current - wanted).abs() / wanted > 0.03)
        .map(|_| base.scaled(wanted));
    write(&result)
}

#[wasm_bindgen]
pub fn capture_reset_geo(
    geometry: JsValue,
    base: JsValue,
    scale: f64,
    part: &str,
) -> Result<JsValue, JsValue> {
    let geometry: Geometry = read(geometry)?;
    let base: Geometry = read(base)?;
    let wanted = base.scaled(scale);
    let primary = if part == "primary" || part_is_default(geometry.primary(), base.primary()) {
        wanted.primary()
    } else {
        geometry.primary()
    };
    let ground = if part != "primary" || part_is_default(geometry.ground(), base.ground()) {
        wanted.ground()
    } else {
        geometry.ground()
    };
    write(&Geometry::from_parts(primary, ground))
}

#[derive(Clone, Copy, Deserialize, Serialize)]
struct ScanHit {
    dx: f64,
    dy: f64,
    w: f64,
    h: f64,
}

#[derive(Deserialize, Serialize)]
struct Streak {
    mon: String,
    hits: Vec<ScanHit>,
}

#[wasm_bindgen]
pub fn capture_next_scan_streak(
    previous: JsValue,
    monitor: String,
    hit: JsValue,
) -> Result<JsValue, JsValue> {
    let Some(hit): Option<ScanHit> = read(hit)? else {
        return Ok(JsValue::NULL);
    };
    let previous: Option<Streak> = read(previous)?;
    let mut hits = previous
        .filter(|streak| streak.mon == monitor)
        .map(|streak| streak.hits)
        .unwrap_or_default();
    hits.push(hit);
    if hits.len() > 5 {
        hits.drain(..hits.len() - 5);
    }
    write(&Streak { mon: monitor, hits })
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct PrimaryBox {
    offset_x: f64,
    offset_y: f64,
    width: f64,
    height: f64,
}

fn median(mut values: Vec<f64>) -> f64 {
    values.sort_by(f64::total_cmp);
    values[values.len() / 2]
}

#[wasm_bindgen]
pub fn capture_scan_fit(geometry: JsValue, hits: JsValue, need: usize) -> Result<JsValue, JsValue> {
    let geometry: PrimaryBox = read(geometry)?;
    let hits: Vec<ScanHit> = read(hits)?;
    if need == 0 || hits.len() < need {
        return Ok(JsValue::NULL);
    }
    let rows: Vec<_> = hits[hits.len() - need..]
        .iter()
        .map(|hit| {
            let left = if hit.dx + hit.w / 2.0 < 0.0 {
                -(hit.dx + hit.w)
            } else {
                hit.dx
            };
            (left, left + hit.w, hit.dy + hit.h / 2.0, hit.h)
        })
        .collect();
    let height = median(rows.iter().map(|row| row.3).collect());
    let center = median(rows.iter().map(|row| row.2).collect());
    let left = median(rows.iter().map(|row| row.0).collect());
    if rows.iter().any(|row| {
        (row.3 - height).abs() > height * 0.5
            || (row.2 - center).abs() > height * 0.75
            || (row.0 - left).abs() > height * 1.5
    }) {
        return Ok(JsValue::NULL);
    }
    if rows.iter().all(|row| {
        row.0 >= geometry.offset_x
            && row.1 <= geometry.offset_x + geometry.width
            && row.2 - row.3 / 2.0 >= geometry.offset_y
            && row.2 + row.3 / 2.0 <= geometry.offset_y + geometry.height
    }) {
        return Ok(JsValue::NULL);
    }
    let pad = js_round(height * 0.25);
    let min_left = rows.iter().map(|row| row.0).fold(f64::INFINITY, f64::min);
    let max_right = rows
        .iter()
        .map(|row| row.1)
        .fold(f64::NEG_INFINITY, f64::max);
    let max_height = rows
        .iter()
        .map(|row| row.3)
        .fold(f64::NEG_INFINITY, f64::max);
    let height = js_round(height * 1.6).max(max_height + pad * 2.0);
    write(&PrimaryBox {
        offset_x: js_round(min_left) - pad,
        offset_y: js_round(center - height / 2.0),
        width: geometry
            .width
            .max(js_round(max_right - min_left) + pad * 2.0),
        height,
    })
}

#[wasm_bindgen]
pub fn capture_refit_streak(
    previous: Option<String>,
    width: f64,
    height: f64,
    mismatched: bool,
) -> Result<JsValue, JsValue> {
    if !mismatched {
        return write(&(false, Option::<String>::None));
    }
    let key = format!("{width}x{height}");
    if previous.as_deref() == Some(&key) {
        write(&(true, Option::<String>::None))
    } else {
        write(&(false, Some(key)))
    }
}
