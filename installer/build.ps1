<#
  Builds the app and its installer:
  target/installer/MchoseAudioSwitcher-Setup-<version>.exe

  Usage (PowerShell 7):  ./installer/build.ps1 [-Version 0.1.5]

  -Version makes a release build: the .exe carries that number and checks for
  updates. Without it, the number comes from Cargo.toml and the app never
  checks for updates, so a local installer cannot replace itself with the
  published release. Requires Rust and Inno Setup 6
  (winget install JRSoftware.InnoSetup). The release workflow runs this script
  with -Version.
#>
param([string]$Version)

$ErrorActionPreference = 'Stop'
Set-Location (Split-Path $PSScriptRoot)

$release = [bool]$Version
if (-not $release) {
    $Version = [regex]::Match((Get-Content Cargo.toml -Raw), '(?m)^version\s*=\s*"([^"]+)"').Groups[1].Value
}
if ($Version -notmatch '^\d+\.\d+\.\d+$') { throw "invalid version '$Version'" }

# build.rs writes this number into the .exe and turns the updater on; without
# it, build.rs takes the number from Cargo.toml and leaves the updater off.
if ($release) { $env:APP_VERSION = $Version } else { Remove-Item env:APP_VERSION -ErrorAction SilentlyContinue }
try {
    cargo build --release --locked
    if ($LASTEXITCODE) { throw 'cargo build failed' }
} finally {
    Remove-Item env:APP_VERSION -ErrorAction SilentlyContinue
}

$iscc = @(
    (Get-Command iscc -ErrorAction SilentlyContinue)?.Source
    "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe"
    "$env:ProgramFiles\Inno Setup 6\ISCC.exe"
    "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe"
) | Where-Object { $_ -and (Test-Path $_) } | Select-Object -First 1
if (-not $iscc) { throw 'Inno Setup 6 not found (winget install JRSoftware.InnoSetup)' }

& $iscc /Qp "/DAppVersion=$Version" installer/setup.iss
if ($LASTEXITCODE) { throw 'ISCC failed' }
