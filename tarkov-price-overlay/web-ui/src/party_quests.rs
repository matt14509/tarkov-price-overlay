use serde::{Deserialize, Serialize};
use std::collections::HashSet;

const PREFIX: &str = "TPOQ1:";
pub(crate) const MAX_CODE_BYTES: usize = 262_144;
const MAX_GOALS: usize = 256;
const MODES: &[&str] = &["regular", "pve", "pvp-season"];

#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct Goal {
    name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    objective: String,
    p: [f64; 3],
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct Snapshot {
    room: String,
    mid: String,
    map: String,
    mode: String,
    at: u64,
    goals: Vec<Goal>,
}

impl Snapshot {
    fn valid(&self) -> bool {
        self.room.len() == 6
            && self.room.bytes().all(|b| b"23456789ABCDEFGHJKMNPQRSTUVWXYZ".contains(&b))
            && (4..=40).contains(&self.mid.len())
            && self.mid.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
            && (1..=40).contains(&self.map.len())
            && self.map.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
            && MODES.contains(&self.mode.as_str())
            && (1..=9_007_199_254_740_991).contains(&self.at)
            && self.goals.len() <= MAX_GOALS
            && self.goals.iter().all(Goal::valid)
    }

    fn deduplicate(&mut self) {
        let mut seen = HashSet::new();
        self.goals.retain_mut(|goal| {
            goal.p = goal.p.map(|v| if v == 0.0 { 0.0 } else { v });
            seen.insert((goal.name.clone(), goal.objective.clone(), goal.p.map(f64::to_bits)))
        });
    }

    fn encode(mut self) -> Option<String> {
        self.deduplicate();
        if !self.valid() {
            return None;
        }
        let code = format!("{PREFIX}{}", serde_json::to_string(&self).ok()?);
        (code.len() <= MAX_CODE_BYTES).then_some(code)
    }

    fn decode(code: &str) -> Option<Self> {
        let code = code.trim();
        if code.len() > MAX_CODE_BYTES {
            return None;
        }
        let mut snapshot: Self = serde_json::from_str(code.strip_prefix(PREFIX)?).ok()?;
        if !snapshot.valid() {
            return None;
        }
        snapshot.deduplicate();
        Some(snapshot)
    }
}

impl Goal {
    fn valid(&self) -> bool {
        !self.name.trim().is_empty()
            && self.name.chars().count() <= 160
            && self.objective.chars().count() <= 320
            && !self.name.chars().chain(self.objective.chars()).any(char::is_control)
            && self.p.iter().all(|v| v.is_finite() && v.abs() <= 100_000.0)
    }
}

#[cfg(target_arch = "wasm32")]
mod wasm {
    use super::Snapshot;
    use wasm_bindgen::prelude::*;

    #[wasm_bindgen]
    pub fn encode_party_quests(snapshot: JsValue) -> Option<String> {
        serde_wasm_bindgen::from_value::<Snapshot>(snapshot).ok()?.encode()
    }

    #[wasm_bindgen]
    pub fn decode_party_quests(code: &str) -> JsValue {
        Snapshot::decode(code)
            .and_then(|snapshot| serde_wasm_bindgen::to_value(&snapshot).ok())
            .unwrap_or(JsValue::NULL)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snapshot() -> Snapshot {
        Snapshot {
            room: "ABCDE2".into(),
            mid: "player123".into(),
            map: "customs".into(),
            mode: "regular".into(),
            at: 1_800_000_000_000,
            goals: vec![Goal { name: "Проверка".into(), objective: "Найти документы".into(), p: [-1.2, 3.0, 6.0] }],
        }
    }

    #[test]
    fn round_trip_preserves_localized_points_and_an_empty_refresh() {
        let code = snapshot().encode().unwrap();
        assert_eq!(Snapshot::decode(&format!(" {code}\n")), Some(snapshot()));
        let mut empty = snapshot();
        empty.goals.clear();
        assert!(Snapshot::decode(&empty.encode().unwrap()).unwrap().goals.is_empty());
    }

    #[test]
    fn malformed_and_oversized_codes_are_rejected() {
        let code = snapshot().encode().unwrap();
        assert!(Snapshot::decode(&code.replace("TPOQ1:", "TPOQ2:")).is_none());
        assert!(Snapshot::decode(&code.replace("customs", "../customs")).is_none());
        assert!(Snapshot::decode(&code.replace("-1.2", "100001")).is_none());
        assert!(Snapshot::decode(&code.replace("Найти документы", &"x".repeat(321))).is_none());
        assert!(Snapshot::decode(&format!("{PREFIX}{}", "x".repeat(MAX_CODE_BYTES))).is_none());
    }
}
