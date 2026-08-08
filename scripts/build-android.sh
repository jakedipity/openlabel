#!/usr/bin/env bash
#
# Build the OpenLabel Android APK with the native OpenLabelBridge shim wired in.
#
# Usage:
#   ./scripts/build-android.sh            # debug (fast, unoptimized, debug-signed)
#   ./scripts/build-android.sh --release  # optimized ([profile.release] + R8), debug-key signed
#
# `dx build --platform android` generates the Android project fresh under target/ on
# every run, so the custom Kotlin bridge, the Bluetooth permissions, the Activity
# init() call, and the pinned minSdk are (re)applied here after generation, then the
# APK is repackaged with Gradle. Idempotent: safe to re-run.
#
# The --release build is minified with R8; a keep rule preserves the JNI-facing bridge
# (R8 can't see the native call sites), and it is signed with the debug key so it stays
# sideloadable (real release signing isn't set up yet).
#
# Requires: dx (dioxus-cli 0.6.x), cargo-ndk, Android NDK + SDK, JDK 17, and the env
# vars JAVA_HOME / ANDROID_HOME / ANDROID_NDK_HOME set (see CONTRIBUTING.md).
set -euo pipefail

PROFILE=debug
DX_FLAGS=()
GRADLE_TASK=assembleDebug
if [[ "${1:-}" == "--release" ]]; then
  PROFILE=release
  DX_FLAGS=(--release)
  GRADLE_TASK=assembleRelease
elif [[ -n "${1:-}" ]]; then
  echo "unknown argument: $1 (expected --release or nothing)" >&2
  exit 2
fi

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

# Resolve the toolchain from standard env vars — no dependency on any version manager.
# Install the SDK/NDK/JDK however you like and point these at them.
if [ -z "${ANDROID_HOME:-}" ] && [ -n "${ANDROID_SDK_ROOT:-}" ]; then
  ANDROID_HOME="$ANDROID_SDK_ROOT"
fi
if [ -z "${ANDROID_HOME:-}" ] && [ -d "$HOME/Library/Android/sdk" ]; then
  ANDROID_HOME="$HOME/Library/Android/sdk"   # Android Studio default (macOS)
fi
if [ -z "${ANDROID_HOME:-}" ]; then
  echo "error: set ANDROID_HOME (or ANDROID_SDK_ROOT) to your Android SDK." >&2
  exit 1
fi
export ANDROID_HOME
export ANDROID_SDK_ROOT="$ANDROID_HOME"

if [ -z "${ANDROID_NDK_HOME:-}" ]; then
  ANDROID_NDK_HOME="$(ls -d "$ANDROID_HOME"/ndk/* 2>/dev/null | sort -V | tail -1)"
fi
if [ -z "${ANDROID_NDK_HOME:-}" ] || [ ! -d "$ANDROID_NDK_HOME" ]; then
  echo "error: no NDK found. Set ANDROID_NDK_HOME or install one under \$ANDROID_HOME/ndk." >&2
  exit 1
fi
export ANDROID_NDK_HOME

# dx and Gradle need a JDK (17+). Accept JAVA_HOME or java on PATH.
if [ -z "${JAVA_HOME:-}" ] && ! command -v java >/dev/null 2>&1; then
  echo "error: no JDK found. Set JAVA_HOME or put java (17+) on PATH." >&2
  exit 1
fi

# Align shared-library LOAD segments to 16 KB so the app loads on Android 15+ devices
# with a 16 KB memory page size. dx overrides .cargo/config.toml target rustflags, so it
# must go through RUSTFLAGS (append-safe).
export RUSTFLAGS="${RUSTFLAGS:-} -C link-arg=-Wl,-z,max-page-size=16384"

echo "Profile: $PROFILE"
echo "ANDROID_HOME=$ANDROID_HOME"
echo "ANDROID_NDK_HOME=$ANDROID_NDK_HOME"
echo "JAVA_HOME=${JAVA_HOME:-<using java on PATH>}"

# 1. Cross-compile the Rust .so and generate the base Android project.
( cd "$ROOT/app" && dx build --platform android "${DX_FLAGS[@]}" )

GEN="$ROOT/app/target/dx/openlabel/$PROFILE/android/app"
MAIN="$GEN/app/src/main"
GRADLE="$GEN/app/build.gradle.kts"
[ -d "$MAIN" ] || { echo "generated project not found at $MAIN" >&2; exit 1; }

# 2. Add the OpenLabelBridge Kotlin shim.
DEST="$MAIN/kotlin/co/dipity/openlabel"
mkdir -p "$DEST"
cp "$ROOT/android/app/src/main/kotlin/co/dipity/openlabel/OpenLabelBridge.kt" "$DEST/"

# 3. Merge the Bluetooth permissions (idempotent).
MANIFEST="$MAIN/AndroidManifest.xml"
if ! grep -q BLUETOOTH_CONNECT "$MANIFEST"; then
  perl -0pi -e 's{(<uses-permission android:name="android.permission.INTERNET" />)}{$1\n    <uses-permission android:name="android.permission.BLUETOOTH_CONNECT" />\n    <uses-permission android:name="android.permission.BLUETOOTH_SCAN" android:usesPermissionFlags="neverForLocation" />}' "$MANIFEST"
fi

# 4. Call OpenLabelBridge.init(this) from the Activity's onCreate (idempotent).
ACT="$MAIN/kotlin/dev/dioxus/main/MainActivity.kt"
if ! grep -q "OpenLabelBridge.init" "$ACT"; then
  perl -0pi -e 's{class MainActivity : WryActivity\(\)\s*$}{class MainActivity : WryActivity() {\n    override fun onCreate(savedInstanceState: android.os.Bundle?) {\n        super.onCreate(savedInstanceState)\n        co.dipity.openlabel.OpenLabelBridge.init(this)\n    }\n}}' "$ACT"
fi

# 4b. dx's generated WryActivity returns PackageInfo.versionName (now @Nullable in the
#     android-36 SDK) from a non-null String function. Null-coalesce it (idempotent).
WRY="$MAIN/kotlin/dev/dioxus/main/WryActivity.kt"
perl -pi -e 's{return info\.versionName\s*$}{return info.versionName ?: ""\n}' "$WRY"

# 5. Align application id + SDK with the pinned decisions: co.dipity.openlabel,
#    minSdk 31 (confines Bluetooth to the modern CONNECT/SCAN permission model), and
#    compile/targetSdk 36 (dx defaults to 33, which trips the "built for an older
#    version of Android" install warning on recent devices; 36 = Android 16, the
#    latest installable platform).
perl -pi -e 's{namespace\s*=\s*"co\.dipity\.Openlabel"}{namespace = "co.dipity.openlabel"}; s{applicationId = "co\.dipity\.Openlabel"}{applicationId = "co.dipity.openlabel"}; s{minSdk = \d+}{minSdk = 31}; s{compileSdk = \d+}{compileSdk = 36}; s{targetSdk = \d+}{targetSdk = 36}' "$GRADLE"

# dx pins AGP 8.7.0, which was tested only up to compileSdk 35 and otherwise fails the
# build on compileSdk 36. This flag downgrades that to a warning (compiling against a
# newer android.jar is safe; the check is a guardrail, not a technical limit).
PROPS="$GEN/gradle.properties"
if [ -f "$PROPS" ] && ! grep -q "suppressUnsupportedCompileSdk" "$PROPS"; then
  printf '\nandroid.suppressUnsupportedCompileSdk=36\n' >> "$PROPS"
fi
perl -pi -e 's{co\.dipity\.Openlabel\.BuildConfig}{co.dipity.openlabel.BuildConfig}' "$ACT"

# 6. Release-only: sign with the debug key (so it installs) and keep the JNI-facing
#    bridge through R8 minification (R8 cannot see calls that come from native code).
if [[ "$PROFILE" == release ]]; then
  if ! grep -q 'signingConfigs.getByName("debug")' "$GRADLE"; then
    perl -0pi -e 's{(getByName\("release"\)\s*\{\s*\n)(\s*)(isMinifyEnabled)}{${1}${2}signingConfig = signingConfigs.getByName("debug")\n${2}${3}}' "$GRADLE"
  fi
  cat > "$GEN/app/openlabel-keep.pro" <<'EOF'
# The bridge's static methods are called from Rust over JNI, and nativeOnSvgPicked is
# implemented in Rust — R8 sees no Kotlin caller, so keep the whole class + native methods.
-keep class co.dipity.openlabel.OpenLabelBridge { *; }
-keepclasseswithmembernames class * { native <methods>; }
EOF
fi

# 7. Repackage the APK with the bridge compiled in, then copy it to a branded name
#    (Gradle names its output after the module, "app-<profile>.apk").
( cd "$GEN" && ./gradlew "$GRADLE_TASK" )

OUT_DIR="$GEN/app/build/outputs/apk/$PROFILE"
APK="$OUT_DIR/openlabel-$PROFILE.apk"
cp "$OUT_DIR/app-$PROFILE.apk" "$APK"
echo
echo "Built ($PROFILE): $APK"
