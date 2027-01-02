<#
.SYNOPSIS
  Build LUNA Focus Fader v1 release artifacts on Windows:
    1) Portable ZIP (default distribution)
    2) NSIS Installer (.exe, preserves settings/shortcuts on overwrite install)
.PARAMETER SkipTests
  Skip the unit tests (run them separately).
.PARAMETER Unsigned
  Build without an updater signature. The installer can be signed afterwards with
  "tauri signer sign", so the key does not have to be present during the build.
#>

[CmdletBinding()]
param(
    [switch]$SkipTests,
    [switch]$Unsigned
)

$ErrorActionPreference = "Stop"

$RootDir = Split-Path -Parent $PSScriptRoot
Push-Location $RootDir

try {
    $Pkg = Get-Content -Raw -Path (Join-Path $RootDir "package.json") | ConvertFrom-Json
    $Version = $Pkg.version

    Write-Host "==> LUNA Focus Fader v$Version release build" -ForegroundColor Cyan

    # Without a key the Tauri CLI fails only after the whole build, so stop here instead.
    if (-not $Unsigned -and -not $env:TAURI_SIGNING_PRIVATE_KEY) {
        throw "TAURI_SIGNING_PRIVATE_KEY is not set. Set it, or pass -Unsigned and sign the installer afterwards."
    }

    if (-not (Test-Path (Join-Path $RootDir "node_modules"))) {
        Write-Host "==> Installing frontend dependencies..."
        npm ci
        if ($LASTEXITCODE -ne 0) { throw "npm ci failed with exit code $LASTEXITCODE" }
    }

    if (-not $SkipTests) {
        Write-Host "==> Running core Rust unit tests..."
        cargo test --manifest-path (Join-Path $RootDir "src-tauri\crates\focus-fader-core\Cargo.toml")
        if ($LASTEXITCODE -ne 0) { throw "core tests failed with exit code $LASTEXITCODE" }

        Write-Host "==> Running frontend unit tests..."
        npm test
        if ($LASTEXITCODE -ne 0) { throw "frontend tests failed with exit code $LASTEXITCODE" }
    }

    Write-Host "==> Building Tauri app and NSIS installer (no code-signing certificate; SmartScreen warning expected)..."
    $TargetRelease = Join-Path $RootDir "src-tauri\target\release"
    $NsisDir = Join-Path $TargetRelease "bundle\nsis"
    # Remove this version's earlier output so that only a fresh installer can be picked up.
    Get-ChildItem -Path $NsisDir -Filter "*_${Version}_*-setup.exe*" -ErrorAction SilentlyContinue | Remove-Item -Force
    # --ci: fail instead of waiting for a password prompt.
    $TauriArgs = @("build", "--ci", "--bundles", "nsis")
    if ($Unsigned) { $TauriArgs += "--no-sign" }
    # Panic messages embed source paths; keep this PC's user folder out of the shipped exe.
    $OldFlags = $env:CARGO_ENCODED_RUSTFLAGS
    $env:CARGO_ENCODED_RUSTFLAGS = "--remap-path-prefix=$env:USERPROFILE=~"
    try {
        node (Join-Path $RootDir "node_modules\@tauri-apps\cli\tauri.js") @TauriArgs
    }
    finally {
        $env:CARGO_ENCODED_RUSTFLAGS = $OldFlags
    }
    if ($LASTEXITCODE -ne 0) {
        throw "tauri build failed with exit code $LASTEXITCODE"
    }

    $ReleaseDir = Join-Path $RootDir "release"
    New-Item -ItemType Directory -Force -Path $ReleaseDir | Out-Null

    $ExePath = Join-Path $TargetRelease "luna-focus-fader.exe"
    if (-not (Test-Path $ExePath)) {
        throw "Built executable not found at $ExePath"
    }
    # Rust embeds paths as UTF-8, so compare the UTF-8 bytes (Latin-1 maps each byte to one character).
    $Latin1 = [Text.Encoding]::GetEncoding(28591)
    $ExeText = $Latin1.GetString([IO.File]::ReadAllBytes($ExePath))
    $UserPath = $Latin1.GetString([Text.Encoding]::UTF8.GetBytes($env:USERPROFILE))
    if ($ExeText.IndexOf($UserPath, [StringComparison]::OrdinalIgnoreCase) -ge 0) {
        throw "The executable contains this PC's user folder path"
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
    # The folder keeps installers of earlier versions, so match this version only.
    $NsisExe = Get-ChildItem -Path $NsisDir -Filter "*_${Version}_*-setup.exe" -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($null -eq $NsisExe) {
        throw "NSIS installer for v$Version not found under $NsisDir"
    }
    $DestNsis = Join-Path $ReleaseDir "LUNA-Focus-Fader-v$Version-windows-x64-setup.exe"
    # A signature from an earlier build does not match the new installer.
    if (Test-Path "$DestNsis.sig") { Remove-Item -Force "$DestNsis.sig" }
    Copy-Item $NsisExe.FullName $DestNsis -Force
    Write-Host "  [OK] NSIS Installer : $DestNsis" -ForegroundColor Green
    if (-not $Unsigned) {
        Copy-Item "$($NsisExe.FullName).sig" "$DestNsis.sig" -Force
        Write-Host "  [OK] Signature      : $DestNsis.sig" -ForegroundColor Green
    }

    Write-Host "  [OK] Portable ZIP   : $ZipPath" -ForegroundColor Green
    Write-Host "==> Build completed." -ForegroundColor Cyan
}
finally {
    Pop-Location
}
