use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::Value;
use wasm_bindgen::prelude::*;

pub(crate) fn read<T: DeserializeOwned>(value: JsValue) -> Result<T, JsValue> {
    serde_wasm_bindgen::from_value(value).map_err(|error| JsValue::from_str(&error.to_string()))
}

pub(crate) fn write<T: Serialize>(value: &T) -> Result<JsValue, JsValue> {
    value
        .serialize(&serde_wasm_bindgen::Serializer::json_compatible())
        .map_err(|error| JsValue::from_str(&error.to_string()))
}

pub(crate) fn js_round(value: f64) -> f64 {
    (value + 0.5).floor()
}

#[wasm_bindgen]
pub fn item_price_color_tier(
    flea: Option<f64>,
    trader: Option<f64>,
    width: Option<f64>,
    height: Option<f64>,
) -> Option<String> {
    let price = flea.or(trader)?;
    if price <= 0.0 {
        return None;
    }
    let slots = match (width, height) {
        (Some(w), Some(h)) if w > 0.0 && h > 0.0 => w * h,
        _ => 1.0,
    };
    let rate = price / slots;
    Some(
        if rate >= 100_000.0 {
            "jackpot"
        } else if rate >= 50_000.0 {
            "rare"
        } else if rate >= 25_000.0 {
            "good"
        } else if rate >= 10_000.0 {
            "common"
        } else {
            "junk"
        }
        .to_owned(),
    )
}

#[wasm_bindgen]
pub fn compute_loot_tier(price_per_slot: f64, needed: bool, kappa: bool, rare: bool) -> String {
    (if rare || price_per_slot >= 100_000.0 {
        "S"
    } else if price_per_slot >= 50_000.0 {
        "A"
    } else if kappa || price_per_slot >= 30_000.0 {
        "B"
    } else if needed || price_per_slot >= 10_000.0 {
        "C"
    } else {
        "D"
    })
    .to_owned()
}

#[wasm_bindgen]
pub fn overlay_flea_prices(
    last_low: Option<f64>,
    average: Option<f64>,
) -> Result<JsValue, JsValue> {
    let last_low = last_low.filter(|price| *price > 0.0);
    let average = average.filter(|price| *price > 0.0);
    write(
        &serde_json::json!({"lastLow": last_low, "average": average, "primary": last_low.or(average)}),
    )
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct FontSize {
    font_size: f64,
    migrated: bool,
}

#[wasm_bindgen]
pub fn resolve_card_font_size(
    stored: Option<f64>,
    bumped_before: bool,
) -> Result<JsValue, JsValue> {
    let raw = stored.filter(|value| value.is_finite()).unwrap_or(15.0);
    let font_size = if !bumped_before && raw == 13.0 {
        15.0
    } else {
        raw
    };
    write(&FontSize {
        font_size: font_size.clamp(12.0, 24.0),
        migrated: !bumped_before,
    })
}

#[wasm_bindgen]
pub fn clamp_player_level(value: f64) -> f64 {
    value.trunc().clamp(1.0, 79.0)
}

#[wasm_bindgen]
pub fn player_level(value: f64) -> Option<f64> {
    (value.is_finite() && value > 0.0).then(|| clamp_player_level(value))
}

#[wasm_bindgen]
pub fn is_flea_unlocked(player: Option<f64>, item: Option<f64>) -> Option<bool> {
    let player = player.filter(|value| value.is_finite() && *value > 0.0)?;
    let item = item.filter(|value| value.is_finite() && *value > 0.0)?;
    Some(player >= item)
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct HoldState {
    over: bool,
    left: bool,
    press_on_card: bool,
}

#[wasm_bindgen]
pub fn hold_step(previous: JsValue, hit: bool, left_down: bool) -> Result<JsValue, JsValue> {
    let previous: HoldState = read(previous)?;
    let press_on_card = left_down
        && if previous.left {
            previous.press_on_card
        } else {
            hit || previous.over
        };
    write(&HoldState {
        over: hit || (left_down && press_on_card),
        left: left_down,
        press_on_card,
    })
}

#[wasm_bindgen]
pub fn same_auto_shot(a: JsValue, b: JsValue) -> bool {
    if a == b {
        return true;
    }
    if a.is_null() || a.is_undefined() || b.is_null() || b.is_undefined() {
        return false;
    }
    let property = |object: &JsValue, name: &str| {
        js_sys::Reflect::get(object, &JsValue::from_str(name)).unwrap_or(JsValue::UNDEFINED)
    };
    for key in [
        "enabled",
        "in_game",
        "in_raid",
        "count",
        "key",
        "manual_key",
        "game_key",
    ] {
        if property(&a, key) != property(&b, key) {
            return false;
        }
    }
    let a = property(&a, "error");
    let b = property(&b, "error");
    a == b || ((a.is_null() || a.is_undefined()) && (b.is_null() || b.is_undefined()))
}

#[derive(Clone, Deserialize, Serialize)]
struct Cluster {
    p: [f64; 3],
    slots: usize,
}

#[wasm_bindgen]
pub fn cluster_pmc_spawns(
    spawns: JsValue,
    max_distance: f64,
    max_height: f64,
) -> Result<JsValue, JsValue> {
    let spawns: Option<Vec<(f64, f64, f64, String)>> = read(spawns)?;
    let points: Vec<_> = spawns
        .unwrap_or_default()
        .into_iter()
        .filter(|row| row.3 == "p")
        .map(|(x, y, z, _)| [x, y, z])
        .collect();
    let mut seen = vec![false; points.len()];
    let mut clusters = Vec::new();
    for start in 0..points.len() {
        if seen[start] {
            continue;
        }
        seen[start] = true;
        let mut stack = vec![start];
        let mut group = vec![points[start]];
        while let Some(index) = stack.pop() {
            let [x, y, z] = points[index];
            for (candidate, [px, py, pz]) in points.iter().copied().enumerate() {
                if !seen[candidate]
                    && (x - px).hypot(z - pz) <= max_distance
                    && (y - py).abs() <= max_height
                {
                    seen[candidate] = true;
                    stack.push(candidate);
                    group.push(points[candidate]);
                }
            }
        }
        let mut sum = [0.0; 3];
        for point in &group {
            for (axis, coordinate) in point.iter().enumerate() {
                sum[axis] += coordinate;
            }
        }
        let slots = group.len();
        clusters.push(Cluster {
            p: sum.map(|value| js_round(value / slots as f64 * 10.0) / 10.0),
            slots,
        });
    }
    write(&clusters)
}

#[derive(Clone, Copy, Deserialize)]
struct MapPoint {
    x: f64,
    y: f64,
    z: f64,
}

impl MapPoint {
    fn distance_to_spawn(self, spawn: &Cluster) -> f64 {
        (self.x - spawn.p[0])
            .hypot(self.z - spawn.p[2])
            .hypot(self.y - spawn.p[1])
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ThreatInput {
    me: MapPoint,
    pmc_spawns: Vec<Cluster>,
    own_anchor: Option<MapPoint>,
    elapsed_sec: Option<f64>,
    max_window_sec: f64,
    sprint_mps: f64,
    max_enemy_dist_m: f64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Threat {
    p: [f64; 3],
    dist_m: f64,
    reach_m: f64,
    remain_sec: f64,
    reached: bool,
}

#[wasm_bindgen]
pub fn compute_pmc_threats(input: JsValue) -> Result<JsValue, JsValue> {
    write(&nearby_pmc_threats(read(input)?))
}

fn nearby_pmc_threats(input: ThreatInput) -> Vec<Threat> {
    let Some(elapsed) = input
        .elapsed_sec
        .filter(|elapsed| (0.0..=input.max_window_sec).contains(elapsed))
    else {
        return Vec::new();
    };
    let Some(first_spawn) = input.pmc_spawns.first() else {
        return Vec::new();
    };
    let [x, _, z] = first_spawn.p;
    let [min_x, min_z, max_x, max_z] = input.pmc_spawns.iter().fold(
        [x, z, x, z],
        |[min_x, min_z, max_x, max_z], spawn| {
            let [x, _, z] = spawn.p;
            [min_x.min(x), min_z.min(z), max_x.max(x), max_z.max(z)]
        },
    );
    // On compact maps, the full distance cap would include the opposite end.
    let nearby_radius = ((max_x - min_x).hypot(max_z - min_z) * 0.4)
        .max(60.0)
        .min(input.max_enemy_dist_m);
    let anchor = input.own_anchor.unwrap_or(input.me);
    let own_spawn = input.own_anchor.and_then(|anchor| {
        input.pmc_spawns.iter().enumerate()
            .filter(|(_, spawn)| (anchor.y - spawn.p[1]).abs() <= 3.5)
            .map(|(index, spawn)| (index, anchor.distance_to_spawn(spawn)))
            .filter(|(_, distance)| *distance <= 14.0)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(index, _)| index)
    });
    let reach_m = elapsed * input.sprint_mps;
    let mut threats = Vec::new();
    for (index, spawn) in input.pmc_spawns.into_iter().enumerate() {
        let start_dist = anchor.distance_to_spawn(&spawn);
        if own_spawn == Some(index) || start_dist > nearby_radius {
            continue;
        }
        let dist_m = input.me.distance_to_spawn(&spawn);
        let threat = Threat {
            p: spawn.p,
            dist_m,
            reach_m,
            remain_sec: js_round((dist_m - reach_m) / input.sprint_mps).max(0.0),
            reached: reach_m >= dist_m,
        };
        threats.push((start_dist, threat));
    }
    threats.sort_by(|a, b| a.0.total_cmp(&b.0));
    threats.into_iter().map(|(_, threat)| threat).collect()
}

#[derive(Deserialize)]
struct ScreenPoint {
    x: f64,
    y: f64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ArrowInput {
    quest_id: Option<String>,
    name: String,
    pick_name: Option<String>,
    x: f64,
    y: Option<f64>,
    z: f64,
    story: Option<String>,
    other_floor: Option<bool>,
    screen: ScreenPoint,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Arrow {
    key: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    quest_id: Option<String>,
    name: String,
    pick_name: String,
    p: [f64; 3],
    angle_deg: f64,
    dist_m: f64,
    story: bool,
    other_floor: bool,
    radius: f64,
}

#[wasm_bindgen]
pub fn compute_quest_arrows(
    me: JsValue,
    me_screen: JsValue,
    quests: JsValue,
    base_radius: f64,
    min_distance: f64,
) -> Result<JsValue, JsValue> {
    let (x, y, z): (f64, f64, f64) = read(me)?;
    let me_screen: ScreenPoint = read(me_screen)?;
    let quests: Vec<ArrowInput> = read(quests)?;
    let mut candidates = Vec::new();
    for quest in quests {
        let dx = quest.screen.x - me_screen.x;
        let dy = quest.screen.y - me_screen.y;
        if dx.hypot(dy) < min_distance {
            continue;
        }
        let pick_name = quest.pick_name.unwrap_or_else(|| quest.name.clone());
        candidates.push(Arrow {
            key: String::new(),
            quest_id: quest.quest_id,
            name: quest.name,
            pick_name,
            p: [quest.x, quest.y.unwrap_or(y), quest.z],
            angle_deg: dx.atan2(-dy).to_degrees(),
            dist_m: (quest.x - x).hypot(quest.z - z),
            story: quest.story.is_some_and(|value| !value.is_empty()),
            other_floor: quest.other_floor.unwrap_or(false),
            radius: base_radius,
        });
    }
    candidates.sort_by(|a, b| a.dist_m.total_cmp(&b.dist_m));
    let mut arrows: Vec<Arrow> = Vec::new();
    for (index, mut arrow) in candidates.into_iter().enumerate() {
        let overlaps = arrows
            .iter()
            .filter(|previous| {
                (((arrow.angle_deg - previous.angle_deg + 540.0) % 360.0) - 180.0).abs() < 14.0
            })
            .count();
        if overlaps >= 3 {
            continue;
        }
        arrow.key = format!("qa{index}");
        arrow.radius += overlaps as f64 * 8.0;
        arrows.push(arrow);
    }
    write(&arrows)
}

#[wasm_bindgen]
pub fn evaluate_price_alarms(
    alarms: JsValue,
    mode: &str,
    prices: JsValue,
    now: f64,
) -> Result<JsValue, JsValue> {
    let mut alarms: Vec<Value> = read(alarms)?;
    let prices: Value = read(prices)?;
    let mut fired = Vec::new();
    for alarm in &mut alarms {
        if alarm["mode"].as_str() != Some(mode) {
            continue;
        }
        let Some(id) = alarm["id"].as_str() else {
            continue;
        };
        let Some(price) = prices[id].as_f64().filter(|value| *value > 0.0) else {
            continue;
        };
        let Some(target) = alarm["price"].as_f64() else {
            continue;
        };
        let hit = if alarm["dir"] == "above" {
            price >= target
        } else {
            price <= target
        };
        alarm["last"] = serde_json::json!(price);
        if hit && alarm["armed"].as_bool() == Some(true) {
            alarm["armed"] = Value::Bool(false);
            alarm["firedAt"] = serde_json::json!(now);
            fired.push(alarm.clone());
        } else if !hit {
            alarm["armed"] = Value::Bool(true);
        }
    }
    write(&serde_json::json!({"next": alarms, "fired": fired}))
}
