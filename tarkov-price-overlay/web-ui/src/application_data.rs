use crate::{
    calculations::{read, write},
    storage,
};
use serde_json::{json, Map, Value};
use std::collections::HashSet;
use wasm_bindgen::prelude::*;

const BACKUP_KEYS: &[&str] = &[
    "tarkov.captureRegion",
    "tarkov.capture.scanFitOff",
    "tarkov.previewAnchorMode",
    "tarkov.hotkey",
    "tarkov.toggleHotkey",
    "tarkov.floorHotkey",
    "tarkov.fleaHotkey",
    "tarkov.fleaPriceGap",
    "tarkov.keySpawns.on",
    "tarkov.keySpawns.pinned",
    "tarkov.party.shareQ",
    "tarkov.hotkeyPassthrough",
    "tarkov.autoHotkey",
    "tarkov.autoLookup",
    "tarkov.cardWidth",
    "tarkov.cardHeight",
    "tarkov.settingsHeight",
    "tarkov.history",
    "tarkov.pinned",
    "tarkov.questDisplayMode",
    "tarkov.manualQuestDone",
    "tarkov.manualQuestStarted",
    "tarkov.hideoutLevels",
    "tarkov.hideoutMgmtLevel",
    "tarkov.soundOn",
    "tarkov.showInTaskbar",
    "tarkov.hoverDodge",
    "tarkov.hoverDodgeMod",
    "tarkov.dodgeAnyWindow",
    "tarkov.autoCheckUpdate",
    "tarkov.autoInstallUpdate",
    "tarkov.priceAlarmOn",
    "tarkov.priceAlarms",
    "tarkov.traderReset.on",
    "tarkov.traderReset.lead",
    "tarkov.traderReset.traders",
    "tarkov.radar.enabled",
    "tarkov.radar.bigMe",
    "tarkov.radar.fixed",
    "tarkov.radar.hiddenQuests",
    "tarkov.radar.lootGroups",
    "tarkov.radar.mapAlpha",
    "tarkov.radar.mapHold",
    "tarkov.radar.mapImg",
    "tarkov.radar.mapLayers",
    "tarkov.radar.mapRot.v2",
    "tarkov.radar.mapSpan",
    "tarkov.radar.mapSpans",
    "tarkov.radar.mini",
    "tarkov.radar.miniAutoHide",
    "tarkov.radar.miniSize",
    "tarkov.radar.miniWithWide",
    "tarkov.radar.myExitsOnly",
    "tarkov.radar.myKeys",
    "tarkov.radar.myKeysOffByMode",
    "tarkov.radar.miniHotkey",
    "tarkov.radar.peekKey",
    "tarkov.radar.peekMode",
    "tarkov.radar.myLabels",
    "tarkov.radar.planSel",
    "tarkov.radar.plans",
    "tarkov.radar.showScav",
    "tarkov.radar.size",
    "tarkov.radar.story",
    "tarkov.radar.width",
    "tarkov.wideMode",
    "tarkov.wideMode.mapCap",
    "tarkov.wideMode.mapCapW",
    "tarkov.wideMode.mapSide",
    "tarkov.party.name",
    "tarkov.party.alias",
    "tarkov.party.share",
];
const BACKUP_MAX_BYTES: usize = 200 * 1024;

const HISTORY_KEY: &str = "tarkov.history";
const HISTORY_LIMIT: usize = 15;

const PLAYER_LEVEL: &str = "tarkov.playerLevel";
const LOOT_IDS: &str = "tarkov.radar.findLoot";
const LOOT_CACHES: &str = "tarkov.radar.findLootHideCaches";
const LOOT_PERCENT: &str = "tarkov.radar.findLootMinPct";

const STALE_PRICE_SECONDS: f64 = 3.0 * 3600.0;

#[wasm_bindgen]
pub fn price_freshness_notice(result: JsValue) -> Result<JsValue, JsValue> {
    let result: Value = read(result)?;
    let age = result["price_age_sec"].as_f64();
    if let Some(market) = result["market_age_sec"].as_f64().filter(|market| {
        *market >= 24.0 * 3600.0 && age.is_none_or(|age| age < STALE_PRICE_SECONDS || *market > age)
    }) {
        return write(&json!({"key":"marketStaleHours","n":(market/3600.0).floor()}));
    }
    let Some(age) = age else {
        return Ok(JsValue::NULL);
    };
    if result["price_source"] != "disk" && age < STALE_PRICE_SECONDS {
        return Ok(JsValue::NULL);
    }
    if age >= 3600.0 {
        write(&json!({"key":"priceStaleHours","n":(age/3600.0).floor()}))
    } else {
        write(&json!({"key":"priceStaleMinutes","n":(age/60.0).floor().max(1.0)}))
    }
}

#[wasm_bindgen]
pub fn season_market_frozen(result: JsValue, mode: &str) -> Result<bool, JsValue> {
    let result: Value = read(result)?;
    Ok(mode == "pvp-season"
        && result["market_age_sec"]
            .as_f64()
            .is_some_and(|age| age >= 48.0 * 3600.0)
        && result["price_age_sec"]
            .as_f64()
            .is_some_and(|age| age < STALE_PRICE_SECONDS))
}

#[wasm_bindgen]
pub fn parse_player_level(raw: &str) -> Option<f64> {
    (!raw.trim().is_empty())
        .then(|| crate::calculations::player_level(js_number(&json!(raw))))
        .flatten()
}

#[wasm_bindgen]
pub fn load_player_level(store: JsValue) -> Option<f64> {
    storage::get(&store, PLAYER_LEVEL).and_then(|raw| parse_player_level(&raw))
}

#[wasm_bindgen]
pub fn save_player_level(store: JsValue, level: Option<f64>) {
    if let Some(level) = level.filter(|level| level.is_finite() && *level > 0.0) {
        storage::set(
            &store,
            PLAYER_LEVEL,
            &crate::calculations::clamp_player_level(level).to_string(),
        );
    } else {
        storage::remove(&store, PLAYER_LEVEL);
    }
}

#[wasm_bindgen]
pub fn load_loot_hide_caches(store: JsValue) -> bool {
    storage::get(&store, LOOT_CACHES).as_deref() == Some("1")
}

#[wasm_bindgen]
pub fn save_loot_hide_caches(store: JsValue, hide: bool) {
    storage::set(&store, LOOT_CACHES, if hide { "1" } else { "0" });
}

#[wasm_bindgen]
pub fn load_min_loot_pct(store: JsValue) -> f64 {
    let value = storage::get(&store, LOOT_PERCENT)
        .map(|value| js_number(&json!(value)))
        .unwrap_or_default();
    if value.is_finite() && value > 0.0 {
        value
    } else {
        0.0
    }
}

#[wasm_bindgen]
pub fn save_min_loot_pct(store: JsValue, value: f64) {
    storage::set(
        &store,
        LOOT_PERCENT,
        &(if value.is_finite() && value > 0.0 {
            value
        } else {
            0.0
        })
        .to_string(),
    );
}

#[wasm_bindgen]
pub fn load_saved_loot_ids(store: JsValue) -> Result<JsValue, JsValue> {
    let value = storage::read_json(&store, LOOT_IDS);
    let ids: Vec<_> = value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter(|id| !id.is_empty())
        .take(12)
        .collect();
    write(&ids)
}

#[wasm_bindgen]
pub fn save_loot_ids(store: JsValue, ids: JsValue) -> Result<(), JsValue> {
    let mut ids: Vec<Value> = read(ids)?;
    ids.truncate(12);
    storage::write_json(&store, LOOT_IDS, &json!(ids));
    Ok(())
}

#[wasm_bindgen]
pub fn load_trader_lead(store: JsValue) -> f64 {
    let value = storage::get(&store, "tarkov.traderReset.lead")
        .map(|value| js_number(&json!(value)))
        .unwrap_or_default();
    if value == 10.0 {
        10.0
    } else {
        5.0
    }
}

#[wasm_bindgen]
pub fn load_trader_keys(store: JsValue) -> Result<JsValue, JsValue> {
    let value = storage::read_json(&store, "tarkov.traderReset.traders");
    if let Some(keys) = value.as_array() {
        let keys: Vec<_> = keys
            .iter()
            .filter_map(Value::as_str)
            .filter(|key| {
                (1..=40).contains(&key.len())
                    && key
                        .bytes()
                        .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == b'-')
            })
            .take(30)
            .collect();
        write(&keys)
    } else {
        write(&[
            "prapor",
            "therapist",
            "skier",
            "peacekeeper",
            "mechanic",
            "ragman",
            "jaeger",
        ])
    }
}

fn history() -> Vec<Value> {
    storage::local_json(HISTORY_KEY)
        .as_array()
        .into_iter()
        .flatten()
        .take(HISTORY_LIMIT)
        .cloned()
        .collect()
}

#[wasm_bindgen]
pub fn load_lookup_history() -> Result<JsValue, JsValue> {
    write(&history())
}

#[wasm_bindgen]
pub fn add_lookup_history(result: JsValue) -> Result<JsValue, JsValue> {
    let result: Value = read(result)?;
    let mut entries = history();
    if let Some(name) = result["item_name"].as_str().filter(|name| !name.is_empty()) {
        entries.retain(|entry| entry["result"]["item_name"] != name);
        entries.insert(
            0,
            json!({"ts": js_sys::Date::now(), "raw_text": result["raw_text"], "result": result}),
        );
        entries.truncate(HISTORY_LIMIT);
        storage::local_write_json(HISTORY_KEY, &json!(entries));
    }
    write(&entries)
}

#[wasm_bindgen]
pub fn clear_lookup_history() {
    storage::local_remove(HISTORY_KEY);
}

const RICH_KINDS: &[&str] = &[
    "shturmans-stash",
    "safe",
    "bank-safe",
    "technical-supply-crate",
    "ration-supply-crate",
    "medical-supply-crate",
    "plastic-suitcase",
];

fn is_rich(row: &Value) -> bool {
    row[4]
        .as_str()
        .is_some_and(|kind| RICH_KINDS.contains(&kind))
}

#[wasm_bindgen]
pub fn rich_loot_container(row: JsValue) -> Result<bool, JsValue> {
    Ok(is_rich(&read(row)?))
}

#[wasm_bindgen]
pub fn loot_row_visible(row: JsValue, active: JsValue) -> Result<bool, JsValue> {
    let row: Value = read(row)?;
    let active: Value = read(active)?;
    let group = match row[4].as_str() {
        Some("ground-cache") => "gc",
        Some("buried-barrel-cache") => "bb",
        _ => row[3].as_str().unwrap_or_default(),
    };
    Ok((active["rich"] == true && is_rich(&row)) || active[group] == true)
}

#[wasm_bindgen]
pub fn count_stash_kinds(rows: JsValue) -> Result<JsValue, JsValue> {
    let rows: Vec<Value> = read(rows)?;
    let (mut ground, mut barrel, mut other) = (0, 0, 0);
    for row in rows {
        match row[4].as_str() {
            Some("ground-cache") => ground += 1,
            Some("buried-barrel-cache") => barrel += 1,
            _ if row[3] == "c" => other += 1,
            _ => {}
        }
    }
    write(&json!({"ground": ground, "barrel": barrel, "other": other}))
}

#[wasm_bindgen]
pub fn count_rich_containers(rows: JsValue) -> Result<usize, JsValue> {
    Ok(read::<Vec<Value>>(rows)?
        .iter()
        .filter(|row| is_rich(row))
        .count())
}

const PRICE_KEY: &str = "tarkov.radar.richLooseMin";
fn valid_loot_price(value: f64) -> u32 {
    if [100000.0, 200000.0, 300000.0, 500000.0, 1000000.0].contains(&value) {
        value as u32
    } else {
        300000
    }
}

#[wasm_bindgen]
pub fn load_rich_loose_min(store: JsValue) -> u32 {
    valid_loot_price(
        storage::get(&store, PRICE_KEY)
            .and_then(|value| value.trim().parse().ok())
            .unwrap_or_default(),
    )
}

#[wasm_bindgen]
pub fn save_rich_loose_min(store: JsValue, value: f64) {
    storage::set(&store, PRICE_KEY, &valid_loot_price(value).to_string());
}

#[wasm_bindgen]
pub fn filter_rich_loose(rows: js_sys::Array, price: f64) -> Result<js_sys::Array, JsValue> {
    let result = js_sys::Array::new();
    if price > 0.0 {
        for row in rows.iter() {
            let value: Value = read(row.clone())?;
            if value[3].as_f64().is_some_and(|value| value >= price) {
                result.push(&row);
            }
        }
    }
    Ok(result)
}

#[wasm_bindgen]
pub fn nearby_loot_doors(
    loot: JsValue,
    locks: js_sys::Array,
    floor_of: js_sys::Function,
) -> Result<js_sys::Array, JsValue> {
    let floor = floor_of.call1(&JsValue::UNDEFINED, &loot)?;
    let p: Vec<Value> = read(loot)?;
    let coords = |v: &Value, i: usize| v[i].as_f64().unwrap_or(f64::NAN);
    let p = json!(p);
    let mut found = Vec::new();
    for lock in locks.iter() {
        let value: Value = read(lock.clone())?;
        let q = &value["p"];
        if value["type"] != "door"
            || value["key"].is_null()
            || value["key"] == false
            || value["key"] == ""
            || (coords(&p, 1) - coords(q, 1)).abs() > 3.0
        {
            continue;
        }
        let lock_point = js_sys::Reflect::get(&lock, &"p".into())?;
        if floor_of.call1(&JsValue::UNDEFINED, &lock_point)? != floor {
            continue;
        }
        let metres = (coords(&p, 0) - coords(q, 0)).hypot(coords(&p, 2) - coords(q, 2));
        if metres <= 10.0 {
            found.push((metres, lock));
        }
    }
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    let result = js_sys::Array::new();
    for (metres, lock) in found.into_iter().take(2) {
        let entry = js_sys::Object::new();
        js_sys::Reflect::set(&entry, &"lock".into(), &lock)?;
        js_sys::Reflect::set(&entry, &"metres".into(), &metres.into())?;
        result.push(&entry);
    }
    Ok(result)
}

#[wasm_bindgen]
pub fn party_import_quests(
    snapshot: JsValue,
    entries: JsValue,
    incoming: JsValue,
) -> Result<JsValue, JsValue> {
    let snapshot: Value = read(snapshot)?;
    let mut entries: Vec<Value> = read(entries)?;
    let mut incoming: Value = read(incoming)?;
    let status = if snapshot["status"] != "on" || incoming["room"] != snapshot["code"] {
        "wrong_room"
    } else if let Some(member) = snapshot["friends"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|friend| friend["mid"] == incoming["mid"] && incoming["mid"] != snapshot["me"]["mid"])
    {
        let id = ["mid", "map", "mode"]
            .map(|key| incoming[key].as_str().unwrap_or_default())
            .join("/");
        if entries.iter().any(|entry| {
            entry["id"] == id
                && entry["at"].as_f64().unwrap_or_default()
                    >= incoming["at"].as_f64().unwrap_or_default()
        }) {
            "older"
        } else {
            entries.retain(|entry| entry["id"] != id);
            incoming["id"] = json!(id);
            incoming["name"] = member["name"].clone();
            incoming["color"] = member["color"].clone();
            entries.push(incoming);
            "ok"
        }
    } else {
        "unknown_member"
    };
    write(&json!({"status": status, "entries": entries}))
}

#[wasm_bindgen]
pub fn party_display_quests(
    entries: JsValue,
    code: JsValue,
    friends: JsValue,
) -> Result<JsValue, JsValue> {
    let code: Value = read(code)?;
    let friends: Vec<Value> = read(friends)?;
    let mut entries: Vec<Value> = read(entries)?;
    entries.retain(|entry| {
        entry["room"] == code
            && entry["goals"]
                .as_array()
                .is_some_and(|goals| !goals.is_empty())
    });
    for entry in &mut entries {
        if let Some(friend) = friends.iter().find(|friend| friend["mid"] == entry["mid"]) {
            entry["name"] = friend["name"].clone();
            entry["color"] = friend["color"].clone();
        }
    }
    write(&entries)
}

#[wasm_bindgen]
pub fn party_quests_for_map(shares: JsValue, map: &str, mode: &str) -> Result<JsValue, JsValue> {
    let shares: Vec<Value> = read(shares)?;
    let shares: Vec<_> = shares.into_iter().filter(|share| share["map"] == map && share["mode"] == mode).map(|share| json!({"name": share["name"], "color": share["color"], "goals": share["goals"]})).collect();
    write(&shares)
}

#[wasm_bindgen]
pub fn backup_keys() -> Result<JsValue, JsValue> {
    write(&BACKUP_KEYS)
}

#[wasm_bindgen]
pub fn backup_read(store: JsValue) -> Result<JsValue, JsValue> {
    let values: Map<_, _> = BACKUP_KEYS
        .iter()
        .filter_map(|&key| {
            storage::get(&store, key).map(|value| (key.to_owned(), Value::String(value)))
        })
        .collect();
    write(&values)
}

fn permitted_backup_entries(data: &Value) -> impl Iterator<Item = (&str, &str)> {
    data.as_object()
        .into_iter()
        .flatten()
        .filter_map(|(key, value)| {
            BACKUP_KEYS
                .contains(&key.as_str())
                .then(|| value.as_str().map(|v| (key.as_str(), v)))
                .flatten()
        })
}

#[wasm_bindgen]
pub fn backup_apply(store: JsValue, data: JsValue) -> Result<usize, JsValue> {
    let data: Value = read(data)?;
    Ok(permitted_backup_entries(&data)
        .filter(|(key, value)| {
            value.encode_utf16().count() <= BACKUP_MAX_BYTES && storage::set(&store, key, value)
        })
        .count())
}

#[wasm_bindgen]
pub fn backup_restorable_count(data: JsValue) -> Result<usize, JsValue> {
    Ok(permitted_backup_entries(&read::<Value>(data)?).count())
}

fn strings(value: &Value, limit: usize) -> impl Iterator<Item = &str> {
    value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter(|s| !s.is_empty() && s.encode_utf16().count() <= 64)
        .take(limit)
}

pub(crate) fn js_number(value: &Value) -> f64 {
    // Keep the browser's numeric coercion for pre-existing backup and route codes.
    #[allow(deprecated)]
    js_sys::Number::new(&write(value).unwrap_or(JsValue::UNDEFINED)).value_of()
}

#[wasm_bindgen]
pub fn backup_plan_progress(
    backup: JsValue,
    own: JsValue,
    manual: JsValue,
) -> Result<JsValue, JsValue> {
    let backup: Value = read(backup)?;
    let own: Value = read(own)?;
    let manual: Value = read(manual)?;
    let mode = backup["mode"]
        .as_str()
        .filter(|mode| matches!(*mode, "pvp" | "pve" | "season"));
    let mut hideout = Map::new();
    if let Some(levels) = backup["hideout"].as_object() {
        for (id, value) in levels {
            let level = js_number(value);
            if id.encode_utf16().count() <= 64
                && level.fract() == 0.0
                && level > 0.0
                && level <= 10.0
            {
                hideout.insert(id.clone(), json!(level as u32));
            }
        }
    }
    let mut known: HashSet<_> = strings(&own["completed"], 3000).collect();
    if let Some(mode) = mode {
        known.extend(
            manual[mode]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str),
        );
    }
    let additions: Vec<_> = if mode.is_some() {
        strings(&backup["completed"], 3000)
            .filter(|id| !known.contains(id))
            .collect()
    } else {
        Vec::new()
    };
    let faction = backup["faction"]
        .as_str()
        .filter(|f| backup["faction_source"] == "manual" && matches!(*f, "BEAR" | "USEC"));
    let known_promo: HashSet<_> = strings(&own["promo_used"], 3000).collect();
    let promo: Vec<_> = strings(&backup["promo_used"], 200)
        .filter(|code| {
            (3..=24).contains(&code.len())
                && code
                    .bytes()
                    .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == b'_' || c == b'-')
                && !known_promo.contains(code)
        })
        .collect();
    write(
        &json!({"mode": mode, "hideout": (!hideout.is_empty()).then_some(hideout), "questsAdd": additions, "faction": faction, "promoAdd": promo}),
    )
}

const ALARMS: &str = "tarkov.priceAlarms";

#[wasm_bindgen]
pub fn load_price_alarms() -> Result<JsValue, JsValue> {
    let alarms = storage::local_json(ALARMS);
    let valid: Vec<_> = alarms
        .as_array()
        .into_iter()
        .flatten()
        .filter(|a| {
            a["id"].is_string()
                && matches!(a["dir"].as_str(), Some("above" | "below"))
                && a["price"].is_number()
        })
        .collect();
    write(&valid)
}

#[wasm_bindgen]
pub fn save_price_alarms(alarms: JsValue) -> Result<(), JsValue> {
    storage::local_write_json(ALARMS, &read(alarms)?);
    Ok(())
}

#[wasm_bindgen]
pub fn upsert_price_alarm(
    alarms: JsValue,
    alarm: JsValue,
    current: JsValue,
) -> Result<JsValue, JsValue> {
    let mut alarms: Vec<Value> = read(alarms)?;
    let mut alarm: Value = read(alarm)?;
    alarms.retain(|row| row["id"] != alarm["id"] || row["mode"] != alarm["mode"]);
    alarm["armed"] = json!(true);
    alarm["last"] = read(current)?;
    alarms.push(alarm);
    write(&alarms)
}

#[wasm_bindgen]
pub fn remove_price_alarm(alarms: JsValue, id: &str, mode: &str) -> Result<JsValue, JsValue> {
    let mut alarms: Vec<Value> = read(alarms)?;
    alarms.retain(|row| row["id"] != id || row["mode"] != mode);
    write(&alarms)
}

fn version_parts(value: &str) -> (Vec<f64>, &str) {
    let value = value.trim();
    let value = value.strip_prefix(['v', 'V']).unwrap_or(value);
    let (core, suffix) = value.split_once('-').unwrap_or((value, ""));
    let core = core
        .split('.')
        .map(|part| {
            let part = part.trim_start();
            let digits = part
                .trim_start_matches(['+', '-'])
                .bytes()
                .take_while(u8::is_ascii_digit)
                .count();
            let sign = usize::from(part.starts_with(['+', '-']));
            part.get(..sign + digits)
                .and_then(|v| v.parse().ok())
                .unwrap_or(0.0)
        })
        .collect();
    (core, suffix)
}

#[wasm_bindgen]
pub fn compare_version(a: &str, b: &str) -> Result<f64, JsValue> {
    let (a_core, a_suffix) = version_parts(a);
    let (b_core, b_suffix) = version_parts(b);
    for i in 0..a_core.len().max(b_core.len()) {
        let difference =
            a_core.get(i).copied().unwrap_or(0.0) - b_core.get(i).copied().unwrap_or(0.0);
        if difference != 0.0 {
            return Ok(difference);
        }
    }
    if a_suffix == b_suffix {
        return Ok(0.0);
    }
    if a_suffix.is_empty() {
        return Ok(1.0);
    }
    if b_suffix.is_empty() {
        return Ok(-1.0);
    }
    let options = js_sys::Object::new();
    js_sys::Reflect::set(&options, &"numeric".into(), &true.into())?;
    Ok(js_sys::JsString::from(a_suffix)
        .locale_compare(b_suffix, &js_sys::Array::new(), &options)
        .into())
}
