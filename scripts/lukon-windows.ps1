# Run from an x64 VS Developer PowerShell with the Windows SDK, Rust and Python 3.
#
# Nikon HE/HE* decoding is selected at build time with the LUKON_NIKON_HE
# environment variable (a script argument is not used):
#   disabled (default)  compile packaging/libraw/nikonhe-disabled.cpp; HE/HE*
#                       open only for their metadata and preview and are
#                       refused for editing.
#   upstream            compile the pinned archive's original decoder.
# Both implementations expose the same libraw image path and symbol names.
# Each mode builds from its own copy of the checksum-verified clean source
# into its own native library directory and Cargo target directory, so a
# switch never reuses the other mode's objects, libraries or executables.
[CmdletBinding()]
param([switch]$Offline)
$ErrorActionPreference = 'Stop'
Push-Location (Split-Path -Parent $PSScriptRoot)
try {
    $requestedMode = $env:LUKON_NIKON_HE
    $nikonHe = if ([string]::IsNullOrWhiteSpace($requestedMode)) { 'disabled' } else { $requestedMode.Trim() }
    if ($nikonHe -cnotin @('disabled', 'upstream')) {
        throw "LUKON_NIKON_HE must be 'disabled' or 'upstream' (got '$requestedMode')"
    }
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
    $upstreamDecoderHash = [regex]::Match($recipe, '(?m)^NIKON_HE_UPSTREAM_SHA256=([a-f0-9]{64})').Groups[1].Value
    $disabledDecoderHash = [regex]::Match($recipe, '(?m)^NIKON_HE_DISABLED_SHA256=([a-f0-9]{64})').Groups[1].Value
    if (!$rev -or !$digest -or !$upstreamDecoderHash -or !$disabledDecoderHash -or !(Select-String -Quiet -SimpleMatch $rev Cargo.toml)) {
        throw "Check the pinned LibRaw revision"
    }
    $archive = "$tools/libraw.tar.gz"
    if (!$Offline) {
        python scripts/bootstrap_download.py "https://github.com/LibRaw/LibRaw/archive/$rev.tar.gz" $archive $digest
        if ($LASTEXITCODE) { throw "LibRaw download failed" }
    }
    if ((Get-FileHash $archive).Hash -ne $digest) { throw "LibRaw archive mismatch" }

    # The extraction is the clean, unmodified source for every mode. The old
    # single-version lukon-revision.txt is deliberately ignored: it was written
    # before the decoder could be switched, so it cannot identify this source.
    $src = "$tools/LibRaw"
    $sourceStamp = "$src/calibraw-source-revision.txt"
    $expectedSourceStamp = "$rev $digest"
    $cleanDecoder = "$src/src/decoders/nikonhe.cpp"
    $clean = (Test-Path $sourceStamp) `
        -and ((Get-Content -LiteralPath $sourceStamp -Raw).Trim() -eq $expectedSourceStamp) `
        -and (Test-Path $cleanDecoder) `
        -and ((Get-FileHash -LiteralPath $cleanDecoder).Hash.ToLower() -eq $upstreamDecoderHash)
    if (!$clean) {
        if (Test-Path $src) {
            Write-Host "Resetting the LibRaw clean source at $src"
            Remove-Item -LiteralPath $src -Recurse -Force
        }
        # Extract regular files through the standard library rather than tar's
        # archive mode bits or tar.exe: some Windows sandboxes revoke access to
        # directories created with a 0700 mode, and tar.exe can be unavailable.
        $extractScript = "$tools/libraw-extract.py"
        $extractCode = @'
import os, shutil, sys, tarfile
archive, dest = sys.argv[1], sys.argv[2]
with tarfile.open(archive, "r:gz") as tar:
    for member in tar:
        parts = member.name.split("/", 1)
        if len(parts) != 2 or not parts[1] or not member.isfile():
            continue
        target = os.path.join(dest, *parts[1].split("/"))
        os.makedirs(os.path.dirname(target), exist_ok=True)
        with tar.extractfile(member) as source, open(target, "wb") as output:
            shutil.copyfileobj(source, output)
        os.utime(target, (member.mtime, member.mtime))
'@
        Set-Content -LiteralPath $extractScript -Value $extractCode -Encoding utf8
        python $extractScript $archive $src
        if ($LASTEXITCODE) { throw "LibRaw extraction failed" }
        if ((Get-FileHash -LiteralPath $cleanDecoder).Hash.ToLower() -ne $upstreamDecoderHash) {
            throw "The extracted LibRaw archive does not contain the pinned upstream nikonhe.cpp"
        }
        Set-Content -LiteralPath $sourceStamp -Value $expectedSourceStamp -Encoding ascii
    }

    $stub = (Resolve-Path 'packaging/libraw/nikonhe-disabled.cpp').Path
    if ((Get-FileHash -LiteralPath $stub).Hash.ToLower() -ne $disabledDecoderHash) {
        throw "packaging/libraw/nikonhe-disabled.cpp does not match the pinned disabled decoder digest"
    }
    $expectedDecoderHash = if ($nikonHe -eq 'upstream') { $upstreamDecoderHash } else { $disabledDecoderHash }
    $buildRoot = "$tools/libraw-build/$nikonHe"
    $record = "$buildRoot/calibraw-nikon-he-build.txt"
    $buildDecoder = "$buildRoot/src/decoders/nikonhe.cpp"
    $buildLibrary = "$buildRoot/lib/libraw_static.lib"

    function Get-BuildRecord {
        param([string]$Path)
        $fields = @{}
        if (Test-Path -LiteralPath $Path) {
            foreach ($line in Get-Content -LiteralPath $Path) {
                $separator = $line.IndexOf('=')
                if ($separator -gt 0) { $fields[$line.Substring(0, $separator).Trim()] = $line.Substring($separator + 1).Trim() }
            }
        }
        return $fields
    }
    function Test-NikonHeBuild {
        if (!(Test-Path -LiteralPath "$buildRoot/Makefile.msvc") -or !(Test-Path -LiteralPath $buildDecoder) -or !(Test-Path -LiteralPath $buildLibrary)) { return $false }
        $recordFields = Get-BuildRecord $record
        if ($recordFields['schema'] -ne '1' -or $recordFields['mode'] -ne $nikonHe -or $recordFields['revision'] -ne $rev) { return $false }
        if ($recordFields['decoder_sha256'] -ne $expectedDecoderHash) { return $false }
        if ((Get-FileHash -LiteralPath $buildDecoder).Hash.ToLower() -ne $expectedDecoderHash) { return $false }
        return $recordFields['library_sha256'] -eq (Get-FileHash -LiteralPath $buildLibrary).Hash.ToLower()
    }

    if (!(Test-NikonHeBuild)) {
        Write-Host "Staging LibRaw ($nikonHe) from the clean source at $src"
        if (Test-Path -LiteralPath $buildRoot) {
            Remove-Item -LiteralPath $buildRoot -Recurse -Force
        }
        New-Item -ItemType Directory -Force -Path (Split-Path -Parent $buildRoot) | Out-Null
        Copy-Item -LiteralPath $src -Destination $buildRoot -Recurse -Force
        if ($nikonHe -eq 'upstream') {
            if ((Get-FileHash -LiteralPath $buildDecoder).Hash.ToLower() -ne $upstreamDecoderHash) {
                throw "The upstream LibRaw build copy does not contain the pinned nikonhe.cpp"
            }
        } else {
            Copy-Item -LiteralPath $stub -Destination $buildDecoder -Force
            if ((Get-FileHash -LiteralPath $buildDecoder).Hash.ToLower() -ne $disabledDecoderHash) {
                throw "Could not stage the disabled Nikon HE decoder"
            }
            (Get-Item -LiteralPath $buildDecoder).LastWriteTime = Get-Date
        }
    }

    # Never leave a previous record behind if the native build fails below.
    if (Test-Path -LiteralPath $record) { Remove-Item -LiteralPath $record -Force }
    Push-Location $buildRoot
    try {
        # nmake tracks object/lib timestamps inside this per-mode directory.
        # First use of a mode compiles the whole archive (including
        # nikonhe_st.obj) here; later runs are incremental within that mode.
        nmake.exe /f Makefile.msvc lib\libraw_static.lib
        if ($LASTEXITCODE) { throw "LibRaw build failed ($nikonHe)" }
    } finally { Pop-Location }
    if (!(Test-Path -LiteralPath $buildLibrary)) { throw "LibRaw did not produce $buildLibrary" }
    $actualDecoderHash = (Get-FileHash -LiteralPath $buildDecoder).Hash.ToLower()
    if ($actualDecoderHash -ne $expectedDecoderHash) { throw "LibRaw's compiled decoder source changed unexpectedly" }
    $libraryHash = (Get-FileHash -LiteralPath $buildLibrary).Hash.ToLower()
    $buildRecordLines = @(
        'schema=1'
        "mode=$nikonHe"
        "revision=$rev"
        "decoder_sha256=$actualDecoderHash"
        "library_sha256=$libraryHash"
    ) | Set-Content -LiteralPath $record -Encoding ascii
    Write-Host "LibRaw ${nikonHe}: library sha256=$libraryHash decoder sha256=$actualDecoderHash"

    $env:CALIBRAW_LIBRAW_ROOT = $buildRoot
    # Keep native libraries, Rust outputs and packaging inputs of the two modes
    # apart. Cargo must not move a fingerprinted build script/object cache from
    # one decoder implementation to the other.
    $targetDir = "$PWD/target/nikon-he/$nikonHe"
    $env:CARGO_TARGET_DIR = $targetDir
    cargo build --locked -p calibraw-cli --bin lukon -p calibraw-ui --bin calibraw -p lukon-camera --bin lukon-receive
    if ($LASTEXITCODE) { throw "Lukon Lab build failed ($nikonHe)" }

    $binaryInfo = @()
    # The Windows UI presents through DX12 + DirectComposition to keep DWM in
    # the path of windowed VRR modes. Its view-transform shader needs DXC;
    # wgpu loads dxcompiler.dll from beside the application before trying FXC.
    $sdkBin = if ($env:WindowsSdkVerBinPath) { Join-Path $env:WindowsSdkVerBinPath 'x64' } else { $null }
    if (!$sdkBin) { throw 'WindowsSdkVerBinPath is not set; run from a Windows SDK developer environment' }
    foreach ($runtime in @('dxcompiler.dll', 'dxil.dll')) {
        $runtimeSource = Join-Path $sdkBin $runtime
        $runtimeDestination = Join-Path "$targetDir/debug" $runtime
        if (Test-Path -LiteralPath $runtimeSource) {
            Copy-Item -LiteralPath $runtimeSource -Destination $runtimeDestination -Force
        } elseif (!(Test-Path -LiteralPath $runtimeDestination)) {
            throw "Missing DXC runtime $runtimeSource; install the DirectX Shader Compiler component of the Windows SDK."
        }
        $binaryInfo += "$runtime sha256=$((Get-FileHash -LiteralPath $runtimeDestination).Hash.ToLower())"
    }
    foreach ($binary in @('lukon.exe', 'calibraw.exe', 'lukon-receive.exe')) {
        $binaryPath = "$targetDir/debug/$binary"
        if (!(Test-Path -LiteralPath $binaryPath)) { throw "Missing built binary $binaryPath" }
        $binaryInfo += "$binary sha256=$((Get-FileHash -LiteralPath $binaryPath).Hash.ToLower())"
    }
    # Read the toolchain identity from files instead of capturing native
    # command output: some Windows sandboxes deny the pipes PowerShell uses
    # for native-command output capture.
    $rustSettings = "$env:RUSTUP_HOME/settings.toml"
    $rustToolchain = 'unknown'
    if (Test-Path -LiteralPath $rustSettings) {
        $rustToolchain = ([regex]::Match((Get-Content -LiteralPath $rustSettings -Raw), '(?m)^default_toolchain\s*=\s*"([^"]+)"').Groups[1].Value)
        if (!$rustToolchain) { $rustToolchain = 'unknown' }
    }
    $targetTriple = 'x86_64-pc-windows-msvc'
    $vcTools = if ($env:VCToolsVersion) { $env:VCToolsVersion } else { 'unknown' }
    $buildRecordLines = @(
        'schema=1'
        "mode=$nikonHe"
        "revision=$rev"
        "decoder_sha256=$actualDecoderHash"
        "library_sha256=$libraryHash"
        'profile=debug'
        "target=$targetTriple"
        "rust_toolchain=$rustToolchain"
        "msvc_tools=$vcTools"
        'decode_flags=/DLIBRAW_NODLL /DLIBRAW_BUILDLIB /EHsc /MP /MD /O2 /W0'
        "libraw_root=$buildRoot"
        "libraw_target=$targetDir"
    ) + $binaryInfo
    $buildRecordLines | Set-Content -LiteralPath "$targetDir/calibraw-windows-build.txt" -Encoding utf8
    Write-Host "Lukon Lab ($nikonHe) built into $targetDir/debug"
} finally { Pop-Location }
