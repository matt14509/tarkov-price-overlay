use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::time::Duration;

use reqwest::blocking::Client;
use serde_json::{json, Map, Value};

const MAPS: &str = "https://raw.githubusercontent.com/the-hideout/tarkov-dev/main/src/data/maps.json";
const STORY: &str = "https://szepiz.github.io/tarkov-quest-data/mapdata/story.json";
const STORY_RAW: &str = "https://raw.githubusercontent.com/szepiz/tarkov-quest-data/main/mapdata/story.json";
const MARKS: &str = "https://szepiz.github.io/tarkov-quest-data/api/firstparty/story-marks.json";

fn rows(value: &Value) -> impl Iterator<Item = &Value> {
    value.as_array().into_iter().flatten().chain(value.as_object().into_iter().flat_map(|object| object.values()))
}

fn load(client: &Client, url: &str) -> Result<Value, reqwest::Error> {
    client.get(url).send()?.error_for_status()?.json()
}

fn map_images(source: &Value) -> Value {
    let mut maps = Map::new();
    for map in rows(source) {
        let Some(slug) = map["normalizedName"].as_str() else {
            continue;
        };
        if slug == "icebreaker" {
            continue;
        }
        for image in rows(&map["maps"]).filter(|image| image["projection"] == "interactive" && image["bounds"].is_array() && image["transform"].is_array()) {
            let svg = image["svgPath"].as_str();
            let tiles = svg.is_none().then(|| image["tilePath"].as_str()).flatten();
            if svg.is_none() && tiles.is_none() {
                continue;
            }
            let mut layers = Vec::new();
            for (index, layer) in rows(&image["layers"]).enumerate() {
                let group = if svg.is_some() { layer["svgLayer"].as_str().map(str::to_owned) } else { layer["tilePath"].as_str().map(|_| format!("L{index}")) };
                let Some(group) = group else {
                    continue;
                };
                let ext: Vec<_> = rows(&layer["extents"]).filter(|extent| extent["height"].is_array()).map(|extent| json!({"h": extent["height"], "b": rows(&extent["bounds"]).filter(|bound| bound.as_array().is_some_and(|bound| bound.len() >= 2)).map(|bound| json!([bound[0][0], bound[0][1], bound[1][0], bound[1][1]])).collect::<Vec<_>>()})).collect();
                let mut row = json!({"name": layer["name"], "g": group, "ext": ext});
                if svg.is_none() {
                    row["tiles"] = layer["tilePath"].clone();
                }
                layers.push(row);
            }
            let mut entry = json!({"svg": svg, "rot": image["coordinateRotation"].as_f64().unwrap_or(0.0), "bounds": image["bounds"], "transform": image["transform"], "svgBounds": image["svgBounds"], "base": image["svgLayer"], "layers": layers});
            if let Some(tiles) = tiles {
                entry["tiles"] = json!(tiles);
                entry["tileSize"] = json!(image["tileSize"].as_u64().unwrap_or(256));
                entry["minZoom"] = json!(image["minZoom"].as_i64().unwrap_or(0));
                entry["maxZoom"] = json!(image["maxZoom"].as_i64().unwrap_or(5));
                entry["author"] = json!(image["author"].as_str().unwrap_or("tarkov.dev"));
            }
            maps.insert(slug.to_owned(), entry);
        }
    }
    json!({"source": MAPS, "license": "maps.json MIT (Copyright (c) 2019 Oskar Risberg); SVG CC BY-NC-SA 4.0; map tiles Tarkov.dev and TarkovBOT.eu", "maps": maps})
}

fn story_marks(marks: &Value, story: &Value) -> Value {
    let mut chapters: Vec<_> = rows(&story["chapters"]).collect();
    chapters.sort_by_key(|chapter| chapter["order"].as_u64().unwrap_or_default());
    let description: BTreeMap<_, _> = chapters.iter().flat_map(|chapter| rows(&chapter["objectives"])).filter_map(|objective| Some((objective["id"].as_str()?, objective["description"].as_str()?))).collect();
    let chapters: Vec<_> = chapters.into_iter().map(|chapter| json!({"id": chapter["id"], "questId": chapter["questId"], "name": chapter["name"], "order": chapter["order"]})).collect();
    let entries: Vec<_> = rows(&marks["marks"]).map(|mark| {
        let points: Vec<_> = rows(&mark["points"]).map(|point| json!({"map": point["map"].as_str().unwrap_or_default().to_lowercase().split_whitespace().collect::<Vec<_>>().join("-"), "kind": point["kind"], "floor": point["floor"], "pts": rows(&point["pts"]).map(|point| json!([point["x"], point["z"]])).collect::<Vec<_>>()})).collect();
        json!({"id": mark["objectiveId"], "chapter": mark["chapterId"], "quest": mark["sourceQuestId"], "en": description.get(mark["objectiveId"].as_str().unwrap_or_default()).copied().unwrap_or_default(), "points": points})
    }).collect();
    let generated = marks["generatedAt"].as_str().unwrap_or("?");
    json!({"_source": format!("Story objective positions: szepiz/tarkov-quest-data api/firstparty/story-marks.json (CC0-1.0, placed by hand and checked in game, generatedAt {generated}). Chapter list and English fallback wording: tarkov-data-overlay (MIT) via the same project. Display names come from tarkov.dev locale at runtime."), "_url": MARKS, "chapters": chapters, "marks": entries})
}

fn norm(value: &str) -> String {
    value.to_ascii_lowercase().chars().filter(|ch| ch.is_ascii_alphanumeric()).collect()
}

fn extract_list(maps: &Value, locale: &Value, evidence: &Value) -> Value {
    let mut by_map = BTreeMap::<String, BTreeMap<String, (String, BTreeSet<String>)>>::new();
    for map in rows(&maps["maps"]) {
        let Some(slug) = map["normalizedName"].as_str() else {
            continue;
        };
        for extract in rows(&map["extracts"]) {
            let Some(name) = extract["name"].as_str() else {
                continue;
            };
            let name = locale[name].as_str().unwrap_or(name);
            let key = norm(name);
            if key.is_empty() {
                continue;
            }
            let (_, sides) = by_map.entry(slug.to_owned()).or_default().entry(key).or_insert_with(|| (name.to_owned(), BTreeSet::new()));
            if let Some(side) = extract["faction"].as_str() {
                sides.insert(side.to_owned());
            }
        }
    }
    let mut output = Map::new();
    for (slug, entries) in &by_map {
        let base = match slug.as_str() { "night-factory" => "factory", "ground-zero-21" => "ground-zero", "the-lab-dark" => "the-lab", other => other };
        let removed: BTreeSet<_> = evidence["removed"][base].as_object().into_iter().flatten().map(|(name, _)| norm(name)).collect();
        let shared: BTreeSet<_> = evidence["shared"][base].as_object().into_iter().flatten().map(|(name, _)| norm(name)).collect();
        let rows: Vec<_> = entries.iter().filter(|(key, _)| !removed.contains(*key)).map(|(key, (name, sides))| {
            let sides = if sides.is_empty() { by_map.get(base).and_then(|entries| entries.get(key)).map(|(_, sides)| sides).unwrap_or(sides) } else { sides };
            let faction = if shared.contains(key) || sides.len() != 1 { "shared" } else { sides.first().map(String::as_str).unwrap_or("shared") };
            json!({"name": name, "faction": faction})
        }).collect();
        if !rows.is_empty() {
            output.insert(slug.clone(), json!(rows));
        }
    }
    json!({"checked": chrono::Local::now().format("%Y-%m-%d").to_string(), "source": "tarkov.dev extraction data with local faction, map variant and evidence rules", "evidence": evidence, "maps": output})
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let client = Client::builder().timeout(Duration::from_secs(90)).user_agent("tarkov-price-overlay data tools").build()?;
    let directory = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("data");
    let (file, value) = match args.first().map(String::as_str) {
        Some("map-images") => ("td_maps.json", map_images(&load(&client, MAPS)?)),
        Some("story-marks") => ("story_marks.json", story_marks(&load(&client, MARKS)?, &load(&client, STORY).or_else(|_| load(&client, STORY_RAW))?)),
        Some("extracts") => {
            let old = dact_native::game_paths::read_json(&directory.join("extracts_ours.json"))?;
            let maps = load(&client, "https://json.tarkov.dev/regular/maps")?;
            let names = load(&client, "https://json.tarkov.dev/regular/maps_en")?;
            ("extracts_ours.json", extract_list(&maps["data"], &names["data"], &old["evidence"]))
        }
        _ => return Err("usage: update-data <map-images|story-marks|extracts> [--check]".into()),
    };
    let path = directory.join(file);
    if args.iter().any(|arg| arg == "--check") {
        let current = dact_native::game_paths::read_json(&path)?;
        let fields = if file == "story_marks.json" { &["chapters", "marks"][..] } else { &["maps"][..] };
        if fields.iter().any(|field| current[*field] != value[*field]) {
            return Err(format!("{} has changed upstream", path.display()).into());
        }
    } else {
        dact_native::game_paths::save_json(&path, &value)?;
        println!("Updated {}", path.display());
    }
    Ok(())
}
