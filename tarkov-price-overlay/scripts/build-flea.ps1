$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$native = Join-Path $root 'native-core'
cargo build --locked --release --manifest-path (Join-Path $native 'Cargo.toml') --target-dir (Join-Path $native 'target') --features flea-sale --bin tarkov-flea
if ($LASTEXITCODE -ne 0) {
    exit $LASTEXITCODE
}
