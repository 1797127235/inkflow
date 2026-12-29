[CmdletBinding()]
param([ValidatePattern('^[A-Za-z0-9_-]{1,48}$')][string]$Id, [string]$Import)
$ErrorActionPreference = 'Stop'
$config = Join-Path $PSScriptRoot 'InkFlow-Config.exe'
if ($Import) {
    if (!$Id) { throw 'Specify a new theme ID with -Id.' }
    $path = (Resolve-Path -LiteralPath $Import).ProviderPath
    & $config import $Id $path
} elseif ($Id) {
    & $config $Id
} else {
    & $config list
}
if ($LASTEXITCODE -ne 0) { throw 'Cannot load the requested InkFlow theme.' }
