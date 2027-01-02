use std::io::Read;
use std::path::Path;
use std::sync::LazyLock;
use std::time::Duration;

use axum::extract::{Query, State};
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{error, maps, App};

const TTL: Duration = Duration::from_secs(7 * 86400);
static METADATA: LazyLock<Value> = LazyLock::new(|| serde_json::from_str(include_str!("../../data/td_maps.json")).expect("map image metadata"));
static CLIENT: LazyLock<reqwest::blocking::Client> = LazyLock::new(|| reqwest::blocking::Client::builder().connect_timeout(Duration::from_secs(8)).timeout(Duration::from_secs(60)).user_agent("tarkov-price-overlay radar").build().expect("HTTP client"));

pub fn known_maps() -> impl Iterator<Item = &'static str> {
    METADATA["maps"].as_object().into_iter().flatten().map(|(slug, _)| slug.as_str())
}

pub fn meta(slug: &str) -> Option<Value> {
    let data = METADATA["maps"].get(maps::base(slug))?;
    let author = data["author"].as_str().unwrap_or("tarkov.dev");
    let credit = if author.eq_ignore_ascii_case("tarkov.dev") { "tarkov.dev (CC BY-NC-SA 4.0)".to_owned() } else { format!("{author} · tarkov.dev (CC BY-NC-SA 4.0)") };
    let bounds = if data["svg"].is_string() && !data["svgBounds"].is_null() { &data["svgBounds"] } else { &data["bounds"] };
    let layers: Vec<_> = crate::documents::rows(&data["layers"]).filter_map(|layer| {
        let mut row = layer.as_object()?.clone();
        row.remove("tiles");
        Some(Value::Object(row))
    }).collect();
    Some(json!({"url": format!("/radar/mapimg?map={slug}&v=2"), "rot": data["rot"].as_f64().unwrap_or(0.0), "bounds": bounds, "transform": data["transform"], "credit": credit, "base": data["base"], "layers": layers}))
}

fn download(url: &str, max: u64) -> Result<Vec<u8>, String> {
    let mut buffer = Vec::new();
    CLIENT.get(url).send().and_then(reqwest::blocking::Response::error_for_status).map_err(|error| error.to_string())?.take(max + 1).read_to_end(&mut buffer).map_err(|error| error.to_string())?;
    if buffer.len() as u64 > max {
        return Err("image too large".into());
    }
    Ok(buffer)
}

fn fresh(path: &Path) -> bool {
    path.metadata().ok().is_some_and(|metadata| metadata.len() > 1000 && metadata.modified().ok().and_then(|modified| modified.elapsed().ok()).is_some_and(|age| age < TTL))
}

fn write(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let parent = path.parent().ok_or_else(|| std::io::Error::other("missing image directory"))?;
    std::fs::create_dir_all(parent)?;
    let mut temp = tempfile::NamedTempFile::new_in(parent)?;
    temp.write_all(bytes)?;
    temp.persist(path).map_err(|error| error.error)?;
    Ok(())
}

fn styled_svg(bytes: &[u8], base: Option<&str>, layer: Option<&str>) -> Vec<u8> {
    let Some(start) = bytes[..bytes.len().min(4000)].windows(4).position(|part| part == b"<svg") else {
        return bytes.to_vec();
    };
    let Some(end) = bytes[start..].iter().position(|byte| *byte == b'>').map(|end| start + end + 1) else {
        return bytes.to_vec();
    };
    let mut css = ".danger, .danger_small { display: none !important }".to_owned();
    if let Some(base) = base {
        css.push_str(&format!(" svg > g {{ display: none }} svg > g#{base}, svg > g[data-keep-with-group=\"{base}\"] {{ display: inline }}"));
        if let Some(layer) = layer.filter(|layer| *layer != base) {
            css.push_str(&format!(" svg > g#{base}, svg > g[data-keep-with-group=\"{base}\"] {{ opacity: 0.35 }} svg > g#{layer} {{ display: inline; opacity: 1 }}"));
        }
    }
    let mut styled = bytes[..end].to_vec();
    styled.extend_from_slice(format!("<style>{css}</style>").as_bytes());
    styled.extend_from_slice(&bytes[end..]);
    styled
}

fn tiles(directory: &Path, bundled: &Path, slug: &str, data: &Value, layer: Option<&Value>) -> Option<Vec<u8>> {
    let layer = layer.filter(|layer| layer["tiles"].is_string());
    let suffix = layer.and_then(|layer| layer["g"].as_str()).map(|g| format!("-{g}")).unwrap_or_default();
    let path = directory.join(format!("{slug}{suffix}.png"));
    if fresh(&path) {
        return std::fs::read(path).ok();
    }
    if let Ok(bytes) = std::fs::read(bundled.join(path.file_name()?)) {
        return Some(bytes);
    }
    let result = (|| -> Result<Vec<u8>, String> {
        let url = layer.and_then(|layer| layer["tiles"].as_str()).or_else(|| data["tiles"].as_str()).ok_or("tile URL missing")?;
        let transform: [f64; 4] = serde_json::from_value(data["transform"].clone()).map_err(|error| error.to_string())?;
        let bounds: [[f64; 2]; 2] = serde_json::from_value(data["bounds"].clone()).map_err(|error| error.to_string())?;
        let (sin, cos) = data["rot"].as_f64().unwrap_or(0.0).to_radians().sin_cos();
        let project = |[x, z]: [f64; 2]| [transform[0] * (x * cos - z * sin) + transform[1], -transform[2] * (x * sin + z * cos) + transform[3]];
        let [a, b] = bounds.map(project);
        let (xmin, xmax, ymin, ymax) = (a[0].min(b[0]), a[0].max(b[0]), a[1].min(b[1]), a[1].max(b[1]));
        let span = (xmax - xmin).max(ymax - ymin);
        let min_zoom = data["minZoom"].as_i64().unwrap_or(0) as i32;
        let max_zoom = data["maxZoom"].as_i64().unwrap_or(5) as i32;
        let zoom = if span > 0.0 { (2400.0 / span).log2().round() as i32 } else { max_zoom }.clamp(min_zoom, max_zoom);
        let scale = 2.0_f64.powi(zoom);
        let size = data["tileSize"].as_i64().unwrap_or(256) as i32;
        let first = [(xmin * scale / f64::from(size)).floor() as i32, (ymin * scale / f64::from(size)).floor() as i32];
        let last = [((xmax * scale - 1e-6) / f64::from(size)).floor() as i32, ((ymax * scale - 1e-6) / f64::from(size)).floor() as i32];
        let crop = [(xmin * scale - f64::from(first[0] * size)).round() as i32, (ymin * scale - f64::from(first[1] * size)).round() as i32, (xmax * scale - f64::from(first[0] * size)).round() as i32, (ymax * scale - f64::from(first[1] * size)).round() as i32];
        let positions: Vec<_> = (first[0]..=last[0]).flat_map(|x| (first[1]..=last[1]).map(move |y| (x, y))).collect();
        if positions.is_empty() || positions.len() > 1024 || size <= 0 {
            return Err("invalid tile bounds".into());
        }
        let mut bytes = Vec::new();
        let mut manifest = Vec::new();
        for batch in positions.chunks(6) {
            let replies = std::thread::scope(|scope| {
                let workers: Vec<_> = batch.iter().map(|&(x, y)| scope.spawn(move || ((x, y), download(&url.replace("{z}", &zoom.to_string()).replace("{x}", &x.to_string()).replace("{y}", &y.to_string()), 4 * 1024 * 1024)))).collect();
                workers.into_iter().filter_map(|worker| worker.join().ok()).collect::<Vec<_>>()
            });
            for ((x, y), result) in replies {
                if let Ok(png) = result {
                    if png.starts_with(b"\x89PNG") && bytes.len() + png.len() <= 128 * 1024 * 1024 {
                        let start = bytes.len();
                        bytes.extend_from_slice(&png);
                        manifest.push(json!({"x": (x - first[0]) * size, "y": (y - first[1]) * size, "start": start, "end": bytes.len()}));
                    }
                }
            }
        }
        let plan = serde_json::from_value(json!({"size": size, "crop": crop, "tiles": manifest})).map_err(|error| error.to_string())?;
        std::fs::create_dir_all(directory).map_err(|error| error.to_string())?;
        let temporary = tempfile::NamedTempFile::new_in(directory).map_err(|error| error.to_string())?;
        dact_native::map_tiles::stitch(plan, &bytes, temporary.path())?;
        temporary.persist(&path).map_err(|error| error.to_string())?;
        std::fs::read(&path).map_err(|error| error.to_string())
    })();
    result.ok().or_else(|| std::fs::read(path).ok())
}

fn image(state: &Path, assets: &Path, slug: &str, layer: Option<&str>) -> Option<(Vec<u8>, &'static str)> {
    let slug = maps::base(slug);
    let data = METADATA["maps"].get(slug)?;
    let layer = crate::documents::rows(&data["layers"]).find(|row| row["g"].as_str() == layer);
    let directory = state.join("mapimg");
    let bundled = assets.join("mapimg");
    if data["tiles"].is_string() {
        return tiles(&directory, &bundled, slug, data, layer).map(|bytes| (bytes, "image/png"));
    }
    let path = directory.join(format!("{slug}.svg"));
    if !fresh(&path) {
        if let Ok(svg) = std::fs::read(bundled.join(path.file_name()?)) {
            return Some((styled_svg(&svg, data["base"].as_str(), layer.and_then(|row| row["g"].as_str())), "image/svg+xml"));
        }
        if let Ok(bytes) = download(data["svg"].as_str()?, 64 * 1024 * 1024) {
            if bytes[..bytes.len().min(4000)].windows(4).any(|part| part == b"<svg") {
                let _ = write(&path, &bytes);
            }
        }
    }
    let svg = std::fs::read(path).ok()?;
    Some((styled_svg(&svg, data["base"].as_str(), layer.and_then(|row| row["g"].as_str())), "image/svg+xml"))
}

#[derive(Deserialize)]
pub struct ImageQuery {
    map: String,
    layer: Option<String>,
}

pub async fn get(State(app): State<App>, Query(query): Query<ImageQuery>) -> Response {
    match tokio::task::spawn_blocking(move || image(&app.state_directory, &app.assets, &query.map, query.layer.as_deref())).await {
        Ok(Some((bytes, mime))) => ([(header::CONTENT_TYPE, mime), (header::CACHE_CONTROL, "public, max-age=86400")], bytes).into_response(),
        _ => error(StatusCode::NOT_FOUND, "no_map_image").into_response(),
    }
}
