#[cfg(windows)]
mod windows;
mod context;
mod price_field;

use std::path::{Path, PathBuf};

use dact_native::ocr::OcrEngine;
use image::{imageops, RgbImage};

const BASE_W: u32 = 2560;
const BASE_H: u32 = 1440;

#[derive(Clone, Copy)]
struct Area(u32, u32, u32, u32);

impl Area {
    fn at(self, width: u32, height: u32) -> (u32, u32, u32, u32) {
        let Self(x, y, w, h) = self;
        let left = x * width / BASE_W;
        let top = y * height / BASE_H;
        (left, top, (x + w) * width / BASE_W - left, (y + h) * height / BASE_H - top)
    }

    fn crop(self, frame: &RgbImage) -> RgbImage {
        let (x, y, w, h) = self.at(frame.width(), frame.height());
        imageops::crop_imm(frame, x, y, w, h).to_image()
    }
}

const TITLE: Area = Area(4, 150, 200, 27);
const ITEM: Area = Area(919, 547, 590, 39);
const QUANTITY: Area = Area(1498, 563, 83, 41);
const MINIMUM: Area = Area(1418, 288, 159, 27);
const MINIMUM_PADDED: Area = Area(1395, 288, 182, 27);
const MINIMUM_WIDE: Area = Area(1340, 288, 237, 27);
const MINIMUM_LINK: Area = Area(1538, 294, 12, 16);
const RUB_INPUT: Area = Area(942, 714, 512, 43);
const PRICE_TEXT: Area = Area(945, 720, 506, 32);
const RUB_ICON: Area = Area(1456, 716, 39, 37);
const RUB_ICON_TIGHT: Area = Area(1461, 720, 32, 32);
const OTHER_INPUTS: [Area; 2] = [Area(942, 780, 512, 43), Area(942, 845, 512, 43)];
const SUBMIT: Area = Area(1103, 1336, 305, 44);

fn supported_dimensions(width: u32, height: u32) -> bool {
    (1280..=7680).contains(&width) && width * 9 == height.saturating_mul(16)
}

fn normalized(text: &str) -> String {
    text.chars().filter(|c| !c.is_whitespace()).flat_map(char::to_lowercase)
        .map(|c| if c == 'ё' { 'е' } else { c }).collect()
}

fn ruble_symbol(text: &str) -> bool {
    matches!(text, "₽" | "Р" | "р" | "P" | "p")
}

fn digits(text: &str) -> Option<u32> {
    let text = text.trim();
    let parts: Vec<_> = text.split_whitespace().collect();
    if parts.is_empty() || parts.iter().any(|part| !part.bytes().all(|b| b.is_ascii_digit())) {
        return None;
    }
    if parts.len() > 1 && (parts[0].len() > 3 || parts[1..].iter().any(|part| part.len() != 3)) {
        return None;
    }
    parts.concat().parse().ok()
}

fn minimum_rubles(text: &str) -> Option<u32> {
    let text = text.trim();
    let currency = text.chars().last()?;
    if !ruble_symbol(currency.encode_utf8(&mut [0; 4])) {
        return None;
    }
    let value = text[..text.len() - currency.len_utf8()].trim();
    let prefix_end = value.find(|c: char| c.is_ascii_digit())?;
    if !matches!(normalized(value[..prefix_end].trim_end_matches([' ', '.'])).as_str(), "мин" | "min") {
        return None;
    }
    let amount = digits(&value[prefix_end..])?;
    (amount > 0).then_some(amount)
}

fn price_for(minimum: u32) -> Result<u32, String> {
    minimum.checked_sub(1).filter(|&amount| amount > 0)
        .ok_or_else(|| "Цена лота должна быть больше 0 ₽. Лот не размещён.".into())
}

fn short_line(ocr: &mut OcrEngine, image: &RgbImage, area: Area) -> Result<String, String> {
    let (value, confidence) = ocr.read_line(&area.crop(image))?;
    Ok(if confidence >= 0.72 { value.trim().to_owned() } else { String::new() })
}

fn field(ocr: &mut OcrEngine, image: &RgbImage, area: Area) -> Result<String, String> {
    let mut regions = ocr.read(&area.crop(image), 2.0)?;
    regions.retain(|region| region.confidence >= 0.72);
    regions.sort_by_key(|region| region.bounds[0][0]);
    Ok(regions.into_iter().map(|region| region.text).collect::<Vec<_>>().join(" "))
}

#[derive(Debug, PartialEq, Eq)]
struct Offer {
    item: String,
    minimum: u32,
}

fn read_selected_item(ocr: &mut OcrEngine, image: &RgbImage) -> Result<String, String> {
    if !supported_dimensions(image.width(), image.height()) {
        return Err("Откройте Tarkov в формате 16:9 с разрешением от 1280×720.".into());
    }
    if normalized(&short_line(ocr, image, TITLE)?) != "выставлениелотов" {
        return Err("Откройте окно «Выставление лотов» в расположении как на скриншоте.".into());
    }
    let name = field(ocr, image, ITEM)?;
    if name.chars().filter(|c| c.is_alphanumeric()).count() < 4 {
        return Err("Название выбранного предмета должно быть видно.".into());
    }
    let quantity = normalized(&short_line(ocr, image, QUANTITY)?);
    if !matches!(quantity.as_str(), "x1" | "х1" | "×1") {
        return Err("Выберите ровно один предмет. Отключите «Автовыбор похожих» в игре, если выбрано несколько.".into());
    }
    Ok(name)
}

fn read_minimum(ocr: &mut OcrEngine, image: &RgbImage) -> Result<Option<u32>, String> {
    for area in [MINIMUM, MINIMUM_PADDED, MINIMUM_WIDE] {
        if let Some(minimum) = minimum_rubles(&short_line(ocr, image, area)?) {
            return Ok(Some(minimum));
        }
    }
    Ok(None)
}

fn read_offer(ocr: &mut OcrEngine, image: &RgbImage) -> Result<Offer, String> {
    let item = read_selected_item(ocr, image)?;
    let minimum = read_minimum(ocr, image)?.ok_or("Не удалось распознать строку «МИН.» с ценой в рублях.")?;
    Ok(Offer { item, minimum })
}

fn read_requirements(ocr: &mut OcrEngine, image: &RgbImage) -> Result<(), String> {
    let (symbol, confidence) = ocr.read_line(&RUB_ICON.crop(image))?;
    let (tight_symbol, tight_confidence) = ocr.read_line(&RUB_ICON_TIGHT.crop(image))?;
    if !((confidence >= 0.58 && ruble_symbol(symbol.trim()))
        || (tight_confidence >= 0.58 && ruble_symbol(tight_symbol.trim()))
        || ruble_symbol(&field(ocr, image, RUB_ICON)?)) {
        return Err("Поле суммы в рублях не распознано.".into());
    }
    for area in OTHER_INPUTS {
        let amount = normalized(&field(ocr, image, area)?);
        let empty_placeholder = amount.is_empty() && normalized(&short_line(ocr, image, area)?) == "введитесумму";
        if !matches!(amount.as_str(), "введитесумму" | "0") && !empty_placeholder {
            return Err("Очистите поля долларов и евро перед размещением лота.".into());
        }
    }
    Ok(())
}

fn assets() -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|error| error.to_string())?;
    let packaged = exe.parent().ok_or("Нет папки программы.")?.join("_internal/native");
    if packaged.is_dir() {
        return Ok(packaged);
    }
    Ok(Path::new(env!("CARGO_MANIFEST_DIR")).join("models"))
}

fn submit_visible(ocr: &mut OcrEngine, image: &RgbImage) -> Result<bool, String> {
    let (text, confidence) = ocr.read_line(&SUBMIT.crop(image))?;
    Ok(confidence >= 0.65 && context::menu_text(&text) == "разместитьлот")
}

fn run() -> Result<(), String> {
    let mut arguments = std::env::args_os().skip(1);
    let mode = arguments.next();
    if mode.as_deref().is_some_and(|arg| arg == "--once") {
        let mut coordinate = || arguments.next().and_then(|value| value.to_str()?.parse::<i32>().ok()).ok_or("Не получены координаты курсора.");
        let point = (coordinate()?, coordinate()?);
        #[cfg(windows)]
        return windows::sell_once(point);
        #[cfg(not(windows))]
        return Err("Автовыставление доступно в Windows.".into());
    }
    if mode.as_deref().is_some_and(|arg| arg == "--inspect-hover") {
        let tooltip = arguments.next().ok_or("Нужен скриншот с подсказкой.")?;
        let menu = arguments.next().ok_or("Нужен скриншот с контекстным меню.")?;
        let mut coordinate = || arguments.next().and_then(|value| value.to_str()?.parse::<u32>().ok()).ok_or("Укажите X и Y курсора.");
        let point = (coordinate()?, coordinate()?);
        let before = image::open(tooltip).map_err(|error| error.to_string())?.into_rgb8();
        let opened = image::open(menu).map_err(|error| error.to_string())?.into_rgb8();
        if !supported_dimensions(before.width(), before.height()) || before.dimensions() != opened.dimensions()
            || point.0 >= before.width() || point.1 >= before.height() {
            return Err("Размеры кадров или координаты курсора не совпадают.".into());
        }
        let mut ocr = OcrEngine::open(&assets()?)?;
        let item = context::hovered_item(&mut ocr, &before, point)?;
        let started = std::time::Instant::now();
        let ((x, y), (_, _, width, height)) = context::offer_command(&mut ocr, &before, &opened, point)?;
        println!("{item} · пункт выставления лота ({x}, {y}) · область {width}×{height} · {} мс", started.elapsed().as_millis());
        return Ok(());
    }
    if mode.as_deref().is_some_and(|arg| arg == "--inspect") {
        let file = arguments.next().ok_or("Укажите PNG с открытым окном выставления лота.")?;
        let image = image::open(file).map_err(|error| error.to_string())?.into_rgb8();
        let mut ocr = OcrEngine::open(&assets()?)?;
        let offer = read_offer(&mut ocr, &image)?;
        read_requirements(&mut ocr, &image)?;
        if !submit_visible(&mut ocr, &image)? {
            return Err("Кнопка «Разместить лот» не распознана.".into());
        }
        println!("{} · минимум {} ₽ · цена лота {} ₽", offer.item, offer.minimum, price_for(offer.minimum)?);
        return Ok(());
    }
    let quote = mode.as_deref().is_some_and(|arg| arg == "--quote");
    let hover = mode.as_deref().is_some_and(|arg| arg == "--hover");
    let hotkey = mode.as_deref().is_some_and(|arg| arg == "--hotkey");
    if mode.is_some() && !quote && !hover && !hotkey {
        return Err("Использование: tarkov-flea.exe [--quote | --hotkey | --inspect СКРИНШОТ.png]".into());
    }
    #[cfg(windows)]
    return if hotkey { windows::listen() } else { windows::hover_once(quote) };
    #[cfg(not(windows))]
    Err("Автовыставление доступно в Windows.".into())
}

fn main() {
    if let Err(error) = run() {
        eprintln!("{error}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_only_a_positive_ruble_minimum_with_valid_digit_groups() {
        assert_eq!(minimum_rubles("МИН. 29 000 ₽"), Some(29_000));
        assert_eq!(minimum_rubles("МИН.29000Р"), Some(29_000));
        assert_eq!(minimum_rubles("MIN. 1 ₽"), Some(1));
        for invalid in ["СРЕДН. 29000 ₽", "МИН. 29 000 $", "МИН. 29 000 €", "МИН. 29 00 ₽", "МИН. 0 ₽", "МИН. 29000", "МИН. 2g000 ₽"] {
            assert_eq!(minimum_rubles(invalid), None, "{invalid}");
        }
        assert_eq!(digits("29 000"), Some(29_000));
        assert_eq!(digits("Введите сумму"), None);
    }

    #[test]
    fn prices_one_ruble_below_the_minimum() {
        assert_eq!(price_for(27_000), Ok(26_999));
        assert_eq!(price_for(29_009), Ok(29_008));
        assert_eq!(price_for(9), Ok(8));
        assert!(price_for(1).is_err());
        assert!(price_for(0).is_err());
    }
}
