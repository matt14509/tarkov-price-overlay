# Build the Windows application and its Rust sidecars.
# Pass -SkipBundle to skip the portable ZIP during local development.
param(
    [switch]$SkipBundle
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root
$native = Join-Path $root 'native-core'
$staged = Join-Path $root 'src-tauri\binaries'
$platform = 'x86_64-pc-windows-msvc'
$assets = Join-Path $staged 'native'
New-Item -ItemType Directory -Force -Path $staged, $assets | Out-Null

Write-Host '[build] preparing pinned OCR models and runtime'
& "$PSScriptRoot\prepare-native.ps1"

Write-Host '[build] compiling Rust server and flea helper'
& cargo build --locked --release --target $platform --target-dir "$native\target" --manifest-path "$native\Cargo.toml" --features server,flea-sale --bin tarkov-server --bin tarkov-flea
if ($LASTEXITCODE -ne 0) { throw 'Rust sidecar build failed' }
foreach ($binary in @('tarkov-server', 'tarkov-flea')) {
    Copy-Item -LiteralPath "$native\target\$platform\release\$binary.exe" -Destination "$staged\$binary-$platform.exe" -Force
}

# Stage only the models, their native runtime and license files. Source data is embedded in the Rust server.
foreach ($file in @('ch_PP-OCRv5_det_mobile.onnx', 'eslav_PP-OCRv5_rec_mobile.onnx', 'onnxruntime.dll', 'onnxruntime_providers_shared.dll', 'PaddleOCR-LICENSE.txt', 'onnxruntime-LICENSE.txt', 'onnxruntime-ThirdPartyNotices.txt')) {
    Copy-Item -LiteralPath "$native\models\$file" -Destination $assets -Force
}

Write-Host '[build] compiling the Tauri EXE'
& "$PSScriptRoot\build-web-ui.ps1"
& cargo build --locked --release --manifest-path "$root\src-tauri\Cargo.toml" --features tauri/custom-protocol
if ($LASTEXITCODE -ne 0) { throw 'Tauri build failed' }

if (-not $SkipBundle) {
    & "$PSScriptRoot\portable.ps1"
}
Write-Host '[build] done.'
