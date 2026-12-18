# Release pipeline for tarkov-price-overlay
#
# What it does:
#   1. Verifies version is bumped consistently across package.json / Cargo.toml / tauri.conf.json
#   2. Builds the portable ZIP via build.ps1
#   3. Pushes dev branch
#   4. Merges dev -> master, pushes master, tags vX.Y.Z
#   5. Creates GitHub Release on the PUBLIC distribution repo (tarkov-price-overlay-releases)
#      with the portable ZIP and SHA-256 checksum
#   6. Returns to dev branch
#
# Usage:
#   pwsh -File scripts\release.ps1 -Version 0.1.2 -Notes "release notes here"
# or:
#   powershell -ExecutionPolicy Bypass -File scripts\release.ps1 -Version 0.1.2 -Notes "..."

param(
    [Parameter(Mandatory=$true)] [string]$Version,
    [Parameter(Mandatory=$true)] [string]$Notes
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

$ghExe = "C:\Program Files\GitHub CLI\gh.exe"
$publicRepo = "pado8/tarkov-price-overlay-releases"

# Validate semver-ish
if ($Version -notmatch '^\d+\.\d+\.\d+$') {
    throw "Version must be like 0.1.2 (got '$Version')"
}
$tag = "v$Version"

Write-Host "[release] === preparing $tag ==="

# 1. Verify versions are consistent
$pkg = (Get-Content "$root\package.json" -Raw | ConvertFrom-Json).version
$cargoLine = (Get-Content "$root\src-tauri\Cargo.toml" | Select-String '^version\s*=').Line
$cargo = $cargoLine -replace '^version\s*=\s*"([^"]+)".*', '$1'
$tauriCfg = (Get-Content "$root\src-tauri\tauri.conf.json" -Raw | ConvertFrom-Json).version

Write-Host "[release] versions: package.json=$pkg, Cargo.toml=$cargo, tauri.conf.json=$tauriCfg"
foreach ($v in @($pkg, $cargo, $tauriCfg)) {
    if ($v -ne $Version) {
        throw "Version mismatch: expected $Version but found '$pkg' / '$cargo' / '$tauriCfg'. Bump all three first."
    }
}

# 2. Confirm we're on dev with clean tree
$branch = (& git branch --show-current).Trim()
if ($branch -ne "dev") {
    throw "Must be on 'dev' branch (currently '$branch'). Run: git checkout dev"
}
$dirty = & git status --porcelain
if ($dirty) {
    throw "Working tree is dirty. Commit or stash first:`n$dirty"
}

# 3. Full build
# Kill any running app/sidecar first — they hold file locks on
# target\release + binaries\native and the build dies with os error 5/32
# (this bit us on v1.1.0 and v1.1.1).
# -like: the staged sidecar runs as "tarkov-server-x86_64-pc-windows-msvc",
# which an exact-name match misses (and it then locks the runtime files during build).
$leftover = Get-Process | Where-Object { $_.ProcessName -like "tarkov-server*" -or $_.ProcessName -eq "tarkov-price-overlay" }
if ($leftover) {
    $leftover | ForEach-Object {
        Write-Host "[release] killing running $($_.ProcessName) (pid $($_.Id)) before build"
        Stop-Process -Id $_.Id -Force -ErrorAction SilentlyContinue
    }
    Start-Sleep -Seconds 2
}
# Official build check (11-20): derive this version's build key from the master key file
# (never printed or committed) and hand it to build.rs via TPO_BUILD_KEY; cleared after the build.
$buildKeyFile = Join-Path $env:USERPROFILE ".tarkov-build\build_master.key"
$hasBuildKey = Test-Path $buildKeyFile
if ($hasBuildKey) {
    $hmac = [System.Security.Cryptography.HMACSHA256]::new([Convert]::FromBase64String((Get-Content -Raw $buildKeyFile).Trim()))
    $env:TPO_BUILD_KEY = [Convert]::ToBase64String($hmac.ComputeHash([Text.Encoding]::UTF8.GetBytes("tpo-build|$Version")))
    $hmac.Dispose()
}
if (-not $hasBuildKey) {
    throw "Official build key not found at $buildKeyFile - run ops\signing\build-key-setup.ps1 once, then release again."
}
Write-Host "[release] building portable ZIP..."
try {
    & "$root\scripts\build.ps1"
} finally {
    Remove-Item Env:TPO_BUILD_KEY -ErrorAction SilentlyContinue
}

$portableZip = "$root\src-tauri\target\release\portable\Tarkov Price Overlay_${Version}_portable.zip"
if (-not (Test-Path $portableZip)) {
    throw "Portable ZIP not found at $portableZip"
}
Write-Host "[release] portable zip ready: $portableZip"

# 4. Push dev, merge to master, tag
Write-Host "[release] pushing dev..."
& git push origin dev

Write-Host "[release] merging dev -> master..."
# 빌드(cargo)가 Cargo.toml 줄끝(CRLF↔LF)만 바꿔 놓아 master 전환이 막히는 일이 반복됐다
# (v1.2.x 두 번 — 2026-10-25엔 master 머지·push가 통째로 빠짐). 내용은 같고 줄끝만
# 다를 때만 되돌린다. 내용이 다르면 그대로 두어 아래 checkout이 멈추게 한다.
& git diff --quiet --ignore-cr-at-eol -- src-tauri/Cargo.toml
if ($LASTEXITCODE -eq 0) { & git checkout -- src-tauri/Cargo.toml }
& git checkout master
if ($LASTEXITCODE -ne 0) {
    throw "git checkout master failed - working tree changed during build. Fix it, then finish manually: git checkout master; git merge --ff-only dev; git tag -a $tag -m 'Release $tag'; git push origin master --tags"
}
& git merge --ff-only dev
if ($LASTEXITCODE -ne 0) {
    Write-Host "[release] fast-forward failed, doing merge commit"
    & git merge --no-ff dev -m "Merge dev for release $tag"
}
& git tag -a $tag -m "Release $tag"
& git push origin master --tags

# Use the same asset names as the GitHub Actions workflow.
$assetsDir = (New-Item -ItemType Directory -Path (Join-Path ([IO.Path]::GetTempPath()) ("tpo-release-" + [Guid]::NewGuid().ToString("N")))).FullName
$zipName = (Split-Path -Leaf $portableZip).Replace(' ', '.')
$zipAsset = Join-Path $assetsDir $zipName
$checksumFile = Join-Path $assetsDir 'SHA256SUMS.txt'
$ghNotesFile = Join-Path $assetsDir "notes.md"
try {
    Copy-Item -LiteralPath $portableZip -Destination $zipAsset
    $checksum = (Get-FileHash -LiteralPath $zipAsset).Hash.ToLowerInvariant()
    [IO.File]::WriteAllText($checksumFile, "$checksum  $zipName`n")
    [IO.File]::WriteAllText($ghNotesFile, $Notes, [Text.UTF8Encoding]::new($false))

    Write-Host "[release] creating GitHub Release on $publicRepo..."
    & $ghExe release create $tag $zipAsset $checksumFile --repo $publicRepo --title "Tarkov Price Overlay $tag" --notes-file $ghNotesFile
    if ($LASTEXITCODE -ne 0) {
        throw "Could not create release $tag on $publicRepo"
    }

    $assets = & $ghExe release view $tag --repo $publicRepo --json assets --jq ".assets[].name"
    if ($LASTEXITCODE -ne 0 -or $assets -notcontains $zipName -or $assets -notcontains 'SHA256SUMS.txt' -or @($assets).Count -ne 2) {
        throw "Release $tag on $publicRepo must contain $zipName and SHA256SUMS.txt"
    }
} finally {
    Remove-Item -LiteralPath $zipAsset, $checksumFile, $ghNotesFile -ErrorAction SilentlyContinue
    if (-not (Get-ChildItem -LiteralPath $assetsDir -Force)) {
        Remove-Item -LiteralPath $assetsDir
    }
}

# 6. Back to dev
& git checkout dev
Write-Host ""
Write-Host "[release] DONE."
Write-Host "  Public release: https://github.com/$publicRepo/releases/tag/$tag"
Write-Host "  Reminder: update project_status.md memory with the new release info."
