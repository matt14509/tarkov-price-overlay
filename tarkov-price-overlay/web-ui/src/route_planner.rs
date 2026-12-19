use crate::{
    application_data::js_number,
    calculations::{js_round, read, write},
    storage,
};
use js_sys::{Array, Object};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{cell::RefCell, collections::HashSet};
use wasm_bindgen::prelude::*;

const PLAN_KEY: &str = "tarkov.radar.plans";
const CODE_PREFIX: &str = "TPO-PLAN1:";
const DIGITS: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyz";

#[wasm_bindgen]
pub fn load_route_plans() -> Result<JsValue, JsValue> {
    let value = storage::local_json(PLAN_KEY);
    let plans: Vec<_> = value
        .as_array()
        .into_iter()
        .flatten()
        .filter(|plan| plan["id"].is_string() && plan["stops"].is_array())
        .collect();
    write(&plans)
}

#[wasm_bindgen]
pub fn save_route_plans(plans: JsValue) -> Result<(), JsValue> {
    storage::local_write_json(PLAN_KEY, &read(plans)?);
    Ok(())
}

fn base36(mut number: u64) -> String {
    if number == 0 {
        return "0".into();
    }
    let mut reversed = Vec::new();
    while number > 0 {
        reversed.push(DIGITS[(number % 36) as usize]);
        number /= 36;
    }
    reversed.reverse();
    String::from_utf8(reversed).unwrap_or_default()
}

#[wasm_bindgen]
pub fn new_route_id() -> String {
    let suffix: String = (0..4)
        .map(|_| DIGITS[(js_sys::Math::random() * 36.0) as usize] as char)
        .collect();
    format!("{}{suffix}", base36(js_sys::Date::now() as u64))
}

#[wasm_bindgen]
pub fn nearest_spawn_group(
    groups: JsValue,
    x: f64,
    z: f64,
    maximum: f64,
) -> Result<JsValue, JsValue> {
    let groups: Option<Vec<Value>> = read(groups)?;
    let mut best = None;
    let mut distance = maximum;
    for group in groups.iter().flatten() {
        let Some(gx) = group["c"][0].as_f64() else {
            continue;
        };
        let Some(gz) = group["c"][1].as_f64() else {
            continue;
        };
        let d = (gx - x).hypot(gz - z);
        if d <= distance {
            distance = d;
            best = Some(group);
        }
    }
    write(&best)
}

#[derive(Deserialize)]
struct Stop {
    p: [f64; 3],
}

#[derive(Deserialize)]
struct Plan {
    stops: Vec<Stop>,
}

#[derive(Deserialize, Serialize)]
struct Exit {
    name: String,
    p: [f64; 3],
}

#[derive(Deserialize)]
struct Extract {
    name: String,
    en: Option<String>,
    p: [f64; 3],
}

#[derive(Deserialize)]
struct Position {
    x: f64,
    z: f64,
}

#[wasm_bindgen]
pub fn route_exit(
    plan: JsValue,
    extracts: JsValue,
    mine: JsValue,
    me: JsValue,
) -> Result<JsValue, JsValue> {
    let plan: Plan = read(plan)?;
    let extracts: Vec<Extract> = read(extracts)?;
    let mine: Option<HashSet<String>> = read(mine)?;
    let me: Option<Position> = read(me)?;
    let Some(mine) = mine else {
        return Ok(JsValue::NULL);
    };
    let Some(last) = plan
        .stops
        .last()
        .map(|stop| stop.p)
        .or_else(|| me.map(|me| [me.x, 0.0, me.z]))
    else {
        return Ok(JsValue::NULL);
    };
    let mut best = None;
    let mut distance = f64::INFINITY;
    for exit in extracts {
        if !exit.en.as_ref().is_some_and(|id| mine.contains(id)) {
            continue;
        }
        let d = (exit.p[0] - last[0]).hypot(exit.p[2] - last[2]);
        if d < distance {
            distance = d;
            best = Some(Exit {
                name: exit.name,
                p: exit.p,
            });
        }
    }
    write(&best)
}

#[derive(Deserialize)]
struct Hazard {
    #[serde(rename = "type")]
    kind: String,
    name: String,
    #[serde(default)]
    outline: Vec<[f64; 2]>,
}

#[derive(Deserialize)]
struct Boss {
    name: String,
    chance: f64,
}

#[derive(Deserialize)]
struct BossZone {
    #[serde(default)]
    anywhere: bool,
    #[serde(default)]
    pts: Vec<[f64; 2]>,
    #[serde(default)]
    bosses: Vec<Boss>,
}

#[derive(Serialize)]
struct Warning {
    at: usize,
    kind: &'static str,
    text: String,
}

fn in_polygon(x: f64, z: f64, polygon: &[[f64; 2]]) -> bool {
    let mut inside = false;
    for (a, b) in polygon.iter().zip(polygon.iter().cycle().skip(1)) {
        if (a[1] > z) != (b[1] > z) && x < (b[0] - a[0]) * (z - a[1]) / (b[1] - a[1]) + a[0] {
            inside = !inside;
        }
    }
    inside
}

#[wasm_bindgen]
pub fn route_warnings(
    plan: JsValue,
    exit: JsValue,
    hazards: JsValue,
    bosses: JsValue,
) -> Result<JsValue, JsValue> {
    let plan: Plan = read(plan)?;
    let exit: Option<Exit> = read(exit)?;
    let hazards: Vec<Hazard> = read(hazards)?;
    let bosses: Vec<BossZone> = read(bosses)?;
    let points: Vec<_> = plan
        .stops
        .iter()
        .map(|s| s.p)
        .chain(exit.map(|e| e.p))
        .collect();
    let mines: Vec<_> = hazards
        .iter()
        .filter(|h| h.kind == "minefield" && h.outline.len() >= 3)
        .collect();
    let mut warnings = Vec::new();
    for (index, segment) in points.windows(2).enumerate() {
        let [ax, _, az] = segment[0];
        let [bx, _, bz] = segment[1];
        let steps = ((bx - ax).hypot(bz - az) / 5.0).ceil().max(1.0) as usize;
        if let Some(hit) = mines.iter().find(|h| {
            (0..=steps).any(|k| {
                let t = k as f64 / steps as f64;
                in_polygon(ax + (bx - ax) * t, az + (bz - az) * t, &h.outline)
            })
        }) {
            warnings.push(Warning {
                at: index,
                kind: "mine",
                text: hit.name.clone(),
            });
        }
    }
    for (index, stop) in plan.stops.iter().enumerate() {
        if let Some(zone) = bosses.iter().find(|zone| {
            !zone.anywhere
                && zone
                    .pts
                    .iter()
                    .any(|p| (p[0] - stop.p[0]).hypot(p[1] - stop.p[2]) <= 35.0)
        }) {
            let text = zone
                .bosses
                .iter()
                .take(2)
                .map(|b| format!("{} {}%", b.name, js_round(b.chance * 100.0)))
                .collect::<Vec<_>>()
                .join(", ");
            warnings.push(Warning {
                at: index,
                kind: "boss",
                text,
            });
        }
    }
    write(&warnings)
}

#[derive(Serialize)]
struct Code<'a> {
    m: &'a Value,
    n: &'a Value,
    s: &'a Value,
    t: Vec<Vec<Value>>,
}

#[wasm_bindgen]
pub fn route_code(plan: JsValue) -> Result<String, JsValue> {
    let plan: Value = read(plan)?;
    let stops = plan["stops"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|stop| {
            vec![
                stop["p"][0].clone(),
                stop["p"][1].clone(),
                stop["p"][2].clone(),
                stop["name"].clone(),
            ]
        })
        .collect();
    let body = serde_json::to_string(&Code {
        m: &plan["map"],
        n: &plan["name"],
        s: &plan["spawn"],
        t: stops,
    })
    .map_err(|error| JsValue::from_str(&error.to_string()))?;
    let binary: String = body.bytes().map(char::from).collect();
    let window = web_sys::window().ok_or_else(|| JsValue::from_str("No browser window"))?;
    Ok(format!("{CODE_PREFIX}{}", window.btoa(&binary)?))
}

fn name(value: &Value, max: usize) -> String {
    let string = if value.is_null() {
        String::new()
    } else if let Some(s) = value.as_str() {
        s.to_owned()
    } else {
        value.to_string()
    };
    String::from_utf16_lossy(&string.encode_utf16().take(max).collect::<Vec<_>>())
}

#[wasm_bindgen]
pub fn route_from_code(code: &str) -> Result<JsValue, JsValue> {
    let Some(code) = code.trim().strip_prefix(CODE_PREFIX) else {
        return Ok(JsValue::NULL);
    };
    let Some(binary) = web_sys::window().and_then(|window| window.atob(code).ok()) else {
        return Ok(JsValue::NULL);
    };
    let bytes: Vec<_> = binary.chars().map(|ch| ch as u8).collect();
    let Ok(value) = serde_json::from_slice::<Value>(&bytes) else {
        return Ok(JsValue::NULL);
    };
    let (Some(map), Some(stops)) = (value["m"].as_str(), value["t"].as_array()) else {
        return Ok(JsValue::NULL);
    };
    let stops: Vec<_> = stops
        .iter()
        .filter_map(|row| {
            let row = row.as_array()?;
            if row.len() < 3 {
                return None;
            }
            let points = [js_number(&row[0]), js_number(&row[1]), js_number(&row[2])];
            points
                .iter()
                .all(|v| v.is_finite())
                .then(|| json!({"p": points, "name": name(row.get(3).unwrap_or(&Value::Null), 80)}))
        })
        .take(200)
        .collect();
    write(
        &json!({"id": new_route_id(), "map": map, "name": name(&value["n"], 60), "spawn": value["s"].as_str(), "stops": stops}),
    )
}

#[wasm_bindgen]
pub fn remap_route_done(old_stops: Array, new_stops: Array, done: Array) -> Array {
    let marked: Vec<_> = done
        .iter()
        .filter_map(|i| i.as_f64())
        .filter(|i| *i >= 0.0 && i.fract() == 0.0 && *i < old_stops.length() as f64)
        .map(|i| old_stops.get(i as u32))
        .collect();
    new_stops
        .iter()
        .enumerate()
        .filter(|(_, row)| marked.iter().any(|old| Object::is(old, row)))
        .map(|(index, _)| JsValue::from_f64(index as f64))
        .collect()
}

#[wasm_bindgen]
pub fn route_reached_indices(
    plan: JsValue,
    x: f64,
    z: f64,
    done: JsValue,
    distance: f64,
) -> Result<JsValue, JsValue> {
    let plan: Plan = read(plan)?;
    let done: HashSet<usize> = read(done)?;
    let reached: Vec<_> = plan
        .stops
        .iter()
        .enumerate()
        .filter(|(index, stop)| {
            !done.contains(index) && (stop.p[0] - x).hypot(stop.p[2] - z) <= distance
        })
        .map(|(index, _)| index)
        .collect();
    write(&reached)
}

#[derive(Deserialize)]
struct Extent {
    h: [f64; 2],
    b: Vec<[f64; 4]>,
}
#[derive(Deserialize)]
struct Floor {
    g: String,
    ext: Vec<Extent>,
}

#[wasm_bindgen]
pub struct FloorResolver {
    floors: Vec<Floor>,
}

#[wasm_bindgen]
impl FloorResolver {
    #[wasm_bindgen(constructor)]
    pub fn new(floors: JsValue) -> Result<FloorResolver, JsValue> {
        Ok(Self {
            floors: read(floors)?,
        })
    }
    pub fn find(&self, x: f64, y: f64, z: f64) -> Option<String> {
        self.floors
            .iter()
            .find(|floor| {
                floor.ext.iter().any(|e| {
                    y >= e.h[0]
                        && y <= e.h[1]
                        && (e.b.is_empty()
                            || e.b.iter().any(|r| {
                                x >= r[0].min(r[2])
                                    && x <= r[0].max(r[2])
                                    && z >= r[1].min(r[3])
                                    && z <= r[1].max(r[3])
                            }))
                })
            })
            .map(|floor| floor.g.clone())
    }
}

#[derive(Default)]
struct Trail {
    key: String,
    points: Vec<[f64; 2]>,
}
thread_local! { static TRAIL: RefCell<Trail> = RefCell::new(Trail::default()); }

#[wasm_bindgen]
pub fn route_trail(
    key: &str,
    x: Option<f64>,
    z: Option<f64>,
    active_map: bool,
) -> Result<JsValue, JsValue> {
    TRAIL.with(|trail| {
        let mut trail = trail.borrow_mut();
        if trail.key != key {
            trail.key = key.to_owned();
            trail.points.clear();
        }
        if let (Some(x), Some(z), true) = (x, z, active_map) {
            if trail
                .points
                .last()
                .is_none_or(|last| (last[0] - x).hypot(last[1] - z) >= 3.0)
            {
                trail.points.push([x, z]);
            }
        }
        write(&trail.points)
    })
}

#[wasm_bindgen]
pub fn raid_remaining(
    side: &str,
    started: Option<f64>,
    duration: Option<f64>,
    now: f64,
) -> Option<f64> {
    let (Some(started), Some(duration), "pmc") = (started, duration, side) else {
        return None;
    };
    let remaining = js_round(duration * 60.0 - (now - started));
    (remaining > 0.0 && remaining <= duration * 60.0).then_some(remaining)
}

#[wasm_bindgen]
pub fn battle_pass_documents(slug: Option<String>) -> Result<JsValue, JsValue> {
    static DATA: std::sync::OnceLock<Value> = std::sync::OnceLock::new();
    let data = DATA.get_or_init(|| {
        serde_json::from_str(include_str!("../data/battle_pass_documents.json"))
            .expect("valid embedded Battle Pass documents")
    });
    let slug = match slug.as_deref() {
        Some("night-factory") => "factory",
        Some("ground-zero-21") => "ground-zero",
        Some(slug) => slug,
        None => "",
    };
    let empty = Vec::new();
    write(data[slug].as_array().unwrap_or(&empty))
}
