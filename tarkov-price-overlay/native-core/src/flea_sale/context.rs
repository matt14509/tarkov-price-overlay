use dact_native::{ocr::TextRegion, tooltip};
use image::{imageops, RgbImage};

use super::{normalized, OcrEngine};

pub type Crop = (u32, u32, u32, u32);
pub const MENU_MISSING: &str = "В контекстном меню не найден пункт выставления на барахолку.";

pub fn same_item_name(first: &str, second: &str) -> bool {
    let first = normalized(first);
    let second = normalized(second);
    first == second || (is_hot_rod(&first) && is_hot_rod(&second))
}

fn is_hot_rod(text: &str) -> bool {
    let text = text.replace(['"', '\'', '«', '»', '„', '“', '”', '‘', '’'], "");
    if matches!(menu_text(&text).as_str(), "банкаэнергетикагорячийэлектрод" | "горячийэлектрод" | "хотрод") {
        return true;
    }
    let latin: String = text.chars().map(|letter| match letter {
        'н' => 'h',
        'о' => 'o',
        'т' => 't',
        letter => letter,
    }).collect();
    matches!(latin.as_str(), "hotrod" | "canofhotrodenergydrink")
}

pub fn menu_text(text: &str) -> String {
    normalized(text).chars().map(|c| match c {
        'c' => 'с', 'o' => 'о', 'p' => 'р', 't' => 'т', 'e' => 'е', 'a' => 'а', 'b' => 'в', 'm' => 'м',
        _ => c,
    }).collect()
}

fn nearby((width, height): (u32, u32), point: (u32, u32), horizontal: u32, vertical: u32) -> Crop {
    let horizontal = horizontal * width / super::BASE_W;
    let vertical = vertical * height / super::BASE_H;
    let left = point.0.saturating_sub(horizontal);
    let top = point.1.saturating_sub(vertical);
    let right = width.min(point.0 + horizontal);
    let bottom = height.min(point.1 + vertical);
    (left, top, right - left, bottom - top)
}

pub fn crop(frame: &RgbImage, (x, y, w, h): Crop) -> RgbImage {
    imageops::crop_imm(frame, x, y, w, h).to_image()
}

pub fn menu_regions((width, height): (u32, u32), (x, y): (u32, u32)) -> [Crop; 2] {
    let margin = 18 * height / super::BASE_H;
    let w = 290 * width / super::BASE_W;
    let h = 300 * height / super::BASE_H;
    let start = |at: u32, limit: u32, span: u32| {
        let after = at.saturating_sub(margin);
        if after + span <= limit {
            after
        } else {
            (at + margin).min(limit).saturating_sub(span)
        }
    };
    [
        (start(x, width, w), start(y, height, h), w, h),
        nearby((width, height), (x, y), 310, 500),
    ]
}

// Белый значок «Создать лот» в сетке контекстного меню при 2560×1440.
const OFFER_ICON: [u16; 16] = [
    0x0000, 0x1000, 0x7800, 0x7c00, 0xfe00, 0xfc00, 0x7800, 0x3000,
    0x0000, 0x00e0, 0xcff0, 0x61f8, 0x3bf6, 0x0fee, 0x001c, 0x0018,
];

fn active_offer_row(menu: &RgbImage, x: u32, y: u32) -> bool {
    if x < 7 || y < 7 || x + 170 >= menu.width() || y + 23 > menu.height() {
        return false;
    }
    let bright = |x, y| menu.get_pixel(x, y).0.into_iter().all(|c| c >= 110);
    let rows: [u32; 30] = std::array::from_fn(|dy| {
        (0..30).fold(0, |bits, dx| bits | (u32::from(bright(x - 7 + dx, y - 7 + dy as u32)) << dx))
    });
    for (dy, slice) in rows.windows(16).enumerate() {
        for dx in 0..=14 {
            let mut errors = 0;
            for (actual, expected) in slice.iter().zip(OFFER_ICON) {
                errors += (((actual >> dx) as u16) ^ expected).count_ones();
                if errors > 28 {
                    break;
                }
            }
            if errors <= 28 {
                let left = x - 7 + dx;
                let top = y - 7 + dy as u32;
                let lit = |i, j| bright(left + i, top + j);
                let active = [(38, 99), (104, 132), (137, 162)].into_iter().all(|(a, b)| {
                    (a..b).filter(|&i| (3..14).any(|j| lit(i, j))).count() >= ((b - a) / 2) as usize
                });
                // Одинаковые цифры по сторонам «/» означают исчерпанный лимит.
                return active && (15..=17).all(|shift| {
                    (137..145).flat_map(|i| (3..14).map(move |j| (i, j)))
                        .filter(|&(i, j)| lit(i, j) != lit(i + shift, j)).count() > 18
                });
            }
        }
    }
    false
}

pub fn preset_command(before: &RgbImage, opened: &RgbImage, (left, top, _, _): Crop, point: (u32, u32), (width, height): (u32, u32)) -> Option<(u32, u32)> {
    if !visibly_changed(before, opened) {
        return None;
    }
    let x = (point.0 - left) * super::BASE_W / width;
    let y = (point.1 - top) * super::BASE_H / height;
    let x = if x > 30 { x.checked_sub(244)? } else { x };
    let y = if y > 30 { y.checked_sub(278)? } else { y };
    let scaled;
    let menu = if opened.dimensions() == (290, 300) {
        opened
    } else {
        scaled = imageops::resize(opened, 290, 300, imageops::FilterType::Triangle);
        &scaled
    };
    let mut command = None;
    for index in 1..=9 {
        let offset = 7 + (80 * index + 1) / 3;
        if active_offer_row(menu, x + 27, y + offset - 9) {
            if command.is_some() {
                return None;
            }
            let target_x = (x + 138) * opened.width() / 290;
            let target_y = (y + offset) * opened.height() / 300;
            let row_height = 10 * opened.height() / 300;
            let half_width = 60 * opened.width() / 290;
            let row = (target_x - half_width, target_y - row_height, 2 * half_width, 2 * row_height);
            if !visibly_changed(&crop(before, row), &crop(opened, row)) {
                return None;
            }
            command = Some((left + target_x, top + target_y));
        }
    }
    command
}

pub fn hovered_item(ocr: &mut OcrEngine, frame: &RgbImage, point: (u32, u32)) -> Result<String, String> {
    let bounds = nearby(frame.dimensions(), point, 660, 185);
    let (left, top, _, _) = bounds;
    let image = crop(frame, bounds);
    let bgr: Vec<u8> = image.pixels().flat_map(|pixel| [pixel[2], pixel[1], pixel[0]]).collect();
    let panel = tooltip::Image::from_bgr(&bgr, image.width() as usize, image.height() as usize, 3, false);
    let (x, y, w, h) = panel.find_near(frame.height() as i32, (point.0 - left) as i32, (point.1 - top) as i32)
        .first().ok_or("Подсказка предмета под курсором не найдена.")?.bounds();
    let tip = imageops::crop_imm(&image, x, y, w, h).to_image();
    let regions = ocr.read(&tip, 2.0)?;
    let mut regions = regions.into_iter().filter(|region| region.confidence >= 0.79).collect::<Vec<_>>();
    regions.sort_by_key(|region| region.bounds[0][1]);
    let first = regions.first().ok_or("Не удалось прочитать название из подсказки.")?;
    let baseline = mid_y(first);
    let mut line: Vec<_> = regions.iter().filter(|region| mid_y(region).abs_diff(baseline) <= (first.bounds[2][1] - first.bounds[0][1]) / 2).collect();
    line.sort_by_key(|region| region.bounds[0][0]);
    let item = line.iter().map(|region| region.text.as_str()).collect::<Vec<_>>().join(" ");
    if item.chars().filter(|c| c.is_alphabetic()).count() < 3 {
        return Err("Подсказка не содержит имени предмета.".into());
    }
    Ok(item)
}

fn mid_y(region: &TextRegion) -> u32 {
    (region.bounds[0][1] + region.bounds[2][1]) / 2
}

fn is_offer_command(text: &str) -> bool {
    let text = menu_text(text);
    let Some(suffix) = text.strip_prefix("создатьлот") else {
        return false;
    };
    suffix.split_once('/').is_some_and(|(used, total)| {
        used.parse::<u32>().ok().zip(total.parse::<u32>().ok()).is_some_and(|(used, total)| used < total)
    })
}

fn command_boxes(regions: &[TextRegion]) -> Vec<(u32, u32, u32, u32)> {
    let mut matches = Vec::new();
    for region in regions.iter().filter(|region| region.confidence >= 0.8) {
        let [left, top] = region.bounds[0];
        let [right, bottom] = region.bounds[2];
        if is_offer_command(&region.text) {
            matches.push((left, top, right, bottom));
            continue;
        }
        let mut neighbors: Vec<_> = regions.iter().filter(|other| {
            other.confidence >= 0.8 && other.bounds[0][0] >= right
                && other.bounds[0][0] - right <= bottom - top
                && mid_y(region).abs_diff(mid_y(other)) <= (bottom - top) / 2
        }).collect();
        neighbors.sort_by_key(|other| other.bounds[0][0]);
        let mut text = region.text.clone();
        let mut edge = right;
        let mut lowest = bottom;
        let mut highest = top;
        for other in neighbors {
            if other.bounds[0][0] < edge || other.bounds[0][0] - edge > bottom - top {
                break;
            }
            text.push(' ');
            text.push_str(&other.text);
            edge = other.bounds[2][0];
            lowest = lowest.max(other.bounds[2][1]);
            highest = highest.min(other.bounds[0][1]);
        }
        if is_offer_command(&text) {
            matches.push((left, highest, edge, lowest));
        }
    }
    matches
}

pub fn offer_command(ocr: &mut OcrEngine, before: &RgbImage, opened: &RgbImage, point: (u32, u32)) -> Result<((u32, u32), Crop), String> {
    let [first, _] = menu_regions(opened.dimensions(), point);
    if let Some(command) = preset_command(&crop(before, first), &crop(opened, first), first, point, opened.dimensions()) {
        return Ok((command, first));
    }
    for bounds in menu_regions(opened.dimensions(), point) {
        let before = crop(before, bounds);
        let opened = crop(opened, bounds);
        if let Some(point) = read_menu(ocr, &before, &opened, bounds)? {
            return Ok((point, bounds));
        }
    }
    Err(MENU_MISSING.into())
}

fn pixel_changed(old: &image::Rgb<u8>, new: &image::Rgb<u8>) -> bool {
    old.0.iter().zip(new.0).any(|(&a, b)| a.abs_diff(b) > 40)
}

fn visibly_changed(before: &RgbImage, opened: &RgbImage) -> bool {
    before.pixels().zip(opened.pixels()).step_by(12)
        .filter(|(old, new)| pixel_changed(old, new)).take(12).count() == 12
}

pub fn read_menu(ocr: &mut OcrEngine, before: &RgbImage, opened: &RgbImage, (left, top, _, _): Crop) -> Result<Option<(u32, u32)>, String> {
    if !visibly_changed(before, opened) {
        return Ok(None);
    }
    let regions = ocr.read(opened, 1.5)?;
    let mut matches: Vec<_> = command_boxes(&regions).into_iter().filter_map(|(x1, y1, x2, y2)| {
        let changed = (y1..y2).flat_map(|y| (x1..x2).map(move |x| (x, y))).filter(|&(x, y)| {
            pixel_changed(before.get_pixel(x, y), opened.get_pixel(x, y))
        }).count() as u32;
        (changed * 14 > (x2 - x1) * (y2 - y1)).then_some((left + (x1 + x2) / 2, top + (y1 + y2) / 2))
    }).collect();
    matches.sort_unstable();
    matches.dedup();
    match matches.as_slice() {
        [point] => Ok(Some(*point)),
        [] => Ok(None),
        _ => Err("Найдено несколько похожих пунктов. Продажа отменена.".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draw_offer(menu: &mut RgbImage, (x, y): (u32, u32), full: bool) {
        let left = x - 111;
        let top = y - 9;
        let white = image::Rgb([210; 3]);
        for (dy, row) in OFFER_ICON.into_iter().enumerate() {
            for dx in 0..16 {
                if row & (1 << dx) != 0 {
                    menu.put_pixel(left + dx, top + dy as u32, white);
                }
            }
        }
        for j in 3..14 {
            for i in (38..99).chain(104..132).chain(137..162) {
                let lit = match i {
                    137..145 => !(139..143).contains(&i) || j == 3 || j == 13,
                    153..161 if full => !(155..159).contains(&i) || j == 3 || j == 13,
                    153..161 => i == 158 || i == 159 || j == 9 || j == 10,
                    _ => j % 2 == 1,
                };
                if lit {
                    menu.put_pixel(left + i, top + j, white);
                }
            }
        }
    }

    #[test]
    fn clicks_a_preset_relative_to_the_cursor_and_flips_near_the_edges() {
        let size = (2560, 1440);
        for (point, expected) in [
            ((2149, 888), (2287, 975)),
            ((549, 888), (687, 948)),
            ((2500, 888), (2394, 975)),
            ((549, 1400), (687, 1209)),
            ((2500, 1400), (2394, 1209)),
        ] {
            let [bounds, _] = menu_regions(size, point);
            let before = RgbImage::new(bounds.2, bounds.3);
            let mut opened = before.clone();
            draw_offer(&mut opened, (expected.0 - bounds.0, expected.1 - bounds.1), false);
            assert_eq!(preset_command(&before, &opened, bounds, point, size), Some(expected));
        }
    }

    #[test]
    fn never_clicks_an_unchanged_disabled_full_or_ambiguous_row() {
        let size = (2560, 1440);
        let point = (2149, 888);
        let [bounds, _] = menu_regions(size, point);
        let before = RgbImage::new(bounds.2, bounds.3);
        let mut opened = before.clone();
        let target = (156, 105);
        let find = |old: &RgbImage, new: &RgbImage| preset_command(old, new, bounds, point, size);
        draw_offer(&mut opened, target, true);
        assert_eq!(find(&before, &opened), None);
        opened = before.clone();
        draw_offer(&mut opened, target, false);
        let disabled = RgbImage::from_fn(290, 300, |x, y| image::Rgb(opened.get_pixel(x, y).0.map(|v| v / 3)));
        assert_eq!(find(&before, &disabled), None);
        assert_eq!(find(&opened, &opened), None);
        let mut old = opened.clone();
        for x in 0..250 {
            old.put_pixel(x, 0, image::Rgb([255; 3]));
        }
        assert_eq!(find(&old, &opened), None);
        draw_offer(&mut opened, (156, 78), false);
        assert_eq!(find(&before, &opened), None);
    }

    #[test]
    fn matches_hot_rod_short_and_localized_names_without_matching_other_drinks() {
        assert!(same_item_name("Hot Rod", "Банка энергетика «Горячий Электрод»"));
        assert!(same_item_name("НОТ Rod", "Can of Hot Rod energy drink"));
        assert!(same_item_name("Водный фильтр", "Водный  фильтр"));
        assert!(!same_item_name("Hot Rod", "Банка энергетика Max Energy"));
        assert!(!same_item_name("Электрод", "Банка энергетика «Горячий Электрод»"));
        assert!(!same_item_name("Hot Rod", "Пустая банка Hot Rod"));
    }

    #[test]
    fn finds_only_the_exact_listing_action() {
        let region = |text: &str, x: u32, y: u32, width: u32| TextRegion {
            text: text.into(), confidence: 0.94,
            bounds: [[x, y], [x + width, y], [x + width, y + 18], [x, y + 18]],
        };
        let regions = [
            region("Поиск по предмету", 10, 0, 180),
            region("Создать", 10, 28, 85),
            region("лот 0/4", 105, 28, 110),
            region("Добавить в избранное", 10, 54, 220),
            region("Не размещать лот", 10, 80, 190),
        ];
        assert_eq!(command_boxes(&regions), vec![(10, 28, 215, 46)]);
        assert!(is_offer_command("СОЗДАТЬ ЛОТ 0/4"));
        assert!(!is_offer_command("СОЗДАТЬ ЛОТ 4/4"));
        assert!(!is_offer_command("СОЗДАТЬ ЛОТ"));
        assert!(!is_offer_command("РАЗМЕСТИТЬ ЛОТ"));
    }

    #[test]
    fn looks_below_and_to_the_right_first_and_flips_at_screen_edges() {
        let [(x, y, w, h), _] = menu_regions((2560, 1440), (2149, 888));
        assert!(x <= 2276 && 2276 < x + w && y <= 975 && 975 < y + h);
        let [(x, y, w, h), _] = menu_regions((1920, 1080), (1890, 1038));
        assert!(x < 1890 && y < 1038 && x + w <= 1920 && y + h <= 1080);
    }
}
