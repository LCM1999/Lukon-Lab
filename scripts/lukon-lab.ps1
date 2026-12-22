# Local ARM64 editor build. Uses the full Rust/egui application with LibRaw.
# The optional Lensfun database is not staged. The Android runtime includes Dawn.
[CmdletBinding()]
param([switch]$PackageOnly, [switch]$Offline, [switch]$AdaptiveIcon, [switch]$Release)
$ErrorActionPreference='Stop'
Push-Location (Split-Path -Parent $PSScriptRoot)
try {
    function Invoke-LabBuildTool {
        $program=$args[0]
        $arguments=$args[1..($args.Length-1)]
        & $program @arguments
        if ($LASTEXITCODE) { throw "$program failed ($LASTEXITCODE)" }
    }
    $tools="$PWD\work\tools"
    $full="$PWD\work\full"
    $sdk="$tools\android-sdk"
    $requestedNikonHe = $env:LUKON_NIKON_HE
    $nikonHe = if ([string]::IsNullOrWhiteSpace($requestedNikonHe)) { 'disabled' } else { $requestedNikonHe.Trim() }
    if ($nikonHe -cnotin @('disabled', 'upstream')) {
        throw "LUKON_NIKON_HE must be 'disabled' or 'upstream' (got '$requestedNikonHe')"
    }
    # Native objects, libraw.a, Cargo outputs and the build record are kept per
    # mode so a switch never reuses the other Nikon HE implementation.
    $rawRoot="$full\raw\$nikonHe"
    $targetDir="$PWD\target\android-nikon-he\$nikonHe"
    $buildRecord="$full\android-local-build.txt"
    $env:JAVA_HOME="$tools\java-check\jdk-17.0.21.1+2"
    $env:CARGO_HOME="$tools\cargo"
    $env:RUSTUP_HOME="$tools\rustup"
    $env:ANDROID_NDK_HOME="$sdk\ndk\28.2.13676358"
    $env:LIBCLANG_PATH="$tools\llvm\clang\native"
    $env:Path="$env:CARGO_HOME\bin;$env:JAVA_HOME\bin;$sdk\build-tools\35.0.0;$env:Path"
    $llvm="$env:ANDROID_NDK_HOME\toolchains\llvm\prebuilt\windows-x86_64\bin"
    $env:CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$llvm\clang.exe"
    $env:CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS='-C link-arg=--target=aarch64-linux-android26 -C link-arg=-Wl,-z,max-page-size=16384 -C link-arg=-lc++_shared'
    $env:CC_aarch64_linux_android="$llvm\clang.exe"
    $env:CFLAGS_aarch64_linux_android="--target=aarch64-linux-android26"
    $env:AR_aarch64_linux_android="$llvm\llvm-ar.exe"
    $resource=(& "$llvm\clang.exe" -print-resource-dir).Trim().Replace('\','/')
    $env:BINDGEN_EXTRA_CLANG_ARGS='--target=aarch64-linux-android26 --sysroot="'+$llvm+'\..\sysroot" -resource-dir="'+$resource+'"'
    $env:CALIBRAW_LIBRAW_ROOT="$rawRoot"
    $env:CARGO_TARGET_DIR="$targetDir"
    $env:CALIBRAW_LOCAL_ANDROID="1"
    $env:CARGO_PROFILE_DEV_DEBUG='0'
    $env:CARGO_PROFILE_DEV_OPT_LEVEL='1'
    $env:CARGO_INCREMENTAL='0'
    $env:ORT_LIB_LOCATION="$full\ort"
    $env:ORT_PREFER_DYNAMIC_LINK="1"
    if($Offline){$env:CARGO_NET_OFFLINE='true'}
    New-Item -ItemType Directory -Force "$full\ort","$PWD\work\phone"|Out-Null
    # The Maven build omits WebGPU. Reuse just the runtime built by the
    # matching upstream release from android/app/src/main/cpp/cmake/OnnxRuntime.cmake.
    $runtime = "$full\ort\libonnxruntime.so"
    $expected = '54E9239B4F57602592DF5FBA2916FCAABC454962B69008263178B79821FB5800'
    if (!(Test-Path $runtime) -or (Get-FileHash $runtime).Hash -ne $expected) {
        $archive = "$PWD\work\brand\upstream.apk"
        if (!(Test-Path $archive) -and !$Offline) {
            New-Item -ItemType Directory -Force "$PWD\work\brand" | Out-Null
            Invoke-LabBuildTool curl.exe -fsSL --retry 2 https://github.com/Duecki1/CalibRaw/releases/download/v1.6.1/CalibRaw-release-arm64-v8a.apk -o $archive
        }
        if ((Get-FileHash $archive).Hash -ne 'F0B45BE19BF5365081658408D1D60400F0EAF0BC117538559657606AD6ECA3A5') {throw 'Upstream release checksum mismatch'}
        Invoke-LabBuildTool tar -xf $archive --strip-components=2 -C "$full\ort" lib/arm64-v8a/libonnxruntime.so
        if ((Get-FileHash $runtime).Hash -ne $expected) {throw 'WebGPU runtime checksum mismatch'}
    }
    $profile='debug'
    $manifestVersion='android:versionCode="1000716" android:versionName="1.6.1-local"'
    $debuggable='true'
    if($Release){
        $profile='release'
        $manifestVersion='android:versionCode="1000717" android:versionName="0.1.0"'
        $debuggable='false'
        if (!$env:CALIBRAW_ANDROID_KEYSTORE_PATH -or !$env:CALIBRAW_ANDROID_STORE_PASSWORD -or
            !$env:CALIBRAW_ANDROID_KEY_ALIAS -or !$env:CALIBRAW_ANDROID_KEY_PASSWORD) {
            throw 'Release signing requires all four CALIBRAW_ANDROID_* signing variables.'
        }
        if (!(Test-Path -LiteralPath $env:CALIBRAW_ANDROID_KEYSTORE_PATH -PathType Leaf)) {
            throw 'Missing release keystore'
        }
        if (!(Test-Path -LiteralPath 'THIRD_PARTY_LICENSES.md' -PathType Leaf)) {
            throw 'Generate THIRD_PARTY_LICENSES.md with scripts/generate_licenses.sh first.'
        }
    }
    if(!$PackageOnly){
        Invoke-LabBuildTool python scripts/lukon-android-raw.py
        $buildArgs=@('build','--locked','--target','aarch64-linux-android','-p','calibraw-ui','--lib','--features','fdroid')
        if($Release){$buildArgs+='--release'}
        Invoke-LabBuildTool cargo @buildArgs
        $soPath="$targetDir\aarch64-linux-android\$profile\libcalibraw.so"
        if(!(Test-Path -LiteralPath $soPath)){throw "Missing Android Rust library $soPath"}
        $rawLibrary="$rawRoot\lib\libraw.a"
        if(!(Test-Path -LiteralPath $rawLibrary)){throw "Missing ARM64 LibRaw archive $rawLibrary"}
        @(
            'schema=1'
            "mode=$nikonHe"
            "profile=$profile"
            "target_dir=$targetDir"
            "so_sha256=$((Get-FileHash -LiteralPath $soPath -Algorithm SHA256).Hash.ToLower())"
            "libraw_sha256=$((Get-FileHash -LiteralPath $rawLibrary -Algorithm SHA256).Hash.ToLower())"
        ) | Set-Content -LiteralPath $buildRecord -Encoding ascii
    }
    $soPath="$targetDir\aarch64-linux-android\$profile\libcalibraw.so"
    if($PackageOnly){
        # Packaging only takes the library of the last full build of this exact
        # mode. A missing record, another mode or a changed library stops here.
        if(!(Test-Path -LiteralPath $buildRecord)){throw "No Android build record at $buildRecord; run a full build first"}
        $record=@{}
        foreach($line in Get-Content -LiteralPath $buildRecord){
            $separator=$line.IndexOf('=')
            if($separator -gt 0){$record[$line.Substring(0,$separator)]=$line.Substring($separator+1)}
        }
        if($record['schema'] -ne '1' -or $record['mode'] -ne $nikonHe){
            throw "Android build record mode '$($record['mode'])' does not match requested mode '$nikonHe'"
        }
        if($record['profile'] -ne $profile){
            throw "Android build record profile '$($record['profile'])' does not match '$profile'"
        }
        if(!(Test-Path -LiteralPath $soPath)){throw "Missing packaged Android Rust library $soPath"}
        $actualSoHash=(Get-FileHash -LiteralPath $soPath -Algorithm SHA256).Hash.ToLower()
        if($record['so_sha256'] -ne $actualSoHash){
            throw "Android Rust library digest $actualSoHash does not match the last full $nikonHe build's record"
        }
    }
    $out="$full\apk-$([guid]::NewGuid().ToString('N').Substring(0,8))"
    $abi="$out\lib\arm64-v8a"
    $src="$PWD\android\app\src\main"
    $jar="$sdk\platforms\android-36\android.jar"
    New-Item -ItemType Directory -Force $abi,"$out\classes","$out\gen"|Out-Null
    $manifest=(Get-Content -Raw -Encoding UTF8 "$src\AndroidManifest.xml").Replace('<manifest ', '<manifest package="de.duecki.calibraw" '+$manifestVersion+' ').Replace('<application','<application android:debuggable="'+$debuggable+'" android:extractNativeLibs="true"')
    [IO.File]::WriteAllText("$out\AndroidManifest.xml",$manifest)
    # HONOR's square mask exposes all four corners. For this local package
    # select the rounded PNGs without changing the standard Gradle resources.
    $resources = "$src\res"
    if (!$AdaptiveIcon) {
        New-Item -ItemType Directory -Path "$out\res" | Out-Null
        Get-ChildItem -LiteralPath $resources -Directory |
            Where-Object Name -ne 'mipmap-anydpi-v26' |
            Copy-Item -Destination "$out\res" -Recurse
        $resources = "$out\res"
    }
    Invoke-LabBuildTool aapt2 compile --dir $resources -o "$out\res.zip"
    Invoke-LabBuildTool aapt2 link -I $jar --manifest "$out\AndroidManifest.xml" --min-sdk-version 26 --target-sdk-version 36 --rename-manifest-package app.lukon.lab --java "$out\gen" -o "$out\unsigned.apk" "$out\res.zip"
    $files=(Get-ChildItem "$src\java","$out\gen" -Recurse -Filter '*.java').FullName
    & javac -encoding UTF-8 --release 17 -classpath $jar -d "$out\classes" @files
    if($LASTEXITCODE){throw 'Java compilation failed'}
    Invoke-LabBuildTool jar cf "$out\activities.jar" -C "$out\classes" .
    Invoke-LabBuildTool d8.bat --lib $jar --min-api 26 --output $out "$out\activities.jar"
    Copy-Item -LiteralPath "$full\ort\libonnxruntime.so","$llvm\..\sysroot\usr\lib\aarch64-linux-android\libc++_shared.so",$soPath -Destination $abi
    foreach($lib in Get-ChildItem $abi -Filter '*.so'){Invoke-LabBuildTool "$llvm\llvm-strip.exe" --strip-debug $lib.FullName}
    Invoke-LabBuildTool jar uMf "$out\unsigned.apk" -C $out classes.dex -C $out lib
    Invoke-LabBuildTool zipalign -f -P 16 4 "$out\unsigned.apk" "$out\aligned.apk"
    if($Release){
        $apk="$PWD\work\phone\Lukon-Lab-0.1.0-arm64-v8a.apk"
        Invoke-LabBuildTool apksigner.bat sign --ks $env:CALIBRAW_ANDROID_KEYSTORE_PATH --ks-key-alias $env:CALIBRAW_ANDROID_KEY_ALIAS --ks-pass env:CALIBRAW_ANDROID_STORE_PASSWORD --key-pass env:CALIBRAW_ANDROID_KEY_PASSWORD --out $apk "$out\aligned.apk"
    }else{
        $key="$PWD\work\phone\debug.jks"
        if(!(Test-Path $key)){
            Invoke-LabBuildTool keytool -genkeypair -keystore $key -storepass android -alias androiddebugkey -keypass android -keyalg RSA -validity 3650 -dname 'CN=Local Android Debug'
        }
        $apk="$PWD\work\phone\Lukon-Lab.apk"
        Invoke-LabBuildTool apksigner.bat sign --ks $key --ks-pass pass:android --out $apk "$out\aligned.apk"
    }
    Invoke-LabBuildTool apksigner.bat verify --verbose $apk
    Write-Output $apk
} finally {Pop-Location}
