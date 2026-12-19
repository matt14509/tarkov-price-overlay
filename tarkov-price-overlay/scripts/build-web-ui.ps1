$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$web = Join-Path $root 'web-ui'
$targetDir = Join-Path $web 'target'
$version = '0.2.130'
$archiveName = "wasm-bindgen-$version-x86_64-pc-windows-msvc"
$toolDir = Join-Path $targetDir $archiveName
$wasmBindgen = Join-Path $toolDir 'wasm-bindgen.exe'

if (!(Test-Path -LiteralPath $wasmBindgen -PathType Leaf)) {
    New-Item -ItemType Directory -Force -Path $toolDir | Out-Null
    $archive = Join-Path $toolDir "$([Guid]::NewGuid().ToString('N')).tar.gz"
    try {
        & curl.exe -fsSL --retry 2 --max-time 120 -o $archive "https://github.com/wasm-bindgen/wasm-bindgen/releases/download/$version/$archiveName.tar.gz"
        if ($LASTEXITCODE -ne 0) {
            throw 'wasm-bindgen download failed'
        }
        # Use the platform SHA-256 implementation in both PowerShell editions.
        $sha256 = [System.Security.Cryptography.SHA256]::Create()
        try {
            $file = [System.IO.File]::OpenRead($archive)
            try {
                $hash = [System.BitConverter]::ToString($sha256.ComputeHash($file)).Replace('-', '')
            } finally {
                $file.Dispose()
            }
        } finally {
            $sha256.Dispose()
        }
        if ($hash -ne '844D23F1B56097549B936DD2E0D561FADEBC1E8C9E985D5068B6B919654104AD') {
            throw 'wasm-bindgen SHA-256 verification failed'
        }
        & tar.exe -xf $archive -C $toolDir --strip-components 1 "$archiveName/wasm-bindgen.exe"
        if ($LASTEXITCODE -ne 0 -or !(Test-Path -LiteralPath $wasmBindgen -PathType Leaf)) {
            throw 'Could not extract wasm-bindgen'
        }
    } finally {
        if (Test-Path -LiteralPath $archive) {
            Remove-Item -LiteralPath $archive -Force
        }
    }
}

& rustup target add wasm32-unknown-unknown
if ($LASTEXITCODE -ne 0) {
    throw 'Could not install the Rust WebAssembly target'
}

& cargo build --locked --release --target wasm32-unknown-unknown --target-dir $targetDir --manifest-path (Join-Path $web 'Cargo.toml')
if ($LASTEXITCODE -ne 0) {
    throw 'Rust web UI build failed'
}

& $wasmBindgen --target web --no-typescript --out-dir (Join-Path $root 'public/rust-ui') (Join-Path $targetDir 'wasm32-unknown-unknown/release/tpo_web_ui.wasm')
if ($LASTEXITCODE -ne 0) {
    throw 'Could not generate the WebAssembly loader'
}

# The browser runs native ES modules. Stage only the application assets and
# the Rust WebAssembly output, excluding tests and any previous build files.
$dist = Join-Path $root 'dist'
if (Test-Path -LiteralPath $dist) {
    $resolvedDist = (Resolve-Path -LiteralPath $dist).ProviderPath
    if ((Split-Path -Parent $resolvedDist) -ne $root -or (Get-Item -LiteralPath $dist).LinkType) {
        throw "Invalid web output directory: $dist"
    }
    Remove-Item -LiteralPath $resolvedDist -Recurse -Force
}
New-Item -ItemType Directory -Force -Path "$dist/src", "$dist/rust-ui" | Out-Null
Copy-Item -LiteralPath (Join-Path $root 'index.html') -Destination $dist
Get-ChildItem -LiteralPath (Join-Path $root 'src') -File | Where-Object Extension -In '.js', '.css' | Copy-Item -Destination "$dist/src"
Get-ChildItem -LiteralPath (Join-Path $root 'public') -File -Filter '*.svg' | Copy-Item -Destination $dist
Copy-Item -LiteralPath "$root/public/rust-ui/tpo_web_ui.js", "$root/public/rust-ui/tpo_web_ui_bg.wasm" -Destination "$dist/rust-ui"
