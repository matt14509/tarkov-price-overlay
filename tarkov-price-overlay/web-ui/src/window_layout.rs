#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(target_arch = "wasm32", derive(serde::Deserialize, serde::Serialize))]
struct Rect {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Side {
    Left,
    #[default]
    Right,
    Top,
    Bottom,
}

impl Side {
    fn parse(value: &str) -> Self {
        match value {
            "left" => Self::Left,
            "top" => Self::Top,
            "bottom" => Self::Bottom,
            _ => Self::Right,
        }
    }

    #[cfg(target_arch = "wasm32")]
    fn name(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Right => "right",
            Self::Top => "top",
            Self::Bottom => "bottom",
        }
    }
}

fn monitor_rect(window: Rect, monitors: &[Rect]) -> Option<Rect> {
    let center_x = window.x + window.w / 2.0;
    let center_y = window.y + window.h / 2.0;
    let centered = monitors.iter().find(|area| {
        center_x >= area.x && center_x < area.x + area.w
            && center_y >= area.y && center_y < area.y + area.h
    });
    centered.or_else(|| {
        let mut best = 0.0;
        let mut chosen = None;
        for area in monitors {
            let width = (window.x + window.w).min(area.x + area.w) - window.x.max(area.x);
            let height = (window.y + window.h).min(area.y + area.h) - window.y.max(area.y);
            let overlap = width.max(0.0) * height.max(0.0);
            if overlap > best {
                best = overlap;
                chosen = Some(area);
            }
        }
        chosen
    }).copied()
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen)]
pub fn overlay_classes(wide: bool, side: &str, portrait: bool, pip: bool, dodging: bool, settling: bool) -> String {
    let side = Side::parse(side);
    let stacked = wide && (portrait || matches!(side, Side::Top | Side::Bottom));
    let mut classes = "overlay".to_owned();
    for (enabled, name) in [
        (wide, " wide"), (wide && side == Side::Left, " map-left"),
        (stacked, " stack"), (stacked && side == Side::Top, " map-top"),
        (wide && portrait, " portrait"), (pip, " pip"), (dodging, " dodge"), (settling, " settling"),
    ] {
        if enabled {
            classes.push_str(name);
        }
    }
    classes
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen)]
pub fn wide_side_code(side: &str) -> String {
    match Side::parse(side) {
        Side::Left => "L",
        Side::Right => "R",
        Side::Top => "T",
        Side::Bottom => "B",
    }.to_owned()
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen)]
pub fn wide_side_reserve(vertical: bool, hidden: bool, width: f64) -> f64 {
    if vertical || hidden { 0.0 } else { width }
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen)]
pub fn portrait_side_height(window_height: f64, requested: Option<f64>, minimum: f64) -> f64 {
    let maximum = (window_height * 0.33).min(520.0).round();
    let Some(requested) = requested.filter(|height| height.is_finite()) else { return maximum };
    requested.ceil().max(minimum.min(maximum)).min(maximum)
}

#[cfg(target_arch = "wasm32")]
mod browser {
    use super::*;
    use wasm_bindgen::prelude::*;

    const WIDE_SIDE_KEY: &str = "tarkov.wideMode.mapSide";

    fn storage() -> Option<web_sys::Storage> {
        web_sys::window()?.local_storage().ok().flatten()
    }

    fn panel_key(bottom: bool) -> &'static str {
        if bottom { "tarkov.radar.hideBottom" } else { "tarkov.radar.hideSide" }
    }

    #[wasm_bindgen]
    pub fn load_wide_side() -> String {
        let value = storage().and_then(|storage| storage.get_item(WIDE_SIDE_KEY).ok().flatten());
        Side::parse(value.as_deref().unwrap_or("")).name().to_owned()
    }

    #[wasm_bindgen]
    pub fn save_wide_side(side: &str) -> bool {
        storage().is_some_and(|storage| storage.set_item(WIDE_SIDE_KEY, Side::parse(side).name()).is_ok())
    }

    #[wasm_bindgen]
    pub fn load_map_collapsed(bottom: bool) -> bool {
        storage().and_then(|storage| storage.get_item(panel_key(bottom)).ok().flatten()).as_deref() == Some("1")
    }

    #[wasm_bindgen]
    pub fn save_map_collapsed(bottom: bool, collapsed: bool) -> bool {
        storage().is_some_and(|storage| storage.set_item(panel_key(bottom), if collapsed { "1" } else { "0" }).is_ok())
    }

    #[wasm_bindgen]
    pub fn wide_monitor_rect(window: JsValue, monitors: JsValue) -> Result<JsValue, JsValue> {
        let window: Rect = serde_wasm_bindgen::from_value(window)?;
        let monitors: Vec<Rect> = serde_wasm_bindgen::from_value(monitors)?;
        Ok(monitor_rect(window, &monitors).map_or(Ok(JsValue::NULL), |rect| serde_wasm_bindgen::to_value(&rect))?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wide_layout_stacks_without_reordering_portrait_windows() {
        assert_eq!(overlay_classes(true, "left", true, false, false, false), "overlay wide map-left stack portrait");
        assert_eq!(overlay_classes(true, "top", false, false, false, false), "overlay wide stack map-top");
        assert_eq!(overlay_classes(true, "bottom", false, false, false, false), "overlay wide stack");
        assert_eq!(overlay_classes(false, "top", true, true, true, true), "overlay pip dodge settling");
        assert_eq!(["left", "right", "top", "bottom", "invalid"].map(wide_side_code), ["L", "R", "T", "B", "R"]);
        assert_eq!(wide_side_reserve(false, false, 312.0), 312.0);
        assert_eq!(wide_side_reserve(true, false, 312.0), 0.0);
        assert_eq!(wide_side_reserve(false, true, 312.0), 0.0);
        assert_eq!(portrait_side_height(1080.0, None, 0.0), 356.0);
        assert_eq!(portrait_side_height(1080.0, Some(42.3), 0.0), 43.0);
        assert_eq!(portrait_side_height(1080.0, Some(42.3), 300.0), 300.0);
        assert_eq!(portrait_side_height(2160.0, Some(875.0), 0.0), 520.0);
    }

    #[test]
    fn fills_the_monitor_selected_by_center_then_overlap() {
        let rect = |x, y, w, h| Rect { x, y, w, h };
        let monitors = [
            rect(0.0, 0.0, 2560.0, 1440.0),
            rect(2560.0, 358.0, 1920.0, 1080.0),
            rect(-1920.0, 357.0, 1920.0, 1080.0),
        ];
        for (window, expected) in [
            (rect(100.0, 50.0, 1600.0, 900.0), Some(monitors[0])),
            (rect(2057.0, 505.0, 2048.0, 1152.0), Some(monitors[1])),
            (rect(1200.0, 300.0, 1600.0, 900.0), Some(monitors[0])),
            (rect(-1900.0, 400.0, 2400.0, 1300.0), Some(monitors[2])),
            (rect(2300.0, -200.0, 420.0, 300.0), Some(monitors[0])),
            (rect(9000.0, 9000.0, 400.0, 300.0), None),
        ] {
            assert_eq!(monitor_rect(window, &monitors), expected);
        }
        assert_eq!(monitor_rect(rect(0.0, 0.0, 400.0, 300.0), &[]), None);
    }
}
