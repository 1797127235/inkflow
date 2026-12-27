#Requires -RunAsAdministrator
$ErrorActionPreference = 'Stop'
if ([IntPtr]::Size -ne 8 -or $env:PROCESSOR_ARCHITECTURE -ne 'AMD64') { throw 'Use x64 PowerShell.' }
$dest = Join-Path $env:ProgramFiles 'InkFlow-Preview'
if (Test-Path -LiteralPath $dest) { throw "Uninstall the previous preview first. Directory already exists at $dest" }
$files = @('InkFlow.exe', 'InkFlow-TIP.dll', 'Check-Apps.ps1', 'Check-Browser.html', 'InkFlow-Host.exe', 'InkFlow-Panel.exe', 'InkFlow-Settings.exe', 'InkFlow-MCP.exe', 'InkFlow-Dict.exe', 'Settings.ps1', 'sdk', 'app', 'source', 'Theme.ps1', 'examples', 'themes', 'resources', 'licenses', 'README.md', 'Start.ps1', 'Uninstall.ps1')
foreach ($item in $files) {
    if (!(Test-Path -LiteralPath (Join-Path $PSScriptRoot $item))) { throw "Missing $item" }
}
$createdMenu = $false
New-Item -ItemType Directory -Path $dest | Out-Null
try {
    foreach ($item in $files) {
        Copy-Item -LiteralPath (Join-Path $PSScriptRoot $item) -Destination $dest -Recurse
    }
    Set-Content -LiteralPath "$dest/.inkflow-preview" -Value 'InkFlow-TIP-x64-v1' -Encoding Ascii
    $shell = New-Object -ComObject WScript.Shell
    $menu = Join-Path ([Environment]::GetFolderPath('CommonPrograms')) 'InkFlow Preview'
    New-Item -ItemType Directory -Path $menu | Out-Null
    $createdMenu = $true
    foreach ($name in @('InkFlow', 'InkFlow-Settings')) {
        $link = $shell.CreateShortcut("$menu\$name.lnk")
        $link.TargetPath = "$dest\$name.exe"
        $link.WorkingDirectory = $dest
        $link.IconLocation = "$dest\InkFlow.exe,0"
        $link.Save()
    }
    $register = Start-Process "$env:SystemRoot/System32/regsvr32.exe" -ArgumentList "/s `"$dest\InkFlow-TIP.dll`"" -Wait -PassThru
    if ($register.ExitCode -ne 0) { throw "TSF registration failed ($($register.ExitCode))" }
} catch {
    if ($createdMenu) { Remove-Item -LiteralPath $menu -Recurse -Force }
    Remove-Item -LiteralPath $dest -Recurse -Force
    throw
}
Write-Host 'Registered InkFlow. Run Start.ps1 from a normal user session, then select InkFlow with Win+Space.'
