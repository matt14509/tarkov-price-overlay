#[cfg(windows)]
mod windows;
mod context;
mod dialog;
mod market;
mod price_field;

use std::path::{Path, PathBuf};

use dact_native::ocr::OcrEngine;
use image::{imageops, RgbImage};

const BASE_W: u32 = 2560;
const BASE_H: u32 = 1440;
const DEFAULT_PRICE_GAP: u8 = 20;
const FRAME_SIZE_ERROR: &str = "Откройте Tarkov в формате 16:9 с разрешением от 1280×720.";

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

const CLOSE: Area = Area(1556, 150, 42, 26);
const ITEM: Area = Area(919, 524, 590, 62);
const ITEM_LAST_LINE: Area = Area(919, 547, 590, 39);
const QUANTITY: Area = Area(1528, 560, 67, 48);
const QUANTITY_WIDE: Area = Area(1470, 560, 111, 48);
const UNIT_LABEL: Area = Area(921, 678, 165, 23);
const PRICE_FOR_ALL: Area = Area(932, 1088, 18, 18);
const SELECTION_FIELDS: [Area; 5] = [ITEM, QUANTITY, QUANTITY_WIDE, UNIT_LABEL, PRICE_FOR_ALL];
const RUB_INPUT: Area = Area(942, 714, 512, 43);
const PRICE_TEXT: Area = Area(945, 720, 506, 32);
const RUB_ICON: Area = Area(1456, 716, 39, 37);
const RUB_ICON_TIGHT: Area = Area(1469, 722, 30, 25);
const RUB_GLYPH: Area = Area(1475, 724, 19, 22);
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

fn parse_price_gap(value: &std::ffi::OsStr) -> Result<u8, String> {
    value.to_str().and_then(|text| text.parse::<u8>().ok()).filter(|&value| value <= 100)
        .ok_or_else(|| "Порог разницы цены должен быть от 0 до 100%.".into())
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

pub(crate) fn item_field_scaled(ocr: &mut OcrEngine, image: &RgbImage, area: Area, scale: f32) -> Result<String, String> {
    let mut regions = ocr.read(&area.crop(image), scale)?;
    regions.retain(|region| region.confidence >= 0.55);
    regions.sort_by_key(|region| region.bounds[0][0]);
    Ok(regions.into_iter().map(|region| region.text).collect::<Vec<_>>().join(" "))
}

#[derive(Debug, PartialEq, Eq)]
struct SelectedItem {
    name: String,
    quantity: u32,
}

impl SelectedItem {
    fn verify(&self, current: &Self) -> Result<(), String> {
        if !market::same_name(&self.name, &current.name) {
            return Err("Выбранный предмет изменился. Лот не размещён.".into());
        }
        if self.quantity != current.quantity {
            return Err("Количество предметов изменилось. Лот не размещён.".into());
        }
        Ok(())
    }

    fn summary(&self, price: u32) -> String {
        if self.quantity == 1 {
            format!("{} · {price} ₽", self.name)
        } else {
            format!("{} ×{} · {price} ₽ за штуку", self.name, self.quantity)
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
struct Offer {
    item: SelectedItem,
    prices: market::MarketPrices,
}

fn selected_quantity(text: &str) -> Option<u32> {
    let text = text.trim().strip_prefix(['x', 'X', 'х', 'Х', '×'])?.trim();
    if text.starts_with('0') {
        return None;
    }
    digits(text).filter(|&count| count > 0)
}

fn validate_batch(price_for_all: bool, label: &str) -> Result<(), String> {
    if price_for_all {
        return Err("Нужна цена за штуку. Снимите галочку «Требовать за все выкладываемые предметы».".into());
    }
    if !matches!(normalized(label).as_str(), "(заодинпредмет)" | "заодинпредмет") {
        return Err("Не удалось подтвердить цену за штуку. Лот не размещён.".into());
    }
    Ok(())
}

fn read_item_name(ocr: &mut OcrEngine, image: &RgbImage) -> Result<String, String> {
    // The last line stays in place. A wrapped name extends upwards.
    let upper = Area(919, 534, 590, 14).crop(image);
    if upper.pixels().filter(|p| p.0.iter().all(|&channel| channel > 175)).count() >= 8 {
        let scale = if image.width() < 1920 { 3.0 } else { 2.0 };
        let lines = market::text_lines(ocr.read(&ITEM.crop(image), scale)?, 0.55);
        if lines.len() != 2 {
            return Err("Не удалось прочитать обе строки названия предмета.".into());
        }
        return Ok(format!("{} {}", lines[0].0, lines[1].0));
    }
    let name = short_line(ocr, image, ITEM_LAST_LINE)?;
    if name.is_empty() {
        return item_field_scaled(ocr, image, ITEM_LAST_LINE, 2.0);
    }
    Ok(name)
}

fn read_selected_item(ocr: &mut OcrEngine, image: &RgbImage) -> Result<SelectedItem, String> {
    let name = read_item_name(ocr, image)?;
    if name.chars().filter(|c| c.is_alphanumeric()).count() < 4 {
        return Err("Название выбранного предмета должно быть видно.".into());
    }
    let mut quantity = selected_quantity(&short_line(ocr, image, QUANTITY)?);
    if quantity.is_none() {
        quantity = selected_quantity(&short_line(ocr, image, QUANTITY_WIDE)?);
    }
    if quantity.is_none() {
        quantity = selected_quantity(&field(ocr, image, QUANTITY_WIDE)?);
    }
    let quantity = quantity.ok_or("Не удалось прочитать количество предметов в лоте.")?;
    if quantity > 1 {
        let price_for_all = dialog::checkmark(&PRICE_FOR_ALL.crop(image));
        validate_batch(price_for_all, &short_line(ocr, image, UNIT_LABEL)?)?;
    }
    Ok(SelectedItem { name, quantity })
}

fn read_requirements(ocr: &mut OcrEngine, image: &RgbImage) -> Result<(), String> {
    let mut rubles = false;
    for (area, threshold) in [(RUB_ICON_TIGHT, 0.58), (RUB_GLYPH, 0.62), (RUB_ICON, 0.58)] {
        let (symbol, confidence) = ocr.read_line(&area.crop(image))?;
        if confidence >= threshold && ruble_symbol(symbol.trim()) {
            rubles = true;
            break;
        }
    }
    if !rubles && !ruble_symbol(&field(ocr, image, RUB_ICON)?) {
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
    let packaged = exe.parent().ok_or("Нет папки программы.")?.join("native");
    if packaged.is_dir() {
        return Ok(packaged);
    }
    Ok(Path::new(env!("CARGO_MANIFEST_DIR")).join("models"))
}

fn run() -> Result<(), String> {
    let mut arguments = std::env::args_os().skip(1);
    let mode = arguments.next();
    if mode.as_deref().is_some_and(|arg| arg == "--once") {
        let mut coordinate = || arguments.next().and_then(|value| value.to_str()?.parse::<i32>().ok()).ok_or("Не получены координаты курсора.");
        let point = (coordinate()?, coordinate()?);
        let gap = arguments.next().map(|value| parse_price_gap(&value)).transpose()?.unwrap_or(DEFAULT_PRICE_GAP);
        #[cfg(windows)]
        return windows::sell_once(point, gap);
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
    if mode.as_deref().is_some_and(|arg| arg == "--inspect-market") {
        let file = arguments.next().ok_or("Укажите снимок таблицы барахолки.")?;
        let item = arguments.next().ok_or("Укажите полное имя предмета.")?;
        let frame = image::open(file).map_err(|error| error.to_string())?.into_rgb8();
        if !supported_dimensions(frame.width(), frame.height()) {
            return Err(FRAME_SIZE_ERROR.into());
        }
        let mut ocr = OcrEngine::open(&assets()?)?;
        let prices = market::live_prices(&mut ocr, &frame, &item.to_string_lossy())?
            .ok_or("Действующее предложение в рублях не подтверждено.")?;
        println!("Минимум {} ₽ · второй {:?} ₽ · цена выставления {} ₽", prices.first, prices.second, prices.listing_price(DEFAULT_PRICE_GAP)?);
        return Ok(());
    }
    if mode.as_deref().is_some_and(|arg| arg == "--inspect") {
        let file = arguments.next().ok_or("Укажите PNG с открытым окном выставления лота.")?;
        let image = image::open(file).map_err(|error| error.to_string())?.into_rgb8();
        if !supported_dimensions(image.width(), image.height()) {
            return Err(FRAME_SIZE_ERROR.into());
        }
        if !dialog::is_open(&CLOSE.crop(&image)) {
            return Err(dialog::NOT_FOUND.into());
        }
        let mut ocr = OcrEngine::open(&assets()?)?;
        let item = read_selected_item(&mut ocr, &image)?;
        read_requirements(&mut ocr, &image)?;
        if !dialog::submit_visible(&mut ocr, &image)? {
            return Err("Кнопка «Разместить лот» не распознана.".into());
        }
        println!("Выбран предмет {} · количество {}. Для цены используйте --inspect-market.", item.name, item.quantity);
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

pub(crate) fn append_log(message: &str) {
    let Some(base) = std::env::var_os("LOCALAPPDATA") else {
        return;
    };
    let dir = PathBuf::from(base).join("TarkovPriceOverlay");
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    let path = dir.join("flea-sale.log");
    if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        use std::io::Write;
        let stamp = chrono::Local::now().format("%Y-%m-%d %H:%M:%S");
        let _ = writeln!(file, "[{stamp}] {message}");
    }
}

fn main() {
    match run() {
        Ok(()) => append_log("OK"),
        Err(error) => {
            append_log(&format!("ERR: {error}"));
            eprintln!("{error}");
            std::process::exit(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_only_explicit_positive_item_counts() {
        for (label, count) in [("x1", 1), ("Х 2", 2), ("х3", 3), ("×12", 12), ("X 1 500", 1500)] {
            assert_eq!(selected_quantity(label), Some(count));
        }
        for label in ["", "3", "x", "х0", "x03", "×-3", "x3 ₽", "x1 2", "x3ci", "x4294967296"] {
            assert_eq!(selected_quantity(label), None, "{label}");
        }
    }

    #[test]
    fn only_accepts_batches_priced_per_item() {
        let unit = "(за один предмет)";
        assert!(validate_batch(false, unit).is_ok());
        assert!(validate_batch(false, "За один предмет").is_ok());
        assert!(validate_batch(true, unit).is_err());
        for label in ["", "(за все предметы)", "цена лота"] {
            assert!(validate_batch(false, label).is_err());
        }
    }

    #[test]
    fn preserves_the_per_item_price_and_rejects_changed_selection() {
        let selection = SelectedItem { name: "Водный фильтр".into(), quantity: 3 };
        let price = price_for(25_677).unwrap();
        assert_eq!(selection.summary(price), "Водный фильтр ×3 · 25676 ₽ за штуку");
        assert!(selection.verify(&selection).is_ok());
        assert!(selection.verify(&SelectedItem { name: selection.name.clone(), quantity: 2 }).is_err());
        assert!(selection.verify(&SelectedItem { name: "Другой предмет".into(), quantity: 3 }).is_err());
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
