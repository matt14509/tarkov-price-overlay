use std::collections::{BTreeMap, HashMap};
use std::io::Read;
use std::sync::OnceLock;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use chrono::DateTime;
use reqwest::blocking::Client;
use serde_json::{json, Map, Value};

use crate::catalog::{CatalogKey, Snapshot};

const BASE: &str = "https://json.tarkov.dev";
const MIRROR: &str = "https://github.com/pado8/tarkov-price-overlay-releases/releases/download/data-mirror";
const LIMIT: u64 = 64 * 1024 * 1024;

#[derive(Default)]
struct Names {
    local: Value,
    english: Value,
}

impl Names {
    fn get(&self, key: &Value) -> Option<String> {
        let key = key.as_str()?;
        let value = self.local[key].as_str().filter(|value| !value.is_empty()).or_else(|| self.english[key].as_str().filter(|value| !value.is_empty())).unwrap_or(key);
        let filtered: String = value.chars().filter(|character| !character.is_control()).collect();
        Some(filtered.split_whitespace().collect::<Vec<_>>().join(" "))
    }
}

struct Source {
    items: Value,
    names: Names,
    traders: Value,
    trader_names: Names,
    hideout: Value,
    hideout_names: Names,
    tasks: Value,
    task_names: Names,
    barters: Value,
    crafts: Value,
}

pub fn fetch(key: CatalogKey) -> Result<Snapshot, String> {
    let client = client()?;
    let get = |kind: &str| load(client, &format!("{}/{kind}", key.mode));
    let names = |kind: &str| translations(client, key.mode, kind, key.lang);
    let mut tasks = get("tasks").unwrap_or_default();
    let mut task_names = names("tasks");
    if let Some(entries) = tasks["tasks"].as_object_mut() {
        for (id, fallback) in crate::documents::MISSING_TASKS["tasks"].as_object().into_iter().flatten() {
            if crate::maps::task_available(fallback, key.mode) {
                entries.entry(id.clone()).or_insert_with(|| fallback.clone());
            }
        }
        for (language, translations) in [(key.lang, &mut task_names.local), ("en", &mut task_names.english)] {
            if !translations.is_object() { *translations = json!({}); }
            if let Some(entries) = translations.as_object_mut() {
                for (key, value) in crate::documents::MISSING_TASKS["loc"][language].as_object().into_iter().flatten() {
                    entries.entry(key.clone()).or_insert_with(|| value.clone());
                }
            }
        }
    }
    let source = Source {
        items: get("items")?, names: names("items"), traders: get("traders").unwrap_or_default(), trader_names: names("traders"),
        hideout: get("hideout").unwrap_or_default(), hideout_names: names("hideout"), tasks, task_names,
        barters: get("barters").unwrap_or_default(), crafts: get("crafts").unwrap_or_default(),
    };
    project(&source, key)
}

pub fn ammo(lang: &str) -> Result<Value, String> {
    let client = client()?;
    let items = load(client, "regular/items")?;
    let names = translations(client, "regular", "items", lang);
    if items["items"].as_object().is_none_or(Map::is_empty) {
        return Err("items feed has no catalog".into());
    }
    Ok(ammo_from_items(&items["items"], &names))
}

pub fn quest_factions() -> Result<BTreeMap<String, String>, String> {
    let document = load(client()?, "regular/tasks")?;
    Ok(objects(&document["tasks"]).filter_map(|(id, task)| task["factionName"].as_str().filter(|name| matches!(*name, "BEAR" | "USEC")).map(|name| (id.to_owned(), name.to_owned()))).collect())
}

pub fn document(path: &str) -> Result<Value, String> {
    load(client()?, path)
}

fn ammo_from_items(items: &Value, names: &Names) -> Value {
    let mut groups: BTreeMap<&str, Vec<Value>> = BTreeMap::new();
    for (id, item) in objects(items) {
        let props = &item["properties"];
        let Some(caliber) = props["caliber"].as_str().filter(|caliber| !caliber.is_empty() && props["propertiesType"] == "ItemPropertiesAmmo") else {
            continue;
        };
        let name = names.get(&item["name"]).filter(|name| !name.is_empty()).unwrap_or_else(|| "?".to_owned());
        let short = names.get(&item["shortName"]).filter(|name| !name.is_empty()).unwrap_or_else(|| name.clone());
        groups.entry(caliber).or_default().push(json!({
            "id": item["id"].as_str().filter(|id| !id.is_empty()).unwrap_or(id), "name": name, "short_name": short,
            "penetration": number(&props["penetrationPower"]).unwrap_or(0.0), "damage": number(&props["damage"]).unwrap_or(0.0),
            "fragmentation": number(&props["fragmentationChance"]).unwrap_or(0.0), "armor_damage": number(&props["armorDamage"]).unwrap_or(0.0),
            "accuracy_mod": number(&props["accuracyModifier"]).unwrap_or(0.0)
        }));
    }
    let calibers: Map<String, Value> = groups.into_iter().map(|(caliber, mut rounds)| {
        rounds.sort_by(|first, second| number(&second["penetration"]).unwrap_or_default().total_cmp(&number(&first["penetration"]).unwrap_or_default()));
        (caliber.to_owned(), json!({"display": caliber_label(caliber), "rounds": rounds}))
    }).collect();
    json!({"calibers": calibers})
}

pub fn trader_resets(mode: &str, bucket: u64) -> Result<Value, String> {
    let response = client()?.get(format!("{BASE}/{mode}/traders?t={bucket}")).send().and_then(reqwest::blocking::Response::error_for_status).map_err(|error| error.to_string())?;
    decode(response).map_err(|error| error.to_string())
}

pub fn trader_names(mode: &str, lang: &str) -> Value {
    let Ok(client) = client() else {
        return Value::Null;
    };
    let local = load(client, &format!("{mode}/traders_{lang}")).unwrap_or_default();
    if lang == "en" || local.as_object().is_some_and(|names| !names.is_empty()) {
        return local;
    }
    load(client, &format!("{mode}/traders_en")).unwrap_or_default()
}

fn client() -> Result<&'static Client, String> {
    static CLIENT: OnceLock<Result<Client, String>> = OnceLock::new();
    CLIENT.get_or_init(|| Client::builder().connect_timeout(Duration::from_secs(5)).timeout(Duration::from_secs(14)).user_agent("Tarkov Price Overlay").build().map_err(|error| error.to_string())).as_ref().map_err(Clone::clone)
}

fn translations(client: &Client, mode: &str, kind: &str, lang: &str) -> Names {
    let mut local = load(client, &format!("{mode}/{kind}_{lang}")).unwrap_or_default();
    if kind == "tasks" && lang == "ko" {
        local = crate::documents::korean_quests(&local);
    }
    let english = if lang == "en" { Value::Null } else { load(client, &format!("{mode}/{kind}_en")).unwrap_or_default() };
    Names { local, english }
}

fn load(client: &Client, path: &str) -> Result<Value, String> {
    let response = client.get(format!("{BASE}/{path}")).send().and_then(reqwest::blocking::Response::error_for_status);
    let response = match response {
        Ok(response) => response,
        Err(error) if error.status() == Some(reqwest::StatusCode::NOT_FOUND) => return Err(format!("{path}: {error}")),
        Err(_) => client.get(format!("{MIRROR}/{}.json", path.replace('/', "__"))).send().and_then(reqwest::blocking::Response::error_for_status).map_err(|error| format!("{path}: {error}"))?,
    };
    decode(response).map_err(|error| format!("{path}: {error}"))
}

fn decode(response: reqwest::blocking::Response) -> serde_json::Result<Value> {
    let value: Value = serde_json::from_reader(response.take(LIMIT))?;
    Ok(match value {
        Value::Object(mut object) => object.remove("data").unwrap_or(Value::Object(object)),
        other => other,
    })
}

fn project(source: &Source, key: CatalogKey) -> Result<Snapshot, String> {
    let items = source.items["items"].as_object().ok_or("items feed has no catalog")?;
    let traders: HashMap<_, _> = objects(&source.traders).filter_map(|(id, item)| source.trader_names.get(&item["name"]).map(|name| (id, name))).collect();
    let mut details = Details::default();
    details.add_tasks(source, &traders);
    details.add_barters(source, items, &traders);
    details.add_hideout(source);
    details.add_crafts(source, items);
    let mut entries = Vec::with_capacity(items.len());
    let mut names = BTreeMap::new();
    let mut short_names = Vec::new();
    let aliases: Value = serde_json::from_str(include_str!("../../data/item_alias.json")).unwrap_or_default();
    for (id, item) in items {
        let Some(name) = source.names.get(&item["name"]) else {
            continue;
        };
        let short = source.names.get(&item["shortName"]);
        names.entry(name.clone()).or_insert(entries.len());
        if let Some(short) = short.as_ref().filter(|short| !short.is_empty()) {
            short_names.push((short.clone(), entries.len()));
        }
        for field in ["name", "shortName"] {
            if let Some(value) = item[field].as_str().and_then(|key| source.names.english[key].as_str()).filter(|name| !name.is_empty()) {
                short_names.push((value.to_owned(), entries.len()));
            }
        }
        for lang in ["en", key.lang] {
            for (name, _) in aliases[lang].as_object().into_iter().flatten().filter(|(_, alias_id)| *alias_id == id) {
                short_names.push((name.clone(), entries.len()));
            }
        }
        let entries_for = details.by_item.remove(id.as_str()).unwrap_or_default();
        entries.push(item_entry(id, item, name, short, source, &traders, entries_for));
    }
    if entries.is_empty() {
        return Err("items feed produced an empty catalog".into());
    }
    for (alias, index) in short_names {
        names.entry(alias).or_insert(index);
    }
    let market = &source.items["fleaMarket"];
    let flea_fee_rates = number(&market["sellOfferFeeRate"]).zip(number(&market["sellRequirementFeeRate"])).filter(|&(ti, tr)| ti > 0.0 && ti < 1.0 && tr > 0.0 && tr < 1.0).map(|(ti, tr)| [ti, tr]);
    let market_ts = items.values().filter(|item| number(&item["avg24hPrice"]).is_some_and(|price| price > 0.0)).filter_map(|item| timestamp(&item["lastScan"])).max_by(f64::total_cmp).or_else(|| items.values().filter_map(|item| timestamp(&item["updated"])).max_by(f64::total_cmp));
    let ts = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs_f64();
    Ok(Snapshot { v: 2, ts, mts: market_ts, lang: key.lang.to_owned(), mode: key.mode.to_owned(), entries, names, hideout: vec![json!({}), json!(details.stations)], flea_fee_rates })
}

fn item_entry(id: &str, item: &Value, name: String, short: Option<String>, source: &Source, traders: &HashMap<&str, String>, details: HashMap<&str, Vec<Value>>) -> Value {
    let types = &item["types"];
    let has_type = |kind: &str| rows(types).any(|value| value == kind);
    let sells = |offer: &Value| Some(json!({"name": trader(traders, &offer["trader"], "?"), "price": number(&offer["priceRUB"])?.round() as i64}));
    let mut sell_for: Vec<_> = rows(&item["sellToTrader"]).filter_map(sells).collect();
    sell_for.sort_by_key(|offer| std::cmp::Reverse(offer["price"].as_i64()));
    let mut buy_for: Vec<_> = rows(&item["buyFromTrader"]).filter_map(|offer| Some(json!({"name": trader(traders, &offer["trader"], "?"), "price": number(&offer["priceRUB"])?.round() as i64, "min_level": integer(&offer["minTraderLevel"], 1)}))).collect();
    buy_for.sort_by_key(|offer| offer["price"].as_i64());
    let mut rounds = rows(&item["containsItems"]).filter_map(|part| part["item"].as_str()).filter_map(|id| {
        let round = &source.items["items"][id];
        round["properties"]["caliber"].as_str().map(|caliber| (id, round, caliber))
    });
    let packed = if has_type("ammoBox") && item["properties"]["caliber"].is_null() { rounds.next() } else { None };
    let caliber = item["properties"]["caliber"].as_str().or_else(|| packed.map(|(_, _, caliber)| caliber)).or_else(|| has_type("preset").then(|| rounds.next().map(|(_, _, caliber)| caliber)).flatten()).map(|caliber| if caliber == "Caliber9x18PMM" { "Caliber9x18PM" } else { caliber });
    let mut entry = json!({
        "id": id, "name": name, "short_name": short, "width": item["width"], "height": item["height"], "weight": item["weight"],
        "icon": item["gridImageLink"], "wiki": item["wikiLink"], "slug": item["normalizedName"], "is_key": has_type("keys"), "no_flea": has_type("noFlea"), "poster": has_type("poster"),
        "base_price": item["basePrice"], "flea": item["avg24hPrice"], "flea_low_24h": item["low24hPrice"], "flea_high_24h": item["high24hPrice"], "flea_last_low": item["lastLowPrice"],
        "flea_last_offer_count": item["lastOfferCount"], "flea_min_level": item["minLevelForFlea"], "flea_change_48h_pct": item["changeLast48hPercent"],
        "trader": sell_for.first().map(|offer| &offer["price"]), "sell_for": sell_for, "buy_for": buy_for, "caliber": caliber, "caliber_display": caliber.map(caliber_label),
        "ammo_pack_round_id": packed.map(|(id, _, _)| id), "ammo_pack_round_name": packed.and_then(|(_, round, _)| source.names.get(&round["name"]))
    });
    for (field, values) in details {
        entry[field] = Value::Array(values);
    }
    entry
}

fn rows(value: &Value) -> std::slice::Iter<'_, Value> {
    value.as_array().map(Vec::as_slice).unwrap_or_default().iter()
}

fn objects(value: &Value) -> impl Iterator<Item = (&str, &Value)> {
    value.as_object().into_iter().flatten().map(|(key, value)| (key.as_str(), value))
}

fn number(value: &Value) -> Option<f64> {
    value.as_f64().or_else(|| value.as_str()?.parse().ok()).filter(|value| value.is_finite())
}

fn integer(value: &Value, default: i64) -> i64 {
    value.as_i64().filter(|&value| value != 0).unwrap_or(default)
}

fn timestamp(value: &Value) -> Option<f64> {
    number(value).map(|value| if value > 1e12 { value / 1000.0 } else { value }).or_else(|| DateTime::parse_from_rfc3339(value.as_str()?).ok().map(|date| date.timestamp_millis() as f64 / 1000.0))
}

fn trader<'a>(names: &'a HashMap<&str, String>, id: &Value, fallback: &'a str) -> &'a str {
    id.as_str().and_then(|id| names.get(id)).map_or(fallback, String::as_str)
}

fn item_ref(part: &Value, items: &Map<String, Value>, names: &Names, barter: bool) -> Option<Value> {
    let item = items.get(part["item"].as_str()?)?;
    let name = names.get(&item["name"])?;
    let short = names.get(&item["shortName"]);
    if barter {
        let (count, approx) = barter_count(&part["count"]);
        Some(json!({"name": name, "short_name": short, "count": count, "approx": approx.then_some(true)}))
    } else {
        Some(json!({"name": name, "short_name": short, "count": number(&part["count"]).filter(|&count| count != 0.0).unwrap_or(1.0)}))
    }
}

fn barter_count(value: &Value) -> (f64, bool) {
    let count = number(value).filter(|&value| value > 0.0).unwrap_or(1.0);
    (count.ceil(), count.fract() != 0.0)
}

fn caliber_label(raw: &str) -> String {
    let caliber = raw.strip_prefix("Caliber").unwrap_or(raw);
    let known = match caliber {
        "1143x23ACP" => ".45 ACP", "9x18PM" => "9x18 PM", "9x18PMM" => "9x18 PMM", "9x19PARA" => "9x19", "9x33R" => ".357", "10x25ECDC" => "10x25",
        "127x99" => ".50 BMG", "12g" => "12 gauge", "20g" => "20 gauge", "366TKM" => ".366 TKM", "40mmRU" => "40mm RU",
        "20x1mm" | "23x75" | "26x75" | "40x46" => caliber,
        "556x45NATO" => "5.56x45 NATO", "725" => "72.5mm", "762x25TT" => "7.62x25 TT", "762x35" => "7.62x35 (.300 BLK)", "784x49" => ".308 ME", "86x70" => ".338 LM",
        _ => "",
    };
    if !known.is_empty() {
        return known.to_owned();
    }
    if let Some((bore, rest)) = caliber.split_once('x').filter(|(bore, rest)| bore.len() > 1 && bore.bytes().all(|byte| byte.is_ascii_digit()) && !rest.is_empty()) {
        let split = if bore.len() == 3 && bore.starts_with("12") { 2 } else { bore.len().saturating_sub(2).max(1) };
        return format!("{}.{}x{rest}", &bore[..split], &bore[split..]);
    }
    caliber.to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_ammo_using_translated_names_and_penetration() {
        let items = json!({
            "pst": {"name": "Pst", "properties": {"propertiesType": "ItemPropertiesAmmo", "caliber": "Caliber9x19PARA", "penetrationPower": 20}},
            "ap": {"name": "AP", "shortName": "AP short", "properties": {"propertiesType": "ItemPropertiesAmmo", "caliber": "Caliber9x19PARA", "penetrationPower": 30}},
            "box": {"name": "Ammo box", "properties": {"propertiesType": "ItemPropertiesAmmoBox", "caliber": "Caliber9x19PARA"}}
        });
        let names = Names { local: json!({"Pst": "Пст", "AP short": "БП"}), ..Names::default() };
        let ammo = ammo_from_items(&items, &names);
        let group = &ammo["calibers"]["Caliber9x19PARA"];
        assert_eq!(group["display"], "9x19");
        assert_eq!(group["rounds"].as_array().unwrap().len(), 2);
        assert_eq!(group["rounds"][0]["short_name"], "БП");
        assert_eq!(group["rounds"][1]["name"], "Пст");
    }

    #[test]
    fn projects_trade_craft_and_quest_counts_from_json() {
        let source = Source {
            items: json!({"items": {"wire": {"name": "wire name", "avg24hPrice": 500, "lastScan": "2026-12-06T00:00:00Z"}, "filter": {"name": "Water filter"}}}),
            names: Names { local: json!({"wire name": "Провода"}), ..Names::default() },
            traders: json!({"ref": {"name": "Ref"}}), trader_names: Names::default(),
            hideout: json!({"station": {"name": "Workbench", "levels": [{"level": 2, "itemRequirements": [{"item": "wire", "count": 2}]}]}}), hideout_names: Names::default(),
            tasks: json!({"tasks": {"task": {"name": "Quest", "objectives": [{"items": ["wire"], "type": "findItem", "count": 3, "foundInRaid": true}, {"items": ["wire"], "type": "giveItem", "count": 3}]}}}), task_names: Names::default(),
            barters: json!([{"trader": "ref", "requiredItems": [{"item": "wire", "count": 1.2}], "offeredItem": {"item": "filter", "count": 1}}]),
            crafts: json!([{"station": "station", "requiredItems": [{"item": "wire", "count": 0.66}], "productItem": {"item": "filter", "count": 1}}]),
        };
        let snapshot = project(&source, CatalogKey::new("ru", "regular")).unwrap();
        let wire = &snapshot.entries[snapshot.names["Провода"]];
        assert_eq!(wire["barters_using"][0]["need_count"].as_f64(), Some(2.0));
        assert_eq!(wire["barters_using"][0]["need_approx"], true);
        assert_eq!(wire["crafts_using"][0]["need_count"].as_f64(), Some(0.66));
        assert_eq!(wire["used_in_tasks"][0]["count"].as_f64(), Some(3.0));
        assert_eq!(wire["needed_for_hideout"][0]["level"], 2);
        assert_eq!(snapshot.mts, Some(1796515200.0));
    }
}

#[derive(Default)]
struct Details<'a> {
    by_item: HashMap<&'a str, HashMap<&'static str, Vec<Value>>>,
    task_names: HashMap<&'a str, String>,
    station_names: HashMap<&'a str, String>,
    stations: Vec<Value>,
}

impl<'a> Details<'a> {
    fn add(&mut self, id: &'a str, field: &'static str, value: Value) {
        self.by_item.entry(id).or_default().entry(field).or_default().push(value);
    }

    fn add_tasks(&mut self, source: &'a Source, traders: &HashMap<&str, String>) {
        for (id, task) in objects(&source.tasks["tasks"]) {
            let Some(name) = source.task_names.get(&task["name"]) else {
                continue;
            };
            self.task_names.insert(id, name.clone());
            let mut item_counts = HashMap::<&str, (f64, f64, bool, usize)>::new();
            for objective in rows(&task["objectives"]) {
                let alternatives = rows(&objective["items"]).len();
                if alternatives > 120 {
                    continue;
                }
                let quantity = number(&objective["count"]).unwrap_or(0.0);
                for item in rows(&objective["items"]).filter_map(Value::as_str) {
                    let state = item_counts.entry(item).or_insert((0.0, 0.0, false, alternatives));
                    if matches!(objective["type"].as_str(), Some("plantItem" | "mark")) {
                        state.1 += quantity;
                    } else {
                        state.0 = state.0.max(quantity);
                    }
                    state.2 |= objective["foundInRaid"].as_bool().unwrap_or_default();
                    state.3 = state.3.min(alternatives);
                }
            }
            for (item, (carry, plant, fir, alternatives)) in item_counts {
                self.add(item, "used_in_tasks", json!({"id": id, "name": name, "slug": task["normalizedName"], "trader": trader(traders, &task["trader"], ""), "min_level": integer(&task["minPlayerLevel"], 0), "count": (carry + plant > 0.0).then_some(carry + plant), "fir": fir, "kappa_required": task["kappaRequired"].as_bool().unwrap_or_default(), "alternatives": alternatives}));
            }
        }
    }

    fn add_barters(&mut self, source: &'a Source, items: &Map<String, Value>, traders: &HashMap<&str, String>) {
        for trade in rows(&source.barters) {
            let Some(product_id) = trade["offeredItem"]["item"].as_str() else {
                continue;
            };
            let name = trader(traders, &trade["trader"], "?");
            let level = integer(&trade["minTraderLevel"], 1);
            let unlock = trade["taskUnlock"].as_str().map(|id| json!({"id": id, "name": self.task_names.get(id).map_or("", String::as_str)}));
            let required: Vec<_> = rows(&trade["requiredItems"]).filter_map(|part| item_ref(part, items, &source.names, true)).collect();
            if !required.is_empty() {
                self.add(product_id, "barters_for", json!({"trader": name, "level": level, "task_unlock": unlock, "items": required}));
            }
            let Some(reward) = item_ref(&trade["offeredItem"], items, &source.names, false) else {
                continue;
            };
            for part in rows(&trade["requiredItems"]) {
                if let Some(id) = part["item"].as_str() {
                    let (count, approx) = barter_count(&part["count"]);
                    self.add(id, "barters_using", json!({"trader": name, "level": level, "task_unlock": unlock, "need_count": count, "need_approx": approx.then_some(true), "rewards": [reward]}));
                }
            }
        }
    }

    fn add_hideout(&mut self, source: &'a Source) {
        for (id, station) in objects(&source.hideout) {
            let name = source.hideout_names.get(&station["name"]).unwrap_or_else(|| "?".to_owned());
            self.station_names.insert(id, name.clone());
            let mut max_level = 0;
            for level in rows(&station["levels"]) {
                let level_number = integer(&level["level"], 1);
                max_level = max_level.max(level_number);
                for part in rows(&level["itemRequirements"]) {
                    if let Some(item) = part["item"].as_str() {
                        self.add(item, "needed_for_hideout", json!({"station": name, "station_id": id, "station_slug": station["normalizedName"].as_str().unwrap_or_default(), "level": level_number, "count": number(&part["count"]).unwrap_or(1.0), "fir": part["attributes"]["foundInRaid"].as_bool().unwrap_or_default()}));
                    }
                }
            }
            self.stations.push(json!({"id": id, "name": name, "maxLevel": max_level}));
        }
        self.stations.sort_by(|first, second| first["name"].as_str().cmp(&second["name"].as_str()));
    }

    fn add_crafts(&mut self, source: &'a Source, items: &Map<String, Value>) {
        for recipe in rows(&source.crafts) {
            let Some(product) = recipe["productItem"]["item"].as_str() else {
                continue;
            };
            let id = recipe["station"].as_str().unwrap_or_default();
            let station = self.station_names.get(id).cloned().unwrap_or_else(|| "?".to_owned());
            let level = integer(&recipe["level"], 1);
            let duration = integer(&recipe["duration"], 0);
            let parts: Vec<_> = rows(&recipe["requiredItems"]).filter_map(|part| item_ref(part, items, &source.names, false)).collect();
            if parts.is_empty() {
                continue;
            }
            self.add(product, "crafts_for", json!({"station": station, "station_id": id, "level": level, "duration_sec": duration, "items": parts}));
            let Some(reward) = item_ref(&recipe["productItem"], items, &source.names, false) else {
                continue;
            };
            let mut amounts = HashMap::<&str, f64>::new();
            for part in rows(&recipe["requiredItems"]) {
                if let Some(id) = part["item"].as_str() {
                    *amounts.entry(id).or_default() += number(&part["count"]).unwrap_or(1.0);
                }
            }
            for (item, count) in amounts {
                self.add(item, "crafts_using", json!({"station": station, "station_id": id, "level": level, "duration_sec": duration, "need_count": (count > 0.0).then(|| (count * 100.0).round() / 100.0), "rewards": [reward]}));
            }
        }
    }
}
