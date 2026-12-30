<#
.SYNOPSIS
    Builds the release Netpane Windows daemon + Tauri v2 desktop installers (.exe NSIS & .msi).
.DESCRIPTION
    Compiles `netpane-daemon.exe` in release mode, stages it alongside the desktop app bundle,
    and runs `npm run tauri build` to produce clean Windows installers under
    `target/release/bundle/`.
#>
$ErrorActionPreference = "Stop"

$repoRoot = Split-Path -Parent $PSScriptRoot
Set-Location $repoRoot

Write-Host "[1/3] Building netpane-daemon (release)..." -ForegroundColor Cyan
cargo build --release -p netpane-daemon
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

$stageDir = Join-Path $repoRoot "apps\desktop\src-tauri\resources"
New-Item -ItemType Directory -Force -Path $stageDir | Out-Null
Copy-Item -Force (Join-Path $repoRoot "target\release\netpane-daemon.exe") (Join-Path $stageDir "netpane-daemon.exe")

Write-Host "[2/3] Installing & building desktop frontend..." -ForegroundColor Cyan
Set-Location (Join-Path $repoRoot "apps\desktop")
npm ci
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

Write-Host "[3/3] Packaging Tauri v2 Windows installers (NSIS .exe + MSI)..." -ForegroundColor Cyan
npm run tauri build
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

Write-Host "Done! Installers are ready under target\release\bundle\" -ForegroundColor Green
