use std::collections::BTreeMap;
use std::io::Cursor;

use axum::body::Bytes;
use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::Json;
use dact_native::ocr::{edit_ratio, OcrEngine, TextRegion};
use dact_native::quest_tracker::Mode;
use image::{imageops, ImageFormat, ImageReader, RgbImage};
use serde::Deserialize;
use serde_json::json;

use crate::{documents, error, maps, App, HttpResult};

#[derive(Deserialize)]
pub struct ImportQuery {
    game_mode: String,
}

pub async fn import(
    State(app): State<App>,
    Query(query): Query<ImportQuery>,
    bytes: Bytes,
) -> HttpResult {
    let mode = match query.game_mode.as_str() {
        "pvp" | "regular" => Mode::Pvp,
        "pve" => Mode::Pve,
        "season" | "pvp-season" => Mode::Season,
        _ => return Err(error(StatusCode::BAD_REQUEST, "bad_quest_mode")),
    };
    tokio::task::spawn_blocking(move || {
        let image =
            decode(&bytes).ok_or_else(|| error(StatusCode::BAD_REQUEST, "bad_quest_image"))?;
        let rows = app
            .lookup
            .with_ocr(&app.assets, |ocr| read_active(ocr, &image))
            .map_err(|detail| {
                eprintln!("[quest import] {detail}");
                error(StatusCode::INTERNAL_SERVER_ERROR, "quest_ocr_failed")
            })?;
        let (lang, rows) =
            rows.ok_or_else(|| error(StatusCode::UNPROCESSABLE_ENTITY, "quest_table_missing"))?;
        let game_mode = documents::mode(&query.game_mode);
        let tasks = maps::tasks(&app.documents.mode(game_mode, "tasks"), game_mode);
        let locale = app.documents.task_locale(game_mode, lang);
        let english = app.documents.mode(game_mode, "tasks_en");
        if tasks.is_empty() || locale.is_null() {
            return Err(error(
                StatusCode::SERVICE_UNAVAILABLE,
                "quest_catalog_unavailable",
            ));
        }
        let catalog: Vec<_> = tasks
            .iter()
            .filter_map(|(id, task)| {
                let name = maps::localized_name(task, &locale, &english)?;
                Some((id.as_str(), normalize(name)))
            })
            .collect();
        let mut matched = BTreeMap::new();
        let mut unmatched = Vec::new();
        for row in rows {
            if let Some(id) = match_title(&row, &catalog) {
                matched.insert(
                    id.to_owned(),
                    maps::localized_name(&tasks[id], &locale, &english),
                );
            } else {
                unmatched.push(row);
            }
        }
        let mut tracker = app
            .quests
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let added = tracker
            .import_started(mode, matched.keys().cloned())
            .map_err(|detail| {
                eprintln!("[quest import] {detail}");
                error(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "quest_import_save_failed",
                )
            })?;
        Ok(Json(
            json!({"added": added, "matched": matched, "unmatched": unmatched}),
        ))
    })
    .await
    .map_err(|_| error(StatusCode::INTERNAL_SERVER_ERROR, "quest_import_failed"))?
}

fn decode(bytes: &[u8]) -> Option<RgbImage> {
    let format = image::guess_format(bytes).ok()?;
    if !matches!(
        format,
        ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::Bmp
    ) {
        return None;
    }
    let reader = || ImageReader::with_format(Cursor::new(bytes), format);
    let (width, height) = reader().into_dimensions().ok()?;
    if !(640..=8192).contains(&width)
        || !(360..=8192).contains(&height)
        || u64::from(width) * u64::from(height) > 24_000_000
    {
        return None;
    }
    Some(reader().decode().ok()?.into_rgb8())
}

fn center(region: &TextRegion) -> [u32; 2] {
    let [left, top] = region.bounds[0];
    let [right, bottom] = region.bounds[2];
    [left.midpoint(right), top.midpoint(bottom)]
}

fn height(region: &TextRegion) -> u32 {
    region.bounds[2][1] - region.bounds[0][1]
}

fn read_active(
    ocr: &mut OcrEngine,
    image: &RgbImage,
) -> Result<Option<(&'static str, Vec<String>)>, String> {
    let (width, h) = image.dimensions();
    let header = imageops::crop_imm(image, 0, 0, width * 3 / 4, h / 5).to_image();
    let header = ocr.read(&header, 1.5)?;
    let find = |names: &[&str]| {
        header.iter().find(|region| {
            let label = normalize(&region.text);
            names.iter().any(|name| label == normalize(name))
        })
    };
    let (Some(title), Some(location), Some(status), Some(progress)) = (
        find(&["задание", "task", "quest"]),
        find(&["локация", "location"]),
        find(&["статус", "status"]),
        find(&["прогресс", "progress"]),
    ) else {
        return Ok(None);
    };
    let [tx, ty] = center(title);
    let [lx, ly] = center(location);
    let [sx, sy] = center(status);
    let [px, py] = center(progress);
    let tolerance = height(status);
    if !(tx < lx && lx < sx && sx < px) || [ly, sy, py].iter().any(|y| y.abs_diff(ty) > tolerance) {
        return Ok(None);
    }
    let top = sy + tolerance;
    let bottom = h * 97 / 100;
    if bottom <= top {
        return Ok(None);
    }
    let read_column = |ocr: &mut OcrEngine, left, right| {
        let mut column =
            imageops::crop_imm(image, left, top, right - left, bottom - top).to_image();
        // The game dims rows for other locations considerably during a raid.
        for pixel in column.pixels_mut() {
            pixel.0 = pixel.0.map(|value| value.saturating_mul(3));
        }
        ocr.read(&column, 1.5)
    };
    let status_left = lx.midpoint(sx);
    let statuses = read_column(ocr, status_left, sx.midpoint(px))?;
    let title_left = tx.saturating_sub((lx - tx) * 7 / 8);
    let title_right = status_left.saturating_sub((sx - lx) * 19 / 20);
    if title_right <= title_left {
        return Ok(None);
    }
    let mut titles = read_column(ocr, title_left, title_right)?;
    titles.sort_by_key(|region| region.bounds[0][0]);
    let active = ["активно", "active", "in progress"].map(normalize);
    let mut rows = Vec::new();
    for status in statuses {
        if !active.contains(&normalize(&status.text)) {
            continue;
        }
        let y = center(&status)[1];
        let name = titles
            .iter()
            .filter(|title| center(title)[1].abs_diff(y) <= height(&status))
            .map(|title| title.text.trim())
            .collect::<Vec<_>>()
            .join(" ");
        if !name.is_empty() {
            rows.push(name);
        }
    }
    let lang = if normalize(&status.text) == normalize("статус") {
        "ru"
    } else {
        "en"
    };
    Ok(Some((lang, rows)))
}

fn normalize(value: &str) -> String {
    let lower = value.to_lowercase();
    let base = lower
        .trim_end()
        .strip_suffix("[pvp zone]")
        .or_else(|| lower.trim_end().strip_suffix("[pve zone]"))
        .unwrap_or(&lower);
    base.chars()
        .filter(|ch| ch.is_alphanumeric())
        .map(|ch| match ch {
            'a' => 'а',
            'b' => 'в',
            'c' => 'с',
            'e' | 'ё' => 'е',
            'h' => 'н',
            'k' => 'к',
            'm' => 'м',
            'o' => 'о',
            'p' => 'р',
            't' => 'т',
            'x' => 'х',
            'y' => 'у',
            _ => ch,
        })
        .collect()
}

fn match_title<'a>(title: &str, catalog: &[(&'a str, String)]) -> Option<&'a str> {
    let title = normalize(title);
    let length = title.chars().count();
    let digits: Vec<_> = title.chars().filter(char::is_ascii_digit).collect();
    let mut best = (None, 0.0);
    let mut runner_up = 0.0;
    for (id, name) in catalog {
        let score = if title == *name {
            1.0
        } else if length >= 8
            && length.abs_diff(name.chars().count()) <= 2
            && digits
                .iter()
                .copied()
                .eq(name.chars().filter(char::is_ascii_digit))
        {
            edit_ratio(&title, name)
        } else {
            continue;
        };
        if score > best.1 {
            runner_up = best.1;
            best = (Some(*id), score);
        } else if score > runner_up {
            runner_up = score;
        }
    }
    (best.1 >= 0.88 && (best.1 - runner_up >= 0.04 || best.1 == 1.0 && runner_up < 1.0))
        .then_some(best.0)
        .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn screenshot_titles_keep_quest_part_numbers_and_reject_duplicate_names() {
        let catalog = [
            ("one", normalize("Мокрое дело. Часть 1")),
            ("two", normalize("Мокрое дело. Часть 2")),
            ("ambiguous", normalize("Техосмотр")),
            ("duplicate", normalize("Техосмотр")),
            ("zone", normalize("Баланс. Часть 2 [PVP ZONE]")),
        ];
        assert_eq!(match_title("Мокрое делo. Часть 2", &catalog), Some("two"));
        assert_eq!(match_title("Мокрое дело. Часть 3", &catalog), None);
        assert_eq!(match_title("Техосмотр", &catalog), None);
        assert_eq!(match_title("Баланс. Часть 2", &catalog), Some("zone"));
    }
}
