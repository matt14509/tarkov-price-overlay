use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::documents::{id, loc, rows, Documents};
use crate::maps::{self, array_point, base, distance, event_base, map_by_slug, point, round, MapData, Point, RULES};
use crate::{error, App, HttpResult};

static USER: LazyLock<Value> = LazyLock::new(|| serde_json::from_str(include_str!("../../data/map_user.json")).expect("map user"));
static BOSS_USER: LazyLock<Value> = LazyLock::new(|| serde_json::from_str(include_str!("../../data/boss_user.json")).expect("boss user"));
static BORDER: LazyLock<Value> = LazyLock::new(|| serde_json::from_str(include_str!("../../data/hazard_border.json")).expect("hazard border"));
static PAINT: LazyLock<Value> = LazyLock::new(|| serde_json::from_str(include_str!("../../data/hazard_paint.json")).expect("hazard paint"));
static CONTAINER_FILL: LazyLock<Value> = LazyLock::new(|| serde_json::from_str(include_str!("../../data/containers_fill.json")).expect("container additions"));
static SEASON_EXTRACTS: LazyLock<Value> = LazyLock::new(|| serde_json::from_str(include_str!("../../data/season_extract_rules.json")).expect("season extracts"));
static MAP_POINTS: LazyLock<Value> = LazyLock::new(|| serde_json::from_str(include_str!("../../data/map_points.json")).expect("release map points"));

fn user(slug: &str) -> &Value {
    if std::env::var("TPO_MAP_USER").as_deref() == Ok("0") { &Value::Null } else { &USER["maps"][slug] }
}

fn position(value: &Value) -> Option<Point> {
    point(value).map(|point| point.map(round))
}

fn outline(value: &Value) -> Vec<[f64; 2]> {
    rows(value).filter_map(position).map(|[x, _, z]| [x, z]).collect()
}

fn xz(value: &Value) -> Option<[f64; 2]> {
    Some([value[0].as_f64()?, value[1].as_f64()?])
}

fn center(points: &[[f64; 2]]) -> [f64; 2] {
    if points.is_empty() {
        return [0.0, 0.0];
    }
    [round(points.iter().map(|point| point[0]).sum::<f64>() / points.len() as f64), round(points.iter().map(|point| point[1]).sum::<f64>() / points.len() as f64)]
}

fn user_key(row: &Value, layer: &str) -> String {
    if layer == "extracts" {
        return format!("ex:{}", row["en"].as_str().or_else(|| row["name"].as_str()).unwrap_or_default());
    }
    let [x, z] = array_point(&row["p"]).map(|[x, _, z]| [x, z]).unwrap_or_else(|| center(&rows(&row["outline"]).filter_map(xz).collect::<Vec<_>>()));
    let kind = if layer == "transits" { "tr" } else { row["ktype"].as_str().or_else(|| row["type"].as_str()).unwrap_or("hz") };
    format!("{kind}:{},{}", x.round_ties_even() as i64, z.round_ties_even() as i64)
}

fn hazard_name(kind: &str, lang: &str, rows: &[Value]) -> String {
    match kind {
        "zone" => String::new(),
        "border" | "sniper" => {
            let names = &RULES["radar"][if kind == "border" { "BORDER_NAME" } else { "SNIPER_NAME" }];
            names[lang].as_str().or_else(|| names["en"].as_str()).unwrap_or(kind).to_owned()
        }
        _ => rows.iter().find(|row| row["type"] == kind && row["name"].as_str().is_some_and(|name| !name.is_empty())).and_then(|row| row["name"].as_str()).unwrap_or(kind).to_owned(),
    }
}

fn apply_user(mut features: Vec<Value>, slug: &str, layer: &str, lang: &str) -> Vec<Value> {
    let rules = &user(slug)[layer];
    let original = features.clone();
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    features.retain_mut(|row| {
        let key = user_key(row, layer);
        let count = seen.entry(key.clone()).or_default();
        let key = if *count > 0 { format!("{key}#{count}") } else { key };
        *count += 1;
        row["k"] = json!(key);
        let patch = &rules["patch"][&key];
        if patch["hide"] == true {
            return false;
        }
        if let Some([x, z]) = xz(&patch["p"]) {
            let old = array_point(&row["p"]).map(|[x, _, z]| [x, z]).unwrap_or_else(|| center(&rows(&row["outline"]).filter_map(xz).collect::<Vec<_>>()));
            if patch["outline"].is_null() {
                row["outline"] = json!(rows(&row["outline"]).filter_map(xz).map(|[a, b]| [round(a + x - old[0]), round(b + z - old[1])]).collect::<Vec<_>>());
            }
            row["p"] = json!([round(x), row["p"][1].as_f64().unwrap_or(0.0), round(z)]);
            if layer == "hazards" && row["type"] == "border" && patch["kind"].is_null() && rows(&patch["outline"]).count() < 3 {
                row["type"] = json!("sniper");
                row["outline"] = json!([]);
                row["name"] = json!(hazard_name("sniper", lang, &original));
            }
        }
        if patch["outline"].is_array() {
            row["outline"] = patch["outline"].clone();
        }
        if let Some(kind) = patch["kind"].as_str() {
            row[if layer == "extracts" { "faction" } else { "type" }] = json!(kind);
            if layer == "hazards" {
                row["name"] = json!(hazard_name(kind, lang, &original));
            }
        }
        if lang == "ko" && patch["label"].as_str().is_some_and(|label| !label.is_empty()) {
            row["name"] = patch["label"].clone();
        }
        true
    });
    for row in rows(&rules["add"]) {
        let Some([x, z]) = xz(&row["p"]) else {
            continue;
        };
        let kind = row["kind"].as_str().filter(|kind| !kind.is_empty()).unwrap_or(if layer == "hazards" { "minefield" } else { layer });
        let name = row["label"].as_str().filter(|label| !label.is_empty()).map(str::to_owned).unwrap_or_else(|| if layer == "hazards" { hazard_name(kind, lang, &features) } else { kind.to_owned() });
        let key = row["id"].as_str().map(str::to_owned).unwrap_or_else(|| features.len().to_string());
        let mut feature = json!({"name": name, "p": [round(x), row["y"].as_f64().unwrap_or(0.0), round(z)], "outline": row["outline"].as_array().cloned().unwrap_or_default(), "k": format!("add:{key}")});
        if layer == "extracts" {
            feature["en"] = json!(name);
            feature["faction"] = json!(if matches!(kind, "pmc" | "scav" | "shared") { kind } else { "shared" });
            feature["switch"] = json!(false);
        } else if layer == "hazards" {
            feature["type"] = json!(kind);
        }
        features.push(feature);
    }
    features
}

// Some maps have a map-wide damage volume far below the playable floors.
fn underground_fire(kind: &str, position: Option<Point>, outline: &[[f64; 2]]) -> bool {
    if kind != "flame" || !position.is_some_and(|[_, y, _]| y < -70.0) {
        return false;
    }
    (0..2).all(|axis| {
        let values = outline.iter().map(|point| point[axis]);
        values.clone().fold(f64::NEG_INFINITY, f64::max) - values.fold(f64::INFINITY, f64::min) > 100.0
    })
}

fn hazards(data: &MapData, map: &Value, slug: &str, lang: &str) -> Vec<Value> {
    let border = BORDER["maps"].get(slug).or_else(|| BORDER["maps"].get(base(slug))).unwrap_or(&Value::Null);
    let mut hazards = Vec::new();
    for row in rows(&map["hazards"]) {
        let position = position(&row["position"]);
        let outline = outline(&row["outline"]);
        if outline.is_empty() && position.is_none() {
            continue;
        }
        let kind = row["hazardType"].as_str().unwrap_or_default();
        if underground_fire(kind, position, &outline) {
            continue;
        }
        let mut item = json!({"name": loc(&data.local, &data.english, &row["name"]).unwrap_or(kind), "type": kind, "p": position, "outline": outline});
        if kind == "sniper" {
            if let Some([x, _, z]) = position {
                let key = format!("{},{}", x.round_ties_even() as i64, z.round_ties_even() as i64);
                if border[&key]["border"] == true {
                    item["type"] = json!("border");
                    item["ktype"] = json!("sniper");
                    item["name"] = json!(hazard_name("border", lang, &[]));
                } else if user(slug)["hazards"]["patch"][format!("sniper:{key}")]["p"].is_null() {
                    continue;
                }
            }
        }
        hazards.push(item);
    }
    let mut sniper_points = Vec::new();
    for row in rows(&map["spawns"]) {
        if !rows(&row["categories"]).any(|category| category.as_str().is_some_and(|name| name.eq_ignore_ascii_case("sniper"))) && !row["zoneName"].as_str().is_some_and(|name| name.to_ascii_lowercase().contains("snipe")) {
            continue;
        }
        if let Some(position) = position(&row["position"]) {
            if !sniper_points.iter().any(|point| distance(*point, position) <= 25.0) {
                sniper_points.push(position);
                hazards.push(json!({"name": hazard_name("sniper", lang, &[]), "type": "sniper", "p": position, "outline": []}));
            }
        }
    }
    hazards.extend(rogues(map, data));
    hazards
}

fn rogues(map: &Value, data: &MapData) -> Vec<Value> {
    let mut zones = BTreeMap::<&str, (Vec<Point>, &str, String, f64)>::new();
    for boss in rows(&map["bosses"]).filter(|boss| rows(&RULES["radar"]["ROGUE_MOBS"]).any(|mob| mob == &boss["mob"])) {
        let name = loc(&data.local, &data.english, &boss["mob"]).unwrap_or("Rogue");
        for spawn in rows(&boss["spawnLocations"]) {
            let Some(key) = spawn["spawnKey"].as_str().or_else(|| spawn["name"].as_str()) else {
                continue;
            };
            let mut points: Vec<_> = rows(&spawn["positions"]).filter_map(point).collect();
            if points.is_empty() {
                points = rows(&map["spawns"]).filter(|row| row["zoneName"] == key).filter_map(|row| point(&row["position"])).collect();
            }
            if points.is_empty() {
                continue;
            }
            let zone = loc(&data.local, &data.english, &spawn["name"]).or_else(|| spawn["name"].as_str()).unwrap_or_default();
            let label = if zone.is_empty() || zone.chars().any(|ch| ch.is_ascii_digit()) && !zone.contains(' ') { name.to_owned() } else { format!("{name} · {zone}") };
            let chance = boss["spawnChance"].as_f64().unwrap_or_default() * spawn["chance"].as_f64().filter(|value| *value != 0.0).unwrap_or(1.0);
            let region = zones.entry(key).or_insert((points, name, label, 0.0));
            region.3 = region.3.max(chance);
        }
    }
    let mut result = Vec::new();
    for (points, _, label, chance) in zones.into_values() {
        for group in clusters(&points.iter().map(|[x, _, z]| [*x, *z]).collect::<Vec<_>>(), 40.0) {
            let [x, z] = center(&group);
            let y = points.iter().filter(|[x, _, z]| group.contains(&[*x, *z])).map(|p| p[1]).sum::<f64>() / group.len() as f64;
            result.push(json!({"name": format!("{label} {}%", (chance * 100.0).round()), "type": "rogue", "p": [x, round(y), z], "outline": []}));
        }
    }
    result
}

fn boss_name(map: &Value, mob: &str, data: &MapData, lang: &str) -> String {
    let goons = mob == "bossKnight" && rows(&map["bosses"]).find(|boss| boss["mob"] == mob).is_some_and(|boss| ["followerBigPipe", "followerBirdEye"].into_iter().all(|mob| rows(&boss["escorts"]).any(|escort| escort.as_str().or_else(|| escort["mob"].as_str()) == Some(mob))));
    let key = json!(mob);
    let name = if goons { "Goons" } else { loc(&data.local, &data.english, &key).unwrap_or(mob) };
    RULES["radar"]["BOSS_NAME_FALLBACK"][lang][name].as_str().unwrap_or(name).to_owned()
}

fn boss_zone_name(value: &Value, data: &MapData, lang: &str) -> String {
    let name = loc(&data.local, &data.english, value).or_else(|| value.as_str()).unwrap_or_default();
    if name.chars().any(|ch| ch.is_ascii_digit()) && !name.contains(' ') {
        return String::new();
    }
    let index = match lang { "ko" => 0, "ru" => 2, _ => 1 };
    RULES["map_labels"]["ZONE_NAMES"][name][index].as_str().or_else(|| RULES["radar"]["PLACE_NAME_FALLBACK"][lang][name].as_str()).unwrap_or(name).to_owned()
}

fn boss_mob_key(mob: &str) -> &str {
    if mob == "Goons" { "bossKnight" } else { mob }
}

fn live_boss_zone_key<'a>(map: &'a Value, zones: &[Value], mob: &str, zone: &str) -> Option<(String, String, f64)> {
    let mob = boss_mob_key(mob);
    let boss = rows(&map["bosses"]).find(|boss| boss["mob"] == mob)?;
    let base = boss["spawnChance"].as_f64()?;
    let locations: Vec<_> = rows(&boss["spawnLocations"]).collect();
    if !zone.is_empty() {
        let location = locations.iter().find(|location| location["spawnKey"] == zone || location["name"] == zone)?;
        let key = location["spawnKey"].as_str().or_else(|| location["name"].as_str()).unwrap_or(zone);
        let chance = location["chance"].as_f64().unwrap_or(1.0);
        return Some((mob.to_owned(), key.to_owned(), base * chance));
    }
    if zones.iter().any(|z| z["zone"].as_str().is_some_and(|zone| !zone.is_empty()) && rows(&z["mobs"]).any(|b| b["mob"].as_str().is_some_and(|b| boss_mob_key(b) == mob))) {
        return None;
    }
    match locations.as_slice() {
        [] => Some((mob.to_owned(), String::new(), base)),
        [location] => {
            let key = location["spawnKey"].as_str().or_else(|| location["name"].as_str())?;
            Some((mob.to_owned(), key.to_owned(), base * location["chance"].as_f64().unwrap_or(1.0)))
        }
        _ => None,
    }
}

fn user_boss_chances(map: &Value, zones: &[Value], cult: bool) -> BTreeMap<(String, String), (f64, usize)> {
    let mut chances = BTreeMap::new();
    for zone in zones.iter().filter(|zone| (zone["kind"] == "cult") == cult) {
        for boss in rows(&zone["mobs"]) {
            if let Some((mob, key, chance)) = boss["mob"].as_str().and_then(|mob| live_boss_zone_key(map, zones, mob, zone["zone"].as_str().unwrap_or_default())) {
                let entry = chances.entry((mob, key)).or_insert((chance, 0));
                entry.1 += 1;
            }
        }
    }
    chances
}

fn boss_zones(map: &Value, data: &MapData, lang: &str, cult: bool) -> Vec<Value> {
    let slug = map["normalizedName"].as_str().unwrap_or_default();
    if std::env::var("TPO_MAP_USER").as_deref() != Ok("0") {
        if let Some(zones) = BOSS_USER["maps"][slug].as_array() {
            let probabilities = user_boss_chances(map, zones, cult);
            return zones.iter().filter(|zone| (zone["kind"] == "cult") == cult).filter_map(|zone| {
                let mut points: Vec<_> = rows(&zone["pts"]).filter_map(xz).collect();
                let anywhere = zone["shape"] == "any";
                let mut bosses: Vec<_> = rows(&zone["mobs"]).filter_map(|boss| {
                    let mob = boss["mob"].as_str()?;
                    let chance = live_boss_zone_key(map, zones, mob, zone["zone"].as_str().unwrap_or_default())
                        .and_then(|(mob, key, _)| probabilities.get(&(mob, key)))
                        .map(|(chance, count)| (chance / *count as f64 * 100.0).round() / 100.0)
                        .unwrap_or_else(|| boss["chance"].as_f64().unwrap_or(0.0));
                    Some(json!({"name": boss_name(map, mob, data, lang), "chance": chance}))
                }).collect();
                if bosses.is_empty() || points.is_empty() && !anywhere {
                    return None;
                }
                bosses.sort_by(|a, b| b["chance"].as_f64().unwrap_or_default().total_cmp(&a["chance"].as_f64().unwrap_or_default()));
                if anywhere {
                    points = vec![center(&points)];
                }
                let mut result = json!({"name": if lang == "ko" { zone["label"].as_str().map(str::to_owned).unwrap_or_else(|| boss_zone_name(&zone["zone"], data, lang)) } else { boss_zone_name(&zone["zone"], data, lang) }, "pts": points, "bosses": bosses, "anywhere": anywhere, "main": anywhere || zone["main"] != false});
                if matches!(zone["shape"].as_str(), Some("poly" | "round")) && points.len() >= 3 {
                    result["poly"] = json!(true);
                    if zone["shape"] == "round" {
                        result["round"] = json!(round(zone["r"].as_f64().unwrap_or(12.0).clamp(1.0, 80.0)));
                    }
                }
                if !anywhere && zone["at"].is_array() {
                    result["at"] = zone["at"].clone();
                }
                if zone["floor"].is_string() {
                    result["floor"] = zone["floor"].clone();
                }
                Some(result)
            }).collect();
        }
    }
    let mut spawns: BTreeMap<&str, Vec<[f64; 2]>> = BTreeMap::new();
    for row in rows(&map["spawns"]) {
        if let (Some(key), Some([x, _, z])) = (row["zoneName"].as_str(), position(&row["position"])) {
            spawns.entry(key).or_default().push([x, z]);
        }
    }
    let mut zones: BTreeMap<String, Value> = BTreeMap::new();
    for boss in rows(&map["bosses"]) {
        let mob = boss["mob"].as_str().unwrap_or_default();
        if mob.is_empty() || mob.starts_with("pmc") || rows(&RULES["radar"]["NON_BOSS_MOBS"]).any(|value| value == mob) || rows(&RULES["radar"]["CULT_MOBS"]).any(|value| value == mob) != cult {
            continue;
        }
        let chance = boss["spawnChance"].as_f64().unwrap_or(0.0);
        let name = boss_name(map, mob, data, lang);
        for spawn in rows(&boss["spawnLocations"]) {
            let Some(key) = spawn["spawnKey"].as_str().or_else(|| spawn["name"].as_str()) else {
                continue;
            };
            let mut points = outline(&spawn["positions"]);
            if points.is_empty() {
                points = spawns.get(key).cloned().unwrap_or_else(|| rows(&RULES["radar"]["BOSS_ANCHORS"][slug][key]).filter_map(xz).collect());
            }
            let rule = &RULES["radar"]["BOSS_SPOTS"][slug][key];
            if let Some(radius) = rule["r"].as_f64() {
                let anchors: Vec<_> = rows(&rule["at"]).filter_map(xz).collect();
                if !anchors.is_empty() {
                    points.retain(|point| anchors.iter().any(|anchor| (point[0] - anchor[0]).hypot(point[1] - anchor[1]) <= radius));
                    if points.is_empty() {
                        points = anchors;
                    }
                }
            }
            for added in rows(&rule["add"]).filter_map(xz) {
                if !points.contains(&added) {
                    points.push(added);
                }
            }
            if points.is_empty() {
                continue;
            }
            let anywhere = matches!(key, "BotZone" | "ZoneSandbox") || loc(&data.english, &Value::Null, &spawn["name"]).is_some_and(|name| name.eq_ignore_ascii_case("any scav spawn"));
            let zone = zones.entry(key.to_owned()).or_insert_with(|| json!({"name": boss_zone_name(&spawn["name"], data, lang), "pts": points, "bosses": [], "anywhere": anywhere, "main": true, "anchors": rule["at"]}));
            if !rows(&zone["bosses"]).any(|row| row["name"] == name) {
                zone["bosses"].as_array_mut().unwrap().push(json!({"name": name, "chance": (chance * spawn["chance"].as_f64().filter(|chance| *chance != 0.0).unwrap_or(1.0) * 100.0).round() / 100.0}));
            }
        }
        if !cult && rows(&boss["spawnLocations"]).next().is_none() && chance > 0.0 && !spawns.is_empty() {
            let points: Vec<_> = spawns.values().flatten().copied().collect();
            zones.insert(format!("roam:{mob}"), json!({"name": "", "pts": [center(&points)], "bosses": [{"name": name, "chance": chance}], "anywhere": true, "main": true}));
        }
    }
    if !cult {
        for extra in rows(&RULES["radar"]["BOSS_EXTRA"]).filter(|extra| extra[0] == slug) {
            let mob = extra[1].as_str().unwrap_or_default();
            let points: Vec<_> = rows(&extra[3]).filter_map(Value::as_str).filter_map(|zone| spawns.get(zone)).flatten().copied().collect();
            if let Some(boss) = rows(&map["bosses"]).find(|boss| boss["mob"] == mob).filter(|_| !points.is_empty()) {
                zones.insert(format!("extra:{mob}:{}", extra[2].as_str().unwrap_or_default()), json!({"name": boss_zone_name(&extra[2], data, lang), "pts": points, "bosses": [{"name": boss_name(map, mob, data, lang), "chance": boss["spawnChance"].as_f64().unwrap_or_default()}], "anywhere": false, "main": true}));
            }
        }
    }
    let mut result = Vec::new();
    for mut zone in zones.into_values() {
        let anchors: Vec<_> = zone.as_object_mut().and_then(|zone| zone.remove("anchors")).as_ref().into_iter().flat_map(rows).filter_map(xz).collect();
        zone["bosses"].as_array_mut().unwrap().sort_by(|a, b| b["chance"].as_f64().unwrap_or_default().total_cmp(&a["chance"].as_f64().unwrap_or_default()));
        if zone["anywhere"] == true {
            zone["pts"] = json!([center(&rows(&zone["pts"]).filter_map(xz).collect::<Vec<_>>())]);
            result.push(zone);
        } else {
            let points: Vec<_> = rows(&zone["pts"]).filter_map(xz).collect();
            let mut groups = clusters(&points, 100.0);
            groups = groups.into_iter().flat_map(|group| if extent(&group) > 220.0 { clusters(&group, 60.0) } else { vec![group] }).collect();
            let main = if anchors.is_empty() {
                groups.iter().enumerate().max_by_key(|(index, group)| (group.len(), std::cmp::Reverse(*index))).map(|(index, _)| index)
            } else {
                let distance = |group: &Vec<[f64; 2]>| group.iter().flat_map(|point| anchors.iter().map(move |anchor| (point[0] - anchor[0]).hypot(point[1] - anchor[1]))).fold(f64::INFINITY, f64::min);
                groups.iter().enumerate().min_by(|(_, a), (_, b)| distance(a).total_cmp(&distance(b))).map(|(index, _)| index)
            };
            for (index, group) in groups.into_iter().enumerate() {
                let mut row = zone.clone();
                row["pts"] = json!(group);
                row["main"] = json!(Some(index) == main);
                result.push(row);
            }
        }
    }
    result
}

fn extent(points: &[[f64; 2]]) -> f64 {
    points.iter().flat_map(|a| points.iter().map(move |b| (a[0] - b[0]).hypot(a[1] - b[1]))).fold(0.0, f64::max)
}

fn clusters(points: &[[f64; 2]], threshold: f64) -> Vec<Vec<[f64; 2]>> {
    let mut groups = Vec::new();
    let mut remaining: BTreeSet<_> = (0..points.len()).collect();
    while let Some(first) = remaining.pop_first() {
        let mut group = vec![points[first]];
        let mut index = 0;
        while index < group.len() {
            let nearby: Vec<_> = remaining.iter().copied().filter(|&i| (group[index][0] - points[i][0]).hypot(group[index][1] - points[i][1]) <= threshold).collect();
            for i in nearby {
                remaining.remove(&i);
                group.push(points[i]);
            }
            index += 1;
        }
        groups.push(group);
    }
    groups
}

fn spawn_groups(map: &Value) -> Vec<Value> {
    let mut points = Vec::new();
    for row in rows(&map["spawns"]).filter(|row| rows(&row["categories"]).any(|category| category == "player")) {
        if let Some([x, _, z]) = position(&row["position"]) {
            let sides: Vec<_> = rows(&row["sides"]).filter_map(Value::as_str).map(str::to_ascii_lowercase).collect();
            let side = if sides == ["scav"] { "s" } else if sides == ["pmc"] { "p" } else { "a" };
            points.push(([x, z], side));
        }
    }
    points.sort_by(|(a, _), (b, _)| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    points.dedup_by_key(|row| row.0);
    let mut groups: Vec<Vec<([f64; 2], &str)>> = Vec::new();
    for (point, side) in points {
        if let Some(group) = groups.iter_mut().find(|group| (point[0] - group[0].0[0]).hypot(point[1] - group[0].0[1]) <= 60.0) {
            group.push((point, side));
        } else {
            groups.push(vec![(point, side)]);
        }
    }
    groups.into_iter().map(|group| {
        let [x, z] = center(&group.iter().map(|row| row.0).collect::<Vec<_>>());
        json!({"id": format!("{}_{}", (x / 10.0).round_ties_even() as i64 * 10, (z / 10.0).round_ties_even() as i64 * 10), "c": [x, z], "n": group.len(), "p": group.iter().filter(|row| row.1 != "s").count(), "s": group.iter().filter(|row| row.1 != "p").count()})
    }).collect()
}

fn label_zones(map: &Value, lang: &str) -> Vec<Value> {
    let mut zones: BTreeMap<&str, Vec<Point>> = BTreeMap::new();
    for row in rows(&map["spawns"]) {
        if let (Some(code), Some(position)) = (row["zoneName"].as_str(), position(&row["position"])) {
            if RULES["map_labels"]["ZONE_NAMES"][code].is_array() {
                zones.entry(code).or_default().push(position);
            }
        }
    }
    for row in rows(&map["bosses"]).flat_map(|boss| rows(&boss["spawnLocations"])) {
        if let Some(code) = row["spawnKey"].as_str().or_else(|| row["name"].as_str()) {
            if RULES["map_labels"]["ZONE_NAMES"][code].is_array() {
                zones.entry(code).or_default().extend(rows(&row["positions"]).filter_map(position));
            }
        }
    }
    let mut result: Vec<Value> = Vec::new();
    let index = match lang { "ko" => 0, "ru" => 2, _ => 1 };
    for (code, points) in zones {
        let groups = clusters(&points.iter().map(|[x, _, z]| [*x, *z]).collect::<Vec<_>>(), 60.0);
        let Some(group) = groups.iter().max_by_key(|group| group.len()).filter(|group| group.len() >= 3 && group.len() * 4 >= points.len() * 3) else {
            continue;
        };
        let [x, z] = center(group);
        let y = points.iter().filter(|point| group.contains(&[point[0], point[2]])).map(|point| point[1]).sum::<f64>() / group.len() as f64;
        let name = &RULES["map_labels"]["ZONE_NAMES"][code][index];
        if !result.iter().any(|row| row["name"] == *name && array_point(&row["p"]).is_some_and(|point| distance(point, [x, y, z]) < 150.0)) {
            result.push(json!({"name": name, "p": [x, round(y), z]}));
        }
    }
    result
}

type LooseItems = BTreeMap<String, (String, i64)>;

fn loose(documents: &Documents, map: &Value, lang: &str, mode: &str) -> (Vec<Value>, Vec<Value>) {
    let reserve = map["normalizedName"] == "reserve";
    if !reserve && rows(&map["lootLoose"]).next().is_none() {
        return (Vec::new(), Vec::new());
    }
    let regular = documents.get("regular/items");
    let pve = (mode == "pve").then(|| documents.get("pve/items"));
    let items = pve.as_ref().and_then(|document| document["items"].as_object()).filter(|items| !items.is_empty()).or_else(|| regular["items"].as_object());
    let Some(items) = items else {
        return (Vec::new(), Vec::new());
    };
    let local = documents.get(&format!("regular/items_{lang}"));
    let english = documents.get("regular/items_en");
    let mut clusters: Vec<(Point, LooseItems)> = Vec::new();
    let mut docs: Vec<(Point, BTreeSet<String>)> = Vec::new();
    let mut slots: Vec<_> = rows(&map["lootLoose"]).cloned().collect();
    if reserve {
        slots.extend(rows(&RULES["radar"]["_RESERVE_TANK_BATTERY_SPOTS"]).map(|row| json!({"position": {"x": row[0], "y": row[1], "z": row[2]}, "items": ["5d03794386f77420415576f5"]})));
    }
    for slot in &slots {
        let Some(point) = position(&slot["position"]) else {
            continue;
        };
        let mut found = BTreeMap::new();
        let mut names = BTreeSet::new();
        for id in rows(&slot["items"]).filter_map(|item| id(item).or_else(|| id(&item["item"]))) {
            if let Some(document) = RULES["radar"]["_BP_DOC_FALLBACK"].get(id) {
                let fallback = document[if lang == "ru" { 1 } else { 0 }].as_str().unwrap_or(id);
                let key = json!(format!("{id} Name"));
                names.insert(loc(&local, &english, &key).unwrap_or(fallback).to_owned());
            }
            let Some(item) = items.get(id) else {
                continue;
            };
            let flea = ["avg24hPrice", "low24hPrice", "lastLowPrice"].into_iter().filter_map(|field| item[field].as_f64()).find(|price| *price > 0.0).unwrap_or(0.0);
            let base = item["basePrice"].as_f64().unwrap_or(0.0);
            let price = if rows(&item["types"]).any(|kind| kind == "noFlea") { flea.max(base) } else if flea > 0.0 { flea } else { base };
            if price < 100_000.0 {
                continue;
            }
            let name = loc(&local, &english, &item["shortName"]).or_else(|| loc(&local, &english, &item["name"])).or_else(|| item["shortName"].as_str()).unwrap_or(id);
            found.insert(id.to_owned(), (name.to_owned(), price as i64));
        }
        if !names.is_empty() {
            if let Some((_, group)) = docs.iter_mut().find(|(position, _)| distance(*position, point) <= 1.5 && (position[1] - point[1]).abs() <= 1.5) {
                group.extend(names);
            } else {
                docs.push((point, names));
            }
        }
        if found.is_empty() {
            continue;
        }
        if let Some((_, cluster)) = clusters.iter_mut().find(|(position, _)| distance(*position, point) <= 1.5 && (position[1] - point[1]).abs() <= 1.5) {
            for (id, (name, price)) in found {
                if cluster.get(&id).is_none_or(|(_, previous)| price > *previous) {
                    cluster.insert(id, (name, price));
                }
            }
        } else {
            clusters.push((point, found));
        }
    }
    let mut loose: Vec<_> = clusters.into_iter().map(|(point, items)| {
        let mut items: Vec<_> = items.into_values().collect();
        items.sort_by(|(a, x), (b, y)| y.cmp(x).then(a.cmp(b)));
        items.truncate(4);
        json!([point[0], point[1], point[2], items[0].1, items])
    }).collect();
    loose.sort_by_key(|row| row[3].as_i64().unwrap_or_default());
    docs.sort_by(|(a, _), (b, _)| a[2].total_cmp(&b[2]).then(a[0].total_cmp(&b[0])));
    (loose, docs.into_iter().map(|(point, names)| json!([point[0], point[1], point[2], names])).collect())
}

fn feature_hazards(data: &MapData, map: &Value, slug: &str, lang: &str) -> Vec<Value> {
    let reference = RULES["radar"]["HAZARDS_SAME_AS"][slug].as_str().unwrap_or(slug);
    let source = map_by_slug(data.maps(), reference).map(|(_, map)| map).unwrap_or(map);
    let mut hazards = apply_user(hazards(data, source, reference, lang), slug, "hazards", lang);
    for operation in [
        json!({"op": "merge", "hazards": hazards, "patches": user(slug)["hazards"]["patch"], "lang": lang}),
        json!({"op": "fit", "limits": BORDER["limits"][reference].as_array().cloned().unwrap_or_default()}),
        json!({"op": "unify"}),
        json!({"op": "rim", "limits": BORDER["limits"][reference].as_array().cloned().unwrap_or_default(), "boxes": RULES["radar"]["HZ_RIM_BOXES"][reference].as_array().cloned().unwrap_or_default()}),
        json!({"op": "paint", "add": PAINT["maps"][reference]["add"].as_array().cloned().unwrap_or_default(), "erase": PAINT["maps"][reference]["erase"].as_array().cloned().unwrap_or_default()}),
    ] {
        let mut operation = operation;
        if operation["op"] == "rim" && rows(&operation["boxes"]).next().is_none() {
            continue;
        }
        if operation["op"] == "paint" && rows(&operation["add"]).next().is_none() && rows(&operation["erase"]).next().is_none() {
            continue;
        }
        operation["hazards"] = json!(hazards);
        if let Ok(result) = serde_json::from_value(operation).map_err(|error| error.to_string()).and_then(dact_native::hazards::apply) {
            hazards = result;
        }
    }
    hazards
}

pub fn build(documents: &Documents, slug: &str, lang: &str, mode: &str) -> Option<Value> {
    let slug = event_base(slug);
    let mode = crate::documents::mode(mode);
    let data = MapData::for_mode(documents, lang, mode);
    let image = crate::map_image::meta(slug);
    let empty_map = json!({"normalizedName": slug});
    let map = map_by_slug(data.maps(), slug).map(|(_, map)| map).or_else(|| image.as_ref().map(|_| &empty_map))?;
    static BTR_MODEL: std::sync::LazyLock<Value> = std::sync::LazyLock::new(|| serde_json::from_str(include_str!("../../data/btr_model.json")).expect("BTR routes"));
    let switches: BTreeMap<_, _> = rows(&map["switches"]).filter_map(|row| Some((row["id"].as_str()?, position(&row["position"])?))).collect();
    let mut extracts = Vec::new();
    let mut transits = Vec::new();
    for target in maps::exits(&data, slug, mode, [0.0; 3], None) {
        let p = maps::point(&target)?;
        if target["kind"] == "extract" {
            let raw = rows(&map["extracts"]).find(|row| {
                position(&row["position"]) == Some(p)
                    && loc(&data.english, &Value::Null, &row["name"]).or_else(|| row["name"].as_str()) == target["en"].as_str()
            });
            let key = raw.and_then(|row| row["name"].as_str()).unwrap_or_default();
            let steps: Vec<_> = rows(&RULES["extract_conditions"]["SWITCHES"][format!("{}:{key}", base(slug))]).filter_map(|row| Some(json!({"id": row[0], "kind": row[1], "p": switches.get(row[0].as_str()?)?}))).collect();
            let mut item = json!({"name": target["name"], "en": target["en"], "p": p, "faction": target["faction"], "switch": target["switch"], "cond": target["cond"], "outline": raw.map(|row| outline(&row["outline"])).unwrap_or_default()});
            if mode == "pvp-season" {
                let english = target["en"].as_str().unwrap_or_default();
                let alias = SEASON_EXTRACTS["same"][base(slug)][english].as_str().unwrap_or(english);
                let rules = &SEASON_EXTRACTS["maps"][base(slug)];
                let (_, _, canonical) = maps::extract_faction(slug, alias);
                if let Some(rule) = rows(rules).find(|rule| rule["name"].as_str().is_some_and(|name| maps::norm(name) == maps::norm(alias)))
                    .or_else(|| (!canonical.is_empty()).then(|| rows(rules).find(|rule| rule["name"].as_str().is_some_and(|name| maps::extract_faction(slug, name).2 == canonical))).flatten()) {
                    item["rule"] = rule.clone();
                }
                if alias != english && extracts.iter().any(|other: &Value| other["en"] == alias) {
                    continue;
                }
                if alias == english {
                    extracts.retain(|other| SEASON_EXTRACTS["same"][base(slug)][other["en"].as_str().unwrap_or_default()] != english);
                }
            }
            if let Some(transfer) = raw.map(|row| &row["transferItem"]) {
                if let Some((item_id, amount)) = id(&transfer["item"]).zip(transfer["count"].as_u64()).filter(|(_, amount)| *amount > 0) {
                    if let Some(currency) = RULES["extract_conditions"]["MONEY_IDS"][item_id].as_str() {
                        item["rule"]["pay"] = json!({"currency": currency, "amount": amount});
                    } else {
                        let items = documents.mode(mode, "items");
                        let local = documents.mode(mode, &format!("items_{lang}"));
                        let english = documents.mode(mode, "items_en");
                        if let Some(name) = loc(&local, &english, &items["items"][item_id]["name"]) {
                            item["rule"]["need"] = json!({"name": name, "n": amount});
                        }
                    }
                }
            }
            // Supplemental seasonal exits can lack a transferItem in the map feed.
            if mode == "pvp-season" && item["rule"]["pay"].is_null()
                && target["en"].as_str().is_some_and(|name| name.ends_with("V-Ex")) {
                let euros = match slug {
                    "ground-zero" => Some(100),
                    "customs" | "woods" | "interchange" => Some(150),
                    "shoreline" | "streets-of-tarkov" | "ground-zero-21" => Some(200),
                    "lighthouse" => Some(250),
                    _ => None,
                };
                if let Some(amount) = euros {
                    item["rule"]["pay"] = json!({"currency": "€", "amount": amount});
                }
            }
            if !steps.is_empty() {
                item["sw"] = json!(steps);
            }
            extracts.push(item);
        } else {
            let raw = rows(&map["transits"]).find(|row| position(&row["position"]) == Some(p));
            transits.push(json!({"name": target["name"], "p": p, "outline": raw.map(|row| outline(&row["outline"])).unwrap_or_default()}));
        }
    }
    let switch_details: Vec<_> = rows(&map["switches"]).filter_map(|row| {
        let id = row["id"].as_str()?;
        let p = switches.get(id)?;
        let exits: Vec<_> = extracts.iter().filter(|exit| rows(&exit["sw"]).any(|step| step["id"] == id)).map(|exit| json!({"id": id, "kind": "exit", "name": exit["name"], "p": exit["p"]})).collect();
        let name = loc(&data.local, &data.english, &row["name"]).or_else(|| row["name"].as_str()).filter(|name| !name.is_empty());
        Some(json!({"id": id, "p": p, "name": name, "exits": exits}))
    }).collect();
    let mut locks: Vec<_> = rows(&map["locks"]).filter_map(|row| Some(json!({"p": position(&row["position"])?, "type": row["lockType"].as_str().unwrap_or("door"), "key": id(&row["key"])}))).collect();
    let mut loot: Vec<_> = rows(&map["lootContainers"]).filter_map(|row| {
        let [x, y, z] = position(&row["position"])?;
        let kind = id(&row["lootContainer"]).and_then(|id| data.document["lootContainers"][id]["normalizedName"].as_str()).unwrap_or_default();
        Some(json!([x, y, z, RULES["radar"]["LOOT_GROUPS"][kind].as_str().unwrap_or("b"), kind]))
    }).collect();
    let original = loot.len();
    for candidate in rows(&CONTAINER_FILL["maps"][base(slug)]) {
        let Some(([x, y, z], kind)) = array_point(&candidate["p"]).zip(candidate["k"].as_str()) else { continue };
        if loot[..original].iter().any(|row| {
            array_point(row).is_some_and(|p| distance(p, [x, y, z]) <= if row[4] == kind { 15.0 } else { 5.0 })
        }) {
            continue;
        }
        loot.push(json!([x, y, z, RULES["radar"]["LOOT_GROUPS"][kind].as_str().unwrap_or("b"), kind]));
    }
    let containers: Vec<_> = loot.iter().filter_map(array_point).collect();
    let kinds: BTreeSet<_> = loot.iter().filter_map(|row| row[4].as_str()).collect();
    let loot_names: BTreeMap<_, _> = rows(&data.document["lootContainers"]).filter_map(|row| {
        let kind = row["normalizedName"].as_str().filter(|kind| kinds.contains(kind))?;
        Some((kind, loc(&data.local, &data.english, &row["name"])?))
    }).collect();
    if locks.iter().any(|row| row["key"].is_string()) {
        let items = documents.get("regular/items");
        let local = documents.get(&format!("regular/items_{lang}"));
        let english = documents.get("regular/items_en");
        for lock in &mut locks {
            if let Some(key) = lock["key"].as_str() {
                let item = &items["items"][key];
                if let Some(name) = loc(&local, &english, &item["name"]).or_else(|| loc(&local, &english, &item["shortName"])) {
                    lock["kn"] = json!(name);
                }
            }
            let mut counts = BTreeMap::<&str, usize>::new();
            if let Some(point) = array_point(&lock["p"]) {
                for row in &loot {
                    if array_point(row).is_some_and(|other| distance(point, other) <= 10.0 && (point[1] - other[1]).abs() <= 3.0) {
                        *counts.entry(row[3].as_str().unwrap_or("b")).or_default() += 1;
                    }
                }
            }
            if !counts.is_empty() {
                lock["loot"] = json!(counts);
            }
        }
    }
    let spawns: Vec<_> = rows(&map["spawns"]).filter_map(|row| {
        let [x, y, z] = position(&row["position"])?;
        let categories: BTreeSet<_> = rows(&row["categories"]).filter_map(Value::as_str).map(str::to_ascii_lowercase).collect();
        let sides: BTreeSet<_> = rows(&row["sides"]).filter_map(Value::as_str).map(str::to_ascii_lowercase).collect();
        let code = if categories.contains("boss") { "b" } else if categories.contains("sniper") { "n" } else if sides.contains("pmc") || categories.contains("player") && sides.contains("all") && !categories.contains("bot") && !categories.contains("botpmc") && !categories.contains("all") { "p" } else if sides.contains("scav") { "s" } else { "o" };
        Some(json!([x, y, z, code]))
    }).collect();
    let weapons: Vec<_> = rows(&map["stationaryWeapons"]).filter_map(|row| position(&row["position"])).collect();
    let btr: Vec<_> = rows(&map["btrStops"]).filter_map(|row| {
        let name = loc(&data.local, &data.english, &row["name"]).unwrap_or("BTR");
        Some(json!({"name": RULES["radar"]["PLACE_NAME_FALLBACK"][lang][name].as_str().unwrap_or(name), "p": position(row)?}))
    }).collect();
    let hazards = feature_hazards(&data, map, slug, lang);
    let pve = (mode == "pve").then(|| documents.get("pve/maps"));
    let mut boss_map = map.clone();
    if let Some((_, pve_map)) = pve.as_ref().and_then(|document| map_by_slug(&document["maps"], slug)) {
        if rows(&pve_map["bosses"]).next().is_some() {
            boss_map["bosses"] = pve_map["bosses"].clone();
        }
    }
    let bosses = boss_zones(&boss_map, &data, lang, false);
    let mut cultists = boss_zones(&boss_map, &data, lang, true);
    if cultists.is_empty() {
        let source = &RULES["radar"]["CULTISTS_FROM"][slug];
        if let Some((_, map)) = source[0].as_str().and_then(|slug| map_by_slug(data.maps(), slug)) {
            cultists = boss_zones(map, &data, lang, true);
            for zone in &mut cultists {
                zone["note"] = source[1].clone();
            }
        }
    }
    let (loose, docs) = loose(documents, map, lang, mode);
    let points: Vec<_> = extracts.iter().chain(transits.iter()).chain(hazards.iter()).chain(locks.iter()).filter_map(|row| array_point(&row["p"])).chain(containers.iter().copied()).chain(spawns.iter().filter_map(array_point)).chain(weapons.iter().copied()).chain(switches.values().copied()).collect();
    let bounds = (!points.is_empty()).then(|| json!({"minx": points.iter().map(|p| p[0]).fold(f64::INFINITY, f64::min), "maxx": points.iter().map(|p| p[0]).fold(f64::NEG_INFINITY, f64::max), "minz": points.iter().map(|p| p[2]).fold(f64::INFINITY, f64::min), "maxz": points.iter().map(|p| p[2]).fold(f64::NEG_INFINITY, f64::max)}));
    let tank: Vec<_> = if slug == "reserve" { rows(&RULES["radar"]["_RESERVE_TANK_BATTERY_SPOTS"]).map(|row| json!([row[0], row[1], row[2], row[if lang == "ru" { 4 } else { 3 }]])).collect() } else { Vec::new() };
    let entrances = &MAP_POINTS["doors"][base(slug)];
    let untar = if mode == "pvp-season" {
        let mut marks: Vec<_> = rows(&MAP_POINTS["untar"][base(slug)]).cloned().collect();
        let mut seen = BTreeSet::new();
        for boss in rows(&map["bosses"]) {
            let Some(role) = boss["mob"].as_str().filter(|id| id.starts_with("untar")) else { continue };
            for [x, y, z] in rows(&boss["spawnLocations"]).flat_map(|loc| rows(&loc["positions"])).filter_map(position) {
                if seen.insert((role, [x, y, z].map(f64::to_bits))) {
                    marks.push(json!({"kind": "spawn", "role": role, "pts": [[x, z]], "y": [y, y]}));
                }
            }
        }
        Value::Array(marks)
    } else { Value::Null };
    Some(json!({"slug": slug, "name": data.map_name(map), "rot": map["coordinateToCardinalRotation"], "bounds": bounds, "img": image, "extracts": apply_user(extracts, slug, "extracts", lang), "transits": apply_user(transits, slug, "transits", lang), "hazards": hazards, "locks": locks, "containers": containers, "loot": loot, "loot_names": loot_names, "loose": loose, "bp_docs": docs, "tank_battery": tank, "spawn_groups": spawn_groups(map), "raid_min": map["raidDuration"], "spawns": spawns, "weapons": weapons, "switches": switch_details, "btr": btr, "btr_model": BTR_MODEL["maps"][base(slug)], "bosses": bosses, "cultists": cultists, "zones": label_zones(map, lang), "entrances": entrances, "untar": untar}))
}

#[derive(Deserialize)]
pub struct FeaturesQuery {
    map: String,
    #[serde(default = "super::default_lang")]
    lang: String,
    #[serde(default = "super::default_mode")]
    game_mode: String,
}

pub async fn get(State(app): State<App>, Query(query): Query<FeaturesQuery>) -> HttpResult {
    let result = tokio::task::spawn_blocking(move || app.map_features.get(&app.documents, &query.map, crate::documents::language(&query.lang), &query.game_mode)).await.map_err(|_| error(StatusCode::INTERNAL_SERVER_ERROR, "map_failed"))?;
    result.map(|value| Json((*value).clone())).ok_or_else(|| error(StatusCode::NOT_FOUND, "unknown_map"))
}

type MapKey = (String, String, &'static str);
type MapDocument = (std::time::Instant, std::sync::Arc<Value>);

#[derive(Default)]
pub struct Cache {
    maps: std::sync::Mutex<BTreeMap<MapKey, MapDocument>>,
}

impl Cache {
    pub fn get(&self, documents: &Documents, slug: &str, lang: &str, mode: &str) -> Option<std::sync::Arc<Value>> {
        let key = (event_base(slug).to_owned(), lang.to_owned(), crate::documents::mode(mode));
        let mut cache = self.maps.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some((at, document)) = cache.get(&key) {
            if at.elapsed() < std::time::Duration::from_secs(6 * 3600) {
                return Some(document.clone());
            }
        }
        let document = std::sync::Arc::new(build(documents, slug, lang, mode)?);
        cache.insert(key, (std::time::Instant::now(), document.clone()));
        Some(document)
    }
}
