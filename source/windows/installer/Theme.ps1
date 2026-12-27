[CmdletBinding()]
param([ValidatePattern('^[A-Za-z0-9_-]{1,48}$')][string]$Id, [string]$Import)
$ErrorActionPreference = 'Stop'
$panel = Join-Path $PSScriptRoot 'InkFlow-Panel.exe'
if ($Import) {
    if (!$Id) { throw 'Specify a new theme ID with -Id.' }
    $path = (Resolve-Path -LiteralPath $Import).ProviderPath
    & $panel --import $Id $path
} elseif ($Id) {
    & $panel --select $Id
} else {
    & $panel --list
}
if ($LASTEXITCODE -ne 0) { throw 'Cannot load the requested InkFlow theme.' }
