param(
    [Parameter(Mandatory = $true)][string]$Version,
    [string]$Repo = "escautis/Fedra",
    [string]$NotesFile = "",
    [switch]$SkipBuild,
    [switch]$NoPush
)
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $MyInvocation.MyCommand.Path
$git = "C:\Program Files\Git\cmd\git.exe"
$gh = "C:\Program Files\GitHub CLI\gh.exe"
if (-not (Test-Path $git)) { $git = "git" }
if (-not (Test-Path $gh)) { $gh = "gh" }
$version = $Version.TrimStart("v")

# 1. version must match Cargo.toml
$cargo = Get-Content (Join-Path $root "Cargo.toml") -Raw
if ($cargo -notmatch '(?m)^version\s*=\s*"([^"]+)"') { throw "versao nao encontrada no Cargo.toml" }
$cargoVersion = $Matches[1]
if ($cargoVersion -ne $version) {
    throw "Cargo.toml esta em $cargoVersion; atualize para $version antes de publicar"
}

# 2. build the release exe (dist\FedraMusic.exe)
$exe = Join-Path $root "dist\FedraMusic.exe"
if (-not $SkipBuild) {
    & powershell -NoProfile -ExecutionPolicy Bypass -File (Join-Path $root "build.ps1")
    if ($LASTEXITCODE -ne 0) { throw "build falhou" }
}
if (-not (Test-Path $exe)) { throw "exe nao encontrado: $exe" }
$size = (Get-Item $exe).Length
$sha = (Get-FileHash $exe -Algorithm SHA256).Hash.ToLower()
Write-Output ("EXE {0} ({1:N0} bytes) sha256 {2}" -f $exe, $size, $sha)

# 3. commit + tag
Push-Location $root
try {
    & $git add -A
    $dirty = & $git status --porcelain
    if ($dirty) {
        & $git commit -m "release v$version"
        if ($LASTEXITCODE -ne 0) { throw "git commit falhou" }
    }
    $tag = "v$version"
    $exists = & $git tag --list $tag
    if (-not $exists) {
        & $git tag -a $tag -m "Fedra Music v$version"
        if ($LASTEXITCODE -ne 0) { throw "git tag falhou" }
    }
    if (-not $NoPush) {
        $prevEap = $ErrorActionPreference
        $ErrorActionPreference = "Continue"
        & $git push origin main
        $pushMain = $LASTEXITCODE
        & $git push origin $tag
        $pushTag = $LASTEXITCODE
        $ErrorActionPreference = $prevEap
        if ($pushMain -ne 0) { throw "git push main falhou" }
        if ($pushTag -ne 0) { throw "git push tag falhou" }
        # 4. GitHub release with the exe attached
        # Release notes: use -NotesFile when given (novidades + correcoes em
        # portugues); always append the exe SHA-256 when it is not in the file.
        $notes = "Fedra Music v$version`n`nSHA-256: $sha"
        if ($NotesFile) {
            if (-not (Test-Path $NotesFile)) { throw "arquivo de notas nao encontrado: $NotesFile" }
            $notes = (Get-Content $NotesFile -Raw -Encoding UTF8).TrimEnd()
            if ($notes -notmatch [regex]::Escape($sha)) {
                $notes = "$notes`n`nSHA-256 do FedraMusic.exe: $sha"
            }
        }
        $prevEap = $ErrorActionPreference
        $ErrorActionPreference = "Continue"
        & $gh release view $tag -R $Repo *> $null
        $relCode = $LASTEXITCODE
        $ErrorActionPreference = $prevEap
        if ($relCode -eq 0) {
            & $gh release upload $tag $exe -R $Repo --clobber
            if ($LASTEXITCODE -ne 0) { throw "gh release upload falhou" }
        } else {
            & $gh release create $tag $exe -R $Repo --title "Fedra Music v$version" --notes $notes
            if ($LASTEXITCODE -ne 0) { throw "gh release create falhou" }
        }
        Write-Output ("OK https://github.com/{0}/releases/tag/{1}" -f $Repo, $tag)
    }
} finally {
    Pop-Location
}
