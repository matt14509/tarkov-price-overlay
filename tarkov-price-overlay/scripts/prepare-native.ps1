# Prepare the Rust OCR/capture library and the pinned offline OCR assets.
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$native = Join-Path $root 'native-core'
$assets = Join-Path $native 'models'
New-Item -ItemType Directory -Force -Path $assets | Out-Null

function Get-VerifiedFile([string]$Url, [string]$Path, [string]$Hash) {
    if ((Test-Path -LiteralPath $Path) -and (Get-FileHash -LiteralPath $Path).Hash -eq $Hash) {
        return
    }
    $temporary = "$Path.$([Guid]::NewGuid().ToString('N')).tmp"
    try {
        & curl.exe -fsSL --retry 2 --max-time 180 -o $temporary $Url
        if ($LASTEXITCODE -ne 0 -or (Get-FileHash -LiteralPath $temporary).Hash -ne $Hash) {
            throw "Failed to download or verify $Url"
        }
        Move-Item -LiteralPath $temporary -Destination $Path -Force
    } finally {
        if (Test-Path -LiteralPath $temporary) {
            Remove-Item -LiteralPath $temporary -Force
        }
    }
}

$rapid = 'https://www.modelscope.cn/models/RapidAI/RapidOCR/resolve/v3.10.0/onnx/PP-OCRv5'
Get-VerifiedFile "$rapid/det/ch_PP-OCRv5_det_mobile.onnx" "$assets\ch_PP-OCRv5_det_mobile.onnx" '4D97C44A20D30A81AAD087D6A396B08F786C4635742AFC391F6621F5C6AE78AE'
Get-VerifiedFile "$rapid/rec/eslav_PP-OCRv5_rec_mobile.onnx" "$assets\eslav_PP-OCRv5_rec_mobile.onnx" '08705D6721849B1347D26187F15A5E362C431963A2A62BFFF4FEAC578C489AAB'
Get-VerifiedFile 'https://raw.githubusercontent.com/PaddlePaddle/PaddleOCR/v3.5.0/LICENSE' "$assets\PaddleOCR-LICENSE.txt" '3840C5C0C61C294264D2DD77B8777BE6DDD90121EF4E0E64ABCD22EDEA581D6E'

$runtime = '1.24.4'
$archive = Join-Path $assets "onnxruntime-$runtime.nupkg"
Get-VerifiedFile "https://api.nuget.org/v3-flatcontainer/microsoft.ml.onnxruntime/$runtime/microsoft.ml.onnxruntime.$runtime.nupkg" $archive '4B978D5065B85E7004B6C6F60CA494BD978FBE6836CBF0A0B52D82B61AB99638'
Add-Type -AssemblyName System.IO.Compression.FileSystem
$package = [IO.Compression.ZipFile]::OpenRead($archive)
try {
    $entries = @{
        'runtimes/win-x64/native/onnxruntime.dll' = 'onnxruntime.dll'
        'runtimes/win-x64/native/onnxruntime_providers_shared.dll' = 'onnxruntime_providers_shared.dll'
        'LICENSE' = 'onnxruntime-LICENSE.txt'
        'ThirdPartyNotices.txt' = 'onnxruntime-ThirdPartyNotices.txt'
    }
    foreach ($entry in $entries.GetEnumerator()) {
        [IO.Compression.ZipFileExtensions]::ExtractToFile($package.GetEntry($entry.Key), (Join-Path $assets $entry.Value), $true)
    }
} finally {
    $package.Dispose()
}

& cargo build --locked --release --target x86_64-pc-windows-msvc --target-dir "$native\target" --manifest-path "$native\Cargo.toml"
if ($LASTEXITCODE -ne 0) {
    throw 'Rust OCR/capture build failed'
}
Copy-Item -LiteralPath "$native\target\x86_64-pc-windows-msvc\release\dact_native.dll" -Destination $assets -Force
