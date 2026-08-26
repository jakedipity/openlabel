# Vendored: nelko-p21-graphics (graphics crate)

This crate is copied from the upstream **nelko-p21-rs** project:

- Source: https://github.com/julienvincent/nelko-p21-rs (directory `crates/graphics`)
- Commit: `49a619169620287f90195fa85d036af39dc2ae73`
- Author: Julien Vincent
- License: MIT (see `LICENCE`)

It was vendored (rather than used as a git dependency) so we can make a small local
modification. Upstream style is preserved (`.rustfmt.toml`, 2-space) to keep the diff
against upstream minimal.

## Local modifications

- `svg::render` renders directly onto the printer's native `LABEL_WIDTH_DOTS x
  LABEL_HEIGHT_DOTS` (96 x 284) portrait pixmap. Upstream instead rasterizes onto a
  landscape `284 x 96` pixmap and then rotates the result 90° clockwise into the
  portrait bitmap. Callers here compose in the printer's portrait frame, so the extra
  rotation turned every label 90°; rendering portrait-native removes it. `transform_for`
  scales to fit the portrait target for the same reason.

The `text` module and the `rotate_clockwise`/`LANDSCAPE_*` helpers in `lib.rs` are
unchanged from upstream.
