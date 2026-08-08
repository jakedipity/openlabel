use crate::Result;
use crate::types::{
  BatteryData, BeepSetting, DeviceConfig, PrintOptions, PrinterStatus, ReadinessStatus,
  TimeoutSetting,
};

/// Protocol-level printer operations.
///
/// Implementations speak to a printer using a concrete protocol and transport. Callers should pass
/// printer-ready bitmap payloads to [`Printer::print_bitmap`]. For the P21 format, grayscale pixels
/// can be converted with [`crate::pixels::pack_bitmap`].
pub trait Printer {
  fn readiness(&mut self) -> Result<ReadinessStatus>;
  fn status(&mut self) -> Result<PrinterStatus>;
  fn config(&mut self) -> Result<DeviceConfig>;
  fn battery(&mut self) -> Result<BatteryData>;
  fn set_timeout(&mut self, timeout: TimeoutSetting) -> Result<()>;
  fn set_beep(&mut self, beep: BeepSetting) -> Result<()>;
  fn selftest(&mut self) -> Result<()>;
  /// Prints a packed bitmap payload.
  ///
  /// The expected dimensions and packing are implementation-specific. The Nelko P21 implementation
  /// expects a `crate::pixels::BITMAP_LEN` byte payload produced by `crate::pixels::pack_bitmap`.
  fn print_bitmap(&mut self, bitmap: &[u8], options: &PrintOptions) -> Result<PrinterStatus>;
}
