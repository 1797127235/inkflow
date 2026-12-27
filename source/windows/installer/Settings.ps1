$ErrorActionPreference = 'Stop'
# Prefer the installed copy so the copied MCP configuration survives deleting the ZIP.
$dir = Join-Path $env:ProgramFiles 'InkFlow-Preview'
if (!(Test-Path -LiteralPath "$dir/InkFlow-Settings.exe")) { $dir = $PSScriptRoot }
Start-Process -FilePath "$dir/InkFlow-Settings.exe" -WorkingDirectory $dir
