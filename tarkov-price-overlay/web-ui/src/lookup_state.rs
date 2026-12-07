const SHARED_SHOT_WINDOW_MS: f64 = 6000.0;

#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen)]
pub fn lookup_target(passthrough: bool, matched: bool, wide: bool) -> String {
    if matched || !passthrough {
        "result"
    } else if wide {
        "keep"
    } else {
        "map"
    }.to_owned()
}

#[derive(Debug, PartialEq)]
#[cfg_attr(target_arch = "wasm32", derive(serde::Serialize))]
struct Press {
    reveal: bool,
    loading: bool,
}

fn press(passthrough: bool, map_shown: bool, wide: bool) -> Press {
    Press {
        reveal: !passthrough || map_shown || wide,
        loading: !passthrough,
    }
}

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn lookup_press(passthrough: bool, map_shown: bool, wide: bool) -> Result<wasm_bindgen::JsValue, wasm_bindgen::JsValue> {
    Ok(serde_wasm_bindgen::to_value(&press(passthrough, map_shown, wide))?)
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen)]
pub fn lookup_screenshot(wide: bool, passthrough: bool, lookup_in_flight: bool, ms_since_press: f64, ms_since_toggle: f64) -> String {
    // A screenshot caused by the hide shortcut must never make the map reappear.
    if passthrough && ms_since_toggle < SHARED_SHOT_WINDOW_MS {
        "quiet"
    } else if wide || (passthrough && (lookup_in_flight || ms_since_press < SHARED_SHOT_WINDOW_MS)) {
        "refresh"
    } else {
        "popup"
    }.to_owned()
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen)]
pub fn lookup_unexamined(text: &str) -> bool {
    const UNKNOWN: &[u8] = b"unknown item";
    let bytes = text.as_bytes();
    let word = |byte: u8| byte.is_ascii_alphanumeric() || byte == b'_';
    text.contains("알 수 없는 아이템") || bytes.windows(UNKNOWN.len()).enumerate().any(|(index, phrase)| {
        phrase.eq_ignore_ascii_case(UNKNOWN)
            && (index == 0 || !word(bytes[index - 1]))
            && bytes.get(index + UNKNOWN.len()).is_none_or(|&byte| !word(byte))
    })
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen)]
pub fn lookup_miss(raw: &str) -> String {
    let text = raw.trim_matches(|ch: char| (ch.is_whitespace() && ch != '\u{85}') || ch == '\u{feff}');
    let is_cjk = |ch: char| ('一'..='鿿').contains(&ch);
    let has_name = |ch: char| ch.is_ascii_alphabetic()
        || ('가'..='힣').contains(&ch) || ('Ѐ'..='ӿ').contains(&ch) || is_cjk(ch);
    let min_len = if text.chars().any(is_cjk) { 2 } else { 3 };
    if text.is_empty() {
        "empty"
    } else if lookup_unexamined(text) {
        "unexamined"
    } else if text.encode_utf16().count() < min_len || !text.chars().any(has_name) {
        "junk"
    } else {
        "no_match"
    }.to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_key_misses_reveal_only_the_map_and_hide_shortcuts_stay_quiet() {
        assert_eq!(press(true, false, false), Press { reveal: false, loading: false });
        assert_eq!(press(true, true, false), Press { reveal: true, loading: false });
        assert_eq!(press(false, false, false), Press { reveal: true, loading: true });
        assert_eq!(lookup_target(true, false, false), "map");
        assert_eq!(lookup_target(true, false, true), "keep");
        assert_eq!(lookup_target(true, true, false), "result");
        assert_eq!(lookup_target(false, false, false), "result");
        assert_eq!(lookup_screenshot(true, true, true, 100.0, 5999.0), "quiet");
        assert_eq!(lookup_screenshot(false, true, false, 5999.0, 6000.0), "refresh");
        assert_eq!(lookup_screenshot(false, true, false, 6000.0, 6000.0), "popup");
        assert_eq!(lookup_screenshot(false, true, true, 6000.0, 6000.0), "refresh");
    }

    #[test]
    fn recognizes_unexamined_items_and_multilingual_names() {
        for (text, want) in [
            (" \u{feff} ", "empty"),
            (" -- ", "junk"),
            ("AK", "junk"),
            ("Болт", "no_match"),
            ("钥匙", "no_match"),
            ("알 수 없는 아이템", "unexamined"),
            ("[UNKNOWN ITEM]", "unexamined"),
            ("pre_unknown item", "no_match"),
        ] {
            assert_eq!(lookup_miss(text), want);
        }
    }
}
