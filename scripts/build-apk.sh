#!/usr/bin/env bash
# Build the signed release APK.
#   scripts/build-apk.sh <output.apk>
# Needs: ANDROID_HOME, ANDROID_NDK_HOME, Java 17, cargo-ndk, the
# aarch64-linux-android Rust target. Signing (optional, otherwise the
# Android debug key is used): TIDEMARK_KEYSTORE, TIDEMARK_KEYSTORE_PASSWORD,
# TIDEMARK_KEY_ALIAS, TIDEMARK_KEY_PASSWORD. Version: TIDEMARK_VERSION_CODE.
set -euo pipefail
OUT="${1:-tidemark.apk}"
case "$OUT" in /*) ;; *) OUT="$PWD/$OUT" ;; esac
cd "$(dirname "$0")/.."
[ -f assets/world.tmw ] || ./scripts/build-data.sh
rm -rf android/app/src/main/jniLibs
cargo ndk -t arm64-v8a --platform 26 -o android/app/src/main/jniLibs build --release -p tidemark-app --lib
mkdir -p android/app/src/main/assets
cp assets/world.tmw android/app/src/main/assets/world.tmw
(cd android && ./gradlew --no-daemon -q assembleRelease)
cp android/app/build/outputs/apk/release/app-release.apk "$OUT"
ls -l "$OUT"
