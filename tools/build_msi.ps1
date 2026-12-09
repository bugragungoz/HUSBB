# Builds the release exe and the Windows Installer package dist\HUSBB-<version>-x64.msi.
#
# Needs WiX Toolset 5 as a .NET tool, once:
#   dotnet tool install --global wix --version 5.0.2
#   wix extension add -g WixToolset.UI.wixext/5.0.2

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Push-Location $root
try {
    $version = (Select-String -Path Cargo.toml -Pattern '^version\s*=\s*"([^"]+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
    cargo build --release
    if ($LASTEXITCODE -ne 0) { throw "cargo build failed" }

    $wix = Get-Command wix -ErrorAction SilentlyContinue
    if (-not $wix) { $wix = Get-Command (Join-Path $env:USERPROFILE '.dotnet\tools\wix.exe') -ErrorAction Stop }

    New-Item -ItemType Directory -Force dist | Out-Null
    $msi = "dist\HUSBB-$version-x64.msi"
    & $wix.Source build installer\husbb.wxs -arch x64 -d "Version=$version" -ext WixToolset.UI.wixext -o $msi
    if ($LASTEXITCODE -ne 0) { throw "wix build failed" }
    Remove-Item dist\*.wixpdb -ErrorAction SilentlyContinue
    Copy-Item target\release\HUSBB.exe "dist\HUSBB-$version.exe" -Force

    Get-ChildItem dist | ForEach-Object {
        '{0}  {1:N1} MB  SHA256 {2}' -f $_.Name, ($_.Length / 1MB), (Get-FileHash $_.FullName -Algorithm SHA256).Hash
    }
}
finally {
    Pop-Location
}
