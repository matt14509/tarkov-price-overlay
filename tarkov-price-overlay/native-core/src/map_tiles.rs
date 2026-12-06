use std::io::Cursor;
use std::path::Path;

use image::{imageops, ImageFormat, ImageReader, Limits, RgbaImage};
use serde::Deserialize;

#[derive(Deserialize)]
pub struct TilePlan {
    size: u32,
    crop: [i32; 4],
    tiles: Vec<Tile>,
}

#[derive(Deserialize)]
struct Tile {
    x: i32,
    y: i32,
    start: usize,
    end: usize,
}

pub fn stitch(plan: TilePlan, bytes: &[u8], output: &Path) -> Result<usize, String> {
    let [left, top, right, bottom] = plan.crop;
    let width = right.checked_sub(left).and_then(|width| u32::try_from(width).ok()).ok_or("invalid tile crop width")?;
    let height = bottom.checked_sub(top).and_then(|height| u32::try_from(height).ok()).ok_or("invalid tile crop height")?;
    if width == 0 || height == 0 || plan.size == 0 || plan.size > 4096 || u64::from(width) * u64::from(height) > 16_000_000 {
        return Err("invalid map canvas dimensions".into());
    }
    let mut image = RgbaImage::new(width, height);
    let mut decoded = 0;
    for tile in plan.tiles {
        let Some(png) = bytes.get(tile.start..tile.end) else {
            return Err("invalid tile offsets".into());
        };
        let mut reader = ImageReader::with_format(Cursor::new(png), ImageFormat::Png);
        let mut limits = Limits::default();
        limits.max_image_width = Some(4096);
        limits.max_image_height = Some(4096);
        limits.max_alloc = Some(64 * 1024 * 1024);
        reader.limits(limits);
        let Ok(bitmap) = reader.decode() else {
            continue;
        };
        let bitmap = bitmap.into_rgba8();
        let resized;
        let bitmap = if bitmap.dimensions() == (plan.size, plan.size) { &bitmap } else { resized = imageops::resize(&bitmap, plan.size, plan.size, imageops::FilterType::CatmullRom); &resized };
        imageops::replace(&mut image, bitmap, i64::from(tile.x) - i64::from(left), i64::from(tile.y) - i64::from(top));
        decoded += 1;
    }
    if decoded == 0 {
        return Err("no readable PNG tiles".into());
    }
    image.save_with_format(output, ImageFormat::Png).map_err(|error| error.to_string())?;
    Ok(decoded)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    #[test]
    fn crops_tiles_and_keeps_unavailable_part_transparent() {
        let mut bytes = Cursor::new(Vec::new());
        RgbaImage::from_pixel(2, 2, Rgba([255, 0, 0, 255])).write_to(&mut bytes, ImageFormat::Png).unwrap();
        let plan = TilePlan { size: 2, crop: [1, 0, 4, 2], tiles: vec![Tile { x: 0, y: 0, start: 0, end: bytes.get_ref().len() }] };
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("map.png");
        assert_eq!(stitch(plan, bytes.get_ref(), &path).unwrap(), 1);
        let image = image::open(path).unwrap().into_rgba8();
        assert_eq!(image.dimensions(), (3, 2));
        assert_eq!(image.get_pixel(0, 1).0, [255, 0, 0, 255]);
        assert_eq!(image.get_pixel(1, 1).0, [0, 0, 0, 0]);
    }
}
