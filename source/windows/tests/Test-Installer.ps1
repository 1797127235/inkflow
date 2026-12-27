#Requires -RunAsAdministrator
# Only run on a disposable Windows runner. Refuse an existing installation.
[CmdletBinding()]
param([Parameter(Mandatory)][string]$Directory)
$ErrorActionPreference = 'Stop'
if ($env:OS -ne 'Windows_NT' -or $env:PROCESSOR_ARCHITECTURE -ne 'AMD64') { throw 'Use x64 Windows.' }
$root = (Resolve-Path -LiteralPath $Directory).ProviderPath
$dest = Join-Path $env:ProgramFiles 'InkFlow-Preview'
$menu = Join-Path ([Environment]::GetFolderPath('CommonPrograms')) 'InkFlow Preview'
$reg = 'HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall\InkFlowPreview'
$com = 'HKLM:\SOFTWARE\Classes\CLSID\{C7A8AEF9-02D6-48DC-B361-3E5467784F14}'
$run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
$setup = Join-Path $root 'InkFlow-Windows11-x64-Setup.exe'
$verify = Join-Path $PSScriptRoot '../release/verify.py'

function Assert-InkFlowClean {
    foreach ($item in @($dest, $menu, $reg, $com)) {
        if (Test-Path -LiteralPath $item) { throw "Unexpected installation state at $item" }
    }
    if (Get-ItemProperty -LiteralPath $run -Name 'InkFlow Preview' -ErrorAction SilentlyContinue) {
        throw 'Unexpected login startup entry.'
    }
}
function Invoke-InkFlowSetup([string]$File, [int]$Expected) {
    $proc = Start-Process -FilePath $File -ArgumentList '/S' -Wait -PassThru
    if ($proc.ExitCode -ne $Expected) { throw "$File returned $($proc.ExitCode), expected $Expected." }
}

Assert-InkFlowClean
& python -B $verify $root
if ($LASTEXITCODE) { throw 'Distribution verification failed.' }
Invoke-InkFlowSetup $setup 0
try {
    $entry = Get-ItemProperty -LiteralPath $reg
    $version = (Get-Content "$root/InkFlow-Windows11-x64-manifest.json" -Raw | ConvertFrom-Json).version
    if ($entry.InstallLocation -ne $dest -or $entry.DisplayVersion -ne $version) { throw 'Wrong installed version.' }
    if ((Get-Item -LiteralPath "$com\InprocServer32").GetValue('') -ne "$dest\InkFlow-TIP.dll") {
        throw 'Unexpected registered TSF DLL.'
    }
    if (!(Test-Path -LiteralPath "$menu\InkFlow.lnk")) { throw 'Missing Start menu shortcut.' }
    if (Get-ItemProperty -LiteralPath $run -Name 'InkFlow Preview' -ErrorAction SilentlyContinue) {
        throw 'Setup enabled login startup without consent.'
    }
    Invoke-InkFlowSetup $setup 12
    & python -B $verify $root --installed $dest
    if ($LASTEXITCODE) { throw 'Installed files differ from the ZIP.' }
    & "$dest\InkFlow-Smoke.exe" --registration
    if ($LASTEXITCODE) { throw 'TSF profile check failed.' }
} finally {
    Invoke-InkFlowSetup "$dest\Uninstall.exe" 0
}
Assert-InkFlowClean
