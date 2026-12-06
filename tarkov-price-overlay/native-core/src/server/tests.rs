use std::io::Write;
use std::path::Path;

use axum::body::{to_bytes, Body};
use axum::http::{Request, StatusCode};
use flate2::write::GzEncoder;
use flate2::Compression;
use serde_json::{json, Value};
use tower::ServiceExt;

use super::routes;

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
    let app = routes(directory.path().to_owned(), directory.path().to_owned());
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
    let app = routes(directory.path().to_owned(), directory.path().to_owned());
    for (host, origin, status) in [("example.test", "http://tauri.localhost", StatusCode::BAD_REQUEST), ("127.0.0.1", "https://example.test", StatusCode::FORBIDDEN), ("localhost", "https://tarkov.aquapado.com", StatusCode::FORBIDDEN), ("localhost", "null", StatusCode::FORBIDDEN)] {
        let request = Request::post("/lookup").header("host", host).header("origin", origin).body(Body::empty()).unwrap();
        assert_eq!(app.clone().oneshot(request).await.unwrap().status(), status);
    }
}
