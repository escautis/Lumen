param(
    [string]$Python = "python"
)

$ErrorActionPreference = "Stop"
$here = Split-Path -Parent $MyInvocation.MyCommand.Path
Set-Location $here

& $Python -m PyInstaller `
    --noconfirm --clean --onefile --windowed `
    --name Lumen `
    --icon "assets\icon.ico" `
    --add-data "assets\icon.ico;assets" `
    --distpath "dist" `
    --workpath "build" `
    "main.py"

if ($LASTEXITCODE -ne 0) { throw "PyInstaller falhou" }
Write-Host "OK: $here\dist\Lumen.exe"
