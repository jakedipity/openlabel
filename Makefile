# OpenLabel developer tasks. Run `make` (or `make help`) to list targets.
#
# Host targets need only Rust. Android targets shell out to scripts/build-android.sh,
# which reads the standard JAVA_HOME / ANDROID_HOME / ANDROID_NDK_HOME env vars — set
# them however you install the toolchain (Android Studio, sdkman, brew, mise, …).
# See CONTRIBUTING.md.

ANDROID_TARGET := aarch64-linux-android

DEBUG_APK   := app/target/dx/openlabel/debug/android/app/app/build/outputs/apk/debug/openlabel-debug.apk
RELEASE_APK := app/target/dx/openlabel/release/android/app/app/build/outputs/apk/release/openlabel-release.apk

.DEFAULT_GOAL := help
.PHONY: help test check check-android fmt fmt-check clippy \
        apk apk-release install install-release logcat ci clean

help: ## List available targets
	@grep -hE '^[a-zA-Z_-]+:.*?## ' $(MAKEFILE_LIST) \
		| sort \
		| awk 'BEGIN{FS=":.*?## "}{printf "  \033[36m%-16s\033[0m %s\n", $$1, $$2}'

## --- Host (Rust only) ---

test: ## Run the host test suite (unit + integration)
	cargo test

check: ## Type-check the host workspace and the Android JNI module
	cargo check --workspace
	cargo check -p openlabel-core --target $(ANDROID_TARGET)

check-android: ## Type-check openlabel-core for the Android target (no NDK/link)
	cargo check -p openlabel-core --target $(ANDROID_TARGET)

fmt: ## Format all Rust code
	cargo fmt --all
	cargo fmt --manifest-path app/Cargo.toml

fmt-check: ## Verify formatting without modifying files
	cargo fmt --all --check
	cargo fmt --manifest-path app/Cargo.toml --check

clippy: ## Lint with clippy
	cargo clippy --workspace --all-targets -- -D warnings

## --- Android (needs NDK + SDK; see CONTRIBUTING.md) ---

apk: ## Build the debug APK with the native bridge wired in
	./scripts/build-android.sh

apk-release: ## Build the optimized, R8-minified release APK (debug-signed)
	./scripts/build-android.sh --release

install: apk ## Build + install the debug APK on a connected device
	adb install -r "$(DEBUG_APK)"

install-release: apk-release ## Build + install the release APK on a connected device
	adb install -r "$(RELEASE_APK)"

logcat: ## Tail the app's logs (bridge, Rust, crashes)
	adb logcat -c && adb logcat OpenLabelBridge:* RustStdoutStderr:* AndroidRuntime:E *:S

## --- Aggregate / housekeeping ---

ci: fmt-check clippy test check-android ## Run the checks CI should gate on

clean: ## Remove all build artifacts (workspace + app/dx output)
	cargo clean
	cargo clean --manifest-path app/Cargo.toml
