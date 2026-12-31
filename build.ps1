param(
    [string]$Python = "python",
    [string]$DistPath = "dist",
    [string]$WorkPath = "build",
    [string]$SpecPath = ""
)

$ErrorActionPreference = "Stop"
$here = Split-Path -Parent $MyInvocation.MyCommand.Path
Set-Location $here

$icon = Join-Path $here "assets\icon.ico"
$iconPng = Join-Path $here "assets\icon.png"
$defaultCover = Join-Path $here "assets\default_cover.png"
$pyiArgs = @(
    "-m", "PyInstaller",
    "--noconfirm", "--clean", "--onefile", "--windowed",
    "--name", "FedraMusic",
    "--icon", $icon,
    "--add-data", "$icon;assets",
    "--add-data", "$iconPng;assets",
    "--add-data", "$defaultCover;assets",
    "--distpath", $DistPath,
    "--workpath", $WorkPath
)
if ($SpecPath) { $pyiArgs += @("--specpath", $SpecPath) }
$pyiArgs += "main.py"

& $Python @pyiArgs
if ($LASTEXITCODE -ne 0) { throw "PyInstaller falhou" }
Write-Host "OK: $(Join-Path $DistPath 'FedraMusic.exe')"
