#!/usr/bin/env bash
# Build APK debug Entrepreneur World tanpa Gradle/Capacitor:
# aapt2 (manifest+assets) -> javac -> d8 (dex) -> zipalign -> apksigner.
# Butuh JDK 17+ dan Android SDK build-tools + platform android-35.
# Env: JAVA_HOME, ANDROID_SDK (default ~/.local/android-sdk).
set -euo pipefail
cd "$(dirname "$0")"
SDK="${ANDROID_SDK:-$HOME/.local/android-sdk}"
BT="$(ls -d "$SDK"/build-tools/*/ | sort -V | tail -1)"
JAR="$SDK/platforms/android-35/android.jar"
JAVAC="${JAVA_HOME:-$HOME/.local/jdk21}/bin/javac"
KEYTOOL="${JAVA_HOME:-$HOME/.local/jdk21}/bin/keytool"
export JAVA_HOME="${JAVA_HOME:-$HOME/.local/jdk21}"
export PATH="$JAVA_HOME/bin:$PATH"
# Game terbaru selalu disalin dari static/game (hasil ./build-game.sh).
mkdir -p www/game build/classes
cp ../static/game/index.html ../static/game/game.wasm ../static/game/mq_js_bundle.js www/game/
rm -f www/game/minecraft-assets-siap.zip
rm -rf build/classes/* build/dex build/base.apk build/unsigned.apk build/aligned.apk build/res.zip
mkdir -p build/dex
# Ikon launcher (res/mipmap-*) dikompilasi aapt2 lalu di-link.
"$BT/aapt2" compile --dir res -o build/res.zip
# versionCode 19: update di atas v0.13.4 (versionCode 18) dengan
# keystore yang sama — satu versi produk 0.14.0 (website/APK/EXE).
"$BT/aapt2" link -o build/base.apk -I "$JAR" --manifest AndroidManifest.xml \
  --min-sdk-version 24 --target-sdk-version 35 \
  --version-code 19 --version-name 0.14.0 build/res.zip
"$JAVAC" -source 17 -target 17 -cp "$JAR" -d build/classes \
  src/id/mulaiusaha/entrepreneurworld/MainActivity.java
"$BT/d8" --lib "$JAR" --min-api 24 --output build/dex \
  build/classes/id/mulaiusaha/entrepreneurworld/*.class
cp build/base.apk build/unsigned.apk
# Aset dimasukkan lewat zip (bukan aapt2 -A) agar nama entri selalu
# memakai '/' di Windows maupun POSIX; aapt2 Windows menulis '\' yang
# tidak dikenali AssetManager/WebView.
rm -rf build/assets
mkdir -p build/assets/assets
cp -r www/. build/assets/assets/
(cd build/assets && zip -q -r ../unsigned.apk assets)
(cd build/dex && zip -q ../unsigned.apk classes.dex)
"$BT/zipalign" -f 4 build/unsigned.apk build/aligned.apk
if [ ! -f build/debug.keystore ]; then
  "$KEYTOOL" -genkeypair -keystore build/debug.keystore -storepass android \
    -keypass android -alias androiddebugkey -keyalg RSA -keysize 2048 \
    -validity 10000 -dname "CN=Entrepreneur World Debug,O=Mulai Usaha Samarinda,C=ID"
fi
mkdir -p ../dist-app
# minSdk 24: skema v2+v3 wajib eksplisit (v1/JAR tidak perlu).
"$BT/apksigner" sign --ks build/debug.keystore --ks-pass pass:android \
  --key-pass pass:android --v1-signing-enabled false \
  --v2-signing-enabled true --v3-signing-enabled true \
  --out ../dist-app/EntrepreneurWorld.apk build/aligned.apk
"$BT/apksigner" verify --verbose ../dist-app/EntrepreneurWorld.apk
"$BT/zipalign" -c 4 ../dist-app/EntrepreneurWorld.apk
"$BT/aapt" dump badging ../dist-app/EntrepreneurWorld.apk | head -n 8
ls -lh ../dist-app/EntrepreneurWorld.apk
sha256sum ../dist-app/EntrepreneurWorld.apk
