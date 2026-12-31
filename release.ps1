param(
    [Parameter(Mandatory = $true)]
    [ValidatePattern('^\d+\.\d+\.\d+$')]
    [string]$Version,

    [string]$Python = "python",
    [string]$Notes = "",
    [string]$NotesFile = "",
    [string]$Git = "git",
    [string]$Gh = "gh"
)

$ErrorActionPreference = "Stop"
$here = Split-Path -Parent $MyInvocation.MyCommand.Path
Set-Location $here


function Resolve-Tool {
    param([string]$Name, [string[]]$Fallbacks)
    $cmd = Get-Command $Name -ErrorAction SilentlyContinue
    if ($cmd) { return $cmd.Source }
    foreach ($f in $Fallbacks) {
        if (Test-Path $f) { return $f }
    }
    throw "Ferramenta nao encontrada: $Name"
}


# Roda um comando externo sem deixar stderr (ex.: "not found") virar erro terminal no PowerShell 5.1.
function Invoke-Quiet {
    param([string]$Exe, [string[]]$Arguments)
    $old = $ErrorActionPreference
    $ErrorActionPreference = "Continue"
    try {
        & $Exe @Arguments *> $null
        return $LASTEXITCODE
    } finally {
        $ErrorActionPreference = $old
    }
}


$git = Resolve-Tool $Git @(
    "C:\Program Files\Git\cmd\git.exe",
    "C:\Program Files\Git\bin\git.exe",
    "$env:LOCALAPPDATA\Programs\Git\cmd\git.exe"
)
$gh = Resolve-Tool $Gh @(
    "C:\Program Files\GitHub CLI\gh.exe",
    "$env:LOCALAPPDATA\Programs\GitHub CLI\gh.exe"
)

$branch = (& $git rev-parse --abbrev-ref HEAD).Trim()
if ($LASTEXITCODE -ne 0) { throw "Diretorio atual nao e um repositorio git." }

$remoteUrl = (& $git remote get-url origin).Trim()
if ($LASTEXITCODE -ne 0 -or -not $remoteUrl) { throw "Remote 'origin' nao configurado." }
if ($remoteUrl -notmatch 'github\.com[:/]([^/]+)/([^/]+?)(?:\.git)?$') {
    throw "Remote origin nao aponta para o GitHub: $remoteUrl"
}
$slug = "$($Matches[1])/$($Matches[2])"

if ((Invoke-Quiet $gh @("auth", "status")) -ne 0) {
    throw "gh sem autenticacao. Rode: `"$gh`" auth login --web"
}

$tag = "v$Version"
if ((Invoke-Quiet $git @("rev-parse", "-q", "--verify", "refs/tags/$tag")) -eq 0) {
    throw "Tag $tag ja existe."
}
$remoteTags = @()
$old = $ErrorActionPreference
$ErrorActionPreference = "Continue"
try {
    $remoteTags = @((& $gh release list --repo $slug --limit 200 --json tagName | ConvertFrom-Json) | ForEach-Object { $_.tagName })
} finally {
    $ErrorActionPreference = $old
}
if ($remoteTags -contains $tag) { throw "Release $tag ja existe em $slug." }

$initPath = Join-Path $here "fedra\__init__.py"
$init = [IO.File]::ReadAllText($initPath)
if ($init -notmatch '__version__\s*=\s*"([^"]+)"') { throw "Nao achei __version__ em fedra\__init__.py" }
$oldVersion = $Matches[1]
$init = [regex]::Replace($init, '(__version__\s*=\s*")[^"]+(")', ('${1}' + $Version + '${2}'))
[IO.File]::WriteAllText($initPath, $init, (New-Object System.Text.UTF8Encoding($false)))

Write-Host "==> $oldVersion -> $Version ($slug, branch $branch)"

Write-Host "==> build"
# Build em pasta temporaria: nao conflita com um Lumen.exe aberto em dist\.
$buildRoot = Join-Path $env:TEMP "lumen_release_$PID"
$distPath = Join-Path $buildRoot "dist"
$workPath = Join-Path $buildRoot "build"
$specPath = Join-Path $buildRoot "spec"
New-Item -ItemType Directory -Force $buildRoot | Out-Null

& powershell -NoProfile -ExecutionPolicy Bypass -File (Join-Path $here "build.ps1") `
    -Python $Python -DistPath $distPath -WorkPath $workPath -SpecPath $specPath
if ($LASTEXITCODE -ne 0) { throw "Build falhou." }

$exe = Join-Path $distPath "FedraMusic.exe"
if (-not (Test-Path $exe)) { throw "Executavel nao gerado: $exe" }

Write-Host "==> selftest"
$selftest = Join-Path $env:TEMP "lumen_selftest_$PID.json"
Remove-Item -Force $selftest -ErrorAction SilentlyContinue
$p = Start-Process -FilePath $exe -ArgumentList @("--selftest", "`"$selftest`"") -PassThru -Wait
if ($p.ExitCode -ne 0 -or -not (Test-Path $selftest)) {
    Remove-Item -Force $selftest -ErrorAction SilentlyContinue
    throw "Selftest do exe falhou (exit $($p.ExitCode))."
}
$result = Get-Content $selftest -Raw | ConvertFrom-Json
Remove-Item -Force $selftest -ErrorAction SilentlyContinue
if (-not $result.ok) {
    throw "Selftest do exe nao passou: $($result | ConvertTo-Json -Compress)"
}

$sha = (Get-FileHash $exe -Algorithm SHA256).Hash.ToLower()
$sizeMb = [math]::Round((Get-Item $exe).Length / 1MB, 1)

Write-Host "==> copia local"
$localDist = Join-Path $here "dist"
New-Item -ItemType Directory -Force $localDist | Out-Null
$localExe = Join-Path $localDist "FedraMusic.exe"
try {
    Copy-Item -Force $exe $localExe -ErrorAction Stop
    Write-Host "dist\FedraMusic.exe atualizado"
} catch {
    $alt = Join-Path $localDist "FedraMusic-$Version.exe"
    Copy-Item -Force $exe $alt
    Write-Host "dist\FedraMusic.exe em uso; novo exe salvo em $alt"
}

Write-Host "==> commit e push"
& $git add -A
if ($LASTEXITCODE -ne 0) { throw "git add falhou." }
& $git commit -m "release $tag" *> $null
if ($LASTEXITCODE -ne 0) { throw "git commit falhou (sem mudancas?)." }
& $git push origin $branch
if ($LASTEXITCODE -ne 0) { throw "git push falhou." }
& $git tag -a $tag -m "Fedra Music $tag"
if ($LASTEXITCODE -ne 0) { throw "git tag falhou." }
& $git push origin "refs/tags/$tag"
if ($LASTEXITCODE -ne 0) { throw "git push da tag falhou." }

Write-Host "==> release $tag"
$notesTmp = Join-Path $env:TEMP "lumen_notes_$PID.md"
if ($NotesFile) {
    $notesText = [IO.File]::ReadAllText($NotesFile)
} elseif ($Notes) {
    $notesText = $Notes
} else {
    $notesText = @"
Fedra Music - Player de musica offline para Windows.

## Download
- ``FedraMusic.exe`` ($sizeMb MB): arquivo unico, portatil, sem instalacao e sem internet.

## Integridade
SHA-256 do ``FedraMusic.exe``: ``$sha``
"@
}
[IO.File]::WriteAllText($notesTmp, $notesText, (New-Object System.Text.UTF8Encoding($false)))

try {
    & $gh release create $tag $exe --repo $slug --title "Fedra Music $tag" --notes-file $notesTmp
    if ($LASTEXITCODE -ne 0) { throw "gh release create falhou." }
    $url = (& $gh release view $tag --repo $slug --json url --jq ".url").Trim()
} finally {
    Remove-Item -Force $notesTmp -ErrorAction SilentlyContinue
}
Remove-Item -Recurse -Force $buildRoot -ErrorAction SilentlyContinue

Write-Host "OK: $url"
Write-Host "SHA-256: $sha"
Write-Host "Tamanho: $sizeMb MB"
