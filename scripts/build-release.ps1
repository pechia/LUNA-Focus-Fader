<#
.SYNOPSIS
  Build LUNA Focus Fader v1 release artifacts on Windows:
    1) Portable ZIP (default distribution)
    2) NSIS Installer (.exe, preserves settings/shortcuts on overwrite install)
#>

[CmdletBinding()]
param(
    [switch]$SkipTests
)

$ErrorActionPreference = "Stop"

$RootDir = Split-Path -Parent $PSScriptRoot
Push-Location $RootDir

try {
    $Pkg = Get-Content -Raw -Path (Join-Path $RootDir "package.json") | ConvertFrom-Json
    $Version = $Pkg.version

    Write-Host "==> LUNA Focus Fader v$Version release build" -ForegroundColor Cyan

    if (-not (Test-Path (Join-Path $RootDir "node_modules"))) {
        Write-Host "==> Installing frontend dependencies..."
        npm install
    }

    if (-not $SkipTests) {
        Write-Host "==> Running core Rust unit tests..."
        cargo test --manifest-path (Join-Path $RootDir "src-tauri\crates\focus-fader-core\Cargo.toml")

        Write-Host "==> Running frontend unit tests..."
        npm test
    }

    Write-Host "==> Building Tauri app and NSIS installer (unsigned; SmartScreen warning expected)..."
    npm run tauri build -- --bundles nsis
    if ($LASTEXITCODE -ne 0) {
        throw "tauri build failed with exit code $LASTEXITCODE"
    }

    $ReleaseDir = Join-Path $RootDir "release"
    New-Item -ItemType Directory -Force -Path $ReleaseDir | Out-Null

    $TargetRelease = Join-Path $RootDir "src-tauri\target\release"
    $ExePath = Join-Path $TargetRelease "luna-focus-fader.exe"
    if (-not (Test-Path $ExePath)) {
        throw "Built executable not found at $ExePath"
    }

    # 1. Portable ZIP
    $StageDir = Join-Path $ReleaseDir "LUNA-Focus-Fader-v$Version-portable"
    if (Test-Path $StageDir) {
        Remove-Item -Recurse -Force $StageDir
    }
    New-Item -ItemType Directory -Force -Path $StageDir | Out-Null

    Copy-Item $ExePath (Join-Path $StageDir "LUNA Focus Fader.exe")
    Copy-Item (Join-Path $RootDir "LICENSE") (Join-Path $StageDir "LICENSE")
    Copy-Item (Join-Path $RootDir "THIRD_PARTY_NOTICES.md") (Join-Path $StageDir "THIRD_PARTY_NOTICES.md")

    $ZipPath = Join-Path $ReleaseDir "LUNA-Focus-Fader-v$Version-windows-x64-portable.zip"
    if (Test-Path $ZipPath) {
        Remove-Item -Force $ZipPath
    }
    Compress-Archive -Path (Join-Path $StageDir "*") -DestinationPath $ZipPath -CompressionLevel Optimal
    Remove-Item -Recurse -Force $StageDir

    # 2. NSIS Installer copy
    $NsisDir = Join-Path $TargetRelease "bundle\nsis"
    $NsisExe = Get-ChildItem -Path $NsisDir -Filter "*-setup.exe" -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($null -ne $NsisExe) {
        $DestNsis = Join-Path $ReleaseDir "LUNA-Focus-Fader-v$Version-windows-x64-setup.exe"
        Copy-Item $NsisExe.FullName $DestNsis -Force
        Write-Host "  [OK] NSIS Installer : $DestNsis" -ForegroundColor Green
    } else {
        Write-Warning "NSIS installer not found under $NsisDir"
    }

    Write-Host "  [OK] Portable ZIP   : $ZipPath" -ForegroundColor Green
    Write-Host "==> Build completed." -ForegroundColor Cyan
}
finally {
    Pop-Location
}
