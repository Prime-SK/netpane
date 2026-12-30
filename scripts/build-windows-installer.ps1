<#
.SYNOPSIS
    Builds the pure-Rust Netpane Windows binaries (`netpane.exe` + `netpane-daemon.exe`),
    portable release ZIP, and Windows NSIS Installer (.exe).
.DESCRIPTION
    Compiles both `netpane-daemon` and the native GPUI `netpane-desktop` app in release mode
    with zero Node.js or WebView2 dependencies, packages a portable ZIP under
    `target/release/bundle/`, and builds `Netpane-<version>-x64-setup.exe` via NSIS.
#>
param(
    [switch]$RequireInstaller
)

$ErrorActionPreference = "Stop"

$repoRoot = Split-Path -Parent $PSScriptRoot
Set-Location $repoRoot

$version = "0.1.0"
$cargoToml = Get-Content (Join-Path $repoRoot "Cargo.toml") -Raw
if ($cargoToml -match 'version\s*=\s*"([^"]+)"') {
    $version = $Matches[1]
}

Write-Host "[1/3] Building pure-Rust netpane-daemon + netpane (GPUI release)..." -ForegroundColor Cyan
cargo build --release -p netpane-daemon -p netpane-desktop
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

$bundleDir = Join-Path $repoRoot "target\release\bundle"
$stageDir = Join-Path $bundleDir "portable-stage"
New-Item -ItemType Directory -Force -Path $bundleDir | Out-Null
if (Test-Path $stageDir) { Remove-Item -Recurse -Force $stageDir }
New-Item -ItemType Directory -Force -Path $stageDir | Out-Null

Write-Host "[2/3] Packaging portable ZIP archive..." -ForegroundColor Cyan
Copy-Item -Force (Join-Path $repoRoot "target\release\netpane.exe") $stageDir
Copy-Item -Force (Join-Path $repoRoot "target\release\netpane-daemon.exe") $stageDir
Copy-Item -Force (Join-Path $repoRoot "LICENSE") $stageDir
Copy-Item -Force (Join-Path $repoRoot "THIRD_PARTY_NOTICES.md") $stageDir

$zipPath = Join-Path $bundleDir "Netpane-$version-windows-x64-portable.zip"
if (Test-Path $zipPath) { Remove-Item -Force $zipPath }
Compress-Archive -Path (Join-Path $stageDir "*") -DestinationPath $zipPath
Remove-Item -Recurse -Force $stageDir
Write-Host "Portable archive ready: $zipPath" -ForegroundColor Green

$makensisPath = $null
$cmd = Get-Command makensis -ErrorAction SilentlyContinue
if ($cmd) {
    $makensisPath = $cmd.Source
} else {
    foreach ($candidate in @(
        "C:\Program Files (x86)\NSIS\makensis.exe",
        "C:\Program Files\NSIS\makensis.exe"
    )) {
        if (Test-Path $candidate) {
            $makensisPath = $candidate
            break
        }
    }
}

if ($makensisPath) {
    Write-Host "[3/3] Building Windows NSIS Installer (.exe) via $makensisPath..." -ForegroundColor Cyan
    & $makensisPath "/DVERSION=$version" (Join-Path $repoRoot "installer\netpane.nsi")
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    Write-Host "Installer ready under $bundleDir" -ForegroundColor Green
} elseif ($RequireInstaller) {
    Write-Error "makensis.exe was not found on PATH or in Program Files\NSIS, and -RequireInstaller was specified."
    exit 1
} else {
    Write-Host "[3/3] Skipping NSIS .exe (makensis not found; portable ZIP was built cleanly)." -ForegroundColor Yellow
}
