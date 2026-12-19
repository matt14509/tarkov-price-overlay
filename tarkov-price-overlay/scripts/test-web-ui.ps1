$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$edge = Join-Path ${env:ProgramFiles(x86)} 'Microsoft\Edge\Application\msedge.exe'
$chrome = Join-Path $env:ProgramFiles 'Google\Chrome\Application\chrome.exe'
$browser = @($chrome, $edge) | Where-Object { Test-Path -LiteralPath $_ } | Select-Object -First 1
if (!$browser) { throw 'Microsoft Edge or Chrome is required to run the browser tests' }

$tempRoot = (New-Item -ItemType Directory -Force -Path (Join-Path $root 'build')).FullName
$work = New-Item -ItemType Directory -Path (Join-Path $tempRoot ("tpo-browser-tests-" + [Guid]::NewGuid().ToString('N')))
$stderr = Join-Path $work.FullName 'stderr.txt'
$profile = Join-Path $work.FullName 'profile'
$url = ([Uri](Join-Path $root 'tests\index.html')).AbsoluteUri

try {
    $args = @(
        '--headless=new', '--disable-gpu', '--no-first-run', '--disable-background-networking', '--disable-extensions', '--enable-logging=stderr',
        '--disable-component-update', '--allow-file-access-from-files', '--remote-debugging-port=0',
        "--user-data-dir=`"$profile`"", "`"$url`""
    )
    $process = Start-Process -FilePath $browser -ArgumentList $args -WindowStyle Hidden -PassThru -RedirectStandardError $stderr
    $portFile = Join-Path $profile 'DevToolsActivePort'
    $deadline = (Get-Date).AddSeconds(30)
    while (!(Test-Path -LiteralPath $portFile) -and (Get-Date) -lt $deadline) {
        if ($process.HasExited) { throw 'Browser exited before opening its test page' }
        Start-Sleep -Milliseconds 100
    }
    $port = (Get-Content -LiteralPath $portFile)[0]
    do {
        $pages = Invoke-RestMethod "http://127.0.0.1:$port/json/list"
        $page = $pages | Where-Object type -eq 'page' | Select-Object -First 1
        if (!$page) { Start-Sleep -Milliseconds 100 }
    } while (!$page -and (Get-Date) -lt $deadline)
    if (!$page) { throw 'Browser test page was not created' }

    # Wait for the actual test result, including modules loaded asynchronously.
    $socket = [Net.WebSockets.ClientWebSocket]::new()
    $cancellation = [Threading.CancellationTokenSource]::new([TimeSpan]::FromSeconds(60))
    $token = $cancellation.Token
    $null = $socket.ConnectAsync([Uri]$page.webSocketDebuggerUrl, $token).GetAwaiter().GetResult()
    $request = @{
        id = 1; method = 'Runtime.evaluate'; params = @{
            expression = 'new Promise(resolve => { const timer = setInterval(() => { const el = document.getElementById("results"); if (el && el.dataset.status !== "running") { clearInterval(timer); resolve({status: el.dataset.status, report: el.textContent}); } }, 100); })'
            awaitPromise = $true; returnByValue = $true
        }
    } | ConvertTo-Json -Compress -Depth 6
    $payload = [Text.Encoding]::UTF8.GetBytes($request)
    $null = $socket.SendAsync([ArraySegment[byte]]::new($payload), [Net.WebSockets.WebSocketMessageType]::Text, $true, $token).GetAwaiter().GetResult()
    do {
        $buffer = [byte[]]::new(8192)
        $message = [IO.MemoryStream]::new()
        do {
            $part = $socket.ReceiveAsync([ArraySegment[byte]]::new($buffer), $token).GetAwaiter().GetResult()
            $message.Write($buffer, 0, $part.Count)
        } while (!$part.EndOfMessage)
        $reply = [Text.Encoding]::UTF8.GetString($message.ToArray()) | ConvertFrom-Json
        $message.Dispose()
    } while ($reply.id -ne 1)
    $result = $reply.result.result.value
    Write-Host $result.report
    if ($result.status -ne 'passed') { throw 'Browser tests failed' }
    $close = [Text.Encoding]::UTF8.GetBytes('{"id":2,"method":"Browser.close"}')
    $null = $socket.SendAsync([ArraySegment[byte]]::new($close), [Net.WebSockets.WebSocketMessageType]::Text, $true, $token).GetAwaiter().GetResult()
    $null = $process.WaitForExit(5000)
} finally {
    if ($socket) { $socket.Dispose() }
    if ($cancellation) { $cancellation.Dispose() }
    if ($process -and !$process.HasExited) { Stop-Process -Id $process.Id -Force -ErrorAction SilentlyContinue; $process.WaitForExit() }
    if ($result.status -ne 'passed' -and (Test-Path -LiteralPath $stderr)) { Get-Content -LiteralPath $stderr -Tail 15 }
    $resolved = (Resolve-Path -LiteralPath $work.FullName).ProviderPath
    if ((Split-Path -Parent $resolved) -eq $tempRoot -and (Split-Path -Leaf $resolved) -like 'tpo-browser-tests-*') {
        Remove-Item -LiteralPath $resolved -Recurse -Force -ErrorAction SilentlyContinue
    }
}
