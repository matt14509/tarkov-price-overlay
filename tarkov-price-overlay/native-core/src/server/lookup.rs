use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

use dact_native::ocr::{price_or_status, rgb_from_screen, unwrap_nospace, OcrEngine};
use dact_native::tooltip::Image;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::catalog::{Catalog, CatalogKey, Catalogs};

#[derive(Deserialize)]
pub struct CaptureRequest {
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    #[serde(default = "super::default_lang")]
    lang: String,
    #[serde(default = "super::default_mode")]
    game_mode: String,
    mirror_x: Option<i32>,
    cursor_x: Option<i32>,
    cursor_y: Option<i32>,
    ground_x: Option<i32>,
    ground_y: Option<i32>,
    ground_width: Option<i32>,
    ground_height: Option<i32>,
    override_text: Option<String>,
    item_id: Option<String>,
    #[serde(default)]
    auto: bool,
    #[serde(default)]
    shared: bool,
    #[serde(default)]
    corrections: HashMap<String, String>,
    client_seq: Option<u64>,
}

pub struct Lookup {
    ocr: Mutex<Option<OcrEngine>>,
    sequence: AtomicU64,
}

impl Lookup {
    pub fn new() -> Self {
        Self { ocr: Mutex::new(None), sequence: AtomicU64::new(0) }
    }

    pub fn get(&self, req: CaptureRequest, catalogs: &Catalogs, assets: &Path) -> Result<Value, String> {
        if let Some(sequence) = req.client_seq {
            self.sequence.fetch_max(sequence, Ordering::Relaxed);
        }
        let catalog = catalogs.load(CatalogKey::new(&req.lang, &req.game_mode));
        if let Some(text) = req.override_text.as_ref().filter(|text| !text.is_empty()) {
            let matched = catalog.as_ref().and_then(|catalog| req.item_id.as_ref().and_then(|id| catalog.entry_by_id(id)).map(|entry| (entry, "c")).or_else(|| lookup_text(catalog, text, &req.corrections)));
            return Ok(response(text, matched, catalog.as_deref(), None, None));
        }
        let Some(catalog) = catalog.as_ref() else {
            return Ok(response("", None, None, None, None));
        };
        #[cfg(not(windows))]
        return Err("screen capture requires Windows".into());
        #[cfg(windows)]
        self.capture(&req, catalog, assets)
    }

    #[cfg(windows)]
    fn capture(&self, req: &CaptureRequest, catalog: &Catalog, assets: &Path) -> Result<Value, String> {
        let cursor = dact_native::capture::cursor();
        let frontend_cursor = req.cursor_x.zip(req.cursor_y);
        let monitor = cursor.or(frontend_cursor).and_then(|(x, y)| dact_native::capture::monitor_at(x, y));
        let moved = |x: i32, y: i32| {
            cursor.zip(frontend_cursor).map_or((x, y), |((cx, cy), (fx, fy))| (x.saturating_sub(fx).saturating_add(cx), y.saturating_sub(fy).saturating_add(cy)))
        };
        let (x, y) = moved(req.x, req.y);
        let mut attempts = Vec::new();
        if !req.auto {
            if let Some(((gx, gy), (width, height))) = req.ground_x.zip(req.ground_y).zip(req.ground_width.zip(req.ground_height)) {
                let (x, y) = moved(gx, gy);
                attempts.push(("ground", Rect { x, y, width, height }));
            }
        }
        attempts.push(("primary", Rect { x, y, width: req.width, height: req.height }));
        if let Some(mx) = req.mirror_x {
            let x = cursor.zip(frontend_cursor).map_or(mx, |((cx, _), (fx, _))| cx.saturating_sub(req.x.saturating_sub(fx)).saturating_sub(req.width));
            attempts.push(("mirror", Rect { x, y, width: req.width, height: req.height }));
        }
        let mut raw = String::new();
        let scale = if monitor.is_some_and(|[_, top, _, bottom]| bottom - top >= 2000) { 1.0 } else { 1.5 };
        let mut last_attempt = None;
        for (attempt, rectangle) in attempts {
            if req.client_seq.is_some_and(|sequence| sequence < self.sequence.load(Ordering::Relaxed)) {
                return Ok(response("", None, Some(catalog), None, Some("superseded")));
            }
            let bounds = rectangle.clamp(monitor);
            if bounds.width <= 0 || bounds.height <= 0 || i64::from(bounds.width) * i64::from(bounds.height) > 64_000_000 {
                continue;
            }
            let mut pixels = vec![0; bounds.width as usize * bounds.height as usize * 4];
            dact_native::capture::screen(&mut pixels, bounds.x, bounds.y, bounds.width as u32, bounds.height as u32).map_err(|error| error.to_string())?;
            if req.shared || req.auto {
                let mut image = Image::from_bgr(&pixels, bounds.width as usize, bounds.height as usize, 4, attempt == "ground");
                if image.find_panel(attempt != "ground").is_none() && !image.has_nospace_banner() {
                    continue;
                }
            }
            last_attempt = Some(attempt);
            let rgb = rgb_from_screen(&pixels, bounds.width as u32, bounds.height as u32, 4);
            let regions = {
                let mut ocr = self.ocr.lock().map_err(|error| error.to_string())?;
                if ocr.is_none() {
                    *ocr = Some(OcrEngine::open(assets)?);
                }
                let engine = ocr.as_mut().expect("OCR was initialized");
                if attempt == "ground" { engine.read(&rgb, scale)? } else { engine.read_tooltip(&rgb, scale)? }
            };
            if regions.is_empty() {
                continue;
            }
            let has_item = regions.iter().any(|region| !price_or_status(&region.text));
            let mut phrases: Vec<_> = regions.iter().filter(|region| !has_item || !price_or_status(&region.text)).map(|region| region.text.as_str()).collect();
            raw = phrases.join(" ");
            phrases.insert(0, &raw);
            for phrase in phrases {
                if let Some(item) = lookup_text(catalog, unwrap_nospace(phrase).unwrap_or(phrase), &req.corrections) {
                    return Ok(response(&raw, Some(item), Some(catalog), Some(attempt), None));
                }
            }
        }
        Ok(response(&raw, None, Some(catalog), last_attempt, last_attempt.is_none().then_some("skip")))
    }
}

fn lookup_text<'a>(catalog: &'a Catalog, text: &str, corrections: &HashMap<String, String>) -> Option<(&'a Value, &'static str)> {
    let text_lower = text.trim().to_lowercase();
    catalog.match_item(corrections.get(&text_lower).map_or(text, String::as_str))
}

fn response(text: &str, matched: Option<(&Value, &str)>, catalog: Option<&Catalog>, attempt: Option<&str>, tooltip_wait: Option<&str>) -> Value {
    let (entry, kind) = matched.map_or((&Value::Null, None), |(entry, kind)| (entry, Some(kind)));
    let mut response = json!({
        "raw_text": text, "match_kind": kind, "catalog_ready": catalog.is_some(), "attempt": attempt, "tooltip_wait": tooltip_wait,
        "catalog_refreshing": false, "item_id": entry["id"], "item_name": entry["name"], "matched_from": kind.filter(|&kind| kind != "c").map(|_| text),
        "flea_price": entry["flea"], "trader_price": entry["trader"], "price_age_sec": catalog.map(Catalog::age),
        "market_age_sec": catalog.and_then(Catalog::market_age), "price_source": catalog.map(|catalog| catalog.source), "flea_fee_rates": catalog.and_then(Catalog::fee_rates),
        "icon": entry["icon"].as_str().filter(|url| !url.contains("unknown-item")), "is_key": entry["is_key"].as_bool().unwrap_or(false),
        "is_event": false, "usage": [], "gunsmith": [], "faction_by_mode": {}
    });
    for key in ["base_price", "short_name", "width", "height", "weight", "wiki", "slug", "no_flea", "flea_low_24h", "flea_high_24h", "flea_last_low", "flea_last_offer_count", "flea_min_level", "flea_change_48h_pct", "caliber", "caliber_display", "ammo_pack_round_id", "ammo_pack_round_name"] {
        response[key] = entry[key].clone();
    }
    for key in ["sell_for", "barters_for", "barters_using", "buy_for", "used_in_tasks", "crafts_for", "crafts_using", "needed_for_hideout"] {
        response[key] = entry[key].as_array().map_or_else(|| json!([]), |array| json!(array));
    }
    response
}

#[cfg(windows)]
struct Rect {
    x: i32,
    y: i32,
    width: i32,
    height: i32,
}

#[cfg(windows)]
impl Rect {
    fn clamp(mut self, monitor: Option<[i32; 4]>) -> Self {
        if let Some([left, top, right, bottom]) = monitor {
            self.width = self.width.clamp(0, right - left);
            self.height = self.height.clamp(0, bottom - top);
            self.x = self.x.clamp(left, right - self.width);
            self.y = self.y.clamp(top, bottom - self.height);
        }
        self
    }
}
