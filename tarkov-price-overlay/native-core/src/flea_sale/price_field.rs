use image::RgbImage;

use super::{digits, OcrEngine};

pub fn read_amount(ocr: &mut OcrEngine, image: &RgbImage) -> Result<Option<u32>, String> {
    let mut lines = ocr.read(image, 2.0)?;
    if lines.iter().any(|region| region.confidence < 0.8) {
        return Ok(None);
    }
    lines.sort_by_key(|region| region.bounds[0][0]);
    let amount = lines.into_iter().map(|region| region.text).collect::<Vec<_>>().join(" ");
    Ok(digits(&amount))
}
