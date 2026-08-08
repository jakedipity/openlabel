# OpenLabel

> Your label printer, minus the garbage app.

OpenLabel is a clean, local, no-account app for Bluetooth label printers. No accounts,
no ads, no cloud, no telemetry — it pairs over Bluetooth, renders your label on the
device, and prints.

It's designed to be printer-neutral, but today it supports one device: the
**Nelko P21**.

## Status

Works end-to-end on a Nelko P21: pair over Bluetooth (in-app or through Android
Settings), load an `.svg`, preview it, and print. It's early — the label size is
fixed to the printer's built-in geometry, and richer features (text/QR entry,
templates, variable label sizes, settings) aren't built yet. See
[Limitations](#limitations).

## How it's built

```
Dioxus UI (Rust)          pick .svg · device picker · Print · preview
        │ calls
openlabel-core (Rust)     renders an SVG to the printer's bitmap (graphics crate),
        │                 prints and reads status over Bluetooth (protocol crate)
        │ JNI
OpenLabelBridge (Kotlin)  wraps the Android Bluetooth + file-picker APIs
```

- The printer protocol and SVG rendering come from
  [nelko-p21-rs](https://github.com/julienvincent/nelko-p21-rs) (MIT © Julien Vincent).
  The **protocol** crate is vendored under `crates/protocol` with one small change (a
  configurable label gap — see its `VENDORED.md`); the **graphics** crate is used
  unchanged as a pinned git dependency.
- The rest is new: `openlabel-core` (rendering + the Bluetooth transport bridge),
  the Dioxus `app`, and the Kotlin `OpenLabelBridge` shim (Bluetooth + file picker).

The label size is fixed (see [Limitations](#limitations)); an SVG is scaled to fit
and centered.

## Testing (no device needed)

Most of the app can be tested without an Android device or a printer:

```bash
make test
```

The integration tests render the sample SVG and check the printed payload is the
right size and the label's border and text land centered.

## Building the Android app

See [CONTRIBUTING.md](CONTRIBUTING.md) for the toolchain setup, then:

```bash
make apk            # debug build
make apk-release    # optimized build
```

`make help` lists all targets; the build prints the APK path when it finishes.

## Running on a device

```bash
make install    # build the debug APK and install it over adb
make logcat     # watch the app's logs
```

1. Open **OpenLabel** and grant the Bluetooth permission.
2. Pair the printer — in Android Settings, or in-app: tap **Scan**, tap the printer,
   accept the system pairing prompt, then **Refresh**.
3. Select the printer and tap **Check status** — a reading confirms the connection.
4. Tap **Load .svg**, pick a file, and tap **Print**.

## Building without a device

The app also builds and runs on your computer as a preview-only mode: the device
list is empty and **Load .svg** loads the bundled sample, so you can iterate on the
UI and rendering without a phone or printer.

## Limitations

- **Fixed label size.** The label geometry is the P21's built-in 14 × 40 mm. Other
  label sizes aren't supported yet.
- **Generic (non-OEM) label rolls** with a different gap may not register correctly —
  the printer takes its gap from the OEM roll's RFID tag and ignores software gap
  settings. OEM-spec rolls work.
- **Recent Android target** is enabled via a compatibility flag on the Dioxus CLI's
  bundled Android Gradle plugin; a newer toolchain would be cleaner.
- **No release signing** yet — release builds are signed with the debug key, which is
  fine for sideloading but not for distribution.

## Licensing

OpenLabel is licensed **AGPL-3.0-or-later** (see `LICENSE`). It bundles Fira Code
(OFL) and depends on the resvg rendering stack (MPL-2.0); the vendored protocol crate
and the graphics crate are MIT. See `NOTICE`.
