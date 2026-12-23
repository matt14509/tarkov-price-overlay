# Build & Release

Windows 포터블 ZIP을 만드는 절차.

## 사전 준비 (한 번만)

1. **Rust stable** with the Windows MSVC target and **Visual Studio C++ Build Tools**.
2. PowerShell and Microsoft Edge (or Chrome for browser tests).

## Windows build

Run the local build script from the repository root:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File .\build.ps1
```

Close the overlay before running the script. It finds an existing Rust toolchain or installs Rust locally under the ignored `tarkov-price-overlay/build/rust-tools` directory if needed. Visual Studio C++ Build Tools must be installed.

Use `-Pull` to fast-forward the current branch before building, `-SkipBundle` to skip the ZIP, or `-CheckOnly` to check the running processes and Rust tools without building or pulling.

The underlying build script can also be run from the application directory:

```powershell
pwsh -File scripts/build.ps1
```

The build prepares the pinned PP-OCRv5 models and ONNX Runtime, compiles the Rust HTTP sidecar and flea helper, and builds the Tauri executable. The portable ZIP contains the three executables and the `native` OCR assets directory.

Output `src-tauri/target/release/portable/Tarkov Price Overlay_<version>_portable.zip`.

Pass `-SkipBundle` to build the executable without zipping it.

## GitHub Actions

The **Windows release** workflow runs for app changes pushed to `dev` and can also be started manually in Actions. A successful `dev` build publishes a GitHub prerelease tagged `dev-<run>.<attempt>` with the portable ZIP and `SHA256SUMS.txt`. The same files are available in the run's `windows-release` artifact.

Push a version tag that matches the package version in the tagged commit to create a draft GitHub Release with the same files. The app opens the Releases page from Settings. For an update, exit the app and extract the new ZIP to a fresh folder.

## Rust web UI

Yew renders setup checks, capture calibration, the first-run tour, display settings, price rows, lookup history, price alerts, the ammo table, hideout levels, raid prep, loot-plan controls, and party controls inside the existing WebView2 windows. The map uses Yew for its SVG layers, toolbar, selected-point details, selectors, quest list, and minimap controls. Rust calculates the map image projection, boss outlines, zoom, panning, and placement of custom labels. The WebAssembly and browser loader build directly with Cargo and wasm-bindgen from `web-ui`.

```powershell
powershell -ExecutionPolicy Bypass -File scripts/build-web-ui.ps1
```

The script compiles Rust to WebAssembly, generates the browser loader under `public/rust-ui`, and copies the HTML, CSS, browser JavaScript modules, and WebAssembly into `dist`. Tauri embeds these assets directly during the Cargo build. The Rust host provides its window, event, dialog and notification APIs to the browser. The WebAssembly module also manages the party WebSocket session and calculates item value, trader alerts, loot matching, capture geometry, faction-specific quests and map threats.

Run the browser interface tests after building the web assets:

```powershell
pwsh -File scripts/test-web-ui.ps1
cargo test --locked --manifest-path web-ui/Cargo.toml
```

## Rust HTTP development

The desktop app and the standalone build use the Axum server in `native-core`. The standalone port defaults to `18766`. Tauri selects a local port when it launches the sidecar.

```powershell
pwsh -File scripts/prepare-native.ps1
cargo run --locked --release --manifest-path native-core/Cargo.toml --features server --bin tarkov-server
cargo test --locked --manifest-path native-core/Cargo.toml --features server
```

The server reads existing catalog and settings files in `%LOCALAPPDATA%\TarkovPriceOverlay`. Set `TPO_STATE_DIR` and `TPO_CATALOG_DIR` to use isolated test state. The portable server loads OCR assets from `native/` next to its executable.

## Data maintenance

The backend embeds the JSON and compressed assets under `native-core/data`. Refresh generated data with the Rust tool and review the diff before committing.

```powershell
cargo run --locked --manifest-path native-core/Cargo.toml --features server --bin update-data -- map-images
cargo run --locked --manifest-path native-core/Cargo.toml --features server --bin update-data -- story-marks
cargo run --locked --manifest-path native-core/Cargo.toml --features server --bin update-data -- extracts
```
