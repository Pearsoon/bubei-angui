$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$src = Join-Path $root 'src-tauri\target\release'
$release = Join-Path $root 'release'
$dest = Join-Path $release 'portable'
New-Item -ItemType Directory -Path $dest -Force | Out-Null
Copy-Item -LiteralPath (Join-Path $src 'bubei-angui.exe') -Destination $dest
$files = @('bubei-angui.exe', 'portable.flag')
$loader = Join-Path $src 'WebView2Loader.dll'
if (Test-Path -LiteralPath $loader) {
    Copy-Item -LiteralPath $loader -Destination $dest
    $files += 'WebView2Loader.dll'
}
$flag = Join-Path $dest 'portable.flag'
if (!(Test-Path -LiteralPath $flag)) { New-Item -ItemType File -Path $flag | Out-Null }
# Never include the portable user's data folder in a distribution archive.
$inputs = $files | ForEach-Object { Join-Path $dest $_ }
Compress-Archive -LiteralPath $inputs -DestinationPath (Join-Path $release 'bubei-angui-windows-x64.zip') -Force
$installer = Get-ChildItem (Join-Path $src 'bundle\nsis') -Filter '*-setup.exe' -File
if (!$installer) { throw 'NSIS installer missing' }
$installer | Copy-Item -Destination $release
