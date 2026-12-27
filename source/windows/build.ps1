[CmdletBinding()]
param(
    [switch]$Test,
    [switch]$Sign,
    [string]$Thumbprint = $env:INKFLOW_SIGN_THUMBPRINT,
    [string]$TimestampUrl = $env:INKFLOW_TIMESTAMP_URL
)
$ErrorActionPreference = 'Stop'
if ($env:OS -ne 'Windows_NT' -or [IntPtr]::Size -ne 8) {
    throw 'Run build.ps1 in 64-bit PowerShell on Windows.'
}

if (!$Sign -and ($PSBoundParameters.ContainsKey('Thumbprint') -or $PSBoundParameters.ContainsKey('TimestampUrl'))) {
    throw 'Specify -Sign when supplying signing parameters.'
}
if ($Sign) {
    $Test = $true
    & "$PSScriptRoot/release/Sign.ps1" -Thumbprint $Thumbprint -TimestampUrl $TimestampUrl
}

function Invoke-InkFlowBuild {
    param([string]$Program, [string[]]$Arguments)
    & $Program @Arguments
    if ($LASTEXITCODE -ne 0) { throw "$Program failed ($LASTEXITCODE)" }
}

Push-Location (Join-Path $PSScriptRoot '../..')
try {
    $target = 'x86_64-pc-windows-msvc'
    $work = Join-Path $PWD 'build/windows-msvc'
    $manifest = 'source/windows/Cargo.toml'
    # Separate lockfiles can select different dependency graphs for the same
    # inkflow-core rlib. Never let the two workspaces share Cargo outputs.
    $cargoArgs = @('--manifest-path', $manifest, '--target', $target, '--locked', '--target-dir', "$work/platform")
    Invoke-InkFlowBuild 'python' @('-B', 'source/engine.py')
    Invoke-InkFlowBuild 'python' @('-B', 'source/prepare.py')
    if ($env:GITHUB_ACTIONS -eq 'true') {
        # The notices step reads offline Cargo metadata for both complete
        # workspaces, including packages outside the selected binaries.
        foreach ($file in @($manifest, 'source/Cargo.toml')) {
            Invoke-InkFlowBuild 'cargo' @('+1.99.1', 'fetch', '--locked', '--target', $target, '--manifest-path', $file)
        }
    }
    $panelArgs = @('--release', '--features', 'panel')
    Invoke-InkFlowBuild 'cargo' (@('+1.99.1', 'build', '--bin', 'InkFlow-Host', '--bin', 'InkFlow-Panel') + $cargoArgs + $panelArgs)
    $shared = @('--manifest-path', 'source/Cargo.toml', '--target', $target, '--locked', '--target-dir', "$work/shared")
    $desktop = @('-p', 'inkflow-desktop', '--release')
    Invoke-InkFlowBuild 'cargo' (@('+1.99.1', 'build', '--bin', 'inkflow-settings', '--bin', 'inkflow-mcp') + $shared + $desktop)
    Invoke-InkFlowBuild 'cargo' (@('+1.99.1', 'build', '--release', '--bin', 'inkflow-dict') + $shared)
    Invoke-InkFlowBuild 'cmake' @('-S', 'source/windows', '-B', "$work/native", '-A', 'x64')
    Invoke-InkFlowBuild 'cmake' @('--build', "$work/native", '--config', 'Release', '--parallel')
    Invoke-InkFlowBuild 'cmake' @('--install', "$work/native", '--config', 'Release', '--prefix', "$work/bin")
    Copy-Item -LiteralPath "$work/platform/$target/release/InkFlow-Host.exe" -Destination "$work/bin" -Force
    Copy-Item -LiteralPath "$work/platform/$target/release/InkFlow-Panel.exe" -Destination "$work/bin" -Force
    foreach ($tool in @('Settings', 'MCP', 'Dict')) {
        $name = $tool.ToLowerInvariant()
        Copy-Item -LiteralPath "$work/shared/$target/release/inkflow-$name.exe" -Destination "$work/bin/InkFlow-$tool.exe" -Force
    }
    if ($Test) {
        Invoke-InkFlowBuild 'python' @('-B', 'source/windows/tests/test_release.py')
        Invoke-InkFlowBuild 'cargo' (@('+1.99.1', 'test', '--lib') + $shared + $desktop)
        Invoke-InkFlowBuild 'cargo' (@('+1.99.1', 'test') + $cargoArgs + $panelArgs)
    }
    $pack = @('-B', 'source/windows/package.py', "$work/bin", $target)
    if ($Test) { $pack += '--test' }
    if ($Sign) {
        $pack += '--sign'
        $oldThumb = $env:INKFLOW_SIGN_THUMBPRINT
        $oldUrl = $env:INKFLOW_TIMESTAMP_URL
        try {
            $env:INKFLOW_SIGN_THUMBPRINT = $Thumbprint
            $env:INKFLOW_TIMESTAMP_URL = $TimestampUrl
            Invoke-InkFlowBuild 'python' $pack
        } finally {
            $env:INKFLOW_SIGN_THUMBPRINT = $oldThumb
            $env:INKFLOW_TIMESTAMP_URL = $oldUrl
        }
    } else {
        Invoke-InkFlowBuild 'python' $pack
    }
} finally {
    Pop-Location
}
