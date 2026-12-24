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
$marker = Get-Item -LiteralPath $flag -Force
$marker.Attributes = $marker.Attributes -bor [IO.FileAttributes]::Hidden
# Never include the portable user's data folder in a distribution archive.
$inputs = $files | ForEach-Object { Join-Path $dest $_ }
$zip = Join-Path $release 'bubei-angui-windows-x64.zip'
$sevenZip = Get-Command 7z.exe -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
if ($sevenZip) {
    # A new archive cannot retain stale files from a previous release.
    $temp = Join-Path $release ([guid]::NewGuid().ToString() + '.zip')
    try {
        & $sevenZip.Source a -tzip -mm=Deflate -mx=9 -mfb=258 -mpass=10 $temp @inputs
        if ($LASTEXITCODE) { throw 'Portable ZIP compression failed' }
        Move-Item -LiteralPath $temp -Destination $zip -Force
    } finally {
        if (Test-Path -LiteralPath $temp) { Remove-Item -LiteralPath $temp }
    }
} else {
    # Compress-Archive skips hidden files.
    Compress-Archive -LiteralPath ($inputs -ne $flag) -DestinationPath $zip -Force
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $archive = [IO.Compression.ZipFile]::Open($zip, 'Update')
    try {
        $archive.CreateEntry($marker.Name).ExternalAttributes = [int]$marker.Attributes
    } finally {
        $archive.Dispose()
    }
}
$installer = Get-ChildItem (Join-Path $src 'bundle\nsis') -Filter '*-setup.exe' -File
if (!$installer) { throw 'NSIS installer missing' }
$installer | Copy-Item -Destination $release
