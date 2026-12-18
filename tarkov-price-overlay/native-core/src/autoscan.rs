use std::path::Path;
use std::time::Instant;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::game_paths;

const CALIB_VERSION: u64 = 3;
const WINDOW: usize = 12;

#[derive(Default, Deserialize, Serialize)]
#[serde(default)]
pub struct Calibration {
    pub off: bool,
    hist: String,
    saved_hist: Option<String>,
    n_off: u64,
    probe_hits: u64,
}

impl Calibration {
    pub fn load(path: &Path) -> Self {
        let value = game_paths::read_json(path).unwrap_or_default();
        if value["calib"].as_u64() != Some(CALIB_VERSION) {
            return Self::default();
        }
        let mut hist: String = value["hist"].as_str().unwrap_or_default().chars().filter(|ch| matches!(ch, 'h' | 'm')).collect();
        hist.drain(..hist.len().saturating_sub(WINDOW));
        Self { off: value["off"].as_bool().unwrap_or(false), saved_hist: Some(hist.clone()), hist, ..Self::default() }
    }

    fn save(&mut self, path: &Path) {
        let value = json!({"calib": CALIB_VERSION, "off": self.off, "hist": self.hist, "ts": chrono::Utc::now().timestamp()});
        match game_paths::save_json(path, &value) {
            Ok(()) => self.saved_hist = Some(self.hist.clone()),
            Err(error) => eprintln!("[tooltip] calibration save failed: {error}"),
        }
    }

    pub fn learn(&mut self, path: &Path, tip_state: &str, found: bool, attempt: Option<&str>) {
        if self.off {
            return;
        }
        let mark = match tip_state {
            "present" | "waited_ok" => 'h',
            "waited_none" if found && matches!(attempt, Some("primary" | "mirror")) => 'm',
            _ => return,
        };
        self.hist.push(mark);
        self.hist.drain(..self.hist.len().saturating_sub(WINDOW));
        let n = self.hist.len();
        let misses = self.hist.bytes().filter(|&ch| ch == b'm').count();
        if self.hist.ends_with("mmmm") || (n >= 8 && 4 * misses >= 3 * n) {
            self.off = true;
            self.probe_hits = 0;
            self.n_off = 0;
            self.save(path);
        } else if n.is_multiple_of(6) && self.saved_hist.as_deref() != Some(&self.hist) {
            self.save(path);
        }
    }

    pub fn should_probe(&mut self) -> bool {
        self.n_off += 1;
        self.n_off.is_multiple_of(30)
    }

    pub fn record_probe(&mut self, path: &Path, seen: bool) {
        if !seen || !self.off {
            return;
        }
        self.probe_hits += 1;
        if self.probe_hits >= 3 {
            self.off = false;
            self.hist.clear();
            self.probe_hits = 0;
            self.save(path);
        }
    }
}

#[derive(Deserialize)]
pub struct PeekRequest {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub mirror_x: Option<i32>,
    pub cursor_x: Option<i32>,
    pub cursor_y: Option<i32>,
}

pub fn peek(request: PeekRequest) -> Value {
    let start = Instant::now();
    #[cfg(windows)]
    let result = (|| -> std::io::Result<bool> {
        use crate::capture::{monitor_at, CaptureRect};
        let monitor = request.cursor_x.zip(request.cursor_y).and_then(|(x, y)| monitor_at(x, y));
        for x in std::iter::once(request.x).chain(request.mirror_x) {
            let bounds = CaptureRect { x, y: request.y, width: request.width, height: request.height }.clamp(monitor);
            if bounds.image(false)?.find_panel(true).is_some() {
                return Ok(true);
            }
        }
        Ok(false)
    })();
    #[cfg(not(windows))]
    let result: std::io::Result<bool> = Err(std::io::Error::other("screen capture requires Windows"));
    match result {
        Ok(hit) => json!({"tooltip": hit, "ms": (start.elapsed().as_secs_f64() * 10000.0).round() / 10.0}),
        Err(error) => json!({"tooltip": false, "error": error.to_string()}),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn learns_misses_and_recovers_after_three_probes() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("tooltip_wait.json");
        let mut state = Calibration::default();
        for _ in 0..3 {
            state.learn(&path, "waited_none", true, Some("primary"));
            assert!(!state.off);
        }
        state.learn(&path, "waited_none", true, Some("mirror"));
        assert!(Calibration::load(&path).off);
        for _ in 0..3 {
            for _ in 0..29 {
                assert!(!state.should_probe());
            }
            assert!(state.should_probe());
            state.record_probe(&path, true);
        }
        assert!(!state.off);
        assert!(!Calibration::load(&path).off);
    }

    #[test]
    fn uses_miss_ratio_and_avoids_redundant_writes() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("tooltip_wait.json");
        let mut state = Calibration::default();
        for _ in 0..2 {
            state.learn(&path, "present", true, Some("primary"));
            for _ in 0..3 {
                state.learn(&path, "waited_none", true, Some("primary"));
            }
        }
        assert!(state.off);
        let mut state = Calibration::default();
        for _ in 0..12 {
            state.learn(&path, "present", true, Some("primary"));
        }
        std::fs::remove_file(&path).unwrap();
        for _ in 0..30 {
            state.learn(&path, "present", true, Some("primary"));
        }
        assert!(!path.exists());
        state.learn(&path, "waited_none", true, Some("primary"));
        assert!(path.exists());
        game_paths::save_json(&path, &json!({"calib": 0, "off": true})).unwrap();
        assert!(!Calibration::load(&path).off);
    }
}
