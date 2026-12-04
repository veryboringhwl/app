param(
    [switch]$Release,
    [switch]$NoStart
)

$ErrorActionPreference = "Stop"

$root = Split-Path -Parent $PSScriptRoot
$profile = if ($Release) { "release" } else { "debug" }
$bin = Join-Path $root "target\$profile"
$cli = Join-Path $bin "spicetify.exe"

if (Test-Path $cli) {
    & $cli daemon stop *> $null
} else {
    Get-Process spicetify-daemon -ErrorAction SilentlyContinue | Stop-Process -Force
}

Push-Location $root
try {
    $cargo = @("build")
    if ($Release) {
        $cargo += "--release"
    }
    & cargo @cargo
    if ($LASTEXITCODE -ne 0) {
        exit $LASTEXITCODE
    }
} finally {
    Pop-Location
}

if (-not $NoStart) {
    & $cli daemon start
    if ($LASTEXITCODE -ne 0) {
        exit $LASTEXITCODE
    }
    Write-Host "daemon dev loop ready ($profile)"
}
