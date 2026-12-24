$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$src = Join-Path $root 'src-tauri\target\release'
$release = Join-Path $root 'release'
$dest = Join-Path $release 'portable'
New-Item -ItemType Directory -Path (Join-Path $dest 'data') -Force | Out-Null
Copy-Item -LiteralPath (Join-Path $src 'bubei-angui.exe') -Destination $dest
$files = @('bubei-angui.exe')
$loader = Join-Path $src 'WebView2Loader.dll'
if (Test-Path -LiteralPath $loader) {
    Copy-Item -LiteralPath $loader -Destination $dest
    $files += 'WebView2Loader.dll'
}
# Never include the portable user's data folder in a distribution archive.
$inputs = @($files | ForEach-Object { Join-Path $dest $_ })
$zip = Join-Path $release 'bubei-angui-windows-x64.zip'
$sevenZip = Get-Command 7z.exe -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
$temp = Join-Path $release ([guid]::NewGuid().ToString() + '.zip')
try {
    if ($sevenZip) {
        & $sevenZip.Source a -tzip -mm=Deflate -mx=9 -mfb=258 -mpass=10 $temp @inputs
        if ($LASTEXITCODE) { throw 'Portable ZIP compression failed' }
    } else {
        Compress-Archive -LiteralPath $inputs -DestinationPath $temp
    }
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $archive = [IO.Compression.ZipFile]::Open($temp, 'Update')
    try {
        $archive.CreateEntry('data/') | Out-Null
    } finally {
        $archive.Dispose()
    }
    Move-Item -LiteralPath $temp -Destination $zip -Force
} finally {
    if (Test-Path -LiteralPath $temp) { Remove-Item -LiteralPath $temp }
}
$installer = Get-ChildItem (Join-Path $src 'bundle\nsis') -Filter '*-setup.exe' -File
if (!$installer) { throw 'NSIS installer missing' }
$installer | Copy-Item -Destination $release
