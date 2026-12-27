[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Directory,
    [Parameter(Mandatory)][ValidatePattern('^[0-9A-Fa-f]{40}$')][string]$Thumbprint
)
# Run as the ordinary desktop user on a Windows 11 x64 test machine after
# installing the signed candidate. No automatic system key injection.
$ErrorActionPreference = 'Stop'
if ($env:OS -ne 'Windows_NT' -or $env:PROCESSOR_ARCHITECTURE -ne 'AMD64') {
    throw 'Use Windows x64 PowerShell.'
}
$os = Get-CimInstance Win32_OperatingSystem
if ($os.ProductType -ne 1 -or [int]$os.BuildNumber -lt 22000) { throw 'Windows 11 client required.' }
$root = (Resolve-Path -LiteralPath $Directory).ProviderPath
$dest = Join-Path $env:ProgramFiles 'InkFlow-Preview'
& python -B "$PSScriptRoot/verify.py" $root --publisher $Thumbprint --installed $dest
if ($LASTEXITCODE -ne 0) { throw 'Package or signature verification failed.' }
$m = Get-Content -LiteralPath "$root/InkFlow-Windows11-x64-manifest.json" -Raw -Encoding UTF8 | ConvertFrom-Json
$reg = Get-ItemProperty 'HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall\InkFlowPreview'
if ($reg.DisplayVersion -ne $m.version -or $reg.InstallLocation -ne $dest) { throw 'Wrong installed version.' }
$clsid = 'HKLM:\SOFTWARE\Classes\CLSID\{C7A8AEF9-02D6-48DC-B361-3E5467784F14}\InprocServer32'
if ((Get-Item -LiteralPath $clsid).GetValue('') -ne "$dest\InkFlow-TIP.dll") { throw 'Wrong COM server path.' }
& "$dest/InkFlow-Smoke.exe" --registration
if ($LASTEXITCODE -ne 0) { throw 'Enable the installed InkFlow profile for this user.' }
$session = [Diagnostics.Process]::GetCurrentProcess().SessionId
foreach ($name in @('InkFlow', 'InkFlow-Host', 'InkFlow-Panel')) {
    $running = @(Get-Process -Name $name -ErrorAction SilentlyContinue |
        Where-Object { $_.SessionId -eq $session -and $_.Path -eq "$dest\$name.exe" })
    if ($running.Count -ne 1) { throw "Expected one $name process in this desktop session." }
}
$latency = & "$dest/InkFlow-Smoke.exe" --benchmark
if ($LASTEXITCODE -ne 0) { throw 'Benchmark failed. Check default full-pinyin settings.' }
$measurement = $latency | ConvertFrom-Json
if ($measurement.samples -ne 1200) { throw 'Incomplete benchmark.' }
foreach ($app in @('Notepad', 'VSCode')) {
    & "$dest/Check-Apps.ps1" -App $app
}
$manual = [ordered]@{
    Edge = '用 Edge 打开安装目录的 Check-Browser.html，确认前三项通过，密码和只读框无候选'
    Chrome = '在 Chrome 重复网页测试，检查滚动时的候选位置'
    Word = '在 Word x64 中测试选区替换、粘贴和切换文档，确认无误删或误提交'
    Dpi = '在不同缩放比例的屏幕间移动编辑器，检查候选定位、鼠标命中和不抢焦点'
    Tray = '确认托盘中英文、无痕提示及重启输入服务后的实际上屏'
    Login = '确认已分别测试开启和关闭登录启动后的重新登录行为'
}
foreach ($item in $manual.GetEnumerator()) {
    if ((Read-Host "$($item.Value)。通过请输入 PASS") -cne 'PASS') { throw "Not confirmed: $($item.Key)" }
}
$report = [ordered]@{
    utc = [DateTime]::UtcNow.ToString('o')
    windows_build = $os.BuildNumber
    version = $m.version
    publisher = $Thumbprint
    artifacts = $m.sha256
    key_latency_us = $measurement
    text_checked = @('Notepad', 'VSCode')
    manually_confirmed = @($manual.Keys)
}
$filename = "acceptance-$([guid]::NewGuid()).json"
$report | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath (Join-Path $root $filename) -Encoding UTF8
Write-Host "Recorded $filename. Check uninstall and rollback separately."
