# Vendored: nelko-p21-graphics (graphics crate)

This crate is copied from the upstream **nelko-p21-rs** project:

- Source: https://github.com/julienvincent/nelko-p21-rs (directory `crates/graphics`)
- Commit: `49a619169620287f90195fa85d036af39dc2ae73`
- Author: Julien Vincent
- License: MIT (see `LICENCE`)

It was vendored (rather than used as a git dependency) so we can make local
modifications. Upstream style is preserved (`.rustfmt.toml`, 2-space) to keep the diff
against upstream minimal.

## Local modifications

- `svg::render` renders directly onto the printer's native `LABEL_WIDTH_DOTS x
  LABEL_HEIGHT_DOTS` (96 x 284) portrait pixmap. Upstream instead rasterizes onto a
  landscape `284 x 96` pixmap and then rotates the result 90° clockwise into the
  portrait bitmap. Callers here compose in the printer's portrait frame, so the extra
  rotation turned every label 90°; rendering portrait-native removes it. `transform_for`
  scales to fit the portrait target for the same reason.

- `svg::SvgOptions` gained `width_dots` and `height_dots`, which `svg::render` and
  `transform_for` rasterize against instead of the `LABEL_*` constants. They default to
  the P21's 96 x 284, so a caller that does not set them renders exactly as before. This
  is what lets a printer whose geometry follows the label stock share the renderer.

- `svg::usvg_options` points fontdb's five generic families (serif, sans-serif, cursive,
  fantasy, monospace) at a face that is actually loaded. Upstream leaves fontdb's defaults,
  which name "Times New Roman", "Arial" and friends. usvg ends its family search with the
  generic serif family and drops the text node when even that misses, so on Android — where
  only the bundled faces load — any SVG naming an unavailable font silently lost all of its
  text while its shapes still rendered.

The `text` module and the `rotate_clockwise`/`LANDSCAPE_*` helpers in `lib.rs` are
unchanged from upstream.
