use image::{imageops, RgbImage};

use dact_native::ocr::TextRegion;

use super::{context, digits, field, ruble_symbol, short_line, Area, OcrEngine};

const CELL: u32 = 63;

pub const ADD: Area = Area(1520, 79, 250, 52);
pub const ADD_LABEL: Area = Area(1460, 79, 310, 52);
pub const TITLE_FLEA: Area = Area(1290, 16, 250, 56);
const TRADERS_TAB: Area = Area(1180, 1385, 173, 55);
pub const CHAR_TAB: Area = Area(989, 1385, 178, 55);
pub const FLEA_TAB: Area = Area(1353, 1385, 207, 55);
pub const SORT: Area = Area(1837, 143, 90, 43);
const STASH: Area = Area(49, 283, 840, 1092);
const CHARACTER_STASH: Area = Area(1688, 106, 840, 1160);
pub const SCROLLBAR: Area = Area(889, 283, 12, 1134);

fn area(x: u32, y: u32, w: u32, h: u32) -> Area {
    Area(x * 4 / 3, y * 4 / 3, w * 4 / 3, h * 4 / 3)
}

fn luma(pixel: &image::Rgb<u8>) -> u8 {
    let [r, g, b] = pixel.0;
    ((u16::from(r) + 2 * u16::from(g) + u16::from(b)) / 4) as u8
}

#[derive(Debug, PartialEq, Eq)]
pub enum Sort {
    Ascending,
    Descending,
    Unknown,
}

pub fn sort_direction(frame: &RgbImage) -> Sort {
    let caret = area(1424, 116, 18, 19).crop(frame);
    let image = imageops::resize(&caret, 18, 19, imageops::FilterType::Triangle);
    let mut widths = Vec::new();
    for y in 0..image.height() {
        let bright: Vec<_> = (0..image.width()).filter(|&x| luma(image.get_pixel(x, y)) > 115).collect();
        if let (Some(&left), Some(&right)) = (bright.first(), bright.last()) {
            widths.push(right - left + 1);
        }
    }
    if widths.len() < 4 || widths.len() > 10 {
        return Sort::Unknown;
    }
    let n = widths.len();
    let top = widths[..n / 2].iter().sum::<u32>() as f32 / (n / 2) as f32;
    let bottom = widths[n / 2..].iter().sum::<u32>() as f32 / (n - n / 2) as f32;
    if bottom - top >= 2.0 {
        Sort::Ascending
    } else if top - bottom >= 2.0 {
        Sort::Descending
    } else {
        Sort::Unknown
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourceTab {
    Character,
    Traders,
    Flea,
}

impl SourceTab {
    pub fn area(self) -> Area {
        match self {
            Self::Character => CHAR_TAB,
            Self::Traders => TRADERS_TAB,
            Self::Flea => FLEA_TAB,
        }
    }

    pub fn visible(self, ocr: &mut OcrEngine, frame: &RgbImage) -> Result<bool, String> {
        let label = context::menu_text(&field(ocr, frame, self.area())?);
        Ok(label.contains(match self {
            Self::Character => "персонаж",
            Self::Traders => "торговцы",
            Self::Flea => "барахол",
        }))
    }
}

pub fn active_tab(frame: &RgbImage) -> Option<SourceTab> {
    [SourceTab::Character, SourceTab::Traders, SourceTab::Flea].into_iter().find(|tab| {
        let Area(x, _, w, _) = tab.area();
        let crop = Area(x, 1401, w, 32).crop(frame);
        let bright = crop.pixels().filter(|pixel| luma(pixel) > 120).count();
        bright * 2 > (crop.width() * crop.height()) as usize
    })
}

pub fn character_stash_point(frame: &RgbImage, point: (u32, u32)) -> Option<(u32, u32)> {
    let (x, y, w, h) = STASH.at(frame.width(), frame.height());
    let (cx, cy, cw, ch) = CHARACTER_STASH.at(frame.width(), frame.height());
    let (dx, dy) = (point.0.checked_sub(x)?, point.1.checked_sub(y)?);
    (dx < w && dy < h && dx < cw && dy < ch).then_some((cx + dx, cy + dy))
}

pub fn browse_visible(ocr: &mut OcrEngine, frame: &RgbImage) -> Result<bool, String> {
    let text = context::menu_text(&field(ocr, frame, ADD_LABEL)?);
    if text.contains("предложен") {
        return Ok(true);
    }
    let title_crop = TITLE_FLEA.crop(frame);
    let mean_luma = title_crop.pixels().map(|p| u64::from(luma(p))).sum::<u64>()
        / u64::from((title_crop.width() * title_crop.height()).max(1));
    if mean_luma < 105 {
        return Ok(false);
    }
    let title_text = context::menu_text(&field(ocr, frame, TITLE_FLEA)?);
    Ok(title_text.contains("барахол"))
}

fn correct_item_name(s: &str) -> String {
    s.replace("Crickent", "Cricket").replace("crickent", "cricket")
}

fn item_key(s: &str) -> String {
    let name = correct_item_name(s);
    let mut key = String::new();
    for word in name.split(|c: char| !c.is_alphanumeric()) {
        let word = context::menu_text(word).replace('h', "н");
        // OCR can read a Cyrillic word as Latin letters and a digit, e.g. "Ha6op".
        // Keep digits in model numbers, quantities and room numbers.
        if let Some((before, after)) = word.split_once('6') {
            if !before.is_empty() && !after.is_empty()
                && before.chars().chain(after.chars()).all(|c| ('а'..='я').contains(&c))
            {
                key.push_str(before);
                key.push('б');
                key.push_str(after);
                continue;
            }
        }
        key.push_str(&word);
    }
    key
}

pub fn same_name(first: &str, second: &str) -> bool {
    context::same_item_name(first, second) || item_key(first) == item_key(second)
}

pub(super) fn text_lines(mut regions: Vec<TextRegion>) -> Vec<(String, (u32, u32))> {
    regions.retain(|r| r.confidence >= 0.65);
    let mid_y = |r: &TextRegion| (r.bounds[0][1] + r.bounds[2][1]) / 2;
    regions.sort_by_key(|r| mid_y(r));
    let mut rows: Vec<Vec<TextRegion>> = Vec::new();
    for region in regions {
        if let Some(row) = rows.last_mut() {
            let first = &row[0];
            let tolerance = (first.bounds[2][1].saturating_sub(first.bounds[0][1]) / 2).max(4);
            if mid_y(first).abs_diff(mid_y(&region)) <= tolerance {
                row.push(region);
                continue;
            }
        }
        rows.push(vec![region]);
    }
    rows.into_iter().map(|mut row| {
        row.sort_by_key(|r| r.bounds[0][0]);
        let point = ((row[0].bounds[0][0] + row.last().unwrap().bounds[2][0]) / 2, mid_y(&row[0]));
        let title = row.into_iter().map(|r| r.text).collect::<Vec<_>>().join(" ");
        (title, point)
    }).collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Condition {
    current: u32,
    maximum: u32,
}

pub fn parse_condition(text: &str) -> Option<Condition> {
    use std::sync::OnceLock;
    static FRACTION: OnceLock<regex::Regex> = OnceLock::new();
    let regex = FRACTION.get_or_init(|| regex::Regex::new(r"([0-9]+(?:[.,][0-9]{1,2})?)\s*/\s*([0-9]+(?:[.,][0-9]{1,2})?)").unwrap());
    let number = |text: &str| -> Option<u32> {
        let value = text.replace(',', ".").parse::<f64>().ok()?;
        (value <= 10000.0).then_some((value * 100.0).round() as u32)
    };
    let parts = regex.captures(text)?;
    let current = number(&parts[1])?;
    let maximum = number(&parts[2])?;
    (maximum > 0 && current <= maximum).then_some(Condition { current, maximum })
}

fn read_condition(ocr: &mut OcrEngine, crop: &RgbImage) -> Result<Option<Condition>, String> {
    let mut values = Vec::new();
    for scale in [2.0, 3.0] {
        let mut regions = ocr.read(crop, scale)?;
        regions.retain(|r| r.confidence >= 0.55);
        regions.sort_by_key(|r| r.bounds[0][0]);
        let text = regions.into_iter().map(|r| r.text).collect::<Vec<_>>().join(" ");
        if let Some(value) = parse_condition(&text) {
            values.push(value);
        }
    }
    if values.len() == 2 && values[0] != values[1] {
        return Err("Распознавание прочности дало разные значения.".into());
    }
    Ok(values.first().copied())
}

fn row_condition(ocr: &mut OcrEngine, frame: &RgbImage, y: u32) -> Result<Option<Condition>, String> {
    let text = area(900, y + 25, 430, 23).crop(frame);
    if let Some(condition) = read_condition(ocr, &text)? {
        return Ok(Some(condition));
    }
    read_condition(ocr, &area(837, y + 37, 63, 30).crop(frame))
}

fn row_name(ocr: &mut OcrEngine, frame: &RgbImage, y: u32, expected: Option<&str>) -> Result<String, String> {
    // Read the title as a single line first. Detection can split it into words
    // and discard the first word when the cursor overlaps the offer.
    if let Some(item) = expected {
        let title = short_line(ocr, frame, area(903, y + 6, 427, 19))?;
        if same_name(&title, item) {
            return Ok(title);
        }
    }
    let lines = text_lines(ocr.read(&area(903, y + 6, 427, 36).crop(frame), 2.0)?);
    let mut names = Vec::new();
    for (title, _) in lines {
        let lower = title.to_lowercase().replace('r', "г");
        if lower.starts_with("всего") {
            break;
        }
        names.push(title);
    }
    Ok(names.join(" "))
}

pub fn table_name(ocr: &mut OcrEngine, frame: &RgbImage, expected: Option<&str>) -> Result<Option<String>, String> {
    if !browse_visible(ocr, frame)? {
        return Ok(None);
    }
    let name = row_name(ocr, frame, 144, expected)?;
    Ok((!name.is_empty()).then_some(name))
}

#[cfg(test)]
pub fn table_matches(ocr: &mut OcrEngine, frame: &RgbImage, item: &str) -> Result<bool, String> {
    Ok(table_name(ocr, frame, Some(item))?.is_some_and(|name| same_name(&name, item)))
}

pub fn table_prices_visible(ocr: &mut OcrEngine, frame: &RgbImage, name: &str) -> Result<bool, String> {
    for row in 0..4 {
        let y = 144 + row * 72;
        if !same_name(&row_name(ocr, frame, y, Some(name))?, name) {
            break;
        }
        if matches!(row_price(ocr, frame, y)?, RowPrice::Rubles(_)) {
            return Ok(true);
        }
    }
    Ok(false)
}

fn rubles(text: &str) -> Option<u32> {
    let text = text.trim();
    let symbol = text.chars().last()?;
    if !ruble_symbol(symbol.encode_utf8(&mut [0; 4])) {
        return None;
    }
    digits(text[..text.len() - symbol.len_utf8()].trim()).filter(|&value| value > 1)
}

#[derive(Debug)]
enum RowPrice {
    Rubles(u32),
    Foreign,
    Unknown,
}

fn row_price(ocr: &mut OcrEngine, frame: &RgbImage, y: u32) -> Result<RowPrice, String> {
    let price = area(1335, y + 8, 169, 35);
    let mut values = Vec::new();
    let mut foreign = 0;
    for scale in [2.0, 2.5, 3.0] {
        let mut regions = ocr.read(&price.crop(frame), scale)?;
        regions.retain(|r| r.confidence >= 0.65);
        regions.sort_by_key(|r| r.bounds[0][0] + r.bounds[2][0]);
        let text = regions.into_iter().map(|r| r.text).collect::<Vec<_>>().join(" ");
        if text.contains(['$', '€']) {
            foreign += 1;
            continue;
        }
        if let Some(value) = rubles(&text) {
            values.push(value);
            if values.iter().filter(|&&other| other == value).count() >= 2 {
                return Ok(RowPrice::Rubles(value));
            }
        }
    }
    Ok(if foreign >= 2 { RowPrice::Foreign } else { RowPrice::Unknown })
}

#[derive(Debug, PartialEq, Eq)]
pub enum UnitKind {
    PerItem,
    Skip,
    Unknown,
}

pub fn classify_unit(text: &str) -> UnitKind {
    let unit = item_key(text).replace('3', "з");
    if matches!(unit.as_str(), "запредмет" | "заодинпредмет")
        || unit.contains("запред")
        || unit.contains("заодин")
    {
        return UnitKind::PerItem;
    }
    if unit.contains("завсе") || unit.contains("бартер") || unit.contains("набор") {
        return UnitKind::Skip;
    }
    UnitKind::Unknown
}

fn read_unit_text(ocr: &mut OcrEngine, frame: &RgbImage, area_box: Area) -> Result<String, String> {
    let mut regions = ocr.read(&area_box.crop(frame), 2.5)?;
    regions.retain(|region| region.confidence >= 0.50);
    regions.sort_by_key(|region| region.bounds[0][0]);
    Ok(regions.into_iter().map(|region| region.text).collect::<Vec<_>>().join(" "))
}

#[cfg(test)]
pub fn live_minimum(ocr: &mut OcrEngine, frame: &RgbImage, item: &str) -> Result<Option<u32>, String> {
    Ok(live_prices(ocr, frame, item, None)?.map(|prices| prices.first))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MarketPrices {
    pub first: u32,
    pub second: Option<u32>,
}

impl MarketPrices {
    pub fn listing_price(self, gap_percent: u8) -> Result<u32, String> {
        if let Some(second) = self.second {
            if second >= self.first && u64::from(second - self.first) * 100 > u64::from(second) * u64::from(gap_percent) {
                return Ok(second);
            }
        }
        super::price_for(self.first)
    }
}

pub fn live_prices(ocr: &mut OcrEngine, frame: &RgbImage, item: &str, condition: Option<Condition>) -> Result<Option<MarketPrices>, String> {
    if !browse_visible(ocr, frame)? || sort_direction(frame) != Sort::Ascending {
        return Ok(None);
    }
    let mut minimum = None;
    for row in 0..12 {
        let y = 144 + row * 72;
        let name = row_name(ocr, frame, y, Some(item))?;
        if name.is_empty() {
            break;
        }
        if !same_name(&name, item) {
            if minimum.is_some() { break; }
            return Ok(None);
        }
        let button = area(1690, y + 12, 160, 47);
        let label = context::menu_text(&field(ocr, frame, button)?);
        let crop = button.crop(frame);
        let bright = crop.pixels().filter(|p| luma(p) > 145).count();
        if bright * 1000 < (crop.width() * crop.height()) as usize * 4 {
            continue;
        }
        if label != "купить" {
            if ["снять", "удалить", "продан", "нетвналич", "обмен"].iter().any(|word| label.contains(word)) {
                continue;
            }
            return Ok(None);
        }
        match classify_unit(&read_unit_text(ocr, frame, area(1335, y + 41, 169, 22))?) {
            UnitKind::PerItem => {}
            UnitKind::Skip => continue,
            UnitKind::Unknown => return Ok(None),
        }
        let listed_condition = row_condition(ocr, frame, y)?;
        if condition.is_none() && listed_condition.is_some() {
            return Err("На барахолке указана прочность, но прочность выбранного предмета не распознана.".into());
        }
        if listed_condition != condition {
            continue;
        }
        match row_price(ocr, frame, y)? {
            RowPrice::Rubles(price) => {
                if let Some(first) = minimum {
                    return Ok((price >= first).then_some(MarketPrices { first, second: Some(price) }));
                }
                minimum = Some(price);
            }
            RowPrice::Foreign => continue,
            RowPrice::Unknown => return Ok(None),
        }
    }
    Ok(minimum.map(|first| MarketPrices { first, second: None }))
}

fn checked_marker(cell: &RgbImage, x: u32, y: u32) -> Option<f32> {
    let v = |dx, dy| f32::from(luma(cell.get_pixel(x + dx, y + dy)));
    let sat = |dx, dy| {
        let [r, g, b] = cell.get_pixel(x + dx, y + dy).0;
        f32::from(r.max(g).max(b) - r.min(g).min(b))
    };
    let bg_points = [(2,3), (3,4), (4,5), (5,4), (6,5), (7,3), (8,3)];
    let bg_vals: [f32; 7] = bg_points.map(|(dx, dy)| v(dx, dy));
    let bg = bg_vals.iter().sum::<f32>() / 7.0;
    let bg_spread = bg_vals.iter().copied().fold(f32::MIN, f32::max)
        - bg_vals.iter().copied().fold(f32::MAX, f32::min);
    if bg < 55.0 || bg_spread > 35.0 {
        return None;
    }
    let left_pts = [(2,6), (3,7), (4,8), (5,9)];
    let right_pts = [(6,9), (7,8), (8,7), (9,6), (9,5)];
    let left = left_pts.iter().map(|&(dx,dy)| v(dx,dy)).sum::<f32>() / 4.0;
    let right = right_pts.iter().map(|&(dx,dy)| v(dx,dy)).sum::<f32>() / 5.0;
    if left - bg < 18.0 || right - bg < 18.0 {
        return None;
    }
    let stroke_sat = left_pts.iter().chain(right_pts.iter()).map(|&(dx,dy)| sat(dx,dy)).sum::<f32>() / 9.0;
    if stroke_sat > 35.0 {
        return None;
    }
    let top_border: [f32; 9] = std::array::from_fn(|i| v(i as u32 + 1, 1));
    let top_mean = top_border.iter().sum::<f32>() / 9.0;
    let top_spread = top_border.iter().copied().fold(f32::MIN, f32::max)
        - top_border.iter().copied().fold(f32::MAX, f32::min);
    let left_border: [f32; 8] = std::array::from_fn(|i| v(0, i as u32 + 2));
    let left_mean = left_border.iter().sum::<f32>() / 8.0;
    let left_spread = left_border.iter().copied().fold(f32::MIN, f32::max)
        - left_border.iter().copied().fold(f32::MAX, f32::min);
    if top_mean - bg < 8.0 || left_mean - bg < 6.0 || top_spread > 35.0 || left_spread > 35.0 {
        return None;
    }
    Some((left - bg).min(right - bg))
}

fn selected_marker_positions(stash: &RgbImage) -> Vec<(u32, u32)> {
    let cols = stash.width() / CELL;
    let max_y = stash.height().saturating_sub(11);
    let mut markers = Vec::new();
    for col in 0..cols {
        let mut col_hits: Vec<(f32, u32)> = Vec::new();
        for y in 0..=max_y {
            let mut best: Option<f32> = None;
            for dx in 2..=8 {
                let px = col * CELL + dx;
                if px + 10 >= stash.width() {
                    break;
                }
                if let Some(score) = checked_marker(stash, px, y) {
                    if best.is_none_or(|b| score > b) {
                        best = Some(score);
                    }
                }
            }
            if let Some(score) = best {
                if let Some(last) = col_hits.last_mut() {
                    if y.saturating_sub(last.1) <= 20 {
                        if score > last.0 {
                            *last = (score, y);
                        }
                        continue;
                    }
                }
                col_hits.push((score, y));
            }
        }
        for (_, y) in col_hits {
            markers.push((col, y));
        }
    }
    markers.sort_by_key(|&(col, y)| (y / CELL, col, y));
    markers
}

#[cfg(test)]
fn selected_grid_cells(stash: &RgbImage) -> Vec<(u32, u32)> {
    selected_marker_positions(stash).into_iter().map(|(col, y)| (col, y / CELL)).collect()
}

pub fn selected_points(frame: &RgbImage) -> Vec<(u32, u32)> {
    let (x, y, width, height) = STASH.at(frame.width(), frame.height());
    let stash = imageops::resize(&STASH.crop(frame), 10 * CELL, 13 * CELL, imageops::FilterType::Triangle);
    selected_marker_positions(&stash).into_iter().map(|(col, marker_y)| {
        let cy = (marker_y + 27).min(13 * CELL - 6);
        (x + (2 * col + 1) * width / 20, y + cy * height / (13 * CELL))
    }).collect()
}

fn highlighted_cell(stash: &RgbImage, col: u32, top: u32) -> bool {
    if (col + 1) * CELL > stash.width() || top + CELL > stash.height() {
        return false;
    }
    let x = col * CELL;
    let corners = [(5, 18), (CELL - 7, 18), (5, CELL - 7), (CELL - 7, CELL - 7)];
    corners.iter().filter(|&&(dx, dy)| {
        let pixel = stash.get_pixel(x + dx, top + dy);
        let [r, g, b] = pixel.0;
        luma(pixel) >= 60 && r.max(g).max(b) - r.min(g).min(b) <= 35
    }).count() >= 3
}

pub fn selected_condition(ocr: &mut OcrEngine, frame: &RgbImage, quantity: u32) -> Result<Option<Condition>, String> {
    let stash = imageops::resize(&STASH.crop(frame), 10 * CELL, 13 * CELL, imageops::FilterType::Triangle);
    let markers = selected_marker_positions(&stash);
    let mut values = Vec::new();
    for &(col, marker_y) in &markers {
        let top = marker_y.saturating_sub(5);
        let occupied = |c, y: u32| markers.iter().any(|&(other, my)| other == c && my.abs_diff(y + 5) <= 8);
        let mut width = 1;
        while col + width < 10 && !occupied(col + width, top) && highlighted_cell(&stash, col + width, top) {
            width += 1;
        }
        let mut height = 1;
        while top + (height + 1) * CELL <= stash.height() && !occupied(col, top + height * CELL)
            && highlighted_cell(&stash, col, top + height * CELL) {
            height += 1;
        }
        let bottom = (top + height * CELL).min(stash.height());
        let crop = imageops::crop_imm(&stash, col * CELL, bottom.saturating_sub(19), width * CELL, 19).to_image();
        if let Some(value) = read_condition(ocr, &crop)? {
            values.push(value);
        }
    }
    if values.is_empty() {
        return Ok(None);
    }
    if values.len() != quantity as usize || values.iter().any(|value| *value != values[0]) {
        return Err("Выбранные предметы имеют разную или нераспознанную прочность. Выберите предметы одинаковой прочности.".into());
    }
    Ok(values.first().copied())
}

pub fn scrollbar_center(frame: &RgbImage) -> Option<(u32, u32)> {
    let (x, y, w, _) = SCROLLBAR.at(frame.width(), frame.height());
    let crop = SCROLLBAR.crop(frame);
    let bright_rows: Vec<_> = (0..crop.height()).filter(|&row|
        (0..crop.width()).filter(|&col| luma(crop.get_pixel(col, row)) > 110).count() * 2 >= crop.width() as usize
    ).collect();
    let (&first, &last) = (bright_rows.first()?, bright_rows.last()?);
    if last - first < 10 || (bright_rows.len() as u32) * 10 < (last - first + 1) * 8 {
        return None;
    }
    Some((x + w / 2, y + (first + last) / 2))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uses_second_price_only_when_cheapest_is_far_below_it() {
        let offer = MarketPrices { first: 12_000, second: Some(16_666) };
        assert_eq!(offer.listing_price(20), Ok(16_666));
        assert_eq!(offer.listing_price(30), Ok(11_999));
        assert_eq!(MarketPrices { first: 8_000, second: Some(10_000) }.listing_price(20), Ok(7_999));
        assert_eq!(MarketPrices { first: 8_000, second: Some(10_000) }.listing_price(19), Ok(10_000));
        assert_eq!(MarketPrices { first: 10_000, second: Some(10_000) }.listing_price(0), Ok(9_999));
        assert_eq!(MarketPrices { first: 12_000, second: None }.listing_price(20), Ok(11_999));
        assert_eq!(offer.listing_price(100), Ok(11_999));
    }

    #[test]
    fn condition_fractions_keep_actual_and_maximum_values() {
        assert_eq!(parse_condition("Всего 1 38/38"), Some(Condition { current: 3800, maximum: 3800 }));
        assert_eq!(parse_condition("65,25 / 85.5"), Some(Condition { current: 6525, maximum: 8550 }));
        assert_ne!(parse_condition("38/38"), parse_condition("38/65"));
        assert_eq!(parse_condition("Всего 1"), None);
        assert_eq!(parse_condition("100/65"), None);
    }

    #[test]
    fn reads_real_durability_rows_and_inventory_label() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("..").join("flea-bot").join("Market Desk - local.90").join("crash_logs");
        let table = dir.join("crash_20261221_192805_998_list_modal_closed.png");
        let modal = dir.join("crash_20261221_175448_484_list_verify_fail.png");
        if !table.is_file() || !modal.is_file() { return; }
        let frame = image::open(table).unwrap().into_rgb8();
        let mut ocr = OcrEngine::open(&super::super::assets().unwrap()).unwrap();
        for (row, expected) in [(0, "100/100"), (1, "65/65"), (2, "38/38"), (5, "38/38"), (8, "100/100")] {
            assert_eq!(row_condition(&mut ocr, &frame, 144 + row * 72).unwrap(), parse_condition(expected), "row {row}");
        }
        assert_eq!(row_condition(&mut ocr, &frame, 144 + 7 * 72).unwrap(), None);
        let mut same_item = frame.clone();
        let knives = imageops::crop_imm(&frame, 614, 288, 1255, 5 * 72).to_image();
        imageops::replace(&mut same_item, &knives, 614, 144);
        let different_hp = imageops::crop_imm(&frame, 973, 244, 82, 22).to_image();
        imageops::replace(&mut same_item, &different_hp, 973, 172);
        let knife = "Нож Барс А-2607 Дамаск";
        assert_eq!(live_prices(&mut ocr, &same_item, knife, parse_condition("65/65")).unwrap(), Some(MarketPrices { first: 3899, second: None }));
        assert_eq!(live_prices(&mut ocr, &same_item, knife, parse_condition("38/38")).unwrap(), Some(MarketPrices { first: 3900, second: Some(3999) }));
        assert!(live_prices(&mut ocr, &same_item, knife, None).is_err());
        let modal = image::open(modal).unwrap().into_rgb8();
        let label = imageops::crop_imm(&modal, 615, 586, 63, 18).to_image();
        assert_eq!(read_condition(&mut ocr, &label).unwrap(), parse_condition("400/400"));
        let mut stash = RgbImage::from_pixel(10 * CELL, 13 * CELL, image::Rgb([25, 25, 25]));
        let selected_tile = imageops::crop_imm(&modal, 236, 100, 63, 63).to_image();
        imageops::replace(&mut stash, &selected_tile, 0, 0);
        imageops::replace(&mut stash, &label, 0, 45);
        let mut selected_frame = RgbImage::new(2560, 1440);
        imageops::replace(&mut selected_frame, &imageops::resize(&stash, 840, 1092, imageops::FilterType::Triangle), 49, 283);
        assert_eq!(selected_condition(&mut ocr, &selected_frame, 1).unwrap(), parse_condition("400/400"));
        assert!(selected_condition(&mut ocr, &selected_frame, 2).is_err());
    }

    #[test]
    fn actual_wd40_gap_if_available() {
        let (Some(base), Some(gap)) = (std::env::var_os("ITEM_FILTER_SHOT"), std::env::var_os("ITEM_GAP_SHOT")) else { return };
        let mut frame = image::open(base).unwrap().into_rgb8();
        let gap = image::open(gap).unwrap().into_rgb8();
        // User's table screenshot is cropped from the 2560×1440 game window.
        assert_eq!(frame.dimensions(), (2560, 1440));
        assert_eq!(gap.dimensions(), (1801, 1093));
        imageops::replace(&mut frame, &gap, 748, 110);
        let mut ocr = OcrEngine::open(&super::super::assets().unwrap()).unwrap();
        let prices = live_prices(&mut ocr, &frame, "WD-40 (100мл)", None).unwrap().unwrap();
        assert_eq!(prices, MarketPrices { first: 12_000, second: Some(16_666) });
        assert_eq!(prices.listing_price(20), Ok(16_666));
        assert_eq!(prices.listing_price(30), Ok(11_999));
    }

    #[test]
    fn real_item_filter_prices_if_available() {
        let (Some(filter), Some(search)) = (std::env::var_os("ITEM_FILTER_SHOT"), std::env::var_os("SEARCH_BUG_SHOT")) else { return };
        let filtered = image::open(filter).unwrap().into_rgb8();
        let unfiltered = image::open(search).unwrap().into_rgb8();
        let mut ocr = OcrEngine::open(&super::super::assets().unwrap()).unwrap();
        assert_eq!(active_tab(&filtered), Some(SourceTab::Flea));
        if let Some(path) = std::env::var_os("FLEA_HOVER_SHOT") {
            let character = image::open(path).unwrap().into_rgb8();
            assert_eq!(active_tab(&character), Some(SourceTab::Character));
        }
        if let Some(path) = std::env::var_os("FLEA_TRADER_SHOT") {
            let trader = image::open(path).unwrap().into_rgb8();
            assert_eq!(active_tab(&trader), Some(SourceTab::Traders));
        }
        assert!(table_matches(&mut ocr, &filtered, "Спрей от насекомых PAID AntiRoach").unwrap());
        assert!(!table_matches(&mut ocr, &filtered, "Зажигалка Cricket").unwrap());
        assert_eq!(live_minimum(&mut ocr, &filtered, "Спрей от насекомых PAID AntiRoach").unwrap(), Some(28000));
        assert_eq!(live_minimum(&mut ocr, &unfiltered, "Зажигалка Cricket").unwrap(), Some(13599));
    }

    #[test]
    fn only_ruble_unit_prices_with_valid_groups() {
        assert_eq!(rubles("17 777 ₽"), Some(17777));
        assert_eq!(rubles("19 500P"), Some(19500));
        for invalid in ["19 500 €", "19 500 $", "19 50 ₽", "19 500", "1 ₽"] {
            assert_eq!(rubles(invalid), None);
        }
    }

    #[test]
    fn verifies_complete_item_name() {
        assert!(same_name("Оперативная память", "Оперативная память"));
        assert!(same_name("Ha6op медикаментов", "Набор медикаментов"));
        assert!(same_name("Набор медикаментов", "На6ор медикаментов"));
        assert!(!same_name("Ha6op медикаментов", "Набор инструментов"));
        assert!(!same_name("Ключ от комнаты 6", "Ключ от комнаты 8"));
        assert!(!same_name("Бронежилет 6Б23", "Бронежилет 6Б43"));
        assert!(!same_name("Ключ от комнаты 101", "Ключ от комнаты 102"));
        assert!(!same_name("Фильтр", "Водный фильтр"));
    }

    #[test]
    fn real_market_fixture_if_available() {
        let Some(path) = std::env::var_os("LIVE_FLEA_SHOT") else { return };
        let frame = image::open(path).unwrap().into_rgb8();
        let mut ocr = OcrEngine::open(&super::super::assets().unwrap()).unwrap();
        assert_eq!(sort_direction(&frame), Sort::Ascending);
        assert_eq!(live_minimum(&mut ocr, &frame, "Оперативная память").unwrap(), Some(17777));
        assert_eq!(live_minimum(&mut ocr, &frame, "Дискета Dunduk").unwrap(), None);
        let large = imageops::resize(&frame, 2560, 1440, imageops::FilterType::Triangle);
        assert_eq!(live_minimum(&mut ocr, &large, "Оперативная память").unwrap(), Some(17777));
    }

    #[test]
    fn real_selected_cells_fixture_if_available() {
        let Some(path) = std::env::var_os("FLEA_SELECTED_SHOT") else { return };
        let frame = image::open(path).unwrap().into_rgb8();
        let stash = imageops::crop_imm(&frame, 236, 100, 630, 819).to_image();
        assert_eq!(selected_grid_cells(&stash), vec![(2,0), (4,0), (6,0), (8,0), (0,1)]);
        let mut standard = RgbImage::new(2560, 1440);
        let scaled = imageops::resize(&stash, 840, 1092, imageops::FilterType::Triangle);
        imageops::replace(&mut standard, &scaled, 49, 283);
        let points = selected_points(&standard);
        assert_eq!(points, vec![(259,325), (427,325), (595,325), (763,325), (91,409)]);
    }

    #[test]
    fn recognizes_per_item_unit_labels_and_rejects_pack_or_barter() {
        assert_eq!(classify_unit("за предмет"), UnitKind::PerItem);
        assert_eq!(classify_unit("за предиат"), UnitKind::PerItem);
        assert_eq!(classify_unit("За один предмет"), UnitKind::PerItem);
        assert_eq!(classify_unit("за все"), UnitKind::Skip);
        assert_eq!(classify_unit("за все предметы"), UnitKind::Skip);
        assert_eq!(classify_unit("бартер"), UnitKind::Skip);
        assert_eq!(classify_unit(""), UnitKind::Unknown);
        assert_eq!(classify_unit("неизвестно"), UnitKind::Unknown);
    }

    #[test]
    fn maps_selected_modal_cell_to_character_stash() {
        let frame = RgbImage::new(2560, 1440);
        assert_eq!(character_stash_point(&frame, (91, 325)), Some((1730, 148)));
        assert_eq!(character_stash_point(&frame, (259, 409)), Some((1898, 232)));
        assert_eq!(character_stash_point(&frame, (48, 325)), None);
        assert_eq!(character_stash_point(&frame, (91, 280)), None);
    }

    #[test]
    fn flea_tab_and_header_areas_fit_within_16_9_resolutions() {
        for (w, h) in [(1280, 720), (1920, 1080), (2560, 1440), (3840, 2160)] {
            for area in [FLEA_TAB, ADD_LABEL, TITLE_FLEA] {
                let (x, y, aw, ah) = area.at(w, h);
                assert!(aw > 0 && ah > 0);
                assert!(x + aw <= w && y + ah <= h);
            }
        }
        let (fx, fy, fw, fh) = FLEA_TAB.at(1920, 1080);
        let cx = fx + fw / 2;
        let cy = fy + fh / 2;
        assert!((1015..=1170).contains(&cx));
        assert!((1038..=1080).contains(&cy));
    }

    #[test]
    fn detects_checkmark_with_adjacent_text_shadow_and_fractional_scroll() {
        let mut stash = RgbImage::from_pixel(10 * CELL, 13 * CELL, image::Rgb([25, 25, 25]));
        for x in 126..189 {
            for y in 200..260 {
                stash.put_pixel(x, y, image::Rgb([40, 120, 210]));
            }
        }
        let draw_marker = |img: &mut RgbImage, col: u32, my: u32| {
            let x0 = col * CELL + 5;
            for dy in 0..12 {
                for dx in 0..12 {
                    img.put_pixel(x0 + dx, my + dy, image::Rgb([90, 90, 90]));
                }
            }
            for dx in 1..10 {
                img.put_pixel(x0 + dx, my + 1, image::Rgb([135, 135, 135]));
            }
            for dy in 2..10 {
                img.put_pixel(x0, my + dy, image::Rgb([130, 130, 130]));
            }
            for (dx, dy) in [(2,6),(3,7),(4,8),(5,9),(6,9),(7,8),(8,7),(9,6),(9,5)] {
                img.put_pixel(x0 + dx, my + dy, image::Rgb([165, 165, 165]));
            }
            for dx in 11..14 {
                for dy in 0..6 {
                    img.put_pixel(x0 + dx, my + dy, image::Rgb([20, 20, 20]));
                }
            }
        };
        draw_marker(&mut stash, 0, 32);
        draw_marker(&mut stash, 1, 32);
        assert_eq!(selected_marker_positions(&stash), vec![(0, 32), (1, 32)]);
    }

    #[test]
    fn char_tab_area_fits_within_16_9_resolutions() {
        for (w, h) in [(1280, 720), (1920, 1080), (2560, 1440), (3840, 2160)] {
            let (x, y, aw, ah) = CHAR_TAB.at(w, h);
            assert!(aw > 0 && ah > 0);
            assert!(x + aw <= w && y + ah <= h);
        }
        let (fx, fy, fw, fh) = CHAR_TAB.at(1920, 1080);
        let cx = fx + fw / 2;
        let cy = fy + fh / 2;
        assert!((742..=875).contains(&cx));
        assert!((1038..=1080).contains(&cy));
    }

    #[test]
    fn real_local90_modal_checkmarks_if_available() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("..")
            .join("flea-bot")
            .join("Market Desk - local.90")
            .join("crash_logs");
        let p1 = dir.join("crash_20261221_175448_484_list_verify_fail.png");
        let p2 = dir.join("crash_20261221_192801_416_list_verify_fail.png");
        if !p1.is_file() || !p2.is_file() {
            return;
        }
        let f1 = image::open(p1).unwrap().into_rgb8();
        let s1 = imageops::crop_imm(&f1, 236, 100, 630, 819).to_image();
        assert_eq!(selected_marker_positions(&s1), vec![(0, 5)]);

        let f2 = image::open(p2).unwrap().into_rgb8();
        let s2 = imageops::crop_imm(&f2, 236, 100, 630, 819).to_image();
        assert_eq!(selected_marker_positions(&s2), vec![(0, 5), (1, 5)]);

        let mut s2_scrolled = RgbImage::new(630, 819);
        imageops::replace(&mut s2_scrolled, &imageops::crop_imm(&s2, 0, 0, 630, 819 - 27).to_image(), 0, 27);
        assert_eq!(selected_marker_positions(&s2_scrolled), vec![(0, 32), (1, 32)]);
    }
}
