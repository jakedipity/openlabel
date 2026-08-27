//! Vendored from nelko-p21-rs (`crates/protocol`) —
//! <https://github.com/julienvincent/nelko-p21-rs>, commit 49a6191, MIT © Julien Vincent.
//! See `LICENCE` and `VENDORED.md`.
//!
//! Local modifications:
//!
//! - [`types::PrintOptions`] gained `gap_mm` and `gap_offset_mm` fields that
//!   [`p21::commands::print_job`] emits as the `GAP m,n` values (upstream hardcoded
//!   `GAP 5.0 mm,0 mm`).
//! - [`d530`] is a local addition: the Phomemo D530 Pro, a second TSPL printer whose label
//!   geometry is chosen per job rather than fixed by the hardware.
//! - [`target::Target`] and [`pixels::pack_bitmap_for`] generalize the P21's fixed 96 x 284
//!   dot frame to an arbitrary dot grid, which is what a variable-geometry printer needs.
//! - [`printer::Printer`] gained [`printer::Printer::target`] and default implementations
//!   that report the Nelko-only operations (battery, config, timeout, buzzer, self test) as
//!   [`Error::Unsupported`] rather than requiring every printer to answer them.
//! - [`types::ReadinessStatus`] decodes the full standard TSPL status byte (paper jam, pause
//!   and error, alongside the codes upstream already handled).

pub mod error;
pub mod io;
pub mod p21;
pub mod pixels;
pub mod printer;
pub mod target;
pub mod types;

pub mod d530;

pub use d530::PhomemoD530;
pub use error::{Error, Result};
pub use p21::NelkoP21;
pub use printer::Printer;
pub use target::Target;
pub use types::{
  BatteryData, BeepSetting, DeviceConfig, PaperColor, PaperType, PrintOptions, PrinterStatus,
  ReadinessStatus, TimeoutSetting, Version,
};
