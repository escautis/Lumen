param(
    [string]$Toolchain = "$env:TEMP\opencode\rust_tc",
    [string]$TargetDir = "",
    [switch]$NoCopy,
    [switch]$Check
)
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $MyInvocation.MyCommand.Path
$extraPath = @()
if (Test-Path "$Toolchain\bin\cargo.exe") {
    $extraPath += "$Toolchain\bin"
    $cargo = "$Toolchain\bin\cargo.exe"
} else {
    $cargo = "cargo"
}
$selfContained = Join-Path $Toolchain "lib\rustlib\x86_64-pc-windows-gnu\bin\self-contained"
if (Test-Path $selfContained) { $extraPath += $selfContained }
$msysBin = "$env:TEMP\opencode\msys_bu\mingw64\bin"
if (Test-Path "$msysBin\as.exe") { $extraPath += $msysBin }
if ($extraPath.Count -gt 0) {
    $env:PATH = ($extraPath -join ";") + ";" + $env:PATH
}
if (-not $TargetDir) {
    if ($root -match "\s") {
        # GNU ld breaks on paths with spaces; build outside the root.
        $TargetDir = Join-Path $env:TEMP "opencode\fedra_target"
    } else {
        $TargetDir = Join-Path $root "target"
    }
}
$env:CARGO_TARGET_DIR = $TargetDir
$cargoArgs = @("build", "--release", "--manifest-path", (Join-Path $root "Cargo.toml"))
if ($Check) { $cargoArgs = @("check", "--offline", "--manifest-path", (Join-Path $root "Cargo.toml")) }
elseif (Test-Path "$env:USERPROFILE\.cargo\registry") { $cargoArgs += "--offline" }
Push-Location $root
try {
    & $cargo @cargoArgs
    if ($LASTEXITCODE -ne 0) { throw "cargo build failed ($LASTEXITCODE)" }
    if ($Check) { Write-Output "OK check"; return }
    $exe = Join-Path $TargetDir "release\FedraMusic.exe"
    if (-not (Test-Path $exe)) { throw "executavel nao encontrado: $exe" }
    $size = (Get-Item $exe).Length
    Write-Output ("OK {0} ({1:N0} bytes)" -f $exe, $size)
    if (-not $NoCopy) {
        $dist = Join-Path $root "dist"
        New-Item -ItemType Directory -Force -Path $dist | Out-Null
        Copy-Item $exe (Join-Path $dist "FedraMusic.exe") -Force
        Write-Output ("OK {0}" -f (Join-Path $dist "FedraMusic.exe"))
    }
} finally {
    Pop-Location
}
