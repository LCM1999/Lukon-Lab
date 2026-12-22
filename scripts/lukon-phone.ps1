# Build a standalone ARM64 Wi-Fi inbox from the production Rust receiver.
[CmdletBinding()]
param()
$ErrorActionPreference = 'Stop'
Push-Location (Split-Path -Parent $PSScriptRoot)
try {
    $tools = "$PWD\work\tools"
    $sdk = "$tools\android-sdk"
    $env:JAVA_HOME = "$tools\java-check\jdk-17.0.21.1+2"
    $env:CARGO_HOME = "$tools\cargo"
    $env:RUSTUP_HOME = "$tools\rustup"
    $env:CARGO_PROFILE_DEV_DEBUG = '0'
    $env:Path = "$env:CARGO_HOME\bin;$env:JAVA_HOME\bin;$sdk\build-tools\35.0.0;$env:Path"
    $llvm = "$sdk\ndk\28.2.13676358\toolchains\llvm\prebuilt\windows-x86_64\bin"
    $env:CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER = "$llvm\clang.exe"
    $env:CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS = '-C link-arg=--target=aarch64-linux-android26 -C link-arg=-Wl,-z,max-page-size=16384'
    $env:CC_aarch64_linux_android = "$llvm\clang.exe"
    $env:CFLAGS_aarch64_linux_android = '--target=aarch64-linux-android26'
    $env:AR_aarch64_linux_android = "$llvm\llvm-ar.exe"
    function Invoke-LukonTool {
        $Program = $args[0]
        $arguments = $args[1..($args.Length-1)]
        & $Program @arguments
        if ($LASTEXITCODE) { throw "$Program failed ($LASTEXITCODE)" }
    }
    Invoke-LukonTool cargo build --locked --target aarch64-linux-android -p lukon-camera --example lukon_phone
    $jar = "$sdk\platforms\android-36\android.jar"
    $out = "$PWD\work\phone"
    $build = "$out\build-$([guid]::NewGuid().ToString('N').Substring(0,8))"
    New-Item -ItemType Directory -Force "$build\classes","$build\lib\arm64-v8a" | Out-Null
    Copy-Item -LiteralPath target/aarch64-linux-android/debug/examples/liblukon_phone.so -Destination "$build\lib\arm64-v8a"
    Invoke-LukonTool javac -encoding UTF-8 --release 11 -classpath $jar -d "$build\classes" android/camera-check/CameraActivity.java android/camera-check/NefPreview.java android/app/src/main/java/de/duecki/calibraw/CameraNetwork.java
    Invoke-LukonTool jar cf "$build\activity.jar" -C "$build\classes" .
    Invoke-LukonTool d8.bat --lib $jar --min-api 30 --output $build "$build\activity.jar"
    Invoke-LukonTool aapt2 link -I $jar --manifest android/camera-check/AndroidManifest.xml -o "$build\unsigned.apk"
    Invoke-LukonTool jar uMf "$build\unsigned.apk" -C $build classes.dex -C $build lib
    Invoke-LukonTool zipalign -f -P 16 4 "$build\unsigned.apk" "$build\aligned.apk"
    # Local disposable debug signing only. Never distribute the key.
    $key = "$out\debug.jks"
    if (!(Test-Path $key)) {
        Invoke-LukonTool keytool -genkeypair -keystore $key -storepass android -alias androiddebugkey -keypass android -keyalg RSA -validity 3650 -dname 'CN=Local Android Debug'
    }
    $apk = "$out\Lukon-WiFi.apk"
    Invoke-LukonTool apksigner.bat sign --ks $key --ks-pass pass:android --out $apk "$build\aligned.apk"
    Invoke-LukonTool apksigner.bat verify --verbose $apk
    Write-Output $apk
} finally { Pop-Location }
