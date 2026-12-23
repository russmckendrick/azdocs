<#
.SYNOPSIS
  Makes the Windows installer from a built azdocs.exe and azdocs-launcher.exe.
.PARAMETER Folder
  Where the two programs are. Sign them first.
.PARAMETER Notices
  The licences, from scripts/notices.sh.
.PARAMETER Out
  The .msi to write.
#>
param(
    [Parameter(Mandatory)][string]$Folder,
    [Parameter(Mandatory)][string]$Notices,
    [Parameter(Mandatory)][string]$Out
)
$ErrorActionPreference = "Stop"
$root = Split-Path $PSScriptRoot -Parent
$found = Select-String -Path "$root/Cargo.toml" -Pattern '^version = "([0-9]+\.[0-9]+\.[0-9]+)' | Select-Object -First 1
if (-not $found) { throw "Cargo.toml has no version" }

if (-not (Get-Command wix -ErrorAction SilentlyContinue)) {
    # WiX 5 is the last version that is free for everyone.
    dotnet tool install --global wix --version 5.0.2
    if ($LASTEXITCODE -ne 0) { throw "WiX did not install" }
    $env:PATH += ";$env:USERPROFILE\.dotnet\tools"
}
$folder = (Resolve-Path $Folder).Path
wix build "$root/packaging/windows/azdocs.wxs" -arch x64 -o $Out `
    -d "Version=$($found.Matches[0].Groups[1].Value)" `
    -d "Exe=$folder\azdocs.exe" `
    -d "Launcher=$folder\azdocs-launcher.exe" `
    -d "Icon=$root\packaging\windows\AppIcon.ico" `
    -d "Notices=$((Resolve-Path $Notices).Path)"
if ($LASTEXITCODE -ne 0) { throw "WiX could not make the installer" }
