use std::io::Write;
use std::path::Path;

use axum::body::{to_bytes, Body};
use axum::http::{Request, StatusCode};
use flate2::write::GzEncoder;
use flate2::Compression;
use serde_json::{json, Value};
use tower::ServiceExt;

use super::routes;

async fn request(app: &axum::Router, method: &str, path: &str, origin: Option<&str>, body: Value) -> (StatusCode, Value) {
    let mut request = Request::builder().method(method).uri(path).header("host", "127.0.0.1:18766").header("content-type", "application/json");
    if let Some(origin) = origin {
        request = request.header("origin", origin);
    }
    let response = app.clone().oneshot(request.body(Body::from(body.to_string())).unwrap()).await.unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 32 * 1024 * 1024).await.unwrap();
    (status, serde_json::from_slice(&bytes).unwrap_or_default())
}

fn write_doc(directory: &Path, path: &str, value: Value) {
    let directory = directory.join("mapdata");
    std::fs::create_dir_all(&directory).unwrap();
    let file = std::fs::File::create(directory.join(format!("{}.json.gz", path.replace('/', "__")))).unwrap();
    let mut encoder = GzEncoder::new(file, Compression::fast());
    serde_json::to_writer(&mut encoder, &value).unwrap();
    encoder.finish().unwrap();
}

fn fixture_app(directory: &Path) -> axum::Router {
    let tracker = std::sync::Arc::new(std::sync::Mutex::new(dact_native::quest_tracker::Tracker::new(directory)));
    tracker.lock().unwrap().set_enabled(false).unwrap();
    tracker.lock().unwrap().set_path(directory.to_str().unwrap()).unwrap();
    routes(directory.to_owned(), directory.to_owned(), directory.to_owned(), tracker)
}

#[tokio::test]
async fn map_loads_from_portable_assets_with_empty_profile() {
    let state = tempfile::tempdir().unwrap();
    let assets = tempfile::tempdir().unwrap();
    for name in ["maps", "maps_en", "items", "items_en", "tasks", "tasks_en"] {
        let value = if name == "maps" {
            json!({"maps":{"test":{"normalizedName":"woods","name":"woods_name"}}})
        } else { json!({"woods_name":"Offline Woods"}) };
        write_doc(assets.path(), &format!("regular/{name}"), value);
    }
    let tracker = std::sync::Arc::new(std::sync::Mutex::new(dact_native::quest_tracker::Tracker::new(state.path())));
    tracker.lock().unwrap().set_enabled(false).unwrap();
    tracker.lock().unwrap().set_path(state.path().to_str().unwrap()).unwrap();
    let app = routes(state.path().into(), assets.path().into(), state.path().into(), tracker);
    let (status, radar) = request(&app, "GET", "/radar?map=woods&lang=en&full=true", None, Value::Null).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(radar["map"]["name"], "Offline Woods");
}

#[tokio::test]
async fn backup_requires_the_correct_origin_and_preserves_pending_data() {
    let directory = tempfile::tempdir().unwrap();
    let app = fixture_app(directory.path());
    let website = Some("https://tarkov.aquapado.com");
    let desktop = Some("http://tauri.localhost");
    let snapshot = json!({"app_version": "1.3.8", "install_id": "aabbccdd-1111-2222-3333-aabbccddeeff", "data": {"setting": "value"}});
    assert_eq!(request(&app, "POST", "/backup/snapshot", website, snapshot.clone()).await.0, StatusCode::FORBIDDEN);
    assert_eq!(request(&app, "GET", "/backup/export", None, Value::Null).await.0, StatusCode::FORBIDDEN);
    assert_eq!(request(&app, "GET", "/backup/export", desktop, Value::Null).await.0, StatusCode::FORBIDDEN);
    assert_eq!(request(&app, "POST", "/backup/snapshot", desktop, snapshot.clone()).await.0, StatusCode::OK);
    let export = request(&app, "GET", "/backup/export", website, Value::Null).await;
    assert_eq!(export.1["data"], snapshot["data"]);
    assert_eq!(request(&app, "POST", "/backup/import", desktop, json!({"v": 1, "data": {"x": "y"}})).await.0, StatusCode::FORBIDDEN);
    assert_eq!(request(&app, "POST", "/backup/import", website, json!({"v": 1, "data": {"x": 1}})).await.0, StatusCode::BAD_REQUEST);
    assert_eq!(request(&app, "POST", "/backup/import", website, json!({"v": 1, "data": {"x": "y"}})).await.0, StatusCode::OK);
    assert_eq!(request(&app, "GET", "/backup/pending", desktop, Value::Null).await.1["pending"]["data"], json!({"x": "y"}));
    assert_eq!(request(&app, "POST", "/backup/pending/resolve", desktop, json!({"accept": true})).await.1["state"], "applied");
    assert_eq!(request(&app, "GET", "/backup/import/status", website, Value::Null).await.1["state"], "applied");
    assert_eq!(request(&app, "GET", "/site/id", website, Value::Null).await.0, StatusCode::NOT_FOUND);
    assert_eq!(request(&app, "POST", "/progress/story", website, json!({"done": ["id"]})).await.0, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn progress_and_identity_preserve_existing_state() {
    let directory = tempfile::tempdir().unwrap();
    let app = fixture_app(directory.path());
    let website = Some("https://tarkov.aquapado.com");
    let desktop = Some("http://tauri.localhost");
    assert_eq!(request(&app, "POST", "/app/ident", desktop, json!({"iid": "test", "ver": "1.3.8", "bp": "proof"})).await.0, StatusCode::OK);
    assert_eq!(request(&app, "GET", "/health", website, Value::Null).await.1["bp"], "proof");
    assert!(request(&app, "GET", "/health", desktop, Value::Null).await.1["bp"].is_null());
    assert_eq!(request(&app, "POST", "/sync/hideout", desktop, json!({"levels": {"station": 2, "zero": 0}, "mode": "pve", "faction": "BEAR"})).await.0, StatusCode::OK);
    assert_eq!(request(&app, "POST", "/quests/manual-started", desktop, json!({"by_mode": {"pve": ["quest", "invalid!"]}})).await.0, StatusCode::OK);
    assert_eq!(request(&app, "POST", "/progress/promo", website, json!({"used": [" abc ", "x", "abc", "CODE_"]})).await.1["promo_used"], json!(["ABC", "CODE_"]));
    let value = request(&app, "GET", "/progress?game_mode=auto", website, Value::Null).await.1;
    assert_eq!(value["mode"], "pve");
    assert_eq!(value["hideout"], json!({"station": 2}));
    assert_eq!(value["started_manual"], json!(["quest"]));
    assert_eq!(value["faction"], "BEAR");
    assert_eq!(value["faction_source"], "manual");
    let app = fixture_app(directory.path());
    let value = request(&app, "GET", "/progress", website, Value::Null).await.1;
    assert_eq!(value["mode"], "pve");
    assert_eq!(value["hideout"], json!({"station": 2}));
    assert_eq!(value["promo_used"], json!(["ABC", "CODE_"]));
}

#[tokio::test]
async fn season_map_keeps_its_exits_and_fills_only_missing_containers() {
    let directory = tempfile::tempdir().unwrap();
    let app = fixture_app(directory.path());
    let regular_map = json!({
        "normalizedName": "customs", "name": "Customs",
        "extracts": [{"name": "Trailer Park", "faction": "pmc", "position": {"x": 10, "y": 1, "z": 20}}],
        "lootContainers": [{"lootContainer": "drawer", "position": {"x": -311.1, "y": 0.4, "z": -70.6}}]
    });
    let mut seasonal_map = regular_map.clone();
    seasonal_map["hazards"] = json!([
        {"hazardType":"flame","position":{"x":168,"y":-139.6,"z":-35},
         "outline":[{"x":-389,"y":-139,"z":-453},{"x":726,"y":-139,"z":-453},
                    {"x":726,"y":-139,"z":383},{"x":-389,"y":-139,"z":383}]},
        {"hazardType":"flame","position":{"x":168,"y":1,"z":-35}}
    ]);
    seasonal_map["extracts"].as_array_mut().unwrap().push(json!({
        "name": "Season exit", "faction": "pmc", "position": {"x": 30, "y": 1, "z": 50},
        "transferItem": {"item": "569668774bdc2da2298b4568", "count": 150}
    }));
    let location = json!({"positions": [{"x": 12, "y": 3, "z": 45}]});
    seasonal_map["bosses"] = json!([
        {"mob": "untarQRF", "spawnLocations": [location, location]},
        {"mob": "bossBully", "spawnLocations": [location]}
    ]);
    for (path, document) in [
        ("regular/maps", json!({"maps": {"customs": regular_map}, "lootContainers": {"drawer": {"normalizedName": "drawer"}}})),
        ("pvp-season/maps", json!({"maps": {"customs": seasonal_map}})),
        ("regular/maps_en", json!({"Trailer Park": "Trailer Park", "Season exit": "Season exit"})),
        ("pvp-season/maps_en", json!({})),
        ("regular/items", json!({"items": {}})),
        ("regular/items_en", json!({})),
        ("pvp-season/items", json!({"items": {}})),
        ("pvp-season/items_en", json!({})),
    ] {
        write_doc(directory.path(), path, document);
    }
    let desktop = Some("http://tauri.localhost");
    let (status, regular) = request(&app, "GET", "/radar/map?map=customs&lang=en", desktop, Value::Null).await;
    assert_eq!(status, StatusCode::OK);
    let (status, season) = request(&app, "GET", "/radar/map?map=customs&lang=en&game_mode=pvp-season", desktop, Value::Null).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(regular["extracts"].as_array().unwrap().len(), 1);
    assert_eq!(season["extracts"].as_array().unwrap().len(), 2);
    assert_eq!(season["extracts"][0]["rule"]["gear"], "gps");
    assert!(regular["extracts"][0]["rule"].is_null());
    assert_eq!(regular["entrances"].as_array().unwrap().len(), 80);
    assert_eq!(season["entrances"], regular["entrances"]);
    assert!(regular["untar"].is_null());
    assert_eq!(season["untar"].as_array().unwrap().len(), 22);
    assert_eq!(season["untar"][21]["role"], "untarQRF");
    let fires: Vec<_> = season["hazards"].as_array().unwrap().iter().filter(|h| h["type"] == "flame").collect();
    assert_eq!(fires.len(), 1);
    assert_eq!(fires[0]["p"][1], 1.0);
    assert_eq!(season["extracts"][1]["rule"]["pay"], json!({"currency":"€","amount":150}));
    let loot = season["loot"].as_array().unwrap();
    assert_eq!(loot.iter().filter(|row| row[4] == "drawer").count(), 1);
    assert!(loot.iter().any(|row| row[4] == "technical-supply-crate" || row[4] == "toolbox"));
}

#[tokio::test]
async fn release_147_map_features_include_supplemental_exits_and_the_rerouting_report() {
    let directory = tempfile::tempdir().unwrap();
    let woods = "5704e3c2d2720bac5b8b4567";
    let shore = "5704e554d2720bac5b8b456e";
    let rerouting = "6b13eec0a832ab56bd9466c3";
    let maps = json!({"maps": {
        woods: {"normalizedName": "woods", "name": "Woods"},
        "lighthouse-id": {"normalizedName": "lighthouse", "name": "Lighthouse", "extracts": [
            {"name": "Northern Checkpoint", "position": {"x": 20, "y": 0, "z": 30}},
            {"name": "UN Checkpoint North", "position": {"x": 20, "y": 0, "z": 30}}
        ]},
        shore: {"normalizedName": "shoreline", "name": "Shoreline", "extracts": [
            {"name": "Path to Lighthouse", "position": {"x": 5, "y": 0, "z": 15}},
            {"name": "Climber's Trail", "position": {"x": 7, "y": 0, "z": 17}},
            {"name": "Railway Bridge", "position": {"x": 9, "y": 0, "z": 19}}
        ]}
    }});
    for mode in ["regular", "pve", "pvp-season"] {
        for (name, doc) in [("maps", &maps), ("maps_en", &json!({})), ("tasks", &json!({"tasks": {}})), ("tasks_en", &json!({}))] {
            write_doc(directory.path(), &format!("{mode}/{name}"), doc.clone());
        }
    }
    let app = fixture_app(directory.path());
    let desktop = Some("http://tauri.localhost");
    let season = request(&app, "GET", "/radar/map?map=lighthouse&lang=en&game_mode=pvp-season", desktop, Value::Null).await.1;
    let extracts = season["extracts"].as_array().unwrap();
    let vehicle = extracts.iter().find(|exit| exit["en"] == "UN Road to Reserve V-Ex").unwrap();
    assert_eq!(vehicle["p"], json!([-99.2, -11.7, -809.5]));
    assert_eq!(vehicle["rule"]["untar"], true);
    assert_eq!(vehicle["rule"]["pay"], json!({"currency":"€","amount":250}));
    assert_eq!(extracts.iter().filter(|exit| exit["rule"]["untar"] == true).count(), 2);
    for (mode, name) in [("regular", None), ("pve", Some("Road to Military Base V-Ex"))] {
        let result = request(&app, "GET", &format!("/radar/map?map=lighthouse&lang=en&game_mode={mode}"), desktop, Value::Null).await.1;
        let vehicle = result["extracts"].as_array().unwrap().iter().find(|exit| exit["p"] == json!([-99.2, -11.7, -809.5]));
        assert_eq!(vehicle.and_then(|row| row["en"].as_str()), name);
    }
    let season = request(&app, "GET", "/radar/map?map=shoreline&lang=en&game_mode=pvp-season", desktop, Value::Null).await.1;
    let exits = season["extracts"].as_array().unwrap();
    assert!(exits.iter().any(|exit| exit["en"] == "Path to Lighthouse" && exit["rule"]["gear"] == "gps"));
    assert!(exits.iter().any(|exit| exit["en"] == "Climber's Trail" && exit["rule"]["gear"] == "climb"));
    assert!(exits.iter().any(|exit| exit["en"] == "Railway Bridge" && exit["rule"]["late_min"] == 10));
    request(&app, "POST", "/quests/manual-started", desktop, json!({"by_mode": {"season": [rerouting]}})).await;
    let light = request(&app, "GET", "/radar?map=woods&lang=en&game_mode=pvp-season&light=true", desktop, Value::Null).await.1;
    assert_eq!(light["light"], true);
    assert_eq!(light["map"]["id"], "woods");
    assert_eq!(light["targets"], json!([]));
    assert!(light.get("active_quests").is_none());
    let radar = request(&app, "GET", "/radar?map=woods&lang=en&game_mode=pvp-season&full=true", desktop, Value::Null).await.1;
    assert!(radar["targets"].as_array().unwrap().iter().any(|row| {
        row["task"] == rerouting && row["x"] == 212.3 && row["z"] == -710.3
    }), "{radar}");
    assert!(radar["text_quests"].as_array().unwrap().iter().any(|row| row["task"] == rerouting && row["objective"].as_str().is_some_and(|text| text.contains("Eliminate"))));
}

#[tokio::test]
async fn repeatable_tasks_stay_in_their_mode_and_are_removed_after_turn_in() {
    let directory = tempfile::tempdir().unwrap();
    write_doc(directory.path(), "regular/tasks", json!({"tasks": {}}));
    write_doc(directory.path(), "regular/maps", json!({"maps": {}}));
    write_doc(directory.path(), "regular/maps_en", json!({}));
    write_doc(directory.path(), "pve/tasks", json!({"tasks": {}}));
    let mut tracker = dact_native::quest_tracker::Tracker::new(directory.path());
    tracker.set_enabled(false).unwrap();
    tracker.set_path(directory.path().to_str().unwrap()).unwrap();
    tracker.import_started(dact_native::quest_tracker::Mode::Pvp, ["daily-id".into()]).unwrap();
    let tracker = std::sync::Arc::new(std::sync::Mutex::new(tracker));
    let app = routes(directory.path().into(), directory.path().into(), directory.path().into(), tracker);
    let desktop = Some("http://tauri.localhost");
    let website = Some("https://tarkov.aquapado.com");
    let regular = "/quests/repeatable?game_mode=pvp";
    assert_eq!(request(&app, "GET", regular, website, Value::Null).await.0, StatusCode::FORBIDDEN);
    let data = request(&app, "GET", regular, desktop, Value::Null).await.1;
    assert_eq!(data["candidates"], json!(["daily-id"]));
    let (status, data) = request(&app, "POST", "/quests/repeatable", desktop, json!({
        "game_mode": "pvp", "action": "save", "task": {
            "title": "Daily Task", "kind": "daily", "game_id": "daily-id", "map": "customs",
            "items": [{"name": "Sample Item", "count": 2, "fir": true}]
        }
    })).await;
    assert_eq!(status, StatusCode::OK, "{data}");
    assert_eq!(data["tasks"][0]["title"], "Daily Task");
    assert_eq!(request(&app, "GET", "/quests/repeatable?game_mode=pve", desktop, Value::Null).await.1["tasks"], json!([]));
    drop(app);
    let mut store = super::repeatable::Store::load(directory.path());
    let mode = dact_native::quest_tracker::Mode::Pvp;
    assert_eq!(store.active(directory.path(), mode, &Default::default()).len(), 1);
    assert!(store.active(directory.path(), mode, &[("daily-id".into(), "completed".into())].into()).is_empty());
    assert!(super::repeatable::Store::load(directory.path()).active(directory.path(), mode, &Default::default()).is_empty());
}

#[tokio::test]
async fn radar_reference_and_map_routes_use_the_same_saved_documents() {
    let directory = tempfile::tempdir().unwrap();
    let app = fixture_app(directory.path());
    let map = json!({"maps": {"map-id": {"normalizedName": "test-map", "name": "map_name", "raidDuration": 30, "extracts": [{"name": "exit", "faction": "pmc", "position": {"x": 10, "y": 1, "z": 20}}], "locks": [{"key": "key", "position": {"x": 11, "y": 1, "z": 21}}], "spawns": [{"categories": ["player"], "sides": ["pmc"], "position": {"x": 0, "y": 1, "z": 3}}]}}, "lootContainers": {}});
    let tasks = json!({"tasks": {"task": {"id": "task", "name": "task_name", "trader": "trader-id", "map": "map-id", "objectives": [{"id": "object", "description": "obj_desc", "maps": ["map-id"], "zones": [{"map": "map-id", "position": {"x": 5, "y": 0, "z": 8}}], "requiredKeys": [["key"]]}]}}});
    let items = json!({"items": {"key": {"id": "key", "name": "key_name", "shortName": "key_short", "types": ["keys"], "properties": {"uses": 40}}}});
    for (path, value) in [("regular/maps", map), ("regular/tasks", tasks), ("regular/items", items), ("regular/traders", json!({"trader-id": {"id": "trader-id", "name": "trader_name"}})), ("regular/traders_en", json!({"trader_name": "Prapor"})), ("regular/traders_ru", json!({"trader_name": "Прапор"})), ("regular/maps_en", json!({"map_name": "Test Map", "exit": "Exit A"})), ("regular/maps_ru", json!({"map_name": "Карта"})), ("regular/tasks_en", json!({"task_name": "Quest A", "obj_desc": "Visit the room"})), ("regular/tasks_ru", json!({"task_name": "Задание", "obj_desc": "Посетите комнату"})), ("regular/items_en", json!({"key_name": "Room key", "key_short": "Key"})), ("regular/items_ru", json!({"key_name": "Ключ от комнаты", "key_short": "Ключ"}))] {
        write_doc(directory.path(), path, value);
    }
    let desktop = Some("http://tauri.localhost");
    request(&app, "POST", "/quests/manual-started", desktop, json!({"by_mode": {"pvp": ["task"]}})).await;
    let radar = request(&app, "GET", "/radar?map=test-map&full=true&lang=ru", desktop, Value::Null).await.1;
    assert_eq!(radar["map"]["name"], "Карта");
    assert_eq!(radar["active_quests"], 1);
    assert!(radar["targets"].as_array().unwrap().iter().any(|row| row["task"] == "task" && row["name"] == "Задание"));
    let map = request(&app, "GET", "/radar/map?map=test-map&lang=ru", desktop, Value::Null).await;
    assert_eq!(map.0, StatusCode::OK);
    assert_eq!(map.1["locks"][0]["kn"], "Ключ от комнаты");
    assert_eq!(map.1["extracts"][0]["en"], "Exit A");
    let index = request(&app, "GET", "/reference/index?lang=ru", desktop, Value::Null).await.1;
    assert!(index["entries"].as_array().unwrap().iter().any(|row| row["id"] == "task"));
    assert!(index["entries"].as_array().unwrap().iter().any(|row| row["id"] == "key"));
    let entry = request(&app, "GET", "/reference/entry?kind=key&id=key&lang=ru", desktop, Value::Null).await.1;
    assert_eq!(entry["key_uses"], 40);
    assert_eq!(entry["locations"][0]["map"], "test-map");
    let quest_entry = request(&app, "GET", "/reference/entry?kind=quest&id=task&lang=ru", desktop, Value::Null).await.1;
    assert_eq!(quest_entry["trader"], "Прапор");
    let plan = request(&app, "GET", "/reference/raid?map=test-map&lang=ru", desktop, Value::Null).await.1;
    assert_eq!(plan["plan"]["quests"].as_array().unwrap().len(), 1);
    assert_eq!(plan["plan"]["quests"][0]["trader"], "Прапор");
    assert_eq!(plan["plan"]["exits"].as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn key_spawns_prefer_loose_items_and_label_mixed_piles() {
    let directory = tempfile::tempdir().unwrap();
    let app = fixture_app(directory.path());
    let mut items = serde_json::Map::new();
    for i in 0..20 { items.insert(format!("key{i}"), json!({"types": ["keys"], "shortName": "key_short"})); }
    items.insert("gun".into(), json!({"types": ["gun"]}));
    let pile: Vec<_> = (0..20).map(|i| format!("key{i}")).collect();
    let spot = |x: f64, y: f64, z: f64, ids: Value| json!({"position": {"x": x, "y": y, "z": z}, "items": ids});
    for (path, value) in [
        ("regular/items", json!({"items": items})),
        ("regular/items_en", json!({"key_short": "Key"})),
        ("regular/maps", json!({"maps": {"a": {"normalizedName": "streets-of-tarkov", "name": "streets", "lootLoose": [spot(-40.86,5.04,41.91,json!(["key0"])), spot(-40.85,5.03,41.92,json!(["key0"])), spot(50.,1.,50.,json!(pile))]}, "b": {"normalizedName": "customs", "name": "customs", "lootLoose": [spot(1.,2.,3.,json!(["key0"]))]}}})),
        ("regular/maps_en", json!({"streets": "Streets", "customs": "Customs"})),
        ("regular/maps_ru", json!({"streets": "Улицы", "customs": "Таможня"})),
    ] { write_doc(directory.path(), path, value); }
    let desktop = Some("http://tauri.localhost");
    let result = request(&app, "GET", "/radar/keyspawns?item_id=key0&map=streets-of-tarkov&lang=ru", desktop, Value::Null).await.1;
    assert_eq!(result["total"], 2);
    assert_eq!(result["map"]["name"], "Улицы");
    assert_eq!(result["spawns"][0]["floor"], "Second_Floor");
    assert_eq!(result["spawns"].as_array().unwrap().len(), 1);
    assert_eq!(result["others"][0]["id"], "customs");
    assert_eq!(result["mixed"], false);
    let mixed = request(&app, "GET", "/radar/keyspawns?item_id=key1&map=customs", desktop, Value::Null).await.1;
    assert_eq!(mixed["mixed"], true);
    assert_eq!(mixed["others"][0]["id"], "streets-of-tarkov");
    assert_eq!(request(&app, "GET", "/radar/keyspawns?item_id=gun&map=customs", desktop, Value::Null).await.1["reason"], "not_key");
}

#[tokio::test]
async fn party_quests_share_active_map_tasks_and_recommend_shared_maps() {
    let directory = tempfile::tempdir().unwrap();
    let app = fixture_app(directory.path());
    let id = "0123456789abcdef01234567";
    for (path, value) in [
        ("regular/maps", json!({"maps": {"map-id": {"normalizedName": "customs", "name": "map_name"}}})),
        ("regular/maps_en", json!({"map_name": "Customs"})),
        ("regular/maps_ru", json!({"map_name": "Таможня"})),
        ("regular/tasks", json!({"tasks": {id: {"id": id, "name": "task_name", "map": "map-id", "objectives": [{"id": "obj", "description": "obj_desc", "maps": ["map-id"], "zones": [{"map": "map-id", "position": {"x": 1, "y": 0, "z": 2}}]}]}}})),
        ("regular/tasks_en", json!({"task_name": "Quest A", "obj_desc": "Visit the room"})),
        ("regular/tasks_ru", json!({"task_name": "Задание", "obj_desc": "Посетите комнату"})),
    ] { write_doc(directory.path(), path, value); }
    let desktop = Some("http://tauri.localhost");
    assert_eq!(request(&app, "POST", "/quests/manual-started", desktop, json!({"by_mode": {"pvp": [id]}})).await.0, StatusCode::OK);
    let mine = request(&app, "GET", "/radar/partyquests/mine?game_mode=regular", desktop, Value::Null).await.1;
    assert_eq!(mine, json!({"m": "regular", "s": [id]}));
    let result = request(&app, "POST", "/radar/partyquests", desktop, json!({"game_mode": "regular", "lang": "ru", "members": [{"mid": "friend", "s": [id]}]})).await.1;
    assert_eq!(result["maps"][0], json!({"id": "customs", "name": "Таможня", "shared": 1, "full": 1, "people": 2, "quests": ["Задание"]}));
}

#[test]
fn later_quests_resolve_missing_turn_ins_only_for_strict_earlier_requirements() {
    let directory = tempfile::tempdir().unwrap();
    let parent = "6a880f5d9438980c42076efe";
    let child = "6a88270efbd24b6243010e6d";
    let entries = json!({
        (parent): {"status": "started", "ts": 10},
        (child): {"status": "completed", "ts": 20},
        "successor": {"status": "started", "ts": 30},
        "optional": {"status": "started", "ts": 1},
        "restarted": {"status": "started", "ts": 40},
        "required": {"status": "started", "ts": 5}
    });
    std::fs::write(directory.path().join("quest_state.json"), json!({
        "status_by_mode": {"pvp": entries, "pve": {(parent): {"status": "started", "ts": 10}}}
    }).to_string()).unwrap();
    write_doc(directory.path(), "regular/tasks", json!({"tasks": {
        "successor": {"taskRequirements": [
            {"task": "optional", "status": ["complete", "active"]},
            {"task": "restarted", "status": ["complete"]},
            {"task": "required", "status": ["complete"]}
        ]}
    }}));
    let tracker = dact_native::quest_tracker::Tracker::new(directory.path());
    let documents = crate::documents::Documents::new(directory.path(), directory.path());
    documents.mode("regular", "tasks");
    let pvp = crate::quests::resolved(&tracker, dact_native::quest_tracker::Mode::Pvp, &documents);
    assert_eq!(pvp[parent], "completed");
    assert_eq!(pvp["required"], "completed");
    assert_eq!(pvp["optional"], "started");
    assert_eq!(pvp["restarted"], "started");
    assert_eq!(crate::quests::resolved(&tracker, dact_native::quest_tracker::Mode::Pve, &documents)[parent], "started");
    let saved = std::fs::read(directory.path().join("quest_state.json")).unwrap();
    assert_eq!(serde_json::from_slice::<Value>(&saved).unwrap()["status_by_mode"]["pvp"][parent]["status"], "started");
}

#[tokio::test]
async fn clip_their_wings_uses_the_game_id_and_shows_only_local_objectives() {
    let directory = tempfile::tempdir().unwrap();
    let quest = "6a8814d20d25ca7b2908e13e";
    let maps = json!({"maps": {
        "5704e3c2d2720bac5b8b4567": {"normalizedName": "woods"},
        "56f40101d2720b2a4d8b45d6": {"normalizedName": "customs"},
        "5704e554d2720bac5b8b456e": {"normalizedName": "shoreline"}
    }});
    write_doc(directory.path(), "regular/maps", maps);
    write_doc(directory.path(), "regular/tasks", json!({"tasks": {}}));
    write_doc(directory.path(), "regular/items", json!({"items": {}}));
    for path in ["maps", "tasks", "items"] {
        for lang in ["ru", "en"] {
            write_doc(directory.path(), &format!("regular/{path}_{lang}"), json!({}));
        }
    }
    std::fs::write(directory.path().join("quest_state.json"), json!({
        "status_by_mode": {"pvp": {(quest): {"status": "started", "ts": 1}}}
    }).to_string()).unwrap();
    let app = fixture_app(directory.path());
    let desktop = Some("http://tauri.localhost");
    let candidates = request(&app, "GET", "/quests/candidates?lang=ru", desktop, Value::Null).await.1;
    let matching: Vec<_> = candidates["quests"].as_array().unwrap().iter()
        .filter(|row| row["name"] == "На свет. Подрезать крылья")
        .collect();
    assert_eq!(matching.len(), 1);
    assert_eq!(matching[0]["id"], quest);
    assert_eq!(matching[0]["started"], true);
    for (map, expected) in [
        ("woods", &["6a88159cbdede7eda07cc034", "6a88198560482e63f34d17de", "6a882dd21d79b3fd476e84ee"][..]),
        ("customs", &["6a882f2172a90c8a1ce5a88c", "6a882f6114e73e55ffe7d539"][..]),
        ("shoreline", &["6a885119e48c1d77ffbc248d"][..]),
    ] {
        let radar = request(&app, "GET", &format!("/radar?map={map}&lang=ru"), desktop, Value::Null).await.1;
        let targets = radar["targets"].as_array().unwrap();
        assert_eq!(targets.len(), expected.len());
        for &objective in expected {
            let target = targets.iter().find(|row| row["obj"] == objective).unwrap();
            assert_eq!(target["task"], quest);
            assert!(target["objective"].as_str().is_some_and(|text| !text.is_empty()));
        }
    }
}

#[tokio::test]
async fn lighthouse_fallback_quest_has_three_localized_map_targets() {
    let directory = tempfile::tempdir().unwrap();
    let app = fixture_app(directory.path());
    let lighthouse = "5704e4dad2720bb55b8b4567";
    for (path, value) in [
        ("regular/maps", json!({"maps": {lighthouse: {"normalizedName": "lighthouse"}}})),
        ("regular/maps_en", json!({})),
        ("regular/maps_ru", json!({})),
        ("regular/tasks", json!({"tasks": {}})),
        ("regular/tasks_en", json!({})),
        ("regular/tasks_ru", json!({})),
        ("regular/items", json!({"items": {}})),
        ("regular/items_en", json!({})),
        ("regular/items_ru", json!({})),
        ("regular/traders", json!({"traders": {}})),
        ("regular/traders_en", json!({})),
        ("regular/traders_ru", json!({})),
    ] {
        write_doc(directory.path(), path, value);
    }
    let desktop = Some("http://tauri.localhost");
    let quest = "6a764077161e4b45b101566e";
    let placeholder = "ffffffff0000000000000416";
    request(&app, "POST", "/quests/manual-started", desktop, json!({"by_mode": {"pvp": [placeholder, "honest-review", quest]}})).await;
    let radar = request(&app, "GET", "/radar?map=lighthouse&lang=ru", desktop, Value::Null).await.1;
    let targets = radar["targets"].as_array().unwrap();
    assert_eq!(radar["active_quests"], 1);
    assert_eq!(targets.len(), 3);
    assert!(targets.iter().all(|target| target["task"] == quest && target["name"] == "Честный отзыв" && target["y"].is_null()));
    for (id, x, z) in [("6a7640eeb85e5647f3dac115", -196.7, -248.9), ("6a76410f25ea8c8932a05eed", 9.8, 112.6), ("6a764120b9eb5ecab9aec9de", -169.8, -746.9)] {
        let target = targets.iter().find(|target| target["obj"] == id).unwrap();
        assert_eq!(target["x"], x);
        assert_eq!(target["z"], z);
    }
    assert!(targets.iter().any(|target| target["obj"] == "6a76410f25ea8c8932a05eed" && target["objective"].as_str().unwrap().contains("ООН")));
    let candidates = request(&app, "GET", "/quests/candidates?lang=ru", desktop, Value::Null).await.1;
    let matching: Vec<_> = candidates["quests"].as_array().unwrap().iter().filter(|row| row["name"] == "Честный отзыв").collect();
    assert_eq!(matching.len(), 1);
    assert_eq!(matching[0]["id"], quest);
    assert!(matching[0]["manual"] == true);
    let reference = request(&app, "GET", "/reference/entry?kind=quest&id=ffffffff0000000000000416&lang=ru", desktop, Value::Null).await;
    assert_eq!(reference.0, StatusCode::OK);
    assert_eq!(reference.1["id"], quest);
    assert_eq!(reference.1["locations"].as_array().unwrap().len(), 3);

    // Tarkov.dev may later publish the task before filling in its coordinates.
    // Use the canonical objective IDs in that case as well.
    let tasks = json!({"tasks": {quest: {
        "id": quest, "name": "6a764077161e4b45b101566e name", "normalizedName": "honest-review", "map": lighthouse,
        "objectives": [
            {"id": "6a7640eeb85e5647f3dac115", "description": "6a7640eeb85e5647f3dac115", "type": "visit", "zones": []},
            {"id": "6a76410f25ea8c8932a05eed", "description": "6a76410f25ea8c8932a05eed", "type": "visit", "zones": []},
            {"id": "6a764120b9eb5ecab9aec9de", "description": "6a764120b9eb5ecab9aec9de", "type": "visit", "zones": [{"map": lighthouse, "position": {"x": -169.0, "y": 12.0, "z": -747.0}}]}
        ]
    }}});
    write_doc(directory.path(), "regular/tasks", tasks);
    let app = fixture_app(directory.path());
    request(&app, "POST", "/quests/manual-started", desktop, json!({"by_mode": {"pvp": [quest]}})).await;
    let radar = request(&app, "GET", "/radar?map=lighthouse&lang=ru", desktop, Value::Null).await.1;
    let targets = radar["targets"].as_array().unwrap();
    assert_eq!(targets.len(), 3);
    let official = targets.iter().find(|target| target["obj"] == "6a764120b9eb5ecab9aec9de").unwrap();
    assert_eq!(official["y"], 12.0);
    assert_eq!(official["x"], -169.0);
}

#[tokio::test]
async fn scope_the_clearing_uses_fallbacks_for_empty_upstream_zones() {
    let directory = tempfile::tempdir().unwrap();
    let lighthouse = "5704e4dad2720bb55b8b4567";
    let woods = "5704e3c2d2720bac5b8b4567";
    let quest = "6a763f35ce9a947b4d0918b6";
    let objectives = ["6a763f75f576e81b8e6b8f67", "6a763f7f1ededcaf200ca692", "6a763f8ad239ab959b01b406"];
    let name = "6a763f35ce9a947b4d0918b6 name";
    let mut tasks = json!({"tasks": {quest: {
        "id": quest, "name": name, "normalizedName": "scope-the-clearing", "map": lighthouse,
        "objectives": objectives.iter().map(|id| json!({"id": id, "description": id, "type": "plantItem", "maps": [lighthouse], "zones": []})).collect::<Vec<_>>()
    }}});
    let english = json!({
        name: "Scope the Clearing",
        objectives[0]: "Plant the first Wi-Fi Camera at the smuggler train platform on Lighthouse",
        objectives[1]: "Plant the second Wi-Fi Camera at the smuggler train platform on Lighthouse",
        objectives[2]: "Plant the third Wi-Fi Camera at the Woods transit on Lighthouse"
    });
    let mut russian = english.clone();
    russian[name] = json!("Сечь поляну");
    for (path, value) in [
        ("regular/maps", json!({"maps": {lighthouse: {"normalizedName": "lighthouse"}, woods: {"normalizedName": "woods"}}})),
        ("regular/maps_en", json!({})), ("regular/maps_ru", json!({})),
        ("regular/tasks", tasks.clone()), ("regular/tasks_en", english), ("regular/tasks_ru", russian),
        ("regular/items", json!({"items": {}})), ("regular/items_en", json!({})), ("regular/items_ru", json!({})),
    ] {
        write_doc(directory.path(), path, value);
    }
    let app = fixture_app(directory.path());
    let desktop = Some("http://tauri.localhost");
    request(&app, "POST", "/quests/manual-started", desktop, json!({"by_mode": {"pvp": [quest]}})).await;
    let radar = request(&app, "GET", "/radar?map=lighthouse&lang=ru", desktop, Value::Null).await.1;
    let targets = radar["targets"].as_array().unwrap();
    assert_eq!(targets.len(), 3);
    for (id, x, z) in [(objectives[0], 16.0, -863.5), (objectives[1], 15.2, -904.5), (objectives[2], 105.1, -949.6)] {
        let target = targets.iter().find(|target| target["obj"] == id).unwrap();
        assert_eq!(target["task"], quest);
        assert_eq!(target["name"], "Сечь поляну");
        assert!(target["objective"].as_str().unwrap().contains("камеру"));
        assert_eq!(target["x"], x);
        assert_eq!(target["z"], z);
        assert!(target["y"].is_null());
    }
    let candidates = request(&app, "GET", "/quests/candidates?map=lighthouse&lang=ru", desktop, Value::Null).await.1;
    assert!(candidates["quests"].as_array().unwrap().iter().any(|row| row["id"] == quest));
    let radar = request(&app, "GET", "/radar?map=woods&lang=ru", desktop, Value::Null).await.1;
    assert!(!radar["targets"].as_array().unwrap().iter().any(|row| row["task"] == quest));

    // A later official coordinate must take precedence, including its height.
    tasks["tasks"][quest]["objectives"][0]["zones"] = json!([{"map": lighthouse, "position": {"x": 15.0, "y": 12.5, "z": -860.0}}]);
    write_doc(directory.path(), "regular/tasks", tasks);
    let app = fixture_app(directory.path());
    request(&app, "POST", "/quests/manual-started", desktop, json!({"by_mode": {"pvp": [quest]}})).await;
    let radar = request(&app, "GET", "/radar?map=lighthouse&lang=ru", desktop, Value::Null).await.1;
    let targets = radar["targets"].as_array().unwrap();
    assert_eq!(targets.len(), 3);
    let target = targets.iter().find(|target| target["obj"] == objectives[0]).unwrap();
    assert_eq!(target["x"], 15.0);
    assert_eq!(target["y"], 12.5);
    assert_eq!(target["z"], -860.0);
}

#[tokio::test]
async fn ease_the_move_shows_all_stash_candidates_in_three_objective_groups() {
    let directory = tempfile::tempdir().unwrap();
    let lighthouse = "5704e4dad2720bb55b8b4567";
    let quest = "6a764462e432ba0a190a7fe9";
    let objectives = ["6a7644d7cd5859d2bae67b94", "6a7644e7e4bd2d87892d3cfb", "6a7644f49281c8eb4d773659"];
    let name = "6a764462e432ba0a190a7fe9 name";
    let mut tasks = json!({"tasks": {quest: {
        "id": quest, "name": name, "normalizedName": "ease-the-move", "map": lighthouse,
        "objectives": objectives.iter().map(|id| json!({"id": id, "description": id, "type": "mark", "count": 1, "maps": [lighthouse], "zones": []})).collect::<Vec<_>>()
    }}});
    let english = json!({
        name: "Ease the Move",
        objectives[0]: "Locate and mark the first Rogue stash at the abandoned island village with an MS2000 Marker on Lighthouse",
        objectives[1]: "Locate and mark the second Rogue stash at the abandoned island village with an MS2000 Marker on Lighthouse",
        objectives[2]: "Locate and mark the Rogue stash at the grotto with an MS2000 Marker on Lighthouse"
    });
    let mut russian = english.clone();
    russian[name] = json!("Облегчить переезд");
    for (path, value) in [
        ("regular/maps", json!({"maps": {lighthouse: {"normalizedName": "lighthouse"}}})),
        ("regular/maps_en", json!({})), ("regular/maps_ru", json!({})),
        ("regular/tasks", tasks.clone()), ("regular/tasks_en", english), ("regular/tasks_ru", russian),
        ("regular/items", json!({"items": {}})), ("regular/items_en", json!({})), ("regular/items_ru", json!({})),
    ] {
        write_doc(directory.path(), path, value);
    }
    let app = fixture_app(directory.path());
    let desktop = Some("http://tauri.localhost");
    request(&app, "POST", "/quests/manual-started", desktop, json!({"by_mode": {"pvp": [quest]}})).await;
    let radar = request(&app, "GET", "/radar?map=lighthouse&lang=ru", desktop, Value::Null).await.1;
    let targets = radar["targets"].as_array().unwrap();
    assert_eq!(targets.len(), 6);
    assert!(targets.iter().all(|target| target["task"] == quest && target["name"] == "Облегчить переезд" && target["y"].is_null() && target["objective"].as_str().unwrap().contains("схрон")));
    for (id, expected) in [(objectives[0], 3), (objectives[1], 2), (objectives[2], 1)] {
        let group: Vec<_> = targets.iter().filter(|target| target["obj"] == id).collect();
        assert_eq!(group.len(), expected);
        assert_eq!(group.iter().filter(|target| target["alt"] != true).count(), 1);
        assert!(group.iter().all(|target| if expected > 1 { target["cand"] == expected } else { target["cand"].is_null() }));
    }
    for (id, x, z) in [(objectives[0], -36.9, -385.0), (objectives[0], -150.7, -386.6), (objectives[0], -322.1, -221.4), (objectives[1], -415.2, -278.4), (objectives[1], -443.0, -329.8), (objectives[2], 179.1, -489.0)] {
        assert!(targets.iter().any(|target| target["obj"] == id && target["x"] == x && target["z"] == z));
    }

    // Once the catalog has candidates for an objective, prefer those locations.
    tasks["tasks"][quest]["objectives"][0]["possibleLocations"] = json!([{"map": lighthouse, "positions": [{"x": -40.0, "y": 8.0, "z": -386.0}]}]);
    write_doc(directory.path(), "regular/tasks", tasks);
    let app = fixture_app(directory.path());
    request(&app, "POST", "/quests/manual-started", desktop, json!({"by_mode": {"pvp": [quest]}})).await;
    let radar = request(&app, "GET", "/radar?map=lighthouse&lang=ru", desktop, Value::Null).await.1;
    let targets = radar["targets"].as_array().unwrap();
    assert_eq!(targets.len(), 4);
    let official = targets.iter().find(|target| target["obj"] == objectives[0]).unwrap();
    assert_eq!(official["x"], -40.0);
    assert_eq!(official["y"], 8.0);
    assert!(official["cand"].is_null());
}

fn write_catalog(directory: &Path) {
    let file = std::fs::File::create(directory.join("ru_regular.json.gz")).expect("create snapshot");
    let mut snapshot = GzEncoder::new(file, Compression::fast());
    let data = json!({
        "v": 2, "lang": "ru", "mode": "regular", "ts": 80000.0,
        "entries": [{"id": "ammo", "name": "9x19мм Пст гж", "flea": 260, "flea_last_low": 245, "trader": 92, "sell_for": [{"name": "Prapor", "price": 92}]}],
        "names": {"9x19мм Пст гж": 0}, "hideout": [{}, [{"id": "workbench", "name": "Верстак"}]]
    });
    snapshot.write_all(data.to_string().as_bytes()).expect("write snapshot");
    snapshot.finish().expect("finish snapshot");
}

#[tokio::test]
async fn loads_existing_catalog_and_answers_lookup_and_price_routes() {
    let directory = tempfile::tempdir().expect("create temporary catalog directory");
    write_catalog(directory.path());
    let app = routes(directory.path().to_owned(), directory.path().to_owned(), directory.path().to_owned(), std::sync::Arc::new(std::sync::Mutex::new(dact_native::quest_tracker::Tracker::new(directory.path()))));
    let lookup = Request::post("/lookup").header("host", "127.0.0.1:18766").header("origin", "http://tauri.localhost").header("content-type", "application/json").body(Body::from(json!({"x": 1, "y": 1, "width": 1, "height": 1, "override_text": "9х19мм Пст гж", "lang": "ru"}).to_string())).unwrap();
    let response = app.clone().oneshot(lookup).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()["access-control-allow-origin"], "http://tauri.localhost");
    let value: Value = serde_json::from_slice(&to_bytes(response.into_body(), 262144).await.unwrap()).unwrap();
    assert_eq!(value["item_id"], "ammo");
    assert_eq!(value["flea_price"], 260);
    assert_eq!(value["trader_price"], 92);
    let request = Request::post("/prices").header("content-type", "application/json").body(Body::from(json!({"lang": "ru", "ids": ["ammo", "unknown"]}).to_string())).unwrap();
    let response = app.oneshot(request).await.unwrap();
    let value: Value = serde_json::from_slice(&to_bytes(response.into_body(), 262144).await.unwrap()).unwrap();
    assert_eq!(value["prices"]["ammo"]["low"], 245);
    assert!(value["prices"].get("unknown").is_none());
}

#[tokio::test]
async fn rejects_foreign_hosts_and_origins_before_running_a_lookup() {
    let directory = tempfile::tempdir().expect("create empty catalog directory");
    let app = routes(directory.path().to_owned(), directory.path().to_owned(), directory.path().to_owned(), std::sync::Arc::new(std::sync::Mutex::new(dact_native::quest_tracker::Tracker::new(directory.path()))));
    for (host, origin, status) in [("example.test", "http://tauri.localhost", StatusCode::BAD_REQUEST), ("127.0.0.1", "https://example.test", StatusCode::FORBIDDEN), ("localhost", "https://tarkov.aquapado.com", StatusCode::FORBIDDEN), ("localhost", "null", StatusCode::FORBIDDEN)] {
        let request = Request::post("/lookup").header("host", host).header("origin", origin).body(Body::empty()).unwrap();
        assert_eq!(app.clone().oneshot(request).await.unwrap().status(), status);
    }
}

#[tokio::test]
async fn persists_quest_and_radar_settings_through_http() {
    let directory = tempfile::tempdir().expect("create state directory");
    let shots = directory.path().join("screenshots");
    std::fs::create_dir(&shots).unwrap();
    let app = routes(directory.path().to_owned(), directory.path().to_owned(), directory.path().to_owned(), std::sync::Arc::new(std::sync::Mutex::new(dact_native::quest_tracker::Tracker::new(directory.path()))));
    let cases = [
        ("POST", "/quests/enabled", json!({"enabled": false}), StatusCode::OK, "enabled", json!(false)),
        ("POST", "/quests/path", json!({"path": directory.path()}), StatusCode::OK, "install_path", json!(directory.path())),
        ("POST", "/quests/reset", json!({"game_mode": "pve", "from_now": false}), StatusCode::OK, "quest_count", json!(0)),
        ("GET", "/quests/status", Value::Null, StatusCode::OK, "enabled", json!(false)),
        ("GET", "/autoscan/status", Value::Null, StatusCode::OK, "tooltip_off", json!(false)),
        ("POST", "/autoscan/peek", json!({"x": 0, "y": 0, "width": 0, "height": 0}), StatusCode::OK, "tooltip", json!(false)),
        ("POST", "/radar/folder", json!({"path": shots}), StatusCode::OK, "folder", json!(shots)),
        ("POST", "/radar/folder", json!({"path": shots.join("nonexistent")}), StatusCode::BAD_REQUEST, "", Value::Null),
        ("POST", "/radar/prune", json!({"keep": 25}), StatusCode::OK, "prune_keep", json!(25)),
        ("GET", "/radar/folder", Value::Null, StatusCode::OK, "folder", json!(shots)),
    ];
    for (method, path, body, expected_status, key, expected_value) in cases {
        let request = Request::builder().method(method).uri(path).header("content-type", "application/json").body(Body::from(body.to_string())).unwrap();
        let response = app.clone().oneshot(request).await.unwrap();
        assert_eq!(response.status(), expected_status, "{method} {path}");
        if !key.is_empty() {
            let value: Value = serde_json::from_slice(&to_bytes(response.into_body(), 262144).await.unwrap()).unwrap();
            assert_eq!(value[key], expected_value, "{method} {path}");
        }
    }
    let tracker = dact_native::quest_tracker::Tracker::new(directory.path());
    assert!(!tracker.enabled());
    let settings = dact_native::radar_settings::Settings::load(directory.path());
    assert_eq!(settings.folder.as_deref(), Some(shots.as_path()));
    assert_eq!(settings.prune_keep, Some(25));
}

#[test]
fn map_image_metadata_exposes_valid_layers_for_multifloor_maps() {
    for slug in ["interchange", "customs", "shoreline", "streets-of-tarkov"] {
        let meta = crate::map_image::meta(slug).expect("map image metadata");
        assert!(meta["bounds"].as_array().is_some_and(|bounds| bounds.len() == 2), "{slug} bounds");
        assert!(meta["layers"].as_array().is_some_and(|layers| !layers.is_empty()), "{slug} layers");
    }
}
