//! Vendored from nelko-p21-rs (`crates/protocol`) —
//! <https://github.com/julienvincent/nelko-p21-rs>, commit 49a6191, MIT © Julien Vincent.
//! See `LICENCE` and `VENDORED.md`.
//!
//! Local modification: [`types::PrintOptions`] gained `gap_mm` and `gap_offset_mm`
//! fields that [`p21::commands::print_job`] emits as the `GAP m,n` values (upstream
//! hardcoded `GAP 5.0 mm,0 mm`).

pub mod error;
pub mod io;
pub mod p21;
pub mod pixels;
pub mod printer;
pub mod types;

pub use error::{Error, Result};
pub use p21::NelkoP21;
pub use printer::Printer;
pub use types::{
  BatteryData, BeepSetting, DeviceConfig, PaperColor, PaperType, PrintOptions, PrinterStatus,
  ReadinessStatus, TimeoutSetting, Version,
};
