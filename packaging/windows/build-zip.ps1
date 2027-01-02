# Builds target\ytmu-<version>-windows-x64.zip. To use ytmu, unpack it anywhere
# and start ytmu.exe. Needs get-libraries.ps1 to have been run.
$ErrorActionPreference = 'Stop'
Set-Location "$PSScriptRoot\..\.."

cargo build --release --locked
if ($LASTEXITCODE) { throw 'The build failed' }

$version = (cargo pkgid -p ytmu) -replace '.*[#@]'
$folder = 'target\windows\ytmu'
if (Test-Path $folder) { Remove-Item -Recurse $folder }
New-Item -ItemType Directory $folder | Out-Null

Copy-Item target\release\ytmu.exe, target\windows\mpv\libmpv-2.dll, target\windows\uv\uv.exe $folder
Copy-Item -Recurse packaging\licenses "$folder\licenses"

$zip = "target\ytmu-$version-windows-x64.zip"
Compress-Archive -Force $folder $zip
Write-Host "Built $zip"
