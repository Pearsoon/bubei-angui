# Local GNU build for this workstation. Use npm run win with a standard MSVC install.
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Set-Location -LiteralPath $root
if (!(Test-Path '.tools\llvm\ld.exe') -or !(Test-Path 'D:\mingw64\bin\gcc.exe')) {
    throw 'This local build needs the project Rust tools and D:\mingw64.'
}
npm.cmd run build
if ($LASTEXITCODE) { throw 'Frontend build failed' }

# Old windres and GCC need an ASCII path. Only unmap the drive we created.
$drive = @('B:', 'R:', 'T:', 'V:') | Where-Object { !(Test-Path "$_\") } | Select-Object -First 1
if (!$drive) { throw 'No free build drive' }
subst.exe $drive $root
if ($LASTEXITCODE) { throw 'Cannot create build drive' }
$icon = Join-Path $env:TEMP ("bubei-" + [guid]::NewGuid() + ".ico")
try {
    Set-Location "$drive\"
    $env:CARGO_HOME = "$pwd\.tools\cargo"
    $env:RUSTUP_HOME = "$pwd\.tools\rustup"
    $triple = 'x86_64-pc-windows-gnu'
    $sysroot = "$drive\.tools\rustup\toolchains\stable-$triple"
    $link = "$sysroot\lib\rustlib\$triple\bin\self-contained"
    $env:Path = "D:\mingw64\bin;$link;$env:CARGO_HOME\bin;$env:Path"
    $env:CC_x86_64_pc_windows_gnu = 'D:\mingw64\bin\gcc.exe'
    $env:CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER = "$link\x86_64-w64-mingw32-gcc.exe"
    $env:RUSTFLAGS = "-C link-self-contained=yes -C link-arg=-LD:\mingw64\x86_64-w64-mingw32\lib --sysroot=$sysroot -C link-arg=-B$drive/.tools/llvm/"
    Copy-Item -LiteralPath 'src-tauri\icons\icon.ico' -Destination $icon
    $env:BUBEI_WIN_ICON = $icon
    cargo test --manifest-path src-tauri/Cargo.toml --lib
    if ($LASTEXITCODE) { throw 'Tests failed' }
    cargo build --manifest-path src-tauri/Cargo.toml --bin bubei-angui --release --features tauri/custom-protocol
    if ($LASTEXITCODE) { throw 'Release build failed' }
    Set-Location -LiteralPath $root
    & .\node_modules\.bin\tauri.cmd bundle --bundles nsis --ci --no-binary-patching
    if ($LASTEXITCODE) { throw 'Installer build failed' }
    & .\scripts\portable.ps1
} finally {
    Set-Location -LiteralPath $root
    subst.exe $drive /D
    if (Test-Path -LiteralPath $icon) { Remove-Item -LiteralPath $icon }
}
