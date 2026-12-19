$ErrorActionPreference = "SilentlyContinue"
& reg.exe delete "HKCU\Software\Classes\*\shell\RustyConvert" /f | Out-Null
Write-Output "Removed 'Rusty Convert ile Dönüştür' from right-click menu."
