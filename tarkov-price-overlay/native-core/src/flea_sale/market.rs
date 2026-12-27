use image::{imageops, RgbImage};

use dact_native::ocr::TextRegion;

use super::{context, dialog, digits, field, ruble_symbol, short_line, Area, OcrEngine};

const CELL: u32 = 63;

pub const ADD: Area = Area(1520, 79, 250, 52);
pub const ADD_LABEL: Area = Area(1460, 79, 310, 52);
pub const TITLE_FLEA: Area = Area(1290, 16, 250, 56);
const TRADERS_TAB: Area = Area(1180, 1385, 173, 55);
pub const CHAR_TAB: Area = Area(989, 1385, 178, 55);
pub const FLEA_TAB: Area = Area(1353, 1385, 207, 55);
pub const TAB_STRIP: Area = Area(980, 1380, 600, 60);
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

pub fn active_tab_in_strip(strip: &RgbImage, frame_w: u32, frame_h: u32) -> Option<SourceTab> {
    let (sx, sy, _, _) = TAB_STRIP.at(frame_w, frame_h);
    [SourceTab::Character, SourceTab::Traders, SourceTab::Flea].into_iter().find(|tab| {
        let Area(x, _, w, _) = tab.area();
        let (tx, ty, tw, th) = Area(x, 1401, w, 32).at(frame_w, frame_h);
        let lx = tx.saturating_sub(sx);
        let ly = ty.saturating_sub(sy);
        if lx + tw > strip.width() || ly + th > strip.height() || tw == 0 || th == 0 {
            return false;
        }
        let bright = (0..th).flat_map(|dy| (0..tw).map(move |dx| (dx, dy)))
            .filter(|&(dx, dy)| luma(strip.get_pixel(lx + dx, ly + dy)) > 120)
            .count();
        bright * 2 > (tw * th) as usize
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

fn is_pure_cyrillic(c: char) -> bool {
    matches!(
        c,
        'б' | 'г' | 'д' | 'ж' | 'з' | 'и' | 'й' | 'л' | 'п' | 'ф' | 'ц' | 'ч' | 'ш' | 'щ' | 'ъ' | 'ы' | 'ь' | 'э' | 'ю' | 'я' | 'ё'
    )
}

fn normalize_homoglyphs(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            'B' => out.push('в'),
            'b' => out.push('б'),
            'І' | 'і' | 'Ї' | 'ї' => out.push('i'),
            'Є' | 'є' | 'Ё' | 'ё' | 'E' | 'e' => out.push('е'),
            'Ґ' | 'ґ' => out.push('г'),
            'A' | 'a' => out.push('а'),
            'C' | 'c' => out.push('с'),
            'H' | 'h' => out.push('н'),
            'K' | 'k' => out.push('к'),
            'M' | 'm' => out.push('м'),
            'O' | 'o' => out.push('о'),
            'P' | 'p' => out.push('р'),
            'T' | 't' => out.push('т'),
            'X' | 'x' => out.push('х'),
            'Y' | 'y' => out.push('у'),
            other => {
                for lc in other.to_lowercase() {
                    out.push(lc);
                }
            }
        }
    }
    out
}

fn correct_item_name(s: &str) -> String {
    let s: String = s
        .chars()
        .map(|c| match c {
            'І' | 'Ї' => 'I',
            'і' | 'ї' => 'i',
            _ => c,
        })
        .collect();
    s.replace("Crickent", "Cricket").replace("crickent", "cricket")
}

fn item_key(s: &str) -> String {
    let name = correct_item_name(s);
    let mut key = String::new();
    for raw_word in name.split(|c: char| !c.is_alphanumeric()) {
        if raw_word.is_empty() {
            continue;
        }
        let word = normalize_homoglyphs(raw_word);
        let word = match word.as_str() {
            "на6ор" | "на60р" | "наб0р" => "набор".to_owned(),
            _ => word,
        };
        if let Some((before, after)) = word.split_once('6') {
            if !before.is_empty()
                && !after.is_empty()
                && before.chars().chain(after.chars()).all(|c| ('а'..='я').contains(&c))
            {
                key.push_str(before);
                key.push('б');
                key.push_str(after);
                continue;
            }
        }
        let has_cyrillic = word.chars().any(is_pure_cyrillic);
        for c in word.chars() {
            let mapped = if has_cyrillic && c == 'd' { 'д' } else { c };
            if mapped.is_alphanumeric() {
                key.push(mapped);
            }
        }
    }
    key
}

pub fn same_name(first: &str, second: &str) -> bool {
    if context::same_item_name(first, second) {
        return true;
    }
    let first_key = item_key(first);
    let second_key = item_key(second);
    if first_key == second_key {
        return !first_key.is_empty();
    }
    // The market OCR can split the manufacturer's name and append a glyph to this model.
    static COMTAC_II_OD_GREEN: std::sync::OnceLock<[String; 2]> = std::sync::OnceLock::new();
    let aliases = COMTAC_II_OD_GREEN.get_or_init(|| [
        item_key(r#"Активные наушники Peltor "ComTac II" (OD Green)"#),
        item_key(r#"Активные наушники Pel1 tor "Co r mTac II" (OD Green) т"#),
    ]);
    aliases.contains(&first_key) && aliases.contains(&second_key)
}

pub(super) fn text_lines(mut regions: Vec<TextRegion>, min_conf: f32) -> Vec<(String, (u32, u32))> {
    regions.retain(|r| r.confidence >= min_conf);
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

fn row_name(ocr: &mut OcrEngine, frame: &RgbImage, y: u32, expected: Option<&str>) -> Result<String, String> {
    if let Some(item) = expected {
        let title = short_line(ocr, frame, area(903, y + 6, 427, 19))?;
        if same_name(&title, item) {
            return Ok(title);
        }
    }
    let raw = area(903, y + 6, 427, 36).crop(frame);
    let mut crop = if raw.width() == 427 && raw.height() == 36 {
        raw
    } else {
        imageops::resize(&raw, 427, 36, imageops::FilterType::Triangle)
    };
    let bg = *crop.get_pixel(0, 0);
    for py in 24..36 {
        for px in 0..427 {
            crop.put_pixel(px, py, bg);
        }
    }
    let lines = text_lines(ocr.read(&crop, 2.0)?, 0.55);
    let single = lines.into_iter().next().map(|(title, _)| title).unwrap_or_default();
    if !single.is_empty() && expected.is_none_or(|item| same_name(&single, item)) {
        return Ok(single);
    }
    let lines = text_lines(ocr.read(&area(903, y + 6, 427, 36).crop(frame), 2.0)?, 0.55);
    let mut names = Vec::new();
    for (title, _) in lines {
        let lower = title.to_lowercase().replace('r', "г");
        if lower.starts_with("всего") {
            break;
        }
        names.push(title);
    }
    let wrapped = names.join(" ");
    if !wrapped.is_empty() && (single.is_empty() || expected.is_some_and(|item| same_name(&wrapped, item))) {
        Ok(wrapped)
    } else {
        Ok(single)
    }
}

pub struct TableOffer {
    pub name: String,
    row: u32,
    price: u32,
    unreadable_earlier_row: bool,
}

fn limited_key(item: &str) -> bool {
    let name = normalize_homoglyphs(item);
    let mut words = name.split(|c: char| !c.is_alphanumeric()).filter(|word| !word.is_empty());
    matches!(
        (words.next(), words.next()),
        (Some("ключ" | "ключкарта"), _)
            | (Some("электронный" | "механический"), Some("ключ"))
            | (Some("карта"), Some("доступа"))
    )
}

fn key_uses_area(y: u32) -> Area {
    area(966, y + 28, 192, 21)
}

fn full_key_uses(text: &str) -> bool {
    let Some((left, right)) = text.split_once('/') else { return false };
    let remaining = left.trim_end().rsplit(|c: char| !c.is_ascii_digit()).next().and_then(|s| s.parse::<u32>().ok());
    let capacity = right.trim_start().split(|c: char| !c.is_ascii_digit()).next().and_then(|s| s.parse::<u32>().ok());
    remaining.is_some_and(|uses| uses > 0 && Some(uses) == capacity)
}

fn full_key_at(ocr: &mut OcrEngine, frame: &RgbImage, y: u32) -> Result<bool, String> {
    Ok(full_key_uses(&read_unit_text(ocr, frame, key_uses_area(y))?))
}

pub fn table_offer(ocr: &mut OcrEngine, frame: &RgbImage, expected: Option<&str>) -> Result<Option<TableOffer>, String> {
    if !browse_visible(ocr, frame)? {
        return Ok(None);
    }
    let mut unreadable_earlier_row = false;
    for row in 0..12 {
        let y = 144 + row * 72;
        match offer_price(ocr, frame, y)? {
            RowPrice::Skip => continue,
            RowPrice::Unknown => unreadable_earlier_row = true,
            RowPrice::Rubles(price) => {
                let name = row_name(ocr, frame, y, expected)?;
                if !name.is_empty() {
                    if (limited_key(&name) || expected.is_some_and(limited_key)) && !full_key_at(ocr, frame, y)? {
                        continue;
                    }
                    return Ok(Some(TableOffer { name, row, price, unreadable_earlier_row }));
                }
                unreadable_earlier_row = true;
            }
        }
    }
    Ok(None)
}

impl TableOffer {
    pub fn unchanged(&self, previous: &RgbImage, current: &RgbImage) -> bool {
        dialog::same_fields(previous, current, &[ADD_LABEL, TITLE_FLEA])
            && (0..=self.row).all(|row| {
                let y = 144 + row * 72;
                dialog::same_fields(previous, current, &[
                    area(615, y + 10, 50, 50),
                    area(903, y + 6, 427, 36),
                    area(1335, y + 4, 169, 66),
                    area(1690, y + 12, 160, 47),
                ]) && (!limited_key(&self.name) || dialog::same_fields(previous, current, &[key_uses_area(y)]))
            })
    }
}

#[cfg(test)]
pub fn table_matches(ocr: &mut OcrEngine, frame: &RgbImage, item: &str) -> Result<bool, String> {
    Ok(table_offer(ocr, frame, Some(item))?.is_some_and(|offer| same_name(&offer.name, item)))
}
fn rubles(text: &str) -> Option<u32> {
    let text = text.trim();
    let symbol = text.chars().last()?;
    if !ruble_symbol(symbol.encode_utf8(&mut [0; 4])) {
        return None;
    }
    digits(text[..text.len() - symbol.len_utf8()].trim()).filter(|&value| value > 1)
}

#[derive(Debug, PartialEq, Eq)]
enum RowPrice {
    Rubles(u32),
    Skip,
    Unknown,
}

pub fn is_barter_row(frame: &RgbImage, y: u32) -> bool {
    let crop = area(615, y + 10, 50, 50).crop(frame);
    let (w, h) = (crop.width(), crop.height());
    let total = (w * h) as usize;
    if total == 0 {
        return false;
    }
    let mut edge_sum = 0u64;
    let mut edge_count = 0u64;
    for py in 0..h {
        for px in 0..w {
            if px == 0 || px + 1 == w {
                edge_sum += u64::from(luma(crop.get_pixel(px, py)));
                edge_count += 1;
            }
        }
    }
    let bg = (edge_sum / edge_count.max(1)) as u8;
    let threshold = bg.saturating_add(24).max(55);
    let bright = crop.pixels().filter(|p| luma(p) > threshold).count();
    bright * 100 >= total * 2
}

pub fn is_estimated_barter_text(text: &str) -> bool {
    let clean = context::menu_text(text);
    clean.contains("прим") || clean.contains("бартер")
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
        if is_estimated_barter_text(&text) {
            return Ok(RowPrice::Skip);
        }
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
    if foreign >= 2 {
        return Ok(RowPrice::Skip);
    }
    let est = read_unit_text(ocr, frame, area(1335, y + 4, 169, 66))?;
    Ok(if is_estimated_barter_text(&est) { RowPrice::Skip } else { RowPrice::Unknown })
}

#[derive(Debug, PartialEq, Eq)]
pub enum UnitKind {
    PerItem,
    Skip,
    Unknown,
}

pub fn classify_unit(text: &str) -> UnitKind {
    let unit = item_key(text).replace('3', "з");
    if unit.contains("завсе") || unit.contains("бартер") || unit.contains("набор") || unit.contains("прим") {
        return UnitKind::Skip;
    }
    if matches!(unit.as_str(), "запредмет" | "заодинпредмет" | "за1предмет" | "заіпредмет" | "заiпредмет")
        || unit.contains("запред")
        || unit.contains("заодин")
    {
        return UnitKind::PerItem;
    }
    UnitKind::Unknown
}

fn read_unit_text(ocr: &mut OcrEngine, frame: &RgbImage, area_box: Area) -> Result<String, String> {
    let mut regions = ocr.read(&area_box.crop(frame), 2.5)?;
    regions.retain(|region| region.confidence >= 0.50);
    regions.sort_by_key(|region| region.bounds[0][0]);
    Ok(regions.into_iter().map(|region| region.text).collect::<Vec<_>>().join(" "))
}

fn offer_price(ocr: &mut OcrEngine, frame: &RgbImage, y: u32) -> Result<RowPrice, String> {
    if is_barter_row(frame, y) {
        return Ok(RowPrice::Skip);
    }
    let button = area(1690, y + 12, 160, 47);
    let crop = button.crop(frame);
    let bright = crop.pixels().filter(|p| luma(p) > 145).count();
    if bright * 1000 < (crop.width() * crop.height()) as usize * 4 {
        return Ok(RowPrice::Skip);
    }
    let (text, confidence) = ocr.read_line(&crop)?;
    let label = if confidence >= 0.72 && context::menu_text(&text) == "купить" {
        "купить".to_owned()
    } else {
        context::menu_text(&field(ocr, frame, button)?)
    };
    if label != "купить" {
        return Ok(if ["снять", "удалить", "продан", "нетвналич", "обмен", "закрыто", "недоступ"].iter().any(|word| label.contains(word)) {
            RowPrice::Skip
        } else { RowPrice::Unknown });
    }
    let price = row_price(ocr, frame, y)?;
    if price == RowPrice::Skip {
        return Ok(price);
    }
    Ok(match classify_unit(&read_unit_text(ocr, frame, area(1335, y + 41, 169, 22))?) {
        UnitKind::PerItem => price,
        UnitKind::Skip => RowPrice::Skip,
        UnitKind::Unknown => RowPrice::Unknown,
    })
}

#[cfg(test)]
pub fn live_minimum(ocr: &mut OcrEngine, frame: &RgbImage, item: &str) -> Result<Option<u32>, String> {
    Ok(live_prices(ocr, frame, item)?.map(|prices| prices.first))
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

pub fn live_prices(ocr: &mut OcrEngine, frame: &RgbImage, item: &str) -> Result<Option<MarketPrices>, String> {
    if sort_direction(frame) != Sort::Ascending {
        return Ok(None);
    }
    let Some(offer) = table_offer(ocr, frame, Some(item))? else {
        return Ok(None);
    };
    offer.prices(ocr, frame, item)
}

impl TableOffer {
    pub fn prices(&self, ocr: &mut OcrEngine, frame: &RgbImage, item: &str) -> Result<Option<MarketPrices>, String> {
        if self.unreadable_earlier_row || !same_name(&self.name, item) {
            return Ok(None);
        }
        let first = self.price;
        let key = limited_key(item) || limited_key(&self.name);
        if key && !full_key_at(ocr, frame, 144 + self.row * 72)? {
            return Ok(None);
        }
        for row in self.row + 1..12 {
            let y = 144 + row * 72;
            let price = match offer_price(ocr, frame, y)? {
                RowPrice::Rubles(price) => price,
                RowPrice::Skip | RowPrice::Unknown => continue,
            };
            let name = row_name(ocr, frame, y, Some(item))?;
            if name.is_empty() || !same_name(&name, item) {
                break;
            }
            if key && !full_key_at(ocr, frame, y)? {
                continue;
            }
            return Ok((price >= first).then_some(MarketPrices { first, second: Some(price) }));
        }
        Ok(Some(MarketPrices { first, second: None }))
    }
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
    fn prices_yellow_keycard_with_mixed_script_hover_and_listing_names() {
        let hovered = "Ключ-картa TerraGrouр Labs (Keлтaя)";
        let selected = "Ключ-карта TerraGrouр Labs (Keлтая)";
        assert!(limited_key(hovered));
        assert!(limited_key("Ключ-кaрта TerraGrouр Labs (Keлтaя)"));
        assert!(!limited_key("Ключница"));
        let Some(path) = std::env::var_os("YELLOW_CARD_FLEA_SHOT") else { return };
        let frame = image::open(path).unwrap().into_rgb8();
        let mut ocr = OcrEngine::open(&super::super::assets().unwrap()).unwrap();
        let offer = table_offer(&mut ocr, &frame, Some(hovered)).unwrap().unwrap();
        let prices = offer.prices(&mut ocr, &frame, selected).unwrap();
        assert_eq!(prices, Some(MarketPrices { first: 720_000, second: Some(755_555) }));
        assert_eq!(prices.unwrap().listing_price(10).unwrap(), 719_999);
    }

    #[test]
    fn black_keycard_prices_ignore_used_offers() {
        assert!(!full_key_uses("1/10"));
        assert!(full_key_uses("10 / 10"));
        assert!(!full_key_uses("0/0"));
        let Some(path) = std::env::var_os("BLACK_CARD_FLEA_SHOT") else { return };
        let frame = image::open(path).unwrap().into_rgb8();
        let mut ocr = OcrEngine::open(&super::super::assets().unwrap()).unwrap();
        let item = "Ключ-карта TerraGroup Labs (Черная)";
        let prices = live_prices(&mut ocr, &frame, item).unwrap().unwrap();
        assert_eq!(prices, MarketPrices { first: 455_555, second: Some(465_000) });
        assert_eq!(prices.listing_price(10).unwrap(), 455_554);
    }

    #[test]
    fn reuses_only_unchanged_market_offer_fields() {
        let offer = TableOffer { name: "Магнит".into(), row: 1, price: 25_000, unreadable_earlier_row: false };
        let previous = RgbImage::new(2560, 1440);
        let mut current = previous.clone();
        let (x, y, _, _) = area(1540, 216 + 18, 10, 10).at(2560, 1440);
        current.put_pixel(x, y, image::Rgb([255; 3]));
        assert!(offer.unchanged(&previous, &current));

        for field in [area(1690, 144 + 12, 160, 47), area(1335, 216 + 8, 169, 35)] {
            let mut current = previous.clone();
            let (x, y, _, _) = field.at(2560, 1440);
            current.put_pixel(x, y, image::Rgb([255; 3]));
            assert!(!offer.unchanged(&previous, &current));
        }
    }

    #[test]
    fn reads_gzhel_offers_under_the_locked_trader_barter_if_available() {
        let Some(path) = std::env::var_os("GZHEL_FLEA_SHOT") else { return };
        let frame = image::open(path).unwrap().into_rgb8();
        let mut ocr = OcrEngine::open(&super::super::assets().unwrap()).unwrap();
        let item = "Бронежилет Бнти \"Гжель-к\"";
        assert_eq!(live_prices(&mut ocr, &frame, item).unwrap(), Some(MarketPrices { first: 148_888, second: Some(151_000) }));
    }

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
    fn reconciles_logged_comtac_name_without_matching_other_models() {
        let table = r#"Активные наушники Pel1 tor "Co r mTac II" (OD Green) т"#;
        let selected = r#"Активные наушники Peltor 'ComTac II" (OD Green)"#;
        assert!(same_name(table, selected));
        assert!(same_name(selected, table));
        assert!(!same_name(table, r#"Активные наушники Peltor "ComTac V" (OD Green)"#));
        assert!(!same_name(table, r#"Активные наушники Peltor "ComTac II" (Black)"#));
        assert!(!same_name(table, "Пистолетная рукоятка для АК-12"));
    }

    #[test]
    fn reads_real_offers_regardless_of_durability_labels() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("..").join("flea-bot").join("Market Desk - local.90").join("crash_logs");
        let table = dir.join("crash_20261221_192805_998_list_modal_closed.png");
        if !table.is_file() { return; }
        let frame = image::open(table).unwrap().into_rgb8();
        let mut ocr = OcrEngine::open(&super::super::assets().unwrap()).unwrap();
        let mut same_item = frame.clone();
        let knives = imageops::crop_imm(&frame, 614, 288, 1255, 5 * 72).to_image();
        imageops::replace(&mut same_item, &knives, 614, 144);
        let different_hp = imageops::crop_imm(&frame, 973, 244, 82, 22).to_image();
        imageops::replace(&mut same_item, &different_hp, 973, 172);
        let knife = "Нож Барс А-2607 Дамаск";
        assert_eq!(live_prices(&mut ocr, &same_item, knife).unwrap(), Some(MarketPrices { first: 3899, second: Some(3900) }));
    }

    #[test]
    fn barter_rows_are_skipped_if_available() {
        let Some(path) = std::env::var_os("BARTER_FLEA_SHOT") else { return };
        let frame = image::open(path).unwrap().into_rgb8();
        let mut ocr = OcrEngine::open(&super::super::assets().unwrap()).unwrap();
        let name = "Боевой стимулятор SJ6 TGLabs";
        let expected = Some(MarketPrices { first: 95_999, second: Some(96_000) });
        assert!(table_matches(&mut ocr, &frame, name).unwrap());
        assert_eq!(live_prices(&mut ocr, &frame, name).unwrap(), expected);

        // An available barter still has an estimated value instead of a cash price.
        let mut open_barter = frame.clone();
        let button = area(1690, 144 + 72 + 12, 160, 47).crop(&frame);
        let (x, y, _, _) = area(1690, 144 + 12, 160, 47).at(frame.width(), frame.height());
        imageops::replace(&mut open_barter, &button, x.into(), y.into());
        assert_eq!(offer_price(&mut ocr, &open_barter, 144).unwrap(), RowPrice::Skip);
        assert_eq!(live_prices(&mut ocr, &open_barter, name).unwrap(), expected);

        // More than four unavailable rows must not hide the real offers below.
        let mut blocked = frame.clone();
        let (x, y, w, h) = area(614, 144, 1255, 72).at(frame.width(), frame.height());
        let locked_row = imageops::crop_imm(&frame, x, y, w, h).to_image();
        let available_rows = imageops::crop_imm(&frame, x, y + h, w, h * 2).to_image();
        for row in 1..5 { imageops::replace(&mut blocked, &locked_row, x.into(), (y + h * row).into()); }
        imageops::replace(&mut blocked, &available_rows, x.into(), (y + h * 5).into());
        assert!(table_matches(&mut ocr, &blocked, name).unwrap());
        assert_eq!(live_prices(&mut ocr, &blocked, name).unwrap(), expected);
    }

    #[test]
    fn blood_transfusion_prices_if_available() {
        let Some(path) = std::env::var_os("BLOOD_TRANSFUSION_SHOT") else { return };
        let frame = image::open(path).unwrap().into_rgb8();
        let mut ocr = OcrEngine::open(&super::super::assets().unwrap()).unwrap();
        let name = "Набор для переливания крови";
        assert!(table_matches(&mut ocr, &frame, name).unwrap());
        assert_eq!(live_prices(&mut ocr, &frame, name).unwrap(), Some(MarketPrices { first: 22_222, second: Some(23_333) }));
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
        let prices = live_prices(&mut ocr, &frame, "WD-40 (100мл)").unwrap().unwrap();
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
        assert!(same_name("Ha6op для переливания крови", "Набор для переливания крови"));
        assert!(same_name("Ha6op меdикаментов", "Набор медикаментов"));
        assert!(same_name("На6ор для переливания крови", "Набор для переливания крови"));
        assert!(!same_name("Ha6op для переливания крови", "Набор инструментов"));
        assert!(!same_name("Набор 6", "Набор Б"));
    }

    #[test]
    fn matches_cross_script_ocr_homoglyphs_without_false_positives() {
        assert!(same_name("Шоколадный батончик Slickers", "Шоколадный бaтончик Sliскers"));
        assert!(same_name("Зажигалка Cricket", "Зажигалка Crіckent"));
        assert!(same_name("Бензиновая зажигалка Zibbo", "Бензиновая зажигалkа Zіbbo"));
        assert!(same_name("Бензиновая зажигалка Zibbo", "Бензиновая зажигалка Ziбbo"));
        assert!(same_name("Ha6op медикаментов", "Набор медиkаментов"));
        assert!(same_name("Ha6op медикаментов", "Habop медикаментов"));
        assert!(same_name("Ha6op медикаментов", "На60р медикаментов"));
        assert!(same_name("Ha6op медикаментов", "Набор меdикаментов"));
        assert!(same_name("Водный фильтр", "Bодный фильтр"));

        assert!(!same_name("Боевой стимулятор SJ1 TGLabs", "Боевой стимулятор SJ6 TGLabs"));
        assert!(!same_name("Шлем 6Б47", "Шлем ББ47"));
        assert!(!same_name("Набор 6", "Набор Б"));
        assert!(!same_name("Ключ от комнаты 101", "Ключ от комнаты 102"));
        assert!(!same_name("Фильтр", "Водный фильтр"));
        assert!(!same_name("Ha6op для переливания крови", "Набор инструментов"));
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
        assert_eq!(classify_unit("за і предмет"), UnitKind::PerItem);
        assert_eq!(classify_unit("за 1 предмет"), UnitKind::PerItem);
        assert_eq!(classify_unit("за 7 предметов"), UnitKind::Unknown);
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

    #[test]
    fn detects_barter_row_by_left_exchange_icon_and_estimated_text() {
        let mut frame = RgbImage::from_pixel(1920, 1080, image::Rgb([20, 20, 20]));
        let (x, y, w, h) = area(615, 144 + 10, 50, 50).at(1920, 1080);
        for dy in (h / 3)..(h * 2 / 3) {
            for dx in (w / 3)..(w * 2 / 3) {
                frame.put_pixel(x + dx, y + dy, image::Rgb([200, 200, 200]));
            }
        }
        assert!(is_barter_row(&frame, 144));
        assert!(!is_barter_row(&frame, 144 + 72));
        let (dx0, dy0, dw, dh) = area(615, 144 + 72 + 10, 50, 50).at(1920, 1080);
        for dy in (dh / 3)..(dh * 2 / 3) {
            for dx in (dw / 3)..(dw * 2 / 3) {
                frame.put_pixel(dx0 + dx, dy0 + dy, image::Rgb([78, 78, 78]));
            }
        }
        assert!(is_barter_row(&frame, 144 + 72));
        let (fx0, fy0, fw, fh) = area(615, 144 + 2 * 72 + 10, 50, 50).at(1920, 1080);
        for dy in 0..fh {
            for dx in 0..fw {
                frame.put_pixel(fx0 + dx, fy0 + dy, image::Rgb([75, 75, 75]));
            }
        }
        assert!(!is_barter_row(&frame, 144 + 2 * 72));
        for text in ["(ПРИМ. 8 000 ₽)", "«ПРИМ9RРР.", "ПРИМ.8И00", "прим 8000", "бартер"] {
            assert!(is_estimated_barter_text(text), "{text}");
        }
        for text in ["24 400 ₽", "за предмет", ""] {
            assert!(!is_estimated_barter_text(text), "{text}");
        }
        assert_eq!(classify_unit("ПРИМ.8И00"), UnitKind::Skip);
    }

    #[test]
    fn skips_real_meds_barter_row_if_available() {
        let shot = std::path::Path::new(r"C:\Users\staso\.gemini\antigravity\brain\f2495f4c-187b-4f98-a64a-5a140007cd6e\.user_uploaded\media_1798142940536_82a0c172.jpg");
        if !shot.is_file() {
            return;
        }
        let raw = image::open(shot).unwrap().into_rgb8();
        let mut ocr = OcrEngine::open(&super::super::assets().unwrap()).unwrap();
        for (w, h) in [(1920, 1080), (2560, 1440)] {
            let frame = imageops::resize(&raw, w, h, imageops::FilterType::CatmullRom);
            assert!(is_barter_row(&frame, 144), "{w}x{h}");
            assert!(!is_barter_row(&frame, 144 + 72), "{w}x{h}");
            assert_eq!(offer_price(&mut ocr, &frame, 144).unwrap(), RowPrice::Skip, "{w}x{h}");
            assert!(table_matches(&mut ocr, &frame, "Набор медикаментов").unwrap(), "{w}x{h}");
            assert_eq!(
                live_prices(&mut ocr, &frame, "Набор медикаментов").unwrap(),
                Some(MarketPrices { first: 24_400, second: Some(24_400) }),
                "{w}x{h}"
            );
        }
    }

    #[test]
    fn skips_multiple_and_interleaved_barter_rows_on_sugar_if_available() {
        let shot = std::path::Path::new(r"C:\Users\staso\.gemini\antigravity\brain\f2495f4c-187b-4f98-a64a-5a140007cd6e\.user_uploaded\media_1798223151146_a09bfbba.jpg");
        if !shot.is_file() {
            return;
        }
        let raw = image::open(shot).unwrap().into_rgb8();
        let mut ocr = OcrEngine::open(&super::super::assets().unwrap()).unwrap();
        let expected = Some(MarketPrices { first: 52_000, second: Some(53_000) });
        for (w, h) in [(1920, 1080), (2560, 1440)] {
            let frame = imageops::resize(&raw, w, h, imageops::FilterType::CatmullRom);
            assert!(is_barter_row(&frame, 144), "{w}x{h}");
            assert!(is_barter_row(&frame, 144 + 72), "{w}x{h}");
            for row in 2..12 {
                assert!(!is_barter_row(&frame, 144 + row * 72), "{w}x{h} row {row}");
            }
            assert!(table_matches(&mut ocr, &frame, "Пачка сахара").unwrap(), "{w}x{h}");
            assert_eq!(live_prices(&mut ocr, &frame, "Пачка сахара").unwrap(), expected, "{w}x{h}");
        }

        let frame = imageops::resize(&raw, 2560, 1440, imageops::FilterType::CatmullRom);
        let row_crop = |row: u32| area(614, 144 + row * 72, 1255, 72).crop(&frame);
        let (x0, _, _, _) = area(614, 144, 1255, 72).at(2560, 1440);
        let row0 = row_crop(0);
        let row1 = row_crop(1);
        let row2 = row_crop(2);
        let row3 = row_crop(3);

        let mut three_barters = frame.clone();
        for (dst_row, src) in [(0, &row0), (1, &row1), (2, &row0), (3, &row2), (4, &row3)] {
            let (_, dy, _, _) = area(614, 144 + dst_row * 72, 1255, 72).at(2560, 1440);
            imageops::replace(&mut three_barters, src, x0.into(), dy.into());
        }
        assert!(table_matches(&mut ocr, &three_barters, "Пачка сахара").unwrap());
        assert_eq!(live_prices(&mut ocr, &three_barters, "Пачка сахара").unwrap(), expected);

        let mut interleaved = frame.clone();
        for (dst_row, src) in [(0, &row0), (1, &row2), (2, &row1), (3, &row0), (4, &row3)] {
            let (_, dy, _, _) = area(614, 144 + dst_row * 72, 1255, 72).at(2560, 1440);
            imageops::replace(&mut interleaved, src, x0.into(), dy.into());
        }
        assert!(table_matches(&mut ocr, &interleaved, "Пачка сахара").unwrap());
        assert_eq!(live_prices(&mut ocr, &interleaved, "Пачка сахара").unwrap(), expected);
    }
}
