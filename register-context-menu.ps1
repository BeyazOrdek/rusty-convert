$ErrorActionPreference = "Stop"

$exe = Join-Path $PSScriptRoot "target\release\rusty-convert.exe"
if (-not (Test-Path -LiteralPath $exe)) {
    throw "rusty-convert.exe not found at: $exe"
}
$exe = (Resolve-Path -LiteralPath $exe).Path

$regBase = "HKCU\Software\Classes\*\shell\RustyConvert"
& reg.exe add $regBase /ve /d "Rusty Convert ile Dönüştür" /f | Out-Null
& reg.exe add $regBase /v "Icon" /d "`"$exe`",0" /f | Out-Null
& reg.exe add "$regBase\command" /ve /d "`"$exe`" `"%1`"" /f | Out-Null

Write-Output "Added 'Rusty Convert ile Dönüştür' to Windows Explorer right-click menu."
