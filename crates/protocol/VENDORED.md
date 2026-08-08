# Vendored: nelko-p21-rs (protocol crate)

This crate is copied from the upstream **nelko-p21-rs** project:

- Source: https://github.com/julienvincent/nelko-p21-rs (directory `crates/protocol`)
- Commit: `49a619169620287f90195fa85d036af39dc2ae73`
- Author: Julien Vincent
- License: MIT (see `LICENCE`)

It was vendored (rather than used as a git dependency) so we can make a small local
modification. Upstream style is preserved (`.rustfmt.toml`, 2-space) to keep the diff
against upstream minimal.

## Local modifications

- `types::PrintOptions` gained `gap_mm: f32` (default `5.0`) and `gap_offset_mm: f32`
  (default `0.0`), and `p21::commands::print_job` now emits `GAP {gap_mm} mm,{gap_offset_mm} mm`
  instead of the hardcoded `GAP 5.0 mm,0 mm`. This exposes both the label gap distance
  (`m`) and the gap offset (`n`) as runtime options. With the defaults the emitted
  command is numerically identical to upstream (the offset prints as `0.0` rather than
  `0`).

Everything else is unchanged from upstream.
