$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
$repo = 'matt14509/tarkov-price-overlay'
$api = "https://api.github.com/repos/$repo"
$headers = @{ Accept = 'application/vnd.github+json'; 'X-GitHub-Api-Version' = '2022-11-28' }

function Get-Portable($release) {
    if ($release.draft -or $release.tag_name -cnotmatch '^dev-[1-9][0-9]{0,8}\.[1-9][0-9]{0,5}$') { return }
    $tag = $release.tag_name
    foreach ($asset in $release.assets) {
        if ($asset.name -cnotmatch '^Tarkov[. ]Price[. ]Overlay_([0-9]+\.[0-9]+\.[0-9]+)_portable\.zip$') { continue }
        $version = $Matches[1]
        $url = "https://github.com/$repo/releases/download/$tag/" + [Uri]::EscapeDataString($asset.name)
        if ($asset.browser_download_url -cne $url -or $asset.size -le 0 -or $asset.size -gt 734003200) { continue }
        if ($asset.digest -cnotmatch '^sha256:([0-9a-f]{64})$') { continue }
        $digest = $Matches[1]
        $rollout = 100
        if ($release.body -match '(?m)^Overlay rollout: (100|[1-9]?[0-9])%\r?$') { $rollout = [int]$Matches[1] }
        [PSCustomObject]@{ tag = $tag; version = $version; size = $asset.size; sha256 = $digest; url = $url; rollout = $rollout }
        return
    }
}

if ($env:TPO_FORK_UPDATE_ACTION -eq 'list') {
    $releases = Invoke-RestMethod -Uri "$api/releases?per_page=30" -Headers $headers -TimeoutSec 30
    $assets = @(foreach ($release in $releases) { Get-Portable $release })
    ConvertTo-Json -InputObject $assets -Compress
    exit 0
}

$tag = $env:TPO_FORK_UPDATE_TAG
if ($tag -cnotmatch '^dev-[1-9][0-9]{0,8}\.[1-9][0-9]{0,5}$') { throw 'Invalid release tag.' }
$release = Invoke-RestMethod -Uri "$api/releases/tags/$tag" -Headers $headers -TimeoutSec 30
$asset = Get-Portable $release
if (!$asset -or $asset.tag -cne $tag) { throw 'No verified portable asset for this release.' }

# A newly staged directory contains only known release files. No existing install is overwritten.
$root = [IO.Path]::GetFullPath($env:TPO_FORK_UPDATE_DIR)
if (![IO.Directory]::Exists($root)) { throw 'Missing staging directory.' }
$archive = Join-Path $root 'download.part'
try {
    Invoke-WebRequest -UseBasicParsing -Uri $asset.url -OutFile $archive -TimeoutSec 300
    if ((Get-Item -LiteralPath $archive).Length -ne $asset.size -or
        (Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash -ine $asset.sha256) {
        throw 'Portable download did not match the GitHub release digest.'
    }
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $known = @(
        'Tarkov Price Overlay.exe', 'tarkov-server.exe', 'tarkov-flea.exe', 'READ_ME_FIRST.txt', 'THIRD_PARTY_NOTICES.txt',
        'native/ch_PP-OCRv5_det_mobile.onnx', 'native/eslav_PP-OCRv5_rec_mobile.onnx', 'native/onnxruntime.dll',
        'native/onnxruntime_providers_shared.dll', 'native/PaddleOCR-LICENSE.txt', 'native/onnxruntime-LICENSE.txt',
        'native/onnxruntime-ThirdPartyNotices.txt'
    )
    New-Item -ItemType Directory -Path (Join-Path $root 'native') | Out-Null
    $zip = [IO.Compression.ZipFile]::OpenRead($archive)
    $total = [int64]0
    try {
        foreach ($entry in $zip.Entries) {
            $name = $entry.FullName.Replace('\', '/')
            if ($name -ceq 'native/' -and $entry.Length -eq 0) { continue }
            if ($known -cnotcontains $name) { throw "Unexpected release entry: $name" }
            $total += $entry.Length
            if ($total -gt 1073741824) { throw 'Portable release exceeds the extracted size limit.' }
            [IO.Compression.ZipFileExtensions]::ExtractToFile($entry, (Join-Path $root $name), $false)
        }
    } finally {
        $zip.Dispose()
    }
    foreach ($required in $known) {
        if (![IO.File]::Exists((Join-Path $root $required))) { throw "Missing release file: $required" }
    }
    [IO.File]::WriteAllText((Join-Path $root 'fork-release.txt'), $tag, [Text.UTF8Encoding]::new($false))
} finally {
    if ([IO.File]::Exists($archive)) { Remove-Item -LiteralPath $archive }
}
