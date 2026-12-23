# Local Windows build entry point. Run from any directory.
param(
    [switch]$Pull,
    [switch]$SkipBundle,
    [switch]$CheckOnly
)

$ErrorActionPreference = 'Stop'
$appRoot = Join-Path $PSScriptRoot 'tarkov-price-overlay'
$toolsRoot = Join-Path $appRoot 'build\rust-tools'

function Assert-OverlayClosed {
    $running = Get-Process -Name 'tarkov-price-overlay*', 'Tarkov Price Overlay*', 'tarkov-server*', 'tarkov-flea*' -ErrorAction SilentlyContinue
    if ($running) {
        throw 'Close Tarkov Price Overlay and its background processes before building.'
    }
}

function Enable-Rust {
    if ((Get-Command cargo.exe -ErrorAction SilentlyContinue) -and (Get-Command rustup.exe -ErrorAction SilentlyContinue)) {
        return
    }

    $cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE '.cargo' }
    $cargoBin = Join-Path $cargoHome 'bin'
    if ((Test-Path (Join-Path $cargoBin 'cargo.exe')) -and (Test-Path (Join-Path $cargoBin 'rustup.exe'))) {
        $env:Path = "$cargoBin;$env:Path"
        return
    }

    # Reuse the local toolchain or an existing temporary build toolchain.
    $cachedTools = @($toolsRoot)
    $cachedTools += @(Get-ChildItem -LiteralPath $env:TEMP -Directory -Filter 'tpo-build-tools-*' | Sort-Object LastWriteTime -Descending | Select-Object -ExpandProperty FullName)
    foreach ($directory in $cachedTools) {
        $cargoBin = Join-Path $directory 'cargo\bin'
        $rustupHome = Join-Path $directory 'rustup'
        if ((Test-Path (Join-Path $cargoBin 'cargo.exe')) -and (Test-Path (Join-Path $cargoBin 'rustup.exe')) -and (Test-Path (Join-Path $rustupHome 'toolchains'))) {
            $env:CARGO_HOME = Join-Path $directory 'cargo'
            $env:RUSTUP_HOME = $rustupHome
            $env:Path = "$cargoBin;$env:Path"
            return
        }
    }

    if ($CheckOnly) {
        throw 'Rust was not found. Run build.ps1 without -CheckOnly to install it locally.'
    }

    Write-Host '[build] installing Rust stable (MSVC) locally'
    New-Item -ItemType Directory -Force -Path $toolsRoot | Out-Null
    $env:CARGO_HOME = Join-Path $toolsRoot 'cargo'
    $env:RUSTUP_HOME = Join-Path $toolsRoot 'rustup'
    $env:Path = "$env:CARGO_HOME\bin;$env:Path"
    $installer = Join-Path $toolsRoot 'rustup-init.exe'
    $url = 'https://static.rust-lang.org/rustup/dist/x86_64-pc-windows-msvc/rustup-init.exe'
    try {
        $checksum = & curl.exe -fsSL --retry 2 --max-time 120 "$url.sha256"
        if ($LASTEXITCODE -ne 0) { throw 'Could not download the Rust installer checksum.' }
        & curl.exe -fsSL --retry 2 --max-time 120 -o $installer $url
        if ($LASTEXITCODE -ne 0) { throw 'Could not download the Rust installer.' }
        if ((Get-FileHash -LiteralPath $installer -Algorithm SHA256).Hash -ne ($checksum.Trim() -split '\s+')[0]) {
            throw 'Rust installer SHA-256 verification failed.'
        }
        & $installer -y --default-host x86_64-pc-windows-msvc --default-toolchain stable --profile minimal --no-modify-path
        if ($LASTEXITCODE -ne 0) { throw 'Rust installation failed.' }
    } finally {
        if (Test-Path -LiteralPath $installer -PathType Leaf) {
            Remove-Item -LiteralPath $installer -Force
        }
    }
}

$savedPath = $env:Path
$savedCargoHome = $env:CARGO_HOME
$savedRustupHome = $env:RUSTUP_HOME

Push-Location $PSScriptRoot
try {
    Assert-OverlayClosed

    if ($Pull -and -not $CheckOnly) {
        & git pull --ff-only
        if ($LASTEXITCODE -ne 0) { throw 'Git pull failed.' }
    }

    Enable-Rust
    & cargo --version
    if ($LASTEXITCODE -ne 0) { throw 'Cargo is not working.' }
    & rustup --version
    if ($LASTEXITCODE -ne 0) { throw 'Rustup is not working.' }

    if ($CheckOnly) {
        Write-Host '[build] preflight passed.'
        return
    }

    Assert-OverlayClosed
    & (Join-Path $appRoot 'scripts\build.ps1') -SkipBundle:$SkipBundle
} finally {
    $env:Path = $savedPath
    $env:CARGO_HOME = $savedCargoHome
    $env:RUSTUP_HOME = $savedRustupHome
    Pop-Location
}
