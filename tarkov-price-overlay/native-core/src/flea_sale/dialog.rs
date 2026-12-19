use image::RgbImage;

use super::{context, Area, OcrEngine, SUBMIT};

pub const NOT_FOUND: &str = "Верните окно «Выставление лотов» в стандартное положение у левого нижнего края игры.";

pub(super) fn center((x, y, w, h): context::Crop) -> (u32, u32) {
    (x + w / 2, y + h / 2)
}

pub(super) fn is_open(close: &RgbImage) -> bool {
    let (width, height) = close.dimensions();
    let mut red = 0;
    let mut cross = 0;
    for (x, y, pixel) in close.enumerate_pixels() {
        let [r, g, b] = pixel.0;
        if r.saturating_sub(g.max(b)) >= 24 {
            red += 1;
        } else if (width / 3..2 * width / 3).contains(&x) && r.min(g).min(b) >= 105 &&
            (height / 5..4 * height / 5).contains(&y) {
            cross += 1;
        }
    }
    red * 2 > width * height && cross * 50 > width * height
}

pub(super) fn checkmark(interior: &RgbImage) -> bool {
    let lit = interior.pixels().filter(|p| p.0.iter().all(|&v| v >= 85)).count();
    lit > 0 && lit * 10 >= (interior.width() * interior.height()) as usize
}

pub(super) fn same_fields(before: &RgbImage, after: &RgbImage, areas: &[Area]) -> bool {
    let (width, height) = before.dimensions();
    after.dimensions() == (width, height) && areas.iter().all(|&area| {
        let (x, y, w, h) = area.at(width, height);
        if w == 0 || h == 0 || x + w > width || y + h > height {
            return false;
        }
        let stride = width as usize * 3;
        (y..y + h).all(|row| {
            let start = row as usize * stride + x as usize * 3;
            let end = start + w as usize * 3;
            before.as_raw()[start..end] == after.as_raw()[start..end]
        })
    })
}

pub(super) fn submit_visible(ocr: &mut OcrEngine, frame: &RgbImage) -> Result<bool, String> {
    submit_label(ocr, &SUBMIT.crop(frame))
}

pub(super) fn submit_label(ocr: &mut OcrEngine, crop: &RgbImage) -> Result<bool, String> {
    let (text, confidence) = ocr.read_line(crop)?;
    Ok(confidence >= 0.65 && context::menu_text(&text) == "разместитьлот")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{MINIMUM_LINK, MINIMUM_WIDE, QUANTITY, RUB_INPUT};

    #[test]
    fn uses_the_fixed_offer_controls_at_the_game_resolution() {
        for (area, point) in [(MINIMUM_LINK, (1544, 302)), (RUB_INPUT, (1198, 735)), (SUBMIT, (1255, 1358))] {
            assert_eq!(center(area.at(2560, 1440)), point);
            for width in [1280, 1600, 1920, 3840] {
                let (x, y) = center(area.at(width, width * 9 / 16));
                assert!(x.abs_diff(point.0 * width / 2560) <= 1);
                assert!(y.abs_diff(point.1 * width / 2560) <= 1);
            }
        }
    }

    #[test]
    fn checks_only_the_fixed_close_control_before_opening_a_menu() {
        let mut close = RgbImage::from_pixel(42, 26, image::Rgb([66, 12, 12]));
        assert!(!is_open(&close));
        for i in 0..11 {
            for x in [15 + i, 25 - i] {
                close.put_pixel(x, 7 + i, image::Rgb([180; 3]));
                close.put_pixel(x + 1, 7 + i, image::Rgb([180; 3]));
            }
        }
        assert!(is_open(&close));
        assert!(!is_open(&RgbImage::from_pixel(42, 26, image::Rgb([180; 3]))));
    }

    #[test]
    fn distinguishes_checkbox_interiors_at_different_scales() {
        for side in [6, 9, 12, 18, 36] {
            let mut interior = RgbImage::from_pixel(side, side, image::Rgb([12; 3]));
            assert!(!checkmark(&interior));
            interior.put_pixel(0, 0, image::Rgb([200; 3]));
            assert!(!checkmark(&interior));
            for x in 0..side {
                for y in 0..(side / 6).max(1) {
                    interior.put_pixel(x, (side - x - 1 + y) % side, image::Rgb([170; 3]));
                }
            }
            assert!(checkmark(&interior));
        }
    }

    #[test]
    fn compares_only_the_verified_fields() {
        let before = RgbImage::new(1280, 720);
        let mut after = before.clone();
        after.put_pixel(0, 0, image::Rgb([255, 0, 0]));
        assert!(same_fields(&before, &after, &[MINIMUM_WIDE, QUANTITY]));
        let (x, y, w, _) = QUANTITY.at(before.width(), before.height());
        after.put_pixel(x + w - 1, y, image::Rgb([0, 255, 0]));
        assert!(!same_fields(&before, &after, &[MINIMUM_WIDE, QUANTITY]));
        assert!(!same_fields(&before, &after, &[Area(2560, 0, 8, 8)]));
    }
}
