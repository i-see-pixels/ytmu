# Downloads what ytmu needs on Windows besides Rust crates, into target\windows:
#   mpv\  libmpv-2.dll, and mpv.lib to link to it
#   uv\   uv.exe, which installs Python and yt-dlp on ytmu's first start
# Run this once before building. Run it again to update them.
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue' # drawing it slows downloads down a lot
Set-Location "$PSScriptRoot\..\.."

# Downloads a file from a project's latest release, and checks that it arrived
# as it was uploaded. There is no fixed version, as old mpv builds are deleted.
function Get-ReleaseFile($repository, $pattern, $destination) {
    $headers = @{}
    if ($env:GITHUB_TOKEN) { $headers.Authorization = "Bearer $env:GITHUB_TOKEN" }
    $release = Invoke-RestMethod -Headers $headers `
        "https://api.github.com/repos/$repository/releases/latest"
    $file = @($release.assets | Where-Object name -Match $pattern)[0]
    if (-not $file) { throw "$repository has no file like $pattern" }

    Write-Host "Downloading $($file.name)"
    Invoke-WebRequest -UseBasicParsing $file.browser_download_url -OutFile $destination
    $hash = 'sha256:' + (Get-FileHash $destination -Algorithm SHA256).Hash.ToLower()
    if ($hash -ne $file.digest) { throw "$($file.name) is damaged" }
}

$mpv = New-Item -ItemType Directory -Force target\windows\mpv
$uv = New-Item -ItemType Directory -Force target\windows\uv

Get-ReleaseFile 'zhongfly/mpv-winbuild' '^mpv-dev-lgpl-x86_64-\d+-git-.*\.7z$' "$mpv\mpv.7z"
# 7-Zip if it's there. Otherwise the tar of Windows 11, which reads 7z files too.
if (Get-Command 7z -ErrorAction SilentlyContinue) {
    7z x -y "-o$mpv" "$mpv\mpv.7z" | Out-Null
} else {
    & "$env:SystemRoot\System32\tar.exe" -xf "$mpv\mpv.7z" -C $mpv
}
if ($LASTEXITCODE) { throw 'Could not unpack mpv. Installing 7-Zip may help.' }
# Microsoft's linker understands this file, but looks for another name.
Copy-Item "$mpv\libmpv.dll.a" "$mpv\mpv.lib"

Get-ReleaseFile 'astral-sh/uv' '^uv-x86_64-pc-windows-msvc\.zip$' "$uv\uv.zip"
Expand-Archive -Force "$uv\uv.zip" $uv
