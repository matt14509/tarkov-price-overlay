# Build a portable ZIP of tarkov-price-overlay.
#
# What it does:
#   Copies just the runtime files (main exe + sidecar exe + _internal/)
#   from target\release\ into a staging folder and zips it. The result
#   can be unzipped anywhere and run directly — no install needed.
#
# Output:
#   src-tauri\target\release\portable\Tarkov Price Overlay_<version>_portable.zip
#
# Usage:
#   powershell -ExecutionPolicy Bypass -File scripts\portable.ps1

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
$releaseDir = Join-Path $root "src-tauri\target\release"
$binDir = Join-Path $root "src-tauri\binaries"
# Main app exe only exists in target\release (it's the Tauri Rust binary).
$mainExe = Join-Path $releaseDir "tarkov-price-overlay.exe"
# Use the freshly staged sidecar. target\release can retain obsolete resources
# because Tauri copies files in place between builds.
$serverExe = Join-Path $binDir "tarkov-server-x86_64-pc-windows-msvc.exe"
$fleaExe = Join-Path $binDir "tarkov-flea-x86_64-pc-windows-msvc.exe"
$internalDir = Join-Path $binDir "_internal"
# 11-15: python code archive beside the sidecar exe (spec append_pkg=False) - the exe alone cannot start without it
$serverPkg = Join-Path $binDir "tarkov-server.pkg"

# Read version from package.json
$version = (Get-Content (Join-Path $root "package.json") -Raw | ConvertFrom-Json).version
Write-Host "[portable] version=$version"

foreach ($p in @($mainExe, $serverExe, $fleaExe, $serverPkg, "$internalDir\native\dact_native.dll", "$internalDir\native\onnxruntime.dll")) {
    if (-not (Test-Path $p)) {
        throw "Missing build artifact: $p. Run scripts\build.ps1 -SkipBundle first."
    }
}

foreach ($obsolete in @('torch', 'torchvision', 'easyocr', 'models\easyocr', 'numpy', 'numpy.libs', 'cv2', 'PIL', 'mss')) {
    if (Test-Path -LiteralPath (Join-Path $internalDir $obsolete)) {
        throw "Old OCR files are still staged in $obsolete. Run scripts\build.ps1 -ForcePython."
    }
}

$stageRoot = (New-Item -ItemType Directory -Force -Path (Join-Path $releaseDir "portable")).FullName
$stageName = "Tarkov Price Overlay_${version}_portable"
$zipPath = Join-Path $stageRoot "$stageName.zip"
$stageDir = (New-Item -ItemType Directory -Path (Join-Path $stageRoot ([Guid]::NewGuid().ToString("N")))).FullName
$tempZip = "$stageDir.zip"

try {
    Write-Host "[portable] copying runtime files..."
    Copy-Item $mainExe (Join-Path $stageDir "Tarkov Price Overlay.exe")
    # Rename the triple-suffixed externalBin to the runtime name the app spawns.
    Copy-Item $serverExe (Join-Path $stageDir "tarkov-server.exe")
    Copy-Item $fleaExe (Join-Path $stageDir "tarkov-flea.exe")
    Copy-Item $serverPkg (Join-Path $stageDir "tarkov-server.pkg")
    Copy-Item -Recurse $internalDir $stageDir
    # Third-party notices travel with the extracted app.
    Copy-Item (Join-Path $root "THIRD_PARTY_NOTICES.txt") (Join-Path $stageDir "THIRD_PARTY_NOTICES.txt")

    # Drop a quick-start README inside the ZIP root.
    # Read the template from a separate UTF-8 file so the .ps1 itself can
    # stay ASCII-clean — Windows PowerShell 5.1 reads BOM-less .ps1 files
    # as the system code page (cp949 on Korean Windows), which corrupts any
    # Korean here-strings inline before they ever reach Set-Content.
    $readmeTemplate = Join-Path $PSScriptRoot "portable-readme.txt"
    if (-not (Test-Path $readmeTemplate)) {
        throw "Missing readme template at $readmeTemplate"
    }
    $readmeBytes = [System.IO.File]::ReadAllBytes($readmeTemplate)
    $readmeContent = [System.Text.Encoding]::UTF8.GetString($readmeBytes).Replace("{VERSION}", $version)
    $readmePath = Join-Path $stageDir "READ_ME_FIRST.txt"
    # Write UTF-8 with BOM so Notepad and most archive tools auto-detect it.
    $utf8WithBom = New-Object System.Text.UTF8Encoding($true)
    [System.IO.File]::WriteAllText($readmePath, $readmeContent, $utf8WithBom)

    Write-Host "[portable] zipping..."
    # Prefer 7-Zip when installed: several times faster than Compress-Archive
    # AND produces a smaller archive (= faster user download). Falls back to
    # the built-in cmdlet so the pipeline never depends on 7-Zip.
    $sevenZip = @("$env:ProgramFiles\7-Zip\7z.exe",
                  "${env:ProgramFiles(x86)}\7-Zip\7z.exe") | Where-Object { Test-Path $_ } | Select-Object -First 1
    if ($sevenZip) {
        Write-Host "[portable] using 7-Zip ($sevenZip)"
        & $sevenZip a -tzip -mx=5 -bso0 -bsp1 $tempZip "$stageDir\*"
        if ($LASTEXITCODE -ne 0) { throw "7z failed with exit code $LASTEXITCODE" }
    } else {
        Write-Host "[portable] 7-Zip not found - falling back to Compress-Archive (slower; install 7-Zip to speed this up)"
        Compress-Archive -Path "$stageDir\*" -DestinationPath $tempZip -CompressionLevel Optimal
    }
    Move-Item -LiteralPath $tempZip -Destination $zipPath -Force
} finally {
    if (Test-Path -LiteralPath $tempZip -PathType Leaf) {
        Remove-Item -LiteralPath $tempZip -Force
    }
    if (Test-Path -LiteralPath $stageDir -PathType Container) {
        $resolvedStage = (Resolve-Path -LiteralPath $stageDir).ProviderPath
        if ((Split-Path -Parent $resolvedStage) -eq $stageRoot) {
            Remove-Item -LiteralPath $resolvedStage -Recurse -Force
        }
    }
}

# Show summary
$zipSize = [Math]::Round((Get-Item $zipPath).Length / 1MB, 1)
Write-Host ""
Write-Host "[portable] done."
Write-Host "  Output: $zipPath"
Write-Host "  Size:   ${zipSize} MB"
