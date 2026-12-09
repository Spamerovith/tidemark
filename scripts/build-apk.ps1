# Build the signed release APK on Windows.
#   scripts\build-apk.ps1 -Out <path.apk>
# Tools are taken from E:\BuildTools (junctions to "E:\Claude all\Tools") unless
# ANDROID_HOME / ANDROID_NDK_HOME / JAVA_HOME are already set. The signing key
# is read from "E:\Claude all\Tools\keys\tidemark-release.jks" + .env if present.
param([string]$Out = "tidemark.apk")
# native tools write progress to stderr; failures are detected via $LASTEXITCODE
$ErrorActionPreference = "Continue"
$root = Split-Path -Parent $PSScriptRoot
if (-not [IO.Path]::IsPathRooted($Out)) { $Out = Join-Path (Get-Location) $Out }
if (-not $env:ANDROID_HOME) { $env:ANDROID_HOME = "E:\BuildTools\android-sdk" }
if (-not $env:ANDROID_NDK_HOME) { $env:ANDROID_NDK_HOME = (Get-ChildItem "$env:ANDROID_HOME\ndk" | Sort-Object Name | Select-Object -Last 1).FullName }
if (-not $env:JAVA_HOME) { $env:JAVA_HOME = "E:\BuildTools\jdk17" }
if (-not $env:GRADLE_USER_HOME) { $env:GRADLE_USER_HOME = "E:\BuildTools\gradle-home" }
$keys = "E:\Claude all\Tools\keys"
if (-not $env:TIDEMARK_KEYSTORE -and (Test-Path "$keys\tidemark-release.jks")) {
    $env:TIDEMARK_KEYSTORE = "$keys\tidemark-release.jks"
    Get-Content "$keys\tidemark-release.env" | ForEach-Object {
        $k, $v = $_ -split "=", 2
        if ($k) { Set-Item -Path "env:$k" -Value $v }
    }
}
Push-Location $root
try {
    if (-not (Test-Path "assets\world.tmw")) {
        if (-not (Test-Path "data\raw\ne_10m_admin_1_states_provinces")) { throw "Natural Earth data missing in data\raw (see README)" }
        cargo run --release -p tidemark-data -- --raw data/raw --out assets/world.tmw
        if ($LASTEXITCODE -ne 0) { throw "data build failed" }
    }
    if (Test-Path "android\app\src\main\jniLibs") { Remove-Item -Recurse -Force "android\app\src\main\jniLibs" }
    cargo ndk -t arm64-v8a --platform 26 -o android/app/src/main/jniLibs build --release -p tidemark-app --lib
    if ($LASTEXITCODE -ne 0) { throw "cargo ndk failed" }
    New-Item -ItemType Directory -Force "android\app\src\main\assets" | Out-Null
    Copy-Item "assets\world.tmw" "android\app\src\main\assets\world.tmw" -Force
    Push-Location android
    try {
        .\gradlew.bat --no-daemon -q assembleRelease
        if ($LASTEXITCODE -ne 0) { throw "gradle failed" }
    } finally { Pop-Location }
    Copy-Item "android\app\build\outputs\apk\release\app-release.apk" $Out -Force
    Get-Item $Out | Select-Object FullName, Length
} finally { Pop-Location }
