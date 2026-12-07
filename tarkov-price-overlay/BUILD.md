# Build & Release

Windows 포터블 ZIP을 만드는 절차.

## 사전 준비 (한 번만)

1. **Python 3.11** 설치 (아직 HTTP 사이드카 패키징에 필요)
2. **Node.js 20+** + **npm** 설치
3. **Rust** + **Tauri CLI** 설치
   ```
   rustup default stable
   cargo install tauri-cli --version "^2"
   ```
4. **Visual Studio C++ Build Tools** (Tauri Windows 빌드 필수)
5. 프로젝트 루트(`C:\project\tarkov-price-overlay`)에서:
   ```
   py -3.11 -m venv python-core\.venv
   python-core\.venv\Scripts\Activate.ps1
   pip install -r python-core\requirements.txt
   pip install pyinstaller
   deactivate
   npm install
   ```

## 빌드

```powershell
powershell -ExecutionPolicy Bypass -File scripts\build.ps1
```

스크립트가 하는 일:
1. venv에 의존성 + PyInstaller 설치. `scripts/prepare-native.ps1`에서 Rust DLL을 빌드하고 SHA-256이 고정된 PP-OCRv5 모델과 ONNX Runtime을 준비.
2. `tarkov-server.spec`로 Python 서버를 `dist-python/tarkov-server/`에 패키징
3. 결과를 `src-tauri/binaries/`로 복사 + sidecar 이름 규약(`tarkov-server-x86_64-pc-windows-msvc.exe`)에 맞게 rename
4. Tauri EXE를 빌드하고 실행 파일, 사이드카, 런타임 파일을 ZIP으로 압축

산출물: `src-tauri/target/release/portable/Tarkov Price Overlay_<version>_portable.zip`

For local development, pass `-SkipBundle` to build the executable without zipping it.

## GitHub Actions

The **Windows release** workflow runs for app changes pushed to `dev` and can also be started manually in Actions. A successful `dev` build publishes a GitHub prerelease tagged `dev-<run>.<attempt>` with the portable ZIP and `SHA256SUMS.txt`. The same files are available in the run's `windows-release` artifact.

Push a version tag that matches the package version in the tagged commit to create a draft GitHub Release with the same files. The app opens the Releases page from Settings. For an update, exit the app and extract the new ZIP to a fresh folder.

## Rust web UI

Yew renders setup checks, capture calibration, the first-run tour, display settings, price rows, lookup history, price alerts, the ammo table, hideout levels, raid prep, loot-plan controls, and party controls inside the existing WebView2 windows. The map uses Yew for its SVG layers, toolbar, selected-point details, selectors, quest list, and minimap controls. Rust calculates the map image projection, boss outlines, zoom, panning, and placement of custom labels. The WebAssembly and browser loader build directly with Cargo and wasm-bindgen from `web-ui`.

```powershell
powershell -ExecutionPolicy Bypass -File scripts/build-web-ui.ps1
```

The script writes to `public/rust-ui`. The `npm run build` and `npm run dev` commands run it before Vite builds the React app shell, map state and data loading, and remaining panels.

## Rust HTTP development

The standalone Rust server is available through the Cargo `server` feature on port `18766`. It supports catalog, manual and OCR price lookup, price alarms, hideout stations, ammo stats, and trader reset times. The desktop app still uses the Python HTTP sidecar for the remaining routes.

```powershell
powershell -ExecutionPolicy Bypass -File scripts\prepare-native.ps1
cargo run --locked --release --manifest-path native-core\Cargo.toml --features server --bin tarkov-server
```

The test server reads existing catalog snapshots in `%LOCALAPPDATA%\TarkovPriceOverlay\catalog` or `TPO_CATALOG_DIR`. `/catalog/active` can refresh an active catalog from the public item data feed. The production package uses Rust for screen capture, image processing, map geometry and tile assembly. NumPy, OpenCV, Pillow, and MSS are excluded from the package.

## 검증

- 빌드 후 `dist-python/tarkov-server/tarkov-server.exe`를 더블클릭으로 단독 실행 → 콘솔에 startup 로그 + `[startup] warmup complete`이 떠야 정상.
- 인스톨러 설치 후 시작메뉴에서 앱 실행 → F2 동작 확인.
- 종료 후 작업 관리자에 `tarkov-server.exe`가 좀비로 안 남는지 확인.
- **클린 환경 검증**: Python/Node 미설치된 다른 PC 또는 VM에 설치해 인터넷 끊고 F2 lookup이 동작하는지 확인 (모델 동봉 검증).

## 트러블슈팅

### PyInstaller가 모듈을 못 찾음
- `tarkov-server.spec`의 `hiddenimports`에 누락된 모듈 추가
- 자주 누락: `uvicorn.protocols.*`, `uvicorn.lifespan.*`

### sidecar가 안 뜸
- 단독 실행 (`dist-python/tarkov-server/tarkov-server.exe`)으로 PyInstaller 빌드 자체부터 검증
- Tauri 콘솔 로그에서 `[sidecar/err]` / `[sidecar] terminated` 확인

### 인스톨된 앱에서 OCR 모델/DLL을 못 찾음
- `_internal/native/`에 `dact_native.dll`, `onnxruntime.dll` 및 두 ONNX 모델이 있는지 확인
- 안 풀렸으면 `tauri.conf.json`의 `bundle.resources` 패턴 점검

### 빌드 캐시 정리
```
Remove-Item -Recurse -Force dist-python, build-python, src-tauri\binaries, src-tauri\target
```

## 베타 테스터에게 전달
- 포터블 ZIP을 전달합니다. ZIP 안에 실행 파일과 `READ_ME_FIRST.txt`가 들어 있습니다.
- 코드 사이닝 미적용이라 SmartScreen 우회 안내 포함
