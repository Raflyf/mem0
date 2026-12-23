param(
  [string]$Version = ""
)
$ErrorActionPreference = "Stop"
$Root = Split-Path -Parent $PSScriptRoot
Set-Location $Root

if (-not $Version) {
  $cargo = Get-Content "desktop/Cargo.toml" -Raw
  $m = [regex]::Match($cargo, '(?m)^version\s*=\s*"([^"]+)"')
  if (-not $m.Success) { throw "Could not read version from desktop/Cargo.toml" }
  $Version = $m.Groups[1].Value
}
if ($Version -notmatch '^\d+\.\d+\.\d+$') {
  throw "MSI version must be strict numeric X.Y.Z, got '$Version'"
}

Write-Host "Building mem0-monitor $Version (release)..."
cargo build --release --locked --manifest-path desktop/Cargo.toml
if ($LASTEXITCODE -ne 0) { throw "cargo build failed" }

$meta = cargo metadata --no-deps --format-version 1 --manifest-path desktop/Cargo.toml | ConvertFrom-Json
$exe = Join-Path $meta.target_directory "release\mem0-monitor.exe"
if (-not (Test-Path $exe)) { throw "Built binary not found: $exe" }

$wix = Get-Command wix -ErrorAction SilentlyContinue
if (-not $wix) {
  $toolPath = Join-Path $env:USERPROFILE ".dotnet\tools"
  if (Test-Path (Join-Path $toolPath "wix.exe")) {
    $env:PATH = "$toolPath;$env:PATH"
    $wix = Get-Command wix -ErrorAction SilentlyContinue
  }
}
if (-not $wix) {
  throw "WiX CLI not found. Install it with: dotnet tool install --global wix --version 5.0.2"
}

New-Item -ItemType Directory -Force -Path dist | Out-Null
wix extension add -g WixToolset.UI.wixext/5.0.2
if ($LASTEXITCODE -ne 0) { throw "wix extension add failed" }
wix build packaging/wix/Mem0Monitor.wxs `
  -arch x64 `
  -ext WixToolset.UI.wixext `
  -d "Version=$Version" `
  -d "BinaryPath=$exe" `
  -d "IconPath=$((Resolve-Path 'packaging/assets/mem0.ico').Path)" `
  -d "LicenseRtf=$((Resolve-Path 'packaging/wix/License.rtf').Path)" `
  -d "ArtDir=$((Resolve-Path 'packaging/wix/assets').Path)" `
  -o dist/Mem0Setup.msi
if ($LASTEXITCODE -ne 0) { throw "wix build failed" }

Compress-Archive -Path $exe -DestinationPath "dist/Mem0Monitor-portable-$Version-win64.zip" -Force
Get-Item dist/Mem0Setup.msi, "dist/Mem0Monitor-portable-$Version-win64.zip" | Select-Object Name, Length
