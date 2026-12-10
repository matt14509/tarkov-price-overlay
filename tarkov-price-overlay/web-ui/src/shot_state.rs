use std::collections::HashMap;

pub const DEFAULT_AUTO_KEY: &str = "Pause";
#[cfg(target_arch = "wasm32")]
pub const DEFAULT_GAME_KEY: &str = "PrintScreen";

#[derive(Clone, Debug, Default, PartialEq)]
#[cfg_attr(target_arch = "wasm32", derive(serde::Deserialize, serde::Serialize))]
pub struct Status {
    pub enabled: bool,
    pub in_game: bool,
    #[cfg_attr(target_arch = "wasm32", serde(skip_serializing_if = "Option::is_none"))]
    pub in_raid: Option<bool>,
    pub interval_ms: Option<u32>,
    pub count: u32,
    pub error: Option<String>,
    pub key: Option<String>,
    #[cfg_attr(
        target_arch = "wasm32",
        serde(default, deserialize_with = "present_key", skip_serializing_if = "Option::is_none")
    )]
    pub manual_key: Option<Option<String>>,
    pub game_key: Option<String>,
}

#[cfg(target_arch = "wasm32")]
fn present_key<'de, D: serde::Deserializer<'de>>(input: D) -> Result<Option<Option<String>>, D::Error> {
    serde::Deserialize::deserialize(input).map(Some)
}

pub struct View {
    pub state: &'static str,
    pub label: String,
    pub title: String,
}

pub fn shot_view(status: Option<&Status>, text: &HashMap<String, String>) -> View {
    let localized = |id: &str, default: &str| {
        text.get(id).map_or_else(|| default.to_owned(), Clone::clone)
    };
    let key = status.and_then(|value| value.key.as_deref()).unwrap_or(DEFAULT_AUTO_KEY);
    let title = localized("radarAutoShotHint", "").replacen("{key}", key, 1);
    let (state, label) = match status.filter(|status| status.enabled) {
        None => ("off", localized("radarAutoShotOff", "{key}").replacen("{key}", key, 1)),
        Some(status) if status.in_raid == Some(false) => ("wait", localized("radarAutoShotRaidWait", "Paused outside raid [{key}]").replacen("{key}", key, 1)),
        Some(status) if status.error.as_deref() == Some("uipi") => {
            let error = localized("radarAutoShotErr", "Admin required");
            return View { state: "err", title: error.clone(), label: error };
        }
        Some(status) if !status.in_game => ("wait", localized("radarAutoShotWait", "Wait").replacen("{key}", key, 1)),
        Some(_) => ("on", localized("radarAutoShotOn", "On")),
    };
    View { state, label, title }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn displays_disabled_unfocused_active_and_blocked_states() {
        let text = [
            ("radarAutoShotOff", "Auto shot [{key}]"),
            ("radarAutoShotWait", "Wait game [{key}]"),
            ("radarAutoShotRaidWait", "Paused outside raid [{key}]"),
            ("radarAutoShotHint", "Press {key}"),
            ("radarAutoShotOn", "Auto shot 3s"),
            ("radarAutoShotErr", "Run as admin"),
        ].map(|(key, value)| (key.to_owned(), value.to_owned())).into_iter().collect();
        let off = shot_view(None, &text);
        assert_eq!((off.state, off.label.as_str(), off.title.as_str()), ("off", "Auto shot [Pause]", "Press Pause"));
        let mut status = Status { enabled: true, key: Some("F10".to_owned()), ..Status::default() };
        let waiting = shot_view(Some(&status), &text);
        assert_eq!((waiting.state, waiting.label.as_str(), waiting.title.as_str()), ("wait", "Wait game [F10]", "Press F10"));
        status.in_game = true;
        status.in_raid = Some(false);
        let paused = shot_view(Some(&status), &text);
        assert_eq!((paused.state, paused.label.as_str()), ("wait", "Paused outside raid [F10]"));
        status.in_raid = Some(true);
        assert_eq!(shot_view(Some(&status), &text).label, "Auto shot 3s");
        status.error = Some("uipi".to_owned());
        let blocked = shot_view(Some(&status), &text);
        assert_eq!((blocked.state, blocked.label.as_str(), blocked.title.as_str()), ("err", "Run as admin", "Run as admin"));
    }
}
