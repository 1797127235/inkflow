[CmdletBinding()]
param([ValidateSet('Notepad','VSCode','Browser')][string]$App = 'Notepad', [switch]$Traditional)
$ErrorActionPreference = 'Stop'
if ($App -eq 'Browser') {
    if ($Traditional) { Write-Host '请在页面中选择「繁體」。' }
    Start-Process (Join-Path $PSScriptRoot 'Check-Browser.html')
    return
}
$editor = if ($App -eq 'Notepad') { 'notepad.exe' } else { 'Code.exe' }
if ($App -eq 'VSCode') {
    $locations = @("$env:LOCALAPPDATA\Programs\Microsoft VS Code\Code.exe", "$env:ProgramFiles\Microsoft VS Code\Code.exe")
    $editor = $locations | Where-Object { Test-Path -LiteralPath $_ -PathType Leaf } | Select-Object -First 1
    if (!$editor) { $editor = (Get-Command Code.exe -CommandType Application).Source }
}
$sample = Join-Path ([IO.Path]::GetTempPath()) ("InkFlow-" + [Guid]::NewGuid() + ".txt")
New-Item -Path $sample -ItemType File | Out-Null
try {
    Write-Host '切换至 InkFlow 中文全拼，依次输入 nihao 空格、zhongguo 数字 1，按 Ctrl+S 保存，再关闭测试标签。'
    $expected = if ($Traditional) { '你好中國' } else { '你好中国' }
    Write-Host "预期文本为「$expected」。请只输入测试内容。"
    Start-Process -FilePath $editor -ArgumentList ('"' + $sample + '"')
    [void](Read-Host '完成后回到此处按回车检查')
    $result = [IO.File]::ReadAllText($sample).TrimEnd([char[]]"`r`n")
    if ($result -cne $expected) { throw "$App 上屏结果不符或尚未保存。" }
    Write-Host "$App 已保存预期文本。请另行确认候选定位和焦点。"
} finally {
    Remove-Item -LiteralPath $sample -Force
}
