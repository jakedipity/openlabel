# Vendored: nelko-p21-rs (protocol crate)

This crate is copied from the upstream **nelko-p21-rs** project:

- Source: https://github.com/julienvincent/nelko-p21-rs (directory `crates/protocol`)
- Commit: `49a619169620287f90195fa85d036af39dc2ae73`
- Author: Julien Vincent
- License: MIT (see `LICENCE`)

It was vendored (rather than used as a git dependency) so we can make local
modifications. Upstream style is preserved (`.rustfmt.toml`, 2-space) to keep the diff
against upstream minimal.

## Local modifications

- `types::PrintOptions` gained `gap_mm: f32` (default `5.0`) and `gap_offset_mm: f32`
  (default `0.0`), and `p21::commands::print_job` now emits `GAP {gap_mm} mm,{gap_offset_mm} mm`
  instead of the hardcoded `GAP 5.0 mm,0 mm`. This exposes both the label gap distance
  (`m`) and the gap offset (`n`) as runtime options. With the defaults the emitted
  command is numerically identical to upstream (the offset prints as `0.0` rather than
  `0`).

- `target::Target` (new) describes an arbitrary dot grid, and `pixels::pack_bitmap_for`
  packs to one. `pixels::pack_bitmap` and the `LABEL_*`/`BITMAP_LEN` constants are kept
  and now delegate to `pixels::P21_TARGET`, so the P21 path is byte-for-byte unchanged.
  Unlike upstream's packer, `pack_bitmap_for` pads a short input with white rather than
  panicking.

- `printer::Printer` gained `target()`, and `config`/`battery`/`set_timeout`/`set_beep`/
  `selftest` became default methods returning the new `Error::Unsupported`. Those five
  are Nelko extensions to TSPL, not commands every printer answers; `NelkoP21` overrides
  all of them, so its behaviour is unchanged.

- `types::ReadinessStatus` gained `NotReported`, for a printer that answers but implements
  no status query this understands, and decodes the rest of the standard TSPL status byte —
  `PaperJam` (2), `Paused` (16) and `Error` (128) — which upstream left as
  `Unknown(n)`. The codes upstream already handled are untouched.

- `error::Error` gained `InvalidPayload { expected, actual }` and
  `Unsupported { operation }`.

- `d530` (new module) implements the Phomemo D530 Pro: 300 dpi, with per-job label geometry
  rather than the P21's fixed frame. This is an addition rather than a modification — nothing
  under `p21` depends on it. The printer images labels with TSPL but reports no condition:
  its firmware answers TSPL's status polls with `Cmd error:` and ignores Phomemo's BLE device
  queries (`1F 11 <topic>`) entirely, so readiness is `NotReported` and `<ESC>!?` is sent only
  as a liveness probe for the connect handshake.

Everything else is unchanged from upstream.
