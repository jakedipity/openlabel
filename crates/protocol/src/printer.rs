use crate::target::Target;
use crate::types::{
  BatteryData, BeepSetting, DeviceConfig, PrintOptions, PrinterStatus, ReadinessStatus,
  TimeoutSetting,
};
use crate::{Error, Result};

/// Protocol-level printer operations.
///
/// Implementations speak to a printer using a concrete protocol and transport. Callers should pass
/// printer-ready bitmap payloads to [`Printer::print_bitmap`], packed to [`Printer::target`] with
/// [`crate::pixels::pack_bitmap_for`].
///
/// The battery, configuration and buzzer operations are Nelko extensions to TSPL rather than
/// universal commands; they default to [`Error::Unsupported`] so a mains-powered printer like the
/// Phomemo D530 Pro reports "not supported" instead of hanging on a command it will never answer.
pub trait Printer {
  fn target(&self) -> Target;
  fn readiness(&mut self) -> Result<ReadinessStatus>;
  fn status(&mut self) -> Result<PrinterStatus>;
  /// Prints a packed bitmap payload of exactly [`Printer::target`]`.len()` bytes.
  fn print_bitmap(&mut self, bitmap: &[u8], options: &PrintOptions) -> Result<PrinterStatus>;

  fn config(&mut self) -> Result<DeviceConfig> {
    Err(Error::Unsupported {
      operation: "reading its configuration",
    })
  }

  fn battery(&mut self) -> Result<BatteryData> {
    Err(Error::Unsupported {
      operation: "reading a battery level",
    })
  }

  fn set_timeout(&mut self, _timeout: TimeoutSetting) -> Result<()> {
    Err(Error::Unsupported {
      operation: "an idle timeout",
    })
  }

  fn set_beep(&mut self, _beep: BeepSetting) -> Result<()> {
    Err(Error::Unsupported {
      operation: "a buzzer setting",
    })
  }

  fn selftest(&mut self) -> Result<()> {
    Err(Error::Unsupported {
      operation: "a self test",
    })
  }
}
