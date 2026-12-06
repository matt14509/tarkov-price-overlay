use std::path::Path;

use dact_native::ocr::OcrEngine;

#[test]
#[ignore = "requires the models and runtime prepared by scripts/prepare-native.ps1"]
fn reads_existing_game_image_fixtures() {
    let crate_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let fixture_dir = crate_dir.join("../python-core/test_data");
    let mut engine = OcrEngine::open(&crate_dir.join("models")).expect("load OCR models");
    for (name, expected) in [("tip_ground_label.png", "FMJ"), ("tip_tooltip.png", "Concordia"), ("tip_inventory_none.png", "")] {
        let image = image::open(fixture_dir.join(name)).expect("open fixture").into_rgb8();
        let regions = engine.read(&image, 1.5).expect("run OCR");
        if expected.is_empty() {
            assert!(regions.is_empty(), "{name}: {regions:?}");
        } else {
            assert!(regions.iter().any(|region| region.text.contains(expected)), "{name}: {regions:?}");
        }
        assert!(regions.iter().flat_map(|region| region.bounds).all(|[x, y]| x <= image.width() && y <= image.height()), "{name}: {regions:?}");
    }
}
