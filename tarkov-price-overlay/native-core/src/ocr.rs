use std::path::Path;
use std::sync::LazyLock;

use image::{imageops, Rgb, RgbImage};
use ort::session::Session;
use ort::value::Tensor;
use regex::{Regex, RegexSet};
use serde::Serialize;

const DETECTOR: &str = "ch_PP-OCRv5_det_mobile.onnx";
const RECOGNIZER: &str = "eslav_PP-OCRv5_rec_mobile.onnx";
const LINE_HEIGHT: u32 = 48;
const DETECTOR_LIMIT: f32 = 1280.0;
const TEXT_THRESHOLD: f32 = 0.30;

static TRADE_STATUS: LazyLock<RegexSet> = LazyLock::new(|| RegexSet::new([r"^\d[\d,.\s]*\s*[₽$€]$", r"^[₽$€]\s*\d", r"^#+\s*[₽$€]?", r"^[P₽$€]\s?\d[\d,.\s]{2,}\d$", r"(?i)The trader", r"Пусто|Недостаточ", r"구매할 수 없|판매할 수 없|거래\s*불가|취급하지\s*않", r"(?i)^\s*(SPACE|TRADE)\s*$", r"^\s*거래하기\s*$"]).expect("valid trade status patterns"));
static NOSPACE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^\s*(?:공간\s*[이가]?\s*부족|not\s*enough\s*(?:free\s*)?space|no\s*(?:free\s*)?space|insufficient\s*space|no\s*room|недостаточно\s*(?:свободного\s*)?места|не\s*хватает\s*места|нет\s*места|空间不足|沒有足夠空間|没有足够空间|空间不够|背包已[满滿])\s*").expect("valid inventory banner pattern"));
static CLIPPED_NOSPACE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^(места\s*)[(\[（{<]").expect("valid clipped banner pattern"));

pub struct OcrEngine {
    detector: Session,
    recognizer: Session,
    alphabet: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Bounds {
    left: u32,
    top: u32,
    right: u32,
    bottom: u32,
}

#[derive(Debug, Serialize)]
pub struct TextRegion {
    pub bounds: [[u32; 2]; 4],
    pub text: String,
    pub confidence: f32,
}

impl OcrEngine {
    pub fn open(directory: &Path) -> Result<Self, String> {
        #[cfg(windows)]
        let runtime = "onnxruntime.dll";
        #[cfg(target_os = "linux")]
        let runtime = "libonnxruntime.so";
        #[cfg(target_os = "macos")]
        let runtime = "libonnxruntime.dylib";
        ort::init_from(directory.join(runtime)).map_err(|error| error.to_string())?.commit();
        let detector = load_session(&directory.join(DETECTOR))?;
        let recognizer = load_session(&directory.join(RECOGNIZER))?;
        let dictionary = recognizer.metadata().map_err(|error| error.to_string())?.custom("character").ok_or("OCR model has no character dictionary")?;
        // PaddleOCR appends a space after the characters stored in model metadata.
        let alphabet = dictionary.lines().chain(std::iter::once(" ")).map(str::to_owned).collect();
        Ok(Self { detector, recognizer, alphabet })
    }

    pub fn read(&mut self, image: &RgbImage, scale: f32) -> Result<Vec<TextRegion>, String> {
        self.read_filtered(image, scale, |_| true)
    }

    pub fn read_filtered(&mut self, image: &RgbImage, scale: f32, keep: impl Fn([u32; 4]) -> bool) -> Result<Vec<TextRegion>, String> {
        if image.width() == 0 || image.height() == 0 {
            return Ok(Vec::new());
        }
        let boxes = self.detect(image, scale)?;
        self.recognize_boxes(image, boxes.into_iter().filter(|bounds| keep([bounds.left, bounds.top, bounds.right, bounds.bottom])))
    }

    fn recognize_boxes(&mut self, image: &RgbImage, boxes: impl IntoIterator<Item = Bounds>) -> Result<Vec<TextRegion>, String> {
        let mut results = Vec::new();
        for bounds in boxes {
            let crop = imageops::crop_imm(image, bounds.left, bounds.top, bounds.right - bounds.left, bounds.bottom - bounds.top).to_image();
            let (text, confidence) = self.read_line(&crop)?;
            if !text.trim().is_empty() && confidence >= 0.35 {
                results.push(TextRegion { bounds: [[bounds.left, bounds.top], [bounds.right, bounds.top], [bounds.right, bounds.bottom], [bounds.left, bounds.bottom]], text, confidence });
            }
        }
        Ok(results)
    }

    pub fn read_tooltip(&mut self, image: &RgbImage, scale: f32) -> Result<Vec<TextRegion>, String> {
        if image.width() == 0 || image.height() == 0 {
            return Ok(Vec::new());
        }
        let boxes = self.detect(image, scale)?;
        // The old path recognized all text and then discarded text outside the
        // tooltip background. Classify the boxes first, keeping the fallback
        // for images where no likely tooltip text can actually be recognized.
        let (likely, other): (Vec<_>, Vec<_>) = boxes.into_iter().partition(|bounds| {
            tooltip_background(image, [[bounds.left, bounds.top], [bounds.right, bounds.top], [bounds.right, bounds.bottom], [bounds.left, bounds.bottom]])
        });
        let results = self.recognize_boxes(image, likely)?;
        if results.is_empty() {
            self.recognize_boxes(image, other)
        } else {
            Ok(results)
        }
    }

    pub fn read_exfil(&mut self, image: &RgbImage) -> Result<Vec<TextRegion>, String> {
        let (width, height) = image.dimensions();
        let (left, top, bottom) = match exfil_list_box(image) {
            // Green exit rows can push the detected banner edge below the first exits.
            Some((x, y)) => (x.min(width * 65 / 100), 0, height.min(y + (height as f64 * 0.45) as u32)),
            None => ((width as f64 * 0.55) as u32, 0, height / 2),
        };
        let crop = imageops::crop_imm(image, left, top, width - left, bottom - top).to_image();
        self.read(&crop, 1.5)
    }

    fn detect(&mut self, image: &RgbImage, scale: f32) -> Result<Vec<Bounds>, String> {
        let (width, height) = image.dimensions();
        let scale = scale.clamp(1.0, 3.0).min(DETECTOR_LIMIT / width.max(height) as f32);
        let detector_width = rounded_input(width, scale);
        let detector_height = rounded_input(height, scale);
        let image = imageops::resize(image, detector_width, detector_height, imageops::FilterType::Triangle);
        let mut data = vec![0.0; detector_width as usize * detector_height as usize * 3];
        let stride = detector_width as usize * detector_height as usize;
        let means = [0.485, 0.456, 0.406];
        let deviations = [0.229, 0.224, 0.225];
        for (index, pixel) in image.pixels().enumerate() {
            for channel in 0..3 {
                data[channel * stride + index] = (f32::from(pixel[2 - channel]) / 255.0 - means[channel]) / deviations[channel];
            }
        }
        let tensor = Tensor::from_array(([1, 3, detector_height as usize, detector_width as usize], data)).map_err(|error| error.to_string())?;
        let output = self.detector.run(ort::inputs![tensor]).map_err(|error| error.to_string())?;
        let (shape, scores) = output[0].try_extract_tensor::<f32>().map_err(|error| error.to_string())?;
        let [1, 1, rows, columns] = &shape[..] else {
            return Err(format!("unexpected text detector output: {shape:?}"));
        };
        Ok(detected_boxes(scores, *columns as u32, *rows as u32, width, height))
    }

    pub fn read_line(&mut self, image: &RgbImage) -> Result<(String, f32), String> {
        if image.width() == 0 || image.height() == 0 {
            return Ok((String::new(), 0.0));
        }
        let width = ((f64::from(image.width()) * f64::from(LINE_HEIGHT)) / f64::from(image.height())).ceil().clamp(1.0, 2048.0) as u32;
        let padded = width.max(320).next_multiple_of(8);
        let image = imageops::resize(image, width, LINE_HEIGHT, imageops::FilterType::Triangle);
        let stride = padded as usize * LINE_HEIGHT as usize;
        let mut data = vec![0.0; stride * 3];
        for (x, y, pixel) in image.enumerate_pixels() {
            for channel in 0..3 {
                data[channel * stride + (y * padded + x) as usize] = f32::from(pixel[2 - channel]) / 127.5 - 1.0;
            }
        }
        let tensor = Tensor::from_array(([1, 3, LINE_HEIGHT as usize, padded as usize], data)).map_err(|error| error.to_string())?;
        let output = self.recognizer.run(ort::inputs![tensor]).map_err(|error| error.to_string())?;
        let (shape, scores) = output[0].try_extract_tensor::<f32>().map_err(|error| error.to_string())?;
        let [1, _, classes] = &shape[..] else {
            return Err(format!("unexpected text recognizer output: {shape:?}"));
        };
        let classes = *classes as usize;
        if classes != self.alphabet.len() + 1 {
            return Err(format!("OCR dictionary has {} characters for {classes} classes", self.alphabet.len()));
        }
        Ok(decode_text(scores, classes, &self.alphabet))
    }
}

pub fn rgb_from_screen(pixels: &[u8], width: u32, height: u32, channels: usize) -> RgbImage {
    RgbImage::from_fn(width, height, |x, y| {
        let offset = (y as usize * width as usize + x as usize) * channels;
        if channels == 1 {
            Rgb([pixels[offset]; 3])
        } else {
            Rgb([pixels[offset + 2], pixels[offset + 1], pixels[offset]])
        }
    })
}

fn is_banner_pixel(pixel: &Rgb<u8>) -> bool {
    let [red, green, blue] = pixel.0.map(i16::from);
    green > 150 && green - red > 25 && green - blue > 70 && red > 90
}

pub fn has_exfil_banner(image: &RgbImage) -> bool {
    let (width, height) = image.dimensions();
    let left = (width as f64 * 0.55) as u32;
    let rows = height / 4;
    let pixels = (0..rows).flat_map(|y| (left..width).map(move |x| image.get_pixel(x, y)));
    let green = pixels.filter(|pixel| is_banner_pixel(pixel)).count();
    rows != 0 && width > left && green as f64 >= 0.02 * f64::from(width - left) * f64::from(rows)
}

fn exfil_list_box(image: &RgbImage) -> Option<(u32, u32)> {
    let (width, height) = image.dimensions();
    let left = (width as f64 * 0.45) as u32;
    let mut xs = Vec::new();
    let mut ys = Vec::new();
    for y in 0..height / 4 {
        for x in left..width {
            if is_banner_pixel(image.get_pixel(x, y)) {
                xs.push(x);
                ys.push(y);
            }
        }
    }
    if xs.len() < 50 {
        return None;
    }
    xs.sort_unstable();
    Some((percentile(&xs, 1), percentile(&ys, 99)))
}

fn percentile(sorted: &[u32], percent: usize) -> u32 {
    let position = (sorted.len() - 1) * percent;
    let lower = sorted[position / 100];
    let upper = sorted[position.div_ceil(100)];
    lower + (upper - lower) * (position % 100) as u32 / 100
}

pub fn price_or_status(text: &str) -> bool {
    unwrap_nospace(text).is_none() && TRADE_STATUS.is_match(text.trim())
}

pub fn edit_ratio(a: &str, b: &str) -> f64 {
    let b: Vec<_> = b.chars().collect();
    let mut previous: Vec<usize> = (0..=b.len()).collect();
    for (index, ch) in a.chars().enumerate() {
        let mut current = vec![index + 1];
        for (column, other) in b.iter().enumerate() {
            current.push((current[column] + 1).min(previous[column + 1] + 1).min(previous[column] + usize::from(ch != *other)));
        }
        previous = current;
    }
    1.0 - previous[b.len()] as f64 / a.chars().count().max(b.len()).max(1) as f64
}

pub fn unwrap_nospace(text: &str) -> Option<&str> {
    let text = text.trim();
    let offset = prefix_end(text).or_else(|| {
        const LATIN: &str = "ABCEHKMOPTXYaceopxy";
        const CYRILLIC: &str = "АВСЕНКМОРТХУасеорху";
        let folded: String = text.chars().map(|glyph| LATIN.chars().position(|latin| latin == glyph).and_then(|index| CYRILLIC.chars().nth(index)).unwrap_or(glyph)).collect();
        let count = folded[..prefix_end(&folded)?].chars().count();
        Some(text.char_indices().nth(count).map_or(text.len(), |(offset, _)| offset))
    })?;
    let item = text[offset..].trim().trim_matches(|glyph| "()[]{}<>（）ㅁ|/\\ ".contains(glyph)).trim();
    (!item.is_empty()).then_some(item)
}

fn prefix_end(text: &str) -> Option<usize> {
    NOSPACE.find(text).map(|prefix| prefix.end()).or_else(|| CLIPPED_NOSPACE.captures(text)?.get(1).map(|prefix| prefix.end()))
}

fn tooltip_background(image: &RgbImage, bounds: [[u32; 2]; 4]) -> bool {
    let [left, top] = bounds[0];
    let [right, bottom] = bounds[2];
    let right = right.min(image.width() - 1);
    let bottom = bottom.min(image.height() - 1);
    let mut saturation = [0; 256];
    let mut brightness = [0; 256];
    let mut count = 0;
    let mut sample = |x: u32, y: u32| {
        let [red, green, blue] = image.get_pixel(x, y).0;
        let value = red.max(green).max(blue);
        let delta = value - red.min(green).min(blue);
        let chroma = if value == 0 { 0 } else { (255 * u32::from(delta) + u32::from(value) / 2) / u32::from(value) };
        saturation[chroma as usize] += 1;
        brightness[value as usize] += 1;
        count += 1;
    };
    for x in left..=right {
        for y in (top.saturating_sub(6)..top.saturating_sub(2)).chain((bottom + 2).min(image.height())..(bottom + 6).min(image.height())) {
            sample(x, y);
        }
    }
    for y in top..=bottom {
        for x in (left.saturating_sub(6)..left.saturating_sub(2)).chain((right + 2).min(image.width())..(right + 6).min(image.width())) {
            sample(x, y);
        }
    }
    count == 0 || (crate::tooltip::median(&saturation) < 100.0 && crate::tooltip::median(&brightness) <= 150.0)
}

fn load_session(path: &Path) -> Result<Session, String> {
    // Capture sizes vary. Release tensor allocations after each run instead of keeping the largest arena.
    let cpu = ort::ep::CPU::default().with_arena_allocator(false).build().error_on_failure();
    Session::builder().map_err(|error| error.to_string())?.with_intra_threads(2).map_err(|error| error.to_string())?.with_inter_threads(1).map_err(|error| error.to_string())?.with_execution_providers([cpu]).map_err(|error| error.to_string())?.with_memory_pattern(false).map_err(|error| error.to_string())?.commit_from_file(path).map_err(|error| format!("{}: {error}", path.display()))
}

fn rounded_input(dimension: u32, scale: f32) -> u32 {
    ((dimension as f32 * scale / 32.0).round() as u32).max(1) * 32
}

fn decode_text(scores: &[f32], classes: usize, alphabet: &[String]) -> (String, f32) {
    let mut previous = 0;
    let mut confidence = 0.0;
    let mut count = 0;
    let mut text = String::new();
    for frame in scores.chunks_exact(classes) {
        let Some((index, &score)) = frame.iter().enumerate().max_by(|(_, a), (_, b)| a.total_cmp(b)) else {
            continue;
        };
        if index != 0 && index != previous {
            text.push_str(&alphabet[index - 1]);
            confidence += score;
            count += 1;
        }
        previous = index;
    }
    (text.trim().to_owned(), confidence / count.max(1) as f32)
}

fn detected_boxes(scores: &[f32], columns: u32, rows: u32, width: u32, height: u32) -> Vec<Bounds> {
    let mut mask: Vec<bool> = scores.iter().map(|score| *score >= TEXT_THRESHOLD).collect();
    let mut queue = Vec::new();
    let mut result = Vec::new();
    for index in 0..mask.len() {
        if !mask[index] {
            continue;
        }
        let x = index as u32 % columns;
        let y = index as u32 / columns;
        let mut bounds = Bounds { left: x, right: x + 1, top: y, bottom: y + 1 };
        let mut count = 0;
        let mut total_score = 0.0;
        queue.push((x, y));
        mask[index] = false;
        while let Some((x, y)) = queue.pop() {
            bounds.left = bounds.left.min(x);
            bounds.right = bounds.right.max(x + 1);
            bounds.top = bounds.top.min(y);
            bounds.bottom = bounds.bottom.max(y + 1);
            total_score += scores[(y * columns + x) as usize];
            count += 1;
            for yy in y.saturating_sub(1)..=(y + 1).min(rows - 1) {
                for xx in x.saturating_sub(1)..=(x + 1).min(columns - 1) {
                    let neighbor = (yy * columns + xx) as usize;
                    if mask[neighbor] {
                        mask[neighbor] = false;
                        queue.push((xx, yy));
                    }
                }
            }
        }
        let box_width = bounds.right - bounds.left;
        let box_height = bounds.bottom - bounds.top;
        if box_width < 3 || box_height < 3 || total_score / (count as f32) < 0.5 {
            continue;
        }
        // The DB detector predicts the contracted interior of the text line.
        let margin = (0.75 * box_width as f32 * box_height as f32 / (box_width + box_height) as f32).ceil() as u32;
        result.push(Bounds { left: bounds.left.saturating_sub(margin) * width / columns, top: bounds.top.saturating_sub(margin) * height / rows, right: ((bounds.right + margin).min(columns) * width).div_ceil(columns), bottom: ((bounds.bottom + margin).min(rows) * height).div_ceil(rows) });
    }
    result.sort_by_key(|bounds| (bounds.top, bounds.left));
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ctc_collapses_repeats_and_keeps_letters_separated_by_blanks() {
        let alphabet = vec!["А".to_owned(), "x".to_owned()];
        let (text, confidence) = decode_text(&[0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0], 3, &alphabet);
        assert_eq!(text, "ААx");
        assert_eq!(confidence, 1.0);
    }

    #[test]
    #[ignore = "requires the models and runtime prepared by scripts/prepare-native.ps1"]
    fn tooltip_prefilter_preserves_the_previously_selected_text() {
        let directory = Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut engine = OcrEngine::open(&directory.join("models")).unwrap();
        for name in ["tip_ground_label.png", "tip_tooltip.png", "tip_inventory_none.png"] {
            let image = image::open(directory.join("tests/fixtures").join(name)).unwrap().into_rgb8();
            let (kept, rejected): (Vec<_>, Vec<_>) = engine.read(&image, 1.5).unwrap().into_iter().partition(|region| tooltip_background(&image, region.bounds));
            let expected = if kept.is_empty() { rejected } else { kept };
            let actual = engine.read_tooltip(&image, 1.5).unwrap();
            assert_eq!(serde_json::to_value(actual).unwrap(), serde_json::to_value(expected).unwrap(), "{name}");
        }
    }
}
