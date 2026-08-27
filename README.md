# OpenLabel

> Your label printer, minus the garbage app.

OpenLabel is a clean, local, no-account app for Bluetooth label printers. No accounts,
no ads, no cloud, no telemetry — it renders your label on the device and prints over
Bluetooth.

It's designed to be printer-neutral. Today it supports two devices:

| Printer | Resolution | Label geometry |
| --- | --- | --- |
| **Nelko P21** | 203 dpi | fixed 14 × 40 mm |
| **Phomemo D530 Pro** | 300 dpi | label stock up to 108 mm wide × 6 in long |

Both image labels with TSPL. The app picks the model from the name the printer advertises
over Bluetooth and sizes the render, the print job and the design canvas to that head.

## Status

Runs on Android and works end-to-end with the Nelko P21, and prints on the D530 Pro; see
[Limitations](#limitations) for what is still unconfirmed on the D530.

## How it's built

```
Dioxus UI (Rust)          the on-device app
        │ calls
openlabel-core (Rust)     renders a label to the printer's bitmap (graphics crate),
        │                 prints and reads status over Bluetooth (protocol crate)
        │ JNI
OpenLabelBridge (Kotlin)  wraps the Android Bluetooth + file-picker APIs
```

The UI builds a label-sized SVG that `openlabel-core` renders to both the on-screen
preview and the print payload.

- The printer protocol and SVG rendering come from
  [nelko-p21-rs](https://github.com/julienvincent/nelko-p21-rs) (MIT © Julien Vincent).
  Both are vendored — the **protocol** crate under `crates/protocol` and the **graphics**
  crate under `crates/graphics` — with local changes on top, listed in their crate docs
  and `VENDORED.md` files.
- The rest is new: `openlabel-core` (rendering + the Bluetooth transport bridge),
  the Dioxus `app`, and the Kotlin `OpenLabelBridge` shim (Bluetooth + file picker).

## Testing (no device needed)

Most of the logic runs without an Android device or a printer:

```bash
make test
```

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

The app itself walks you through pairing a printer and printing a label.

## Building without a device

The app also builds and runs on your computer in a preview-only mode (no Bluetooth),
so you can iterate on the UI and rendering without a phone or printer.

## Limitations

- **The D530 Pro reports no status over Bluetooth Classic.** Printing works. Both known
  status protocols were tried against the hardware and refused with `Cmd error:` — TSPL's
  `<ESC>!?`/`<ESC>!S` polls, and Phomemo's `1F 11` device queries (the ones its app uses
  for battery, paper and cover on BLE printers). The device page shows "Not reported"
  rather than a guess, so paper-out and cover-open are invisible on this printer. Changing
  that needs a BLE transport, not a different command.
- **Fixed label size on the P21.** Its geometry is the built-in 14 × 40 mm frame
  regardless of the stock loaded; only the D530 Pro sizes its raster to the label.
- **Generic (non-OEM) label rolls** with a different gap may not register correctly on
  the P21 — it takes its gap from the OEM roll's RFID tag and ignores software gap
  settings. OEM-spec rolls work.
- **Recent Android target** is enabled via a compatibility flag on the Dioxus CLI's
  bundled Android Gradle plugin; a newer toolchain would be cleaner.
- **No release signing** yet — release builds are signed with the debug key, which is
  fine for sideloading but not for distribution.

## Licensing

OpenLabel is licensed **AGPL-3.0-or-later** (see `LICENSE`). It bundles Fira Code
(OFL) and depends on the resvg rendering stack (MPL-2.0); the vendored protocol crate
and the graphics crate are MIT. See `NOTICE`.
