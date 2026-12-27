#Requires -RunAsAdministrator
$ErrorActionPreference = 'Stop'
if ([IntPtr]::Size -ne 8) { throw 'Use x64 PowerShell.' }
$dest = Join-Path $env:ProgramFiles 'InkFlow-Preview'
$directory = Get-Item -LiteralPath $dest
if (($directory.Attributes -band [IO.FileAttributes]::ReparsePoint) -or
    (Get-Content -LiteralPath "$dest/.inkflow-preview" -Raw).Trim() -ne 'InkFlow-TIP-x64-v1') {
    throw 'Unrecognized installation directory.'
}
foreach ($name in @('InkFlow-Settings', 'InkFlow-MCP', 'InkFlow-Dict')) {
    if (Get-Process -Name $name -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq "$dest\$name.exe" }) {
        throw "Close $name before uninstalling."
    }
}
if (Test-Path -LiteralPath "$dest/InkFlow.exe") {
    foreach ($arg in @('--quit', '--startup-off')) {
        $result = Start-Process "$dest/InkFlow.exe" -ArgumentList $arg -Wait -PassThru
        if ($result.ExitCode -ne 0) { throw "InkFlow $arg failed. Close the tray and retry." }
    }
}
if (!(Test-Path -LiteralPath "$dest/.unregistered")) {
    $unregister = Start-Process "$env:SystemRoot/System32/regsvr32.exe" -ArgumentList "/u /s `"$dest\InkFlow-TIP.dll`"" -Wait -PassThru
    if ($unregister.ExitCode -ne 0) { throw "TSF unregistration failed ($($unregister.ExitCode))" }
    New-Item -Path "$dest/.unregistered" -ItemType File | Out-Null
}
Get-Process -Name InkFlow-Host -ErrorAction SilentlyContinue |
    Where-Object { $_.Path -eq "$dest\InkFlow-Host.exe" } | Stop-Process
Get-Process -Name InkFlow-Panel -ErrorAction SilentlyContinue |
    Where-Object { $_.Path -eq "$dest\InkFlow-Panel.exe" } | Stop-Process
try {
    foreach ($item in @('InkFlow.exe', 'InkFlow-TIP.dll', 'Check-Apps.ps1', 'Check-Browser.html', 'InkFlow-Host.exe', 'InkFlow-Panel.exe', 'InkFlow-Settings.exe', 'InkFlow-MCP.exe', 'InkFlow-Dict.exe', 'Settings.ps1', 'sdk', 'app', 'source', 'Theme.ps1', 'examples', 'themes', 'resources', 'licenses', 'README.md', 'Start.ps1', 'Uninstall.ps1')) {
        $path = Join-Path $dest $item
        if (Test-Path -LiteralPath $path) { Remove-Item -LiteralPath $path -Recurse -Force }
    }
} catch {
    throw 'Close applications using InkFlow or sign out, then run Uninstall.ps1 from the extracted ZIP again.'
}
$menu = Join-Path ([Environment]::GetFolderPath('CommonPrograms')) 'InkFlow Preview'
if (Test-Path -LiteralPath $menu) {
    $shell = New-Object -ComObject WScript.Shell
    foreach ($name in @('InkFlow', 'InkFlow-Settings')) {
        $link = "$menu\$name.lnk"
        if ((Test-Path -LiteralPath $link) -and $shell.CreateShortcut($link).TargetPath -eq "$dest\$name.exe") {
            Remove-Item -LiteralPath $link
        }
    }
    if (!(Get-ChildItem -LiteralPath $menu -Force)) { Remove-Item -LiteralPath $menu }
}
Remove-Item -LiteralPath "$dest/.inkflow-preview", "$dest/.unregistered" -Force
if (!(Get-ChildItem -LiteralPath $dest -Force)) { Remove-Item -LiteralPath $dest }
Write-Host 'InkFlow preview uninstalled. Local application data was preserved.'
