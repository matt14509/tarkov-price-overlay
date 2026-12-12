use dact_native::ocr::TextRegion;
use image::RgbImage;

use super::{context, Area, OcrEngine, BASE_H, BASE_W, FRAME_SIZE_ERROR, ITEM, MINIMUM, MINIMUM_LINK, MINIMUM_PADDED, MINIMUM_WIDE, OTHER_INPUTS, PRICE_TEXT, QUANTITY, RUB_GLYPH, RUB_ICON, RUB_ICON_TIGHT, RUB_INPUT, SUBMIT, TITLE};

pub const NOT_FOUND: &str = "Окно «Выставление лотов» не найдено. Откройте его или наведите курсор на предмет.";
const BUTTON_NOT_FOUND: &str = "Окно «Выставление лотов» найдено, но кнопка «Разместить лот» не распознана.";
const TITLE_TEXT: &str = "выставлениелотов";
const SUBMIT_TEXT: &str = "разместитьлот";
const SUBMIT_BAND_TOP: u32 = 1035;
// Centers of the form labels in the same reference coordinates as the field crops.
const FORM_ANCHORS: [(&str, u32, u32); 3] = [("предложение", 1052, 307), ("требования", 1037, 662), ("истекаетчерез", 1065, 962)];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Layout {
    dx: i32,
    dy: i32,
}

pub(super) enum Search {
    Preflight,
    AfterMenu,
}

impl Layout {
    fn from_button(point: (u32, u32), dimensions: (u32, u32)) -> Self {
        Self::from_anchor(point, center(SUBMIT.at(dimensions.0, dimensions.1)))
    }

    fn from_anchor((x, y): (u32, u32), (reference_x, reference_y): (u32, u32)) -> Self {
        Self { dx: x as i32 - reference_x as i32, dy: y as i32 - reference_y as i32 }
    }

    pub fn area(self, area: Area, (width, height): (u32, u32)) -> Option<context::Crop> {
        let (x, y, w, h) = area.at(width, height);
        let x = x.checked_add_signed(self.dx)?;
        let y = y.checked_add_signed(self.dy)?;
        (w > 0 && h > 0 && x + w <= width && y + h <= height).then_some((x, y, w, h))
    }

    pub fn crop(self, frame: &RgbImage, area: Area) -> Result<RgbImage, String> {
        let bounds = self.area(area, frame.dimensions()).ok_or("Часть окна выставления лотов находится за пределами кадра.")?;
        Ok(context::crop(frame, bounds))
    }

    fn fits(self, dimensions: (u32, u32)) -> bool {
        [ITEM, QUANTITY, MINIMUM, MINIMUM_PADDED, MINIMUM_WIDE, MINIMUM_LINK, RUB_INPUT, PRICE_TEXT, RUB_ICON, RUB_ICON_TIGHT, RUB_GLYPH, SUBMIT].into_iter().chain(OTHER_INPUTS).all(|area| self.area(area, dimensions).is_some())
    }
}

pub(super) fn center((x, y, w, h): context::Crop) -> (u32, u32) {
    (x + w / 2, y + h / 2)
}

pub(super) fn changed_outside_menu(before: &RgbImage, after: &RgbImage, (left, top, width, height): context::Crop) -> bool {
    let step = (before.height() / 60).max(1) as usize;
    let mut changed = 0;
    for y in (0..before.height()).step_by(step) {
        for x in (0..before.width()).step_by(step) {
            if (left..left + width).contains(&x) && (top..top + height).contains(&y) {
                continue;
            }
            if before.get_pixel(x, y).0.into_iter().zip(after.get_pixel(x, y).0).any(|(old, new)| old.abs_diff(new) > 32) {
                changed += 1;
                if changed == 12 {
                    return true;
                }
            }
        }
    }
    false
}

fn is_label(text: &str, expected: &str) -> bool {
    context::menu_text(text) == expected
}

fn label_points(regions: &[TextRegion], expected: &str) -> Vec<(u32, u32)> {
    let mut points = Vec::new();
    for region in regions.iter().filter(|region| region.confidence >= 0.65) {
        let [left, top] = region.bounds[0];
        let [right, bottom] = region.bounds[2];
        let text = context::menu_text(&region.text);
        if text == expected {
            points.push(((left + right) / 2, (top + bottom) / 2));
            continue;
        }
        let Some(suffix) = expected.strip_prefix(&text) else {
            continue;
        };
        let height = bottom - top;
        for word in regions.iter().filter(|word| word.confidence >= 0.65) {
            let [x, y] = word.bounds[0];
            let [end, lower] = word.bounds[2];
            if x >= right && x - right <= height && (top + bottom).abs_diff(y + lower) <= height && is_label(&word.text, suffix) {
                points.push(((left + end) / 2, (top.min(y) + bottom.max(lower)) / 2));
            }
        }
    }
    points
}

fn form_layout(regions: &[TextRegion], (width, height): (u32, u32)) -> Option<Layout> {
    let candidates = FORM_ANCHORS.map(|(label, x, y)| {
        let reference = (x * width / BASE_W, y * height / BASE_H);
        label_points(regions, label).into_iter().map(|point| Layout::from_anchor(point, reference)).collect::<Vec<_>>()
    });
    let near = |a: Layout, b: Layout| a.dx.abs_diff(b.dx) <= width / 100 && a.dy.abs_diff(b.dy) <= height / 100;
    let mut matched = Vec::new();
    for (index, group) in candidates.iter().enumerate() {
        for &first in group {
            for &second in candidates[index + 1..].iter().flatten().filter(|&&other| near(first, other)) {
                let layout = Layout { dx: (first.dx + second.dx) / 2, dy: (first.dy + second.dy) / 2 };
                if layout.fits((width, height)) && !matched.iter().any(|&other| near(layout, other)) {
                    matched.push(layout);
                }
            }
        }
    }
    match matched.as_slice() {
        [layout] => Some(*layout),
        _ => None,
    }
}

fn anchor_candidate([left, top, right, bottom]: [u32; 4], (width, height): (u32, u32)) -> bool {
    let text_width = (right - left) * BASE_W / width;
    let text_height = (bottom - top) * BASE_H / height;
    let x = (left + right) * BASE_W / (2 * width);
    let y = (top + bottom) * BASE_H / (2 * height);
    if !(15..=85).contains(&text_height) || !(38..=480).contains(&text_width) {
        return false;
    }
    // The title can sit near the left edge, while the submit label is below the form.
    (x <= 1150 && y <= 255) || (y <= 1055 && text_width >= 90) || y >= SUBMIT_BAND_TOP
}

fn heading_candidate(bounds: [u32; 4], (width, height): (u32, u32)) -> bool {
    let [left, top, right, bottom] = bounds;
    let in_title_area = (left + right) * BASE_W <= 2300 * width && (top + bottom) * BASE_H <= 510 * height;
    anchor_candidate(bounds, (width, height)) && (in_title_area || (right - left) * BASE_W >= 130 * width)
}

fn scan(ocr: &mut OcrEngine, frame: &RgbImage, (x, y, w, h): context::Crop, keep: fn([u32; 4], (u32, u32)) -> bool) -> Result<Vec<TextRegion>, String> {
    let crop = context::crop(frame, (x, y, w, h));
    let mut regions = ocr.read_filtered(&crop, 1.5, |[left, top, right, bottom]| keep([left + x, top + y, right + x, bottom + y], frame.dimensions()))?;
    for region in &mut regions {
        for point in &mut region.bounds {
            point[0] += x;
            point[1] += y;
        }
    }
    Ok(regions)
}

fn button_layout(regions: &[TextRegion], dimensions: (u32, u32)) -> Result<Option<Layout>, String> {
    let mut buttons = Vec::new();
    let tolerance = (dimensions.1 / 100).max(4);
    for point in label_points(regions, SUBMIT_TEXT) {
        if !buttons.iter().any(|&(x, y): &(u32, u32)| x.abs_diff(point.0) <= tolerance && y.abs_diff(point.1) <= tolerance) {
            buttons.push(point);
        }
    }
    match buttons.as_slice() {
        [] => Ok(None),
        [point] => {
            let layout = Layout::from_button(*point, dimensions);
            if !layout.fits(dimensions) {
                return Err("Часть окна выставления лотов находится за пределами кадра.".into());
            }
            Ok(Some(layout))
        }
        _ => Err("Найдено несколько кнопок «Разместить лот». Выставление отменено.".into()),
    }
}

pub(super) fn find(ocr: &mut OcrEngine, frame: &RgbImage, search: Search) -> Result<Option<Layout>, String> {
    let (width, height) = frame.dimensions();
    if !super::supported_dimensions(width, height) {
        return Err(FRAME_SIZE_ERROR.into());
    }
    let band_top = SUBMIT_BAND_TOP * height / BASE_H;
    let bottom = scan(ocr, frame, (0, band_top, width, height - band_top), anchor_candidate)?;
    if let Some(layout) = button_layout(&bottom, frame.dimensions())? {
        return Ok(Some(layout));
    }

    let mut regions = match search {
        Search::Preflight => scan(ocr, frame, (0, 0, width * 7 / 8, height * 3 / 4), heading_candidate)?,
        Search::AfterMenu => ocr.read_filtered(frame, 1.0, |bounds| anchor_candidate(bounds, (width, height)))?,
    };
    if let Some(layout) = button_layout(&regions, frame.dimensions())?.or_else(|| form_layout(&regions, (width, height))) {
        return Ok(Some(layout));
    }
    let (title, confidence) = ocr.read_line(&TITLE.crop(frame))?;
    let title_found = (confidence >= 0.72 && is_label(&title, TITLE_TEXT)) || !label_points(&regions, TITLE_TEXT).is_empty();
    if matches!(search, Search::Preflight) && !title_found && !FORM_ANCHORS.iter().any(|(label, _, _)| !label_points(&regions, label).is_empty()) {
        return Ok(None);
    }

    // Narrower overlapping crops preserve small labels if the first scans cannot read them.
    let tile_width = width * 5 / 8;
    let overlap = height / 25;
    for x in [0, width - tile_width] {
        regions.extend(scan(ocr, frame, (x, band_top - overlap, tile_width, height - band_top + overlap), anchor_candidate)?);
    }
    if let Some(layout) = button_layout(&regions, frame.dimensions())? {
        return Ok(Some(layout));
    }
    for x in [0, width - tile_width] {
        regions.extend(scan(ocr, frame, (x, 0, tile_width, band_top + overlap), anchor_candidate)?);
    }
    if let Some(layout) = form_layout(&regions, (width, height)) {
        return Ok(Some(layout));
    }
    if title_found || !label_points(&regions, TITLE_TEXT).is_empty() {
        Err(BUTTON_NOT_FOUND.into())
    } else {
        Ok(None)
    }
}

pub(super) fn submit_visible(ocr: &mut OcrEngine, frame: &RgbImage, layout: Layout) -> Result<bool, String> {
    let (text, confidence) = ocr.read_line(&layout.crop(frame, SUBMIT)?)?;
    Ok(confidence >= 0.65 && is_label(&text, SUBMIT_TEXT))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn translates_crops_and_click_targets_at_the_current_resolution() {
        let dimensions = (1920, 1080);
        let (x, y) = center(SUBMIT.at(dimensions.0, dimensions.1));
        let layout = Layout::from_button((x + 84, y - 51), dimensions);
        assert_eq!(center(layout.area(SUBMIT, dimensions).unwrap()), (x + 84, y - 51));
        let (x, y, w, h) = PRICE_TEXT.at(dimensions.0, dimensions.1);
        assert_eq!(layout.area(PRICE_TEXT, dimensions), Some((x + 84, y - 51, w, h)));
        assert!(layout.fits(dimensions));
        assert!(!Layout { dx: -2000, dy: 0 }.fits(dimensions));
    }

    #[test]
    fn recognizes_a_split_button_label_without_matching_a_longer_label() {
        let word = |text: &str, left, right, y| TextRegion { text: text.into(), bounds: [[left, y], [right, y], [right, y + 20], [left, y + 20]], confidence: 0.9 };
        let regions = [word("Разместить", 900, 1010, 500), word("лот", 1015, 1050, 501), word("Не разместить лот", 940, 1110, 800)];
        assert_eq!(label_points(&regions, SUBMIT_TEXT), vec![(975, 510)]);
    }

    #[test]
    fn finds_a_moved_form_when_the_title_and_button_are_unreadable() {
        let dimensions = (BASE_W, BASE_H);
        let word = |text: &str, x: u32, y: u32| TextRegion { text: text.into(), bounds: [[x - 90, y - 10], [x + 90, y - 10], [x + 90, y + 10], [x - 90, y + 10]], confidence: 0.9 };
        let regions = [word("Предложение", 1477, 180), word("Требования", 1463, 534), word("Предложение", 200, 200)];
        assert_eq!(form_layout(&regions, dimensions), Some(Layout { dx: 425, dy: -127 }));
        assert_eq!(form_layout(&regions[..1], dimensions), None);
    }

    #[test]
    fn waits_through_menu_hover_without_ignoring_the_dialog_transition() {
        let before = RgbImage::new(192, 120);
        let menu = (140, 50, 40, 35);
        let mut after = RgbImage::from_fn(192, 120, |x, y| {
            image::Rgb(if (140..180).contains(&x) && (50..85).contains(&y) { [96, 0, 0] } else { [0, 0, 0] })
        });
        assert!(!changed_outside_menu(&before, &after, menu));
        for y in 20..80 {
            for x in 30..110 {
                after.put_pixel(x, y, image::Rgb([53, 53, 53]));
            }
        }
        assert!(changed_outside_menu(&before, &after, menu));
    }
}
