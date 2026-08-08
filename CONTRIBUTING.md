# Contributing to OpenLabel

OpenLabel is a local, no-account app for Bluetooth label printers (currently the
Nelko P21). See `README.md` for what it is and how it's built.

The Rust crates hold the logic. The Kotlin adapter (`OpenLabelBridge`) only wraps
Android platform APIs and is called from Rust over JNI. New logic goes in Rust.

## Prerequisites

Host work needs only **Rust**:

```bash
cargo test
```

Android builds also need **JDK 17**, an **Android SDK** (NDK + a platform and
build-tools), `cargo-ndk`, and the **Dioxus CLI** (`dx`, matching the app's 0.6.x):

```bash
cargo install cargo-ndk dioxus-cli@0.6.3 --locked
sdkmanager --licenses
sdkmanager "ndk;27.2.12479018" "platforms;android-36" "build-tools;36.0.0"
```

Set `JAVA_HOME`, `ANDROID_HOME`, and `ANDROID_NDK_HOME`; the build reads them and errors
early if any is missing. Bluetooth Classic doesn't work on an emulator, so running the
app needs a real device.

## Building and running

Build the APK with `make apk` (or `make apk-release`); `make help` lists every target.

Android builds run through `scripts/build-android.sh`, which patches the project `dx`
generates. `dx` regenerates that project on every build, so edit
`android/OpenLabelBridge.kt` and `crates/core/src/android.rs` — never the copies
under `target/`.

### The JNI contract

`crates/core/src/android.rs` and `android/OpenLabelBridge.kt` are two halves of one
interface. If you change a method name, signature, or the package on one side, change the
other (and the JNI descriptor strings) to match — a mismatch fails at runtime, not
compile time.

## Testing

- **Unit tests** live in the module (`#[cfg(test)] mod tests`); use them for private
  helpers.
- **Integration tests** in `crates/core/tests/` see only the public API; use them for
  the public contract.
- Make sure a test fails when the behavior it checks breaks, and cover error paths, not
  just the happy path.

Host tests can't reach the real Bluetooth, JNI, or printing paths — those need a device:

1. `make install`, then `make logcat`.
2. Grant the Bluetooth permission and pair the printer (Android Settings, or in-app:
   Scan → tap it → accept the prompt → Refresh).
3. Pick the printer, tap Check status, then Load .svg → Print.

Include logcat output and/or a photo of the label when reporting a hardware issue.

## Licensing

OpenLabel is AGPL-3.0-or-later (see `LICENSE`), and contributions are accepted under it.
The vendored protocol and graphics crates are MIT, bundled Fira Code is OFL, and resvg is
MPL-2.0 — all AGPL-compatible (see `NOTICE`). New dependencies must be license-compatible.
