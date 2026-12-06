#[cfg(windows)]
mod capture;
pub mod ocr;
mod screenshots;
mod tooltip;

use std::ffi::{c_char, CStr, CString};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::Path;
use std::sync::Mutex;

use image::RgbImage;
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
/// `pixels` points to `length` contiguous RGB bytes for the duration of this call.
#[no_mangle]
pub unsafe extern "C" fn dact_ocr_read(pixels: *const u8, length: usize, width: u32, height: u32, scale: f32, filter_background: u32) -> *mut c_char {
    reply(|| {
        if pixels.is_null() || width == 0 || height == 0 || image_len(width, height, 3) != Some(length) {
            return Err("invalid RGB image".into());
        }
        let pixels = unsafe { std::slice::from_raw_parts(pixels, length) };
        let image = RgbImage::from_raw(width, height, pixels.to_vec()).ok_or("invalid RGB image")?;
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
