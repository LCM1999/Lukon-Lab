# Run from an x64 VS Developer PowerShell with the Windows SDK, Rust and Python 3.
[CmdletBinding()]
param([switch]$Offline)
$ErrorActionPreference = 'Stop'
Push-Location (Split-Path -Parent $PSScriptRoot)
try {
    $tools = Join-Path $PWD 'work/tools'
    New-Item -ItemType Directory -Force -Path $tools | Out-Null
    if (Test-Path "$tools/cargo/bin/cargo.exe") {
        $env:CARGO_HOME = "$tools/cargo"
        $env:RUSTUP_HOME = "$tools/rustup"
        $env:Path = "$tools/cargo/bin;$env:Path"
    }
    if (-not (Get-Command nmake.exe -ErrorAction SilentlyContinue)) {
        $vswhere = "${env:ProgramFiles(x86)}/Microsoft Visual Studio/Installer/vswhere.exe"
        $vs = & $vswhere -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
        if (!$vs) { throw "Install Visual Studio Build Tools with x64 C++ and the Windows SDK." }
        Import-Module "$vs/Common7/Tools/Microsoft.VisualStudio.DevShell.dll"
        Enter-VsDevShell -VsInstallPath $vs -SkipAutomaticLocation -DevCmdArguments '-arch=x64 -host_arch=x64' | Out-Null
    }
    $env:CALIBRAW_LIBRAW_ROOT = "$tools/LibRaw"
    $env:LIBCLANG_PATH = "$tools/llvm/clang/native"
    $env:CARGO_PROFILE_DEV_DEBUG = '0'
    if ($Offline) { $env:CARGO_NET_OFFLINE = 'true' }
    if (!(Test-Path "$env:LIBCLANG_PATH/libclang.dll")) {
        if ($Offline) { throw "Missing libclang in work/tools/llvm" }
        python -m pip install --only-binary=:all: --target "$tools/llvm" libclang==18.1.1
        if ($LASTEXITCODE) { throw "libclang installation failed" }
    }
    $recipe = Get-Content scripts/build_libraw.sh -Raw
    $rev = [regex]::Match($recipe, '(?m)^LIBRAW_SOURCE_REVISION=([a-f0-9]{40})').Groups[1].Value
    $digest = [regex]::Match($recipe, '(?m)^LIBRAW_ARCHIVE_SHA256=([a-f0-9]{64})').Groups[1].Value
    if (!$rev -or !$digest -or !(Select-String -Quiet -SimpleMatch $rev Cargo.toml)) {
        throw "Check the pinned LibRaw revision"
    }
    $archive = "$tools/libraw.tar.gz"
    if (!$Offline) {
        python scripts/bootstrap_download.py "https://github.com/LibRaw/LibRaw/archive/$rev.tar.gz" $archive $digest
        if ($LASTEXITCODE) { throw "LibRaw download failed" }
    }
    if ((Get-FileHash $archive).Hash -ne $digest) { throw "LibRaw archive mismatch" }
    $src = $env:CALIBRAW_LIBRAW_ROOT
    $stamp = "$src/lukon-revision.txt"
    if (!(Test-Path $stamp) -or (Get-Content $stamp -Raw).Trim() -ne $rev) {
        New-Item -ItemType Directory -Force -Path $src | Out-Null
        tar -xzf $archive --strip-components=1 -C $src
        if ($LASTEXITCODE) { throw "LibRaw extraction failed" }
        Set-Content $stamp $rev -Encoding ascii
        $rebuild = @('/A')
    } else {
        $rebuild = @()
    }
    $stub = 'packaging/libraw/nikonhe-disabled.cpp'
    $decoder = "$src/src/decoders/nikonhe.cpp"
    if ((Get-FileHash $stub).Hash -ne (Get-FileHash $decoder).Hash) {
        Copy-Item -LiteralPath $stub -Destination $decoder
        (Get-Item $decoder).LastWriteTime = Get-Date
    }
    Push-Location $src
    try {
        nmake.exe @rebuild /f Makefile.msvc lib\libraw_static.lib
        if ($LASTEXITCODE) { throw "LibRaw build failed" }
    } finally { Pop-Location }
    cargo build --locked -p calibraw-cli --bin lukon -p calibraw-ui --bin calibraw -p lukon-camera --bin lukon-receive
    if ($LASTEXITCODE) { throw "Lukon Lab build failed" }
} finally { Pop-Location }
