# Non-admin smoke test. Does not register the DLL or touch system input settings.
param([switch]$Benchmark)
$ErrorActionPreference = 'Stop'
$previous = $env:LOCALAPPDATA
$temp = Join-Path ([IO.Path]::GetTempPath()) ("inkflow-" + [Guid]::NewGuid())
$server = $null
New-Item -ItemType Directory -Path $temp | Out-Null
try {
    $env:LOCALAPPDATA = $temp
    $setup = Start-Process "$PSScriptRoot/InkFlow-Settings.exe" -ArgumentList '--initialize' -PassThru -Wait
    if ($setup.ExitCode -ne 0 -or !(Test-Path -LiteralPath "$temp/InkFlow/studio/keys.conf")) {
        throw 'Windows preferences check failed.'
    }
    & "$PSScriptRoot/InkFlow-Host.exe" --check "$PSScriptRoot/resources" "$temp/check"
    if ($LASTEXITCODE -ne 0) { throw 'Dictionary check failed.' }
    $ids = Get-ChildItem -Directory -LiteralPath "$PSScriptRoot/themes" | ForEach-Object { $_.Name }
    & "$PSScriptRoot/InkFlow-Panel.exe" --check @ids
    if ($LASTEXITCODE -ne 0) { throw 'Rune theme check failed.' }
    $session = [System.Diagnostics.Process]::GetCurrentProcess().SessionId
    if (Get-Process -Name InkFlow, InkFlow-Host -ErrorAction SilentlyContinue | Where-Object { $_.SessionId -eq $session }) {
        throw 'Exit the tray and other InkFlow hosts before testing.'
    }
    $server = Start-Process "$PSScriptRoot/InkFlow.exe" -ArgumentList '--login' -PassThru
    $pipe = "InkFlow-v3-$([System.Diagnostics.Process]::GetCurrentProcess().SessionId)"
    $probe = [IO.Pipes.NamedPipeClientStream]::new('.', $pipe, [IO.Pipes.PipeDirection]::InOut)
    try { $probe.Connect(15000) } finally { $probe.Dispose() }
    if ($server.HasExited) { throw 'Host failed to start. Close any other preview host first.' }
    & "$PSScriptRoot/InkFlow-Smoke.exe" --tray
    if ($LASTEXITCODE -ne 0) { throw 'Windows smoke test failed.' }
    if ($Benchmark) {
        & "$PSScriptRoot/InkFlow-Smoke.exe" --benchmark
        if ($LASTEXITCODE -ne 0) { throw 'Key benchmark failed.' }
    }
} finally {
    if ($server -and !$server.HasExited) { $server.Kill(); $server.WaitForExit() }
    $env:LOCALAPPDATA = $previous
    Remove-Item -LiteralPath $temp -Force -Recurse
}
