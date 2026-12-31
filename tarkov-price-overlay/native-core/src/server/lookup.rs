use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

use dact_native::ocr::{price_or_status, rgb_from_screen, unwrap_nospace, OcrEngine};
use dact_native::tooltip::Image;
use dact_native::autoscan::Calibration;
#[cfg(windows)]
use dact_native::capture::CaptureRect as Rect;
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
    pub auto_game_mode: bool,
    #[serde(default)]
    shared: bool,
    #[serde(default)]
    corrections: HashMap<String, String>,
    client_seq: Option<u64>,
}

impl CaptureRequest {
    pub fn follow_mode(&mut self, live: &str, catalogs: &Catalogs) -> Option<String> {
        if !self.auto_game_mode || live == self.game_mode {
            return None;
        }
        let key = CatalogKey::new(&self.lang, live);
        if live == "pvp-season" {
            catalogs.mark_active(key);
            if catalogs.load(key).and_then(|catalog| catalog.market_age()).is_none_or(|age| age >= 48 * 3600) {
                return None;
            }
        }
        Some(std::mem::replace(&mut self.game_mode, live.to_owned()))
    }

    pub fn quest_mode(&self) -> dact_native::quest_tracker::Mode {
        dact_native::quest_tracker::Mode::request(&self.game_mode)
    }

    pub fn language(&self) -> &str { &self.lang }
}

type ItemMatch<'a> = (&'a Value, &'static str);

#[cfg(windows)]
struct CaptureLookup<'a> {
    catalog: &'a Catalog,
    assets: &'a Path,
    scale: f32,
    corrections: &'a HashMap<String, String>,
}

#[cfg(windows)]
type ConfirmedTooltip = (&'static str, Vec<u8>);

pub struct Lookup {
    ocr: Mutex<Option<OcrEngine>>,
    sequence: AtomicU64,
    calibration: Mutex<Calibration>,
    calibration_path: PathBuf,
}

impl Lookup {
    pub fn new(state_directory: &Path) -> Self {
        let calibration_path = state_directory.join("tooltip_wait.json");
        Self { ocr: Mutex::new(None), sequence: AtomicU64::new(0), calibration: Mutex::new(Calibration::load(&calibration_path)), calibration_path }
    }

    pub fn tooltip_off(&self) -> bool {
        self.calibration.lock().unwrap_or_else(std::sync::PoisonError::into_inner).off
    }

    pub fn read_exfil(&self, image: &image::RgbImage, assets: &Path) -> Result<Vec<dact_native::ocr::TextRegion>, String> {
        self.with_ocr(assets, |ocr| ocr.read_exfil(image))
    }

    pub fn with_ocr<T>(&self, assets: &Path, operation: impl FnOnce(&mut OcrEngine) -> Result<T, String>) -> Result<T, String> {
        let mut ocr = self.ocr.lock().map_err(|error| error.to_string())?;
        if ocr.is_none() {
            *ocr = Some(OcrEngine::open(assets)?);
        }
        operation(ocr.as_mut().expect("OCR initialized"))
    }

    fn superseded(&self, sequence: Option<u64>) -> bool {
        sequence.is_some_and(|sequence| sequence < self.sequence.load(Ordering::Relaxed))
    }

    #[cfg(windows)]
    fn wait_for_tooltip(&self, attempts: &[(&'static str, Rect)], sequence: Option<u64>, early_scan: impl FnOnce() -> bool) -> (&'static str, Option<ConfirmedTooltip>) {
        use std::time::{Duration, Instant};
        if std::env::var("TPO_TOOLTIP_WAIT").as_deref() == Ok("0") {
            return ("skip", None);
        }
        let start = Instant::now();
        let off = self.tooltip_off();
        let probe = off && self.calibration.lock().unwrap_or_else(std::sync::PoisonError::into_inner).should_probe();
        let tooltip_now = || -> std::io::Result<Option<ConfirmedTooltip>> {
            for (attempt, rectangle) in attempts.iter().filter(|(attempt, _)| matches!(*attempt, "primary" | "mirror")) {
                let pixels = rectangle.pixels()?;
                let image = Image::from_bgr(&pixels, rectangle.width as usize, rectangle.height as usize, 4, false);
                if image.find_panel(true).is_some() {
                    return Ok(Some((*attempt, pixels)));
                }
            }
            Ok(None)
        };
        let wait = || -> std::io::Result<(&'static str, Option<ConfirmedTooltip>)> {
            if let Some(confirmed) = tooltip_now()? {
                if probe {
                    self.calibration.lock().unwrap_or_else(std::sync::PoisonError::into_inner).record_probe(&self.calibration_path, true);
                }
                return Ok(("present", Some(confirmed)));
            }
            for (_, rectangle) in attempts.iter().filter(|(attempt, _)| *attempt == "ground") {
                let mut image = rectangle.image(true)?;
                if image.find_panel(false).is_some() || image.has_nospace_banner() {
                    return Ok(("label", None));
                }
            }
            for (_, rectangle) in attempts.iter().filter(|(attempt, _)| *attempt == "center") {
                if rectangle.image(true)?.has_nospace_banner() {
                    return Ok(("label", None));
                }
            }
            if self.superseded(sequence) {
                return Ok(("superseded", None));
            }
            let deadline = Instant::now() + Duration::from_millis(600);
            // A tooltip can be fully visible outside the configured capture boxes.
            // Try the existing scan before waiting for a tooltip that is already there.
            if early_scan() {
                return Ok(("scan_present", None));
            }
            if off {
                // Calibration disables repeated polling, but the initial detection
                // still lets a visible tooltip complete without the fixed delay.
                std::thread::sleep(Duration::from_millis(300).saturating_sub(start.elapsed()));
                return Ok(("off", None));
            }
            while Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(50));
                if self.superseded(sequence) {
                    return Ok(("superseded", None));
                }
                if let Some(confirmed) = tooltip_now()? {
                    return Ok(("waited_ok", Some(confirmed)));
                }
            }
            Ok(("waited_none", None))
        };
        wait().unwrap_or(("skip", None))
    }

    pub fn get(&self, req: CaptureRequest, catalogs: &Catalogs, assets: &Path) -> Result<Value, String> {
        if let Some(sequence) = req.client_seq {
            self.sequence.fetch_max(sequence, Ordering::Relaxed);
        }
        let key = CatalogKey::new(&req.lang, &req.game_mode);
        catalogs.mark_active(key);
        let catalog = catalogs.load(key).or_else(|| { catalogs.refresh(key); catalogs.load(key) });
        if let Some(text) = req.override_text.as_ref().filter(|text| !text.is_empty()) {
            let matched = catalog.as_ref().and_then(|catalog| req.item_id.as_ref().and_then(|id| catalog.entry_by_id(id)).map(|entry| (entry, "c")).or_else(|| lookup_text(catalog, text, &req.corrections)));
            let mut result = response(text, matched, catalog.as_deref(), None, None);
            result["catalog_refreshing"] = json!(catalogs.refreshing(key));
            return Ok(result);
        }
        let Some(catalog) = catalog.as_ref() else {
            let mut result = response("", None, None, None, None);
            result["catalog_refreshing"] = json!(catalogs.refreshing(key));
            return Ok(result);
        };
        #[cfg(not(windows))]
        return Err("screen capture requires Windows".into());
        #[cfg(windows)]
        {
            let mut result = self.capture(&req, catalog, assets)?;
            result["catalog_refreshing"] = json!(catalogs.refreshing(key));
            Ok(result)
        }
    }

    #[cfg(windows)]
    fn read_attempt<'a>(&self, bounds: Rect, attempt: &str, context: &CaptureLookup<'a>, detect: bool) -> Result<(String, Option<ItemMatch<'a>>), String> {
        let pixels = bounds.pixels().map_err(|error| error.to_string())?;
        self.read_pixels(&pixels, bounds.width, bounds.height, attempt, context, detect)
    }

    #[cfg(windows)]
    fn read_pixels<'a>(&self, pixels: &[u8], width: i32, height: i32, attempt: &str, context: &CaptureLookup<'a>, detect: bool) -> Result<(String, Option<ItemMatch<'a>>), String> {
        if detect || attempt == "center" {
            let mut image = Image::from_bgr(pixels, width as usize, height as usize, 4, matches!(attempt, "ground" | "center"));
            let panel = image.find_panel(attempt != "ground").is_some();
            let banner = image.has_nospace_banner();
            if attempt == "center" && !banner || detect && !panel && !banner {
                return Ok((String::new(), None));
            }
        }
        let rgb = rgb_from_screen(pixels, width as u32, height as u32, 4);
        let regions = {
            let mut ocr = self.ocr.lock().map_err(|error| error.to_string())?;
            if ocr.is_none() {
                *ocr = Some(OcrEngine::open(context.assets)?);
            }
            let engine = ocr.as_mut().expect("OCR was initialized");
            if matches!(attempt, "ground" | "center" | "wide") { engine.read(&rgb, context.scale)? } else { engine.read_tooltip(&rgb, context.scale)? }
        };
        let has_item = regions.iter().any(|region| !price_or_status(&region.text));
        let mut phrases: Vec<_> = regions.iter().filter(|region| !has_item || !price_or_status(&region.text)).map(|region| region.text.as_str()).collect();
        let raw = phrases.join(" ");
        if phrases.len() != 1 {
            phrases.insert(0, &raw);
        }
        let matched = phrases.into_iter().filter_map(|phrase| {
            let unwrapped = unwrap_nospace(phrase);
            if attempt == "center" && unwrapped.is_none() {
                return None;
            }
            lookup_text(context.catalog, unwrapped.unwrap_or(phrase), context.corrections)
        }).next();
        Ok((raw, matched))
    }

    #[cfg(windows)]
    fn scan<'a>(&self, cursor: (i32, i32), monitor: [i32; 4], context: &CaptureLookup<'a>, req: &CaptureRequest) -> (String, Option<ItemMatch<'a>>, Value) {
        let screen_height = monitor[3] - monitor[1];
        let hw = (900.0 * f64::from(screen_height) / 1440.0) as i32;
        let hh = (300.0 * f64::from(screen_height) / 1440.0) as i32;
        let wide = Rect { x: cursor.0 - hw, y: cursor.1 - hh, width: hw * 2, height: hh * 2 }.clamp(Some(monitor));
        let Ok(pixels) = wide.pixels() else {
            return (String::new(), None, json!({"found": 0}));
        };
        let image = Image::from_bgr(&pixels, wide.width as usize, wide.height as usize, 4, false);
        let panels = image.find_near(screen_height, cursor.0 - wide.x, cursor.1 - wide.y);
        let mut info = json!({"found": panels.len()});
        for panel in panels.into_iter().take(2) {
            if self.superseded(req.client_seq) {
                break;
            }
            let (x, y, w, h) = panel.bounds();
            // Read the same captured panel that passed the shape check. A
            // second screen capture can sample a moved or vanished tooltip.
            let stride = wide.width as usize * 4;
            let mut panel_pixels = Vec::with_capacity(w as usize * h as usize * 4);
            for row in y..y + h {
                let offset = row as usize * stride + x as usize * 4;
                panel_pixels.extend_from_slice(&pixels[offset..offset + w as usize * 4]);
            }
            if let Ok((text, Some(item))) = self.read_pixels(&panel_pixels, w as i32, h as i32, "scan", context, false) {
                info["dx"] = json!(wide.x + x as i32 - cursor.0);
                info["dy"] = json!(wide.y + y as i32 - cursor.1);
                info["w"] = json!(w);
                info["h"] = json!(h);
                return (text, Some(item), info);
            }
        }
        info["blk"] = json!(u8::from(pixels.chunks_exact(4).all(|pixel| pixel[..3].iter().all(|value| *value < 8))));
        info["wm"] = json!(dact_native::capture::foreground_mode(cursor.0, cursor.1));
        (String::new(), None, info)
    }

    #[cfg(windows)]
    fn capture(&self, req: &CaptureRequest, catalog: &Catalog, assets: &Path) -> Result<Value, String> {
        let cursor = dact_native::capture::cursor();
        let frontend_cursor = req.cursor_x.zip(req.cursor_y);
        let cursor_at = cursor.or(frontend_cursor);
        let monitor = cursor_at.and_then(|(x, y)| dact_native::capture::monitor_at(x, y));
        let moved = |x: i32, y: i32| cursor.zip(frontend_cursor).map_or((x, y), |((cx, cy), (fx, fy))| (x.saturating_sub(fx).saturating_add(cx), y.saturating_sub(fy).saturating_add(cy)));
        let (x, y) = moved(req.x, req.y);
        let primary = Rect { x, y, width: req.width, height: req.height };
        let mut attempts = vec![("primary", primary)];
        if let Some(mx) = req.mirror_x {
            let x = cursor.zip(frontend_cursor).map_or(mx, |((cx, _), (fx, _))| cx.saturating_sub(req.x.saturating_sub(fx)).saturating_sub(req.width));
            attempts.push(("mirror", Rect { x, y, width: req.width, height: req.height }));
        }
        if !req.auto {
            if let Some(((gx, gy), (width, height))) = req.ground_x.zip(req.ground_y).zip(req.ground_width.zip(req.ground_height)) {
                let (x, y) = moved(gx, gy);
                attempts.push(("ground", Rect { x, y, width, height }));
            }
        }
        let center = monitor.map(|[left, top, right, bottom]| Rect { x: left + (right - left) / 2 - 360, y: top + (bottom - top) / 2 - 100, width: 720, height: 200 }.clamp(monitor));
        if !req.auto {
            if let Some(center) = center {
                attempts.push(("center", center));
            }
        }
        let mut attempts: Vec<_> = attempts.into_iter().map(|(attempt, rect)| (attempt, rect.clamp(monitor))).filter(|(_, rect)| rect.width > 0 && rect.height > 0).collect();
        let scale = if monitor.is_some_and(|[_, top, _, bottom]| bottom - top >= 2000) { 1.0 } else { 1.5 };
        let context = CaptureLookup { catalog, assets, scale, corrections: &req.corrections };
        let mut best = String::new();
        let mut matched = None;
        let mut used = None;
        let mut scan = Value::Null;
        let mut scan_ms = 0;
        let before = std::time::Instant::now();
        let (tip_state, confirmed) = self.wait_for_tooltip(&attempts, req.client_seq, || {
            if req.auto {
                return false;
            }
            let Some((cursor, monitor)) = cursor_at.zip(monitor) else {
                return false;
            };
            let start = std::time::Instant::now();
            let (raw, item, info) = self.scan(cursor, monitor, &context, req);
            scan_ms += start.elapsed().as_millis();
            scan = info;
            if item.is_some() {
                best = raw;
                matched = item;
                used = Some("scan");
            }
            item.is_some()
        });
        let wait_ms = before.elapsed().as_millis().saturating_sub(scan_ms);
        if let Some(index) = attempts.iter().position(|(attempt, _)| confirmed.as_ref().is_some_and(|(name, _)| name == attempt)) {
            attempts.swap(0, index);
        }
        let mut count = 0;
        let mut elapsed = 0u128;
        let shared_lite = req.auto || req.shared && matches!(tip_state, "waited_none" | "off");
        if shared_lite {
            attempts.retain(|(attempt, _)| *attempt != "center");
        }
        for (attempt, bounds) in attempts {
            if self.superseded(req.client_seq) {
                return Ok(response(&best, None, Some(catalog), Some("superseded"), Some("superseded")));
            }
            if matched.is_some() {
                break;
            }
            if attempt == "center" {
                continue;
            }
            let start = std::time::Instant::now();
            let result = match &confirmed {
                Some((name, pixels)) if *name == attempt => self.read_pixels(pixels, bounds.width, bounds.height, attempt, &context, false),
                _ => self.read_attempt(bounds, attempt, &context, req.auto),
            };
            elapsed += start.elapsed().as_millis();
            count += 1;
            let Ok((raw, item)) = result else {
                continue;
            };
            if item.is_some() || raw.len() > best.len() {
                best = raw;
                used = Some(attempt);
            }
            if item.is_some() {
                matched = item;
                break;
            }
        }
        if (matched.is_none() || matches!(used, Some("primary" | "mirror")) && matches!(tip_state, "waited_none" | "off")) && !self.superseded(req.client_seq) {
            if let Some((cursor, monitor)) = cursor_at.zip(monitor) {
                let start = std::time::Instant::now();
                let (raw, item, info) = self.scan(cursor, monitor, &context, req);
                scan_ms += start.elapsed().as_millis();
                scan = info;
                if item.is_some() {
                    if matched.is_some() {
                        scan["over"] = json!(1);
                    }
                    best = raw;
                    matched = item;
                    used = Some("scan");
                }
            }
        }
        if matched.is_none() && !shared_lite && !self.superseded(req.client_seq) {
            if let Some(center) = center {
                let start = std::time::Instant::now();
                let result = self.read_attempt(center, "center", &context, false);
                elapsed += start.elapsed().as_millis();
                count += 1;
                if let Ok((raw, Some(item))) = result {
                    best = raw;
                    matched = Some(item);
                    used = Some("center");
                }
            }
            if matched.is_none() && best.is_empty() {
                let wide = Rect { x: x.saturating_sub((f64::from(req.width) * 0.3) as i32), y: y.saturating_sub(req.height / 2), width: (f64::from(req.width) * 1.6) as i32, height: req.height.saturating_mul(2) }.clamp(monitor);
                let start = std::time::Instant::now();
                let result = self.read_attempt(wide, "wide", &context, false);
                elapsed += start.elapsed().as_millis();
                count += 1;
                if let Ok((raw, item)) = result {
                    if !raw.is_empty() || item.is_some() {
                        best = raw;
                        matched = item;
                        used = Some("wide");
                    }
                }
            }
        }
        self.calibration.lock().unwrap_or_else(std::sync::PoisonError::into_inner).learn(&self.calibration_path, tip_state, matched.is_some(), used);
        let mut result = response(&best, matched, Some(catalog), used, Some(tip_state));
        result["scan"] = scan;
        result["mon"] = json!(monitor.map(|[left, top, right, bottom]| [right - left, bottom - top]));
        result["timing"] = json!({"w": wait_ms, "c": 0, "o": elapsed, "m": 0, "a": count, "s": scan_ms});
        Ok(result)
    }
}

fn lookup_text<'a>(catalog: &'a Catalog, text: &str, corrections: &HashMap<String, String>) -> Option<ItemMatch<'a>> {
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
    for key in ["base_price", "short_name", "width", "height", "weight", "wiki", "slug", "no_flea", "flea_low_24h", "flea_high_24h", "flea_last_low", "flea_last_offer_count", "flea_min_level", "flea_change_48h_pct", "caliber", "caliber_display", "ammo_pack_round_id", "ammo_pack_round_name", "poster"] {
        response[key] = entry[key].clone();
    }
    for key in ["sell_for", "barters_for", "barters_using", "buy_for", "used_in_tasks", "crafts_for", "crafts_using", "needed_for_hideout"] {
        response[key] = entry[key].as_array().map_or_else(|| json!([]), |array| json!(array));
    }
    response
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn scan_match_skips_tooltip_wait_even_with_calibration_off() {
        let directory = tempfile::tempdir().unwrap();
        let lookup = Lookup::new(directory.path());
        for off in [false, true] {
            lookup.calibration.lock().unwrap().off = off;
            assert_eq!(lookup.wait_for_tooltip(&[], None, || true), ("scan_present", None));
        }
    }

    #[test]
    fn superseded_lookup_does_not_scan() {
        let directory = tempfile::tempdir().unwrap();
        let lookup = Lookup::new(directory.path());
        lookup.sequence.store(2, Ordering::Relaxed);
        assert_eq!(lookup.wait_for_tooltip(&[], Some(1), || panic!("superseded lookup should not scan")), ("superseded", None));
    }
}
