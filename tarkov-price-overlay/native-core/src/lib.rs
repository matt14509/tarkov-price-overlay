#[cfg(windows)]
pub mod capture;
mod hazards;
mod map_tiles;
pub mod ocr;
mod quest_log;
mod raster;
pub mod screenshots;
pub mod tooltip;

use std::ffi::{c_char, CStr, CString};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::Path;
use std::sync::Mutex;

use image::{GrayImage, RgbImage};
use ocr::OcrEngine;
use serde::Serialize;

static OCR: Mutex<Option<OcrEngine>> = Mutex::new(None);

fn reply<T: Serialize>(operation: impl FnOnce() -> Result<T, String>) -> *mut c_char {
    let response = match catch_unwind(AssertUnwindSafe(operation)) {
        Ok(Ok(value)) => serde_json::json!({"value": value}),
        Ok(Err(message)) => serde_json::json!({"error": message}),
        Err(_) => serde_json::json!({"error": "native engine panicked"}),
    };
    CString::new(response.to_string()).expect("serialized JSON contains no NUL bytes").into_raw()
}

/// # Safety
/// `path` points to a NUL-terminated UTF-8 path for the duration of this call.
#[no_mangle]
pub unsafe extern "C" fn dact_read_quest_log(path: *const c_char, offset: u64) -> *mut c_char {
    reply(|| {
        if path.is_null() {
            return Err("missing quest log path".into());
        }
        let path = unsafe { CStr::from_ptr(path) }.to_str().map_err(|error| error.to_string())?;
        Ok(quest_log::read(Path::new(path), offset).ok())
    })
}

/// # Safety
/// `directory` points to a NUL-terminated UTF-8 path for the duration of this call.
#[no_mangle]
pub unsafe extern "C" fn dact_ocr_init(directory: *const c_char) -> *mut c_char {
    reply(|| {
        if directory.is_null() {
            return Err("missing OCR asset directory".into());
        }
        let directory = unsafe { CStr::from_ptr(directory) }.to_str().map_err(|error| error.to_string())?;
        let mut engine = OCR.lock().map_err(|error| error.to_string())?;
        if engine.is_none() {
            *engine = Some(OcrEngine::open(Path::new(directory))?);
        }
        Ok(())
    })
}

/// # Safety
/// `pixels` points to `length` contiguous RGB, grayscale, BGR or BGRA bytes for the duration of this call.
#[no_mangle]
pub unsafe extern "C" fn dact_ocr_read(pixels: *const u8, length: usize, width: u32, height: u32, layout: u32, scale: f32, filter_background: u32) -> *mut c_char {
    reply(|| {
        let channels = match layout {
            0 | 2 => 3,
            1 => 1,
            3 => 4,
            _ => return Err("invalid OCR pixel layout".into()),
        };
        if pixels.is_null() || width == 0 || height == 0 || image_len(width, height, channels) != Some(length) {
            return Err("invalid RGB image".into());
        }
        let pixels = unsafe { std::slice::from_raw_parts(pixels, length) };
        let image = if layout == 0 { RgbImage::from_raw(width, height, pixels.to_vec()).ok_or("invalid RGB image")? } else { ocr::rgb_from_screen(pixels, width, height, channels) };
        let mut engine = OCR.lock().map_err(|error| error.to_string())?;
        let engine = engine.as_mut().ok_or("native OCR has not been initialized")?;
        if filter_background == 0 {
            engine.read(&image, scale)
        } else {
            engine.read_tooltip(&image, scale)
        }
    })
}

/// # Safety
/// `path` points to a NUL-terminated UTF-8 path for the duration of this call.
#[no_mangle]
pub unsafe extern "C" fn dact_exfil_image(path: *const c_char, read: u32) -> *mut c_char {
    reply(|| {
        if path.is_null() {
            return Err("missing screenshot path".into());
        }
        let path = unsafe { CStr::from_ptr(path) }.to_str().map_err(|error| error.to_string())?;
        let image = image::open(path).map_err(|error| error.to_string())?.into_rgb8();
        if read == 0 {
            return Ok(serde_json::json!(ocr::has_exfil_banner(&image)));
        }
        let mut engine = OCR.lock().map_err(|error| error.to_string())?;
        let engine = engine.as_mut().ok_or("native OCR has not been initialized")?;
        Ok(serde_json::json!(engine.read_exfil(&image)?))
    })
}

/// # Safety
/// `path` is a NUL-terminated UTF-8 path and `pixels` points to `length` contiguous screen bytes.
#[no_mangle]
pub unsafe extern "C" fn dact_save_png(path: *const c_char, pixels: *const u8, length: usize, width: u32, height: u32, channels: u32) -> *mut c_char {
    reply(|| {
        if path.is_null() || pixels.is_null() || width == 0 || height == 0 || !matches!(channels, 1 | 3 | 4) || image_len(width, height, channels as usize) != Some(length) {
            return Err("invalid PNG capture buffer".into());
        }
        let path = unsafe { CStr::from_ptr(path) }.to_str().map_err(|error| error.to_string())?;
        let pixels = unsafe { std::slice::from_raw_parts(pixels, length) };
        if channels == 1 {
            GrayImage::from_raw(width, height, pixels.to_vec()).ok_or("invalid grayscale image")?.save_with_format(path, image::ImageFormat::Png)
        } else {
            ocr::rgb_from_screen(pixels, width, height, channels as usize).save_with_format(path, image::ImageFormat::Png)
        }.map_err(|error| error.to_string())
    })
}

/// # Safety
/// `plan` and `path` are NUL-terminated UTF-8 strings. `bytes` points to `length` readable bytes.
#[no_mangle]
pub unsafe extern "C" fn dact_stitch_tiles(plan: *const c_char, path: *const c_char, bytes: *const u8, length: usize) -> *mut c_char {
    reply(|| {
        if plan.is_null() || path.is_null() || bytes.is_null() || length > 128 * 1024 * 1024 {
            return Err("invalid map tile buffer".into());
        }
        let plan = serde_json::from_slice(unsafe { CStr::from_ptr(plan) }.to_bytes()).map_err(|error| error.to_string())?;
        let path = unsafe { CStr::from_ptr(path) }.to_str().map_err(|error| error.to_string())?;
        let tiles = unsafe { std::slice::from_raw_parts(bytes, length) };
        map_tiles::stitch(plan, tiles, Path::new(path))
    })
}

/// # Safety
/// `text` points to a NUL-terminated UTF-8 string for the duration of this call.
#[no_mangle]
pub unsafe extern "C" fn dact_ocr_text_rule(text: *const c_char, operation: u32) -> *mut c_char {
    reply(|| {
        if text.is_null() {
            return Err("missing OCR text".into());
        }
        let text = unsafe { CStr::from_ptr(text) }.to_str().map_err(|error| error.to_string())?;
        match operation {
            0 => Ok(serde_json::json!(ocr::price_or_status(text))),
            1 => Ok(serde_json::json!(ocr::unwrap_nospace(text))),
            _ => Err("invalid OCR text operation".into()),
        }
    })
}

/// # Safety
/// `pixels` points to `length` writable bytes for the duration of this call.
#[cfg(windows)]
#[no_mangle]
pub unsafe extern "C" fn dact_capture(pixels: *mut u8, length: usize, x: i32, y: i32, width: u32, height: u32) -> *mut c_char {
    reply(|| {
        if pixels.is_null() || width == 0 || height == 0 || image_len(width, height, 4) != Some(length) {
            return Err("invalid capture buffer".into());
        }
        let pixels = unsafe { std::slice::from_raw_parts_mut(pixels, length) };
        capture::screen(pixels, x, y, width, height).map_err(|error| error.to_string())
    })
}

#[cfg(windows)]
#[no_mangle]
pub extern "C" fn dact_displays() -> *mut c_char {
    reply(|| capture::monitors().map_err(|error| error.to_string()))
}

#[cfg(windows)]
#[no_mangle]
pub extern "C" fn dact_cursor() -> *mut c_char {
    reply(|| Ok(capture::cursor()))
}

/// # Safety
/// `pixels` points to `length` contiguous grayscale, BGR or BGRA bytes for the duration of this call.
#[no_mangle]
pub unsafe extern "C" fn dact_tooltip(pixels: *const u8, length: usize, width: u32, height: u32, channels: u32, operation: u32, screen_height: i32, cursor_x: i32, cursor_y: i32) -> *mut c_char {
    reply(|| {
        if pixels.is_null() || width == 0 || height == 0 || !matches!(channels, 1 | 3 | 4) || image_len(width, height, channels as usize) != Some(length) {
            return Err("invalid tooltip image".into());
        }
        let pixels = unsafe { std::slice::from_raw_parts(pixels, length) };
        let mut image = tooltip::Image::from_bgr(pixels, width as usize, height as usize, channels as usize, matches!(operation, 3 | 4));
        let result = match operation {
            0 => serde_json::to_value(image.find_panel(true)),
            1 => serde_json::to_value(image.find_panel(false)),
            2 => serde_json::to_value(image.find_near(screen_height, cursor_x, cursor_y)),
            3 => serde_json::to_value(image.has_nospace_banner()),
            4 => serde_json::to_value(image.find_panel(false).is_some() || image.has_nospace_banner()),
            _ => return Err("invalid tooltip operation".into()),
        };
        result.map_err(|error| error.to_string())
    })
}

/// # Safety
/// `name` points to a NUL-terminated UTF-8 screenshot name for the duration of this call.
#[no_mangle]
pub unsafe extern "C" fn dact_shot_pose(name: *const c_char) -> *mut c_char {
    reply(|| {
        if name.is_null() {
            return Err("missing screenshot name".into());
        }
        let name = unsafe { CStr::from_ptr(name) }.to_str().map_err(|error| error.to_string())?;
        Ok(screenshots::parse(name))
    })
}

/// # Safety
/// `folder` points to a NUL-terminated UTF-8 directory path for the duration of this call.
#[no_mangle]
pub unsafe extern "C" fn dact_latest_shot(folder: *const c_char) -> *mut c_char {
    reply(|| {
        if folder.is_null() {
            return Err("missing screenshot directory".into());
        }
        let folder = unsafe { CStr::from_ptr(folder) }.to_str().map_err(|error| error.to_string())?;
        screenshots::latest(Path::new(folder)).map_err(|error| error.to_string())
    })
}

/// # Safety
/// `folder` points to a NUL-terminated UTF-8 directory path for the duration of this call.
#[no_mangle]
pub unsafe extern "C" fn dact_shot_summary(folder: *const c_char) -> *mut c_char {
    reply(|| {
        if folder.is_null() {
            return Err("missing screenshot directory".into());
        }
        let folder = unsafe { CStr::from_ptr(folder) }.to_str().map_err(|error| error.to_string())?;
        screenshots::summary(Path::new(folder)).map_err(|error| error.to_string())
    })
}

/// # Safety
/// `operation` points to a NUL-terminated UTF-8 JSON string for the duration of this call.
#[no_mangle]
pub unsafe extern "C" fn dact_hazards(operation: *const c_char) -> *mut c_char {
    reply(|| {
        if operation.is_null() {
            return Err("missing hazard operation".into());
        }
        let payload = unsafe { CStr::from_ptr(operation) }.to_bytes();
        hazards::apply(serde_json::from_slice(payload).map_err(|error| error.to_string())?)
    })
}

/// # Safety
/// `output` points to `length` writable bytes and `polygons` points to a NUL-terminated JSON string.
#[no_mangle]
pub unsafe extern "C" fn dact_raster_polygons(output: *mut u8, length: usize, width: u32, height: u32, x: f64, z: f64, polygons: *const c_char) -> *mut c_char {
    reply(|| {
        if output.is_null() || polygons.is_null() || image_len(width, height, 1) != Some(length) {
            return Err("invalid hazard raster buffer".into());
        }
        let grid = raster::Grid::new([x, z], width, height)?;
        let polygons: Vec<raster::Polygon> = serde_json::from_slice(unsafe { CStr::from_ptr(polygons) }.to_bytes()).map_err(|error| error.to_string())?;
        unsafe { std::slice::from_raw_parts_mut(output, length) }.copy_from_slice(grid.polygons(&polygons).as_raw());
        Ok(())
    })
}

/// # Safety
/// `pixels` points to `length` readable bytes and `hazards`, when non-null, points to a NUL-terminated JSON string.
#[no_mangle]
pub unsafe extern "C" fn dact_raster_areas(pixels: *const u8, length: usize, width: u32, height: u32, x: f64, z: f64, min_area: f64, hazards: *const c_char) -> *mut c_char {
    reply(|| {
        if pixels.is_null() || image_len(width, height, 1) != Some(length) {
            return Err("invalid hazard raster buffer".into());
        }
        let grid = raster::Grid::new([x, z], width, height)?;
        let buffer = unsafe { std::slice::from_raw_parts(pixels, length) }.iter().map(|&pixel| u8::from(pixel != 0)).collect();
        let mask = GrayImage::from_raw(width, height, buffer).ok_or("invalid hazard raster dimensions")?;
        if hazards.is_null() {
            return Ok(serde_json::json!(grid.areas(&mask, min_area)));
        }
        let hazards: Vec<serde_json::Value> = serde_json::from_slice(unsafe { CStr::from_ptr(hazards) }.to_bytes()).map_err(|error| error.to_string())?;
        Ok(hazards::paint_deltas(&hazards, grid, &mask))
    })
}

fn image_len(width: u32, height: u32, channels: usize) -> Option<usize> {
    (width as usize).checked_mul(height as usize)?.checked_mul(channels).filter(|length| *length <= isize::MAX as usize)
}

/// # Safety
/// `value` is either null or an unfreed string returned by this library.
#[no_mangle]
pub unsafe extern "C" fn dact_free(value: *mut c_char) {
    if !value.is_null() {
        drop(unsafe { CString::from_raw(value) });
    }
}
