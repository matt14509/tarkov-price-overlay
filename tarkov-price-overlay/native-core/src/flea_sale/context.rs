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

pub fn hover_bounds((width, height): (u32, u32), point: (u32, u32)) -> Crop {
    nearby((width, height), point, 660, 185)
}

pub fn hovered_item_in_crop(
    ocr: &mut OcrEngine,
    image: &RgbImage,
    (left, top, _, _): Crop,
    point: (u32, u32),
    frame_height: u32,
) -> Result<String, String> {
    let bgr: Vec<u8> = image.pixels().flat_map(|pixel| [pixel[2], pixel[1], pixel[0]]).collect();
    let panel = tooltip::Image::from_bgr(&bgr, image.width() as usize, image.height() as usize, 3, false);
    let (x, y, w, h) = panel.find_near(frame_height as i32, (point.0 - left) as i32, (point.1 - top) as i32)
        .first().ok_or("Подсказка предмета под курсором не найдена.")?.bounds();
    let tip = imageops::crop_imm(image, x, y, w, h).to_image();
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

pub fn hovered_item(ocr: &mut OcrEngine, frame: &RgbImage, point: (u32, u32)) -> Result<String, String> {
    let bounds = hover_bounds(frame.dimensions(), point);
    let image = crop(frame, bounds);
    hovered_item_in_crop(ocr, &image, bounds, point, frame.height())
}

fn mid_y(region: &TextRegion) -> u32 {
    (region.bounds[0][1] + region.bounds[2][1]) / 2
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuAction {
    CreateLot,
    SearchItem,
}

impl MenuAction {
    fn matches(self, text: &str) -> bool {
        match self {
            Self::CreateLot => is_offer_command(text),
            Self::SearchItem => menu_text(text).trim_end_matches(['.', '…']) == "поискпопредмету",
        }
    }

    pub fn missing(self) -> &'static str {
        match self {
            Self::CreateLot => MENU_MISSING,
            Self::SearchItem => "В контекстном меню не найден пункт «Поиск по предмету».",
        }
    }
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

fn command_boxes(regions: &[TextRegion], action: MenuAction) -> Vec<(u32, u32, u32, u32)> {
    let mut matches = Vec::new();
    for region in regions.iter().filter(|region| region.confidence >= 0.8) {
        let [left, top] = region.bounds[0];
        let [right, bottom] = region.bounds[2];
        if action.matches(&region.text) {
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
            if action.matches(&text) {
                matches.push((left, highest, edge, lowest));
                break;
            }
        }
    }
    matches
}

pub fn offer_command(ocr: &mut OcrEngine, before: &RgbImage, opened: &RgbImage, point: (u32, u32)) -> Result<((u32, u32), Crop), String> {
    for bounds in menu_regions(opened.dimensions(), point) {
        let before = crop(before, bounds);
        let opened = crop(opened, bounds);
        if let Some(point) = read_menu(ocr, &before, &opened, bounds, MenuAction::CreateLot)? {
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

pub fn verify_menu_row(
    ocr: &mut OcrEngine,
    before: &RgbImage,
    current: &RgbImage,
    (left, top, width, height): Crop,
    command: (u32, u32),
    action: MenuAction,
) -> Result<bool, String> {
    if command.1 < top {
        return Ok(false);
    }
    let rel_y = command.1 - top;
    let y0 = rel_y.saturating_sub(22);
    let y1 = height.min(rel_y + 22);
    if y1 <= y0 || width == 0 {
        return Ok(false);
    }
    let row = (0, y0, width, y1 - y0);
    let before_row = crop(before, row);
    let current_row = crop(current, row);
    Ok(read_menu(ocr, &before_row, &current_row, (left, top + y0, width, y1 - y0), action)?
        .is_some_and(|pt| pt.0.abs_diff(command.0) <= 8 && pt.1.abs_diff(command.1) <= 8))
}

pub fn read_menu(ocr: &mut OcrEngine, before: &RgbImage, opened: &RgbImage, (left, top, _, _): Crop, action: MenuAction) -> Result<Option<(u32, u32)>, String> {
    if !visibly_changed(before, opened) {
        return Ok(None);
    }
    let regions = ocr.read(opened, 1.5)?;
    let mut matches: Vec<_> = command_boxes(&regions, action).into_iter().filter_map(|(x1, y1, x2, y2)| {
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

    #[test]
    fn reads_item_name_from_hover_fixture() {
        let Some(path) = std::env::var_os("FLEA_HOVER_SHOT") else { return };
        let frame = image::open(path).unwrap().into_rgb8();
        let mut ocr = OcrEngine::open(&super::super::assets().unwrap()).unwrap();
        let name = hovered_item(&mut ocr, &frame, (1360, 108)).unwrap();
        assert!(same_item_name(&name, "Масло для бороды Deadlyslob's"), "{name:?}");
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
            region("Осмотреть", 10, 0, 140),
            region("Создать", 10, 28, 85),
            region("лот 0/4", 105, 28, 110),
            region("Добавить в избранное", 10, 54, 220),
            region("Не размещать лот", 10, 80, 190),
            region("Поиск по", 10, 108, 90),
            region("предмету", 108, 108, 100),
            region("Связанный поиск", 10, 136, 180),
            region("Поиск необходимых предметов", 10, 164, 240),
        ];
        assert_eq!(command_boxes(&regions, MenuAction::CreateLot), vec![(10, 28, 215, 46)]);
        assert_eq!(command_boxes(&regions, MenuAction::SearchItem), vec![(10, 108, 208, 126)]);
        assert!(MenuAction::SearchItem.matches("Поиск по предмету"));
        assert!(!MenuAction::SearchItem.matches("Связанный поиск"));
        assert!(!MenuAction::SearchItem.matches("Поиск необходимых предметов"));
        assert!(is_offer_command("СОЗДАТЬ ЛОТ 0/4"));
        assert!(!is_offer_command("СОЗДАТЬ ЛОТ 4/4"));
        assert!(!is_offer_command("СОЗДАТЬ ЛОТ"));
        assert!(!is_offer_command("РАЗМЕСТИТЬ ЛОТ"));
        assert!(!is_offer_command("Осмотреть"));
    }

    #[test]
    fn looks_below_and_to_the_right_first_and_flips_at_screen_edges() {
        let [(x, y, w, h), _] = menu_regions((2560, 1440), (2149, 888));
        assert!(x <= 2276 && 2276 < x + w && y <= 975 && 975 < y + h);
        let [(x, y, w, h), _] = menu_regions((1920, 1080), (1890, 1038));
        assert!(x < 1890 && y < 1038 && x + w <= 1920 && y + h <= 1080);
    }
}
