# -*- mode: python ; coding: utf-8 -*-
# PyInstaller spec for tarkov-price-overlay Python sidecar.
# Build with: pyinstaller tarkov-server.spec  (run from C:\project)

from pathlib import Path

native_assets = Path(SPECPATH) / "native-core" / "models"
datas = [(str(native_assets / name), "native") for name in (
    "ch_PP-OCRv5_det_mobile.onnx",
    "eslav_PP-OCRv5_rec_mobile.onnx",
    "PaddleOCR-LICENSE.txt",
    "onnxruntime-LICENSE.txt",
    "onnxruntime-ThirdPartyNotices.txt",
)]
binaries = [(str(native_assets / name), "native") for name in (
    "dact_native.dll",
    "onnxruntime.dll",
    "onnxruntime_providers_shared.dll",
)]
hiddenimports = [
    "cv2",
    "uvicorn.workers",
    "uvicorn.protocols.http.auto",
    "uvicorn.protocols.http.h11_impl",
    "uvicorn.protocols.websockets.auto",
    "uvicorn.protocols.websockets.websockets_impl",
    "uvicorn.lifespan.on",
    "uvicorn.lifespan.off",
    "uvicorn.loops.auto",
    "uvicorn.loops.asyncio",
]

# 레이더 자료: 우리 탈출구 표(extracts_ours.json, scripts/extracts_ours.py) + tarkov.dev 지도 그림 메타(td_maps.json)
datas += [("python-core/data", "data")]


a = Analysis(
    ["python-core/main.py"],
    pathex=["python-core"],
    binaries=binaries,
    datas=datas,
    hiddenimports=hiddenimports,
    hookspath=[],
    hooksconfig={},
    runtime_hooks=[],
    excludes=["easyocr", "torch", "torchvision", "scipy", "skimage"],
    noarchive=False,
    optimize=0,
)

# OpenCV is used for still-image operations. Its optional video I/O plugin is unused.
a.binaries = [entry for entry in a.binaries if not entry[0].replace("\\", "/").lower().startswith("cv2/opencv_videoio_ffmpeg")]

pyz = PYZ(a.pure)

exe = EXE(
    pyz,
    a.scripts,
    [],
    exclude_binaries=True,
    name="tarkov-server",
    debug=False,
    bootloader_ignore_signals=False,
    strip=False,
    upx=False,
    console=True,  # keep console while we beta-test; flip to False once stable
    disable_windowed_traceback=False,
    argv_emulation=False,
    target_arch=None,
    codesign_identity=None,
    entitlements_file=None,
    # 11-15 releases 이슈 #5(Win11 스마트 앱 컨트롤이 서명 없는 새 exe 를 막음): 파이썬 코드 묶음(PKG)을 exe 뒤에 붙이지 않고
    # 옆 파일 tarkov-server.pkg 로 둔다 → tarkov-server.exe 는 PyInstaller 실행기만 남아, build.ps1 의 SOURCE_DATE_EPOCH 고정과 함께
    # 코드가 바뀌어도 해시가 같다(11-15 실험: 코드 다른 두 빌드 exe·DLL 193개 모두 동일). 한 번 평판이 쌓이면 다음 릴리즈에도 안 막힌다.
    # ⚠ PyInstaller·파이썬 버전이나 이 EXE 옵션을 바꾸면 exe 해시가 바뀌어 평판이 0부터 다시 시작한다.
    append_pkg=False,
)

coll = COLLECT(
    exe,
    a.binaries,
    a.datas,
    strip=False,
    upx=False,
    upx_exclude=[],
    name="tarkov-server",
)
