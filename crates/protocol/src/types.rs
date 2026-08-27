use std::fmt;

use crate::{Error, Result};

/// The printer's answer to `<ESC>!?`, a standard TSPL one-byte status shared by both the
/// Nelko P21 and the Phomemo D530 Pro.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadinessStatus {
  Ready,
  LidOpen,
  PaperJam,
  OutOfPaper,
  Paused,
  Busy,
  Error,
  /// The printer answered but implements no status query this understands. Distinct from
  /// [`ReadinessStatus::Unknown`], which carries a code the printer did report.
  NotReported,
  Unknown(u8),
}

impl From<u8> for ReadinessStatus {
  fn from(value: u8) -> Self {
    match value {
      0 => Self::Ready,
      1 => Self::LidOpen,
      2 => Self::PaperJam,
      4 => Self::OutOfPaper,
      16 => Self::Paused,
      32 => Self::Busy,
      128 => Self::Error,
      value => Self::Unknown(value),
    }
  }
}

impl fmt::Display for ReadinessStatus {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      Self::Ready => f.write_str("Ready"),
      Self::LidOpen => f.write_str("Lid Open"),
      Self::PaperJam => f.write_str("Paper jam"),
      Self::OutOfPaper => f.write_str("Paper not loaded"),
      Self::Paused => f.write_str("Paused"),
      Self::Busy => f.write_str("Busy"),
      Self::Error => f.write_str("Printer error"),
      Self::NotReported => f.write_str("Not reported"),
      Self::Unknown(value) => write!(f, "Unknown ({value})"),
    }
  }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaperType {
  Continuous,
  Gapped,
  Blackmark,
  Unknown(u8),
}

impl From<u8> for PaperType {
  fn from(value: u8) -> Self {
    match value {
      0 => Self::Continuous,
      1 => Self::Gapped,
      2 => Self::Blackmark,
      value => Self::Unknown(value),
    }
  }
}

impl fmt::Display for PaperType {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      Self::Continuous => f.write_str("Continuous"),
      Self::Gapped => f.write_str("Gapped"),
      Self::Blackmark => f.write_str("Blackmark"),
      Self::Unknown(value) => write!(f, "Unknown ({value})"),
    }
  }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaperColor {
  Unknown,
  Transparent,
  White,
  Pink,
  Blue,
  Yellow,
  Other(u8),
}

impl From<u8> for PaperColor {
  fn from(value: u8) -> Self {
    match value {
      0 => Self::Unknown,
      2 => Self::Transparent,
      3 => Self::White,
      4 => Self::Pink,
      5 => Self::Blue,
      6 => Self::Yellow,
      value => Self::Other(value),
    }
  }
}

impl fmt::Display for PaperColor {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      Self::Unknown => f.write_str("Unknown"),
      Self::Transparent => f.write_str("Transparent"),
      Self::White => f.write_str("White"),
      Self::Pink => f.write_str("Pink"),
      Self::Blue => f.write_str("Blue"),
      Self::Yellow => f.write_str("Yellow"),
      Self::Other(value) => write!(f, "Unknown ({value})"),
    }
  }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimeoutSetting {
  Never,
  Minutes15,
  Minutes30,
  Minutes60,
}

impl TimeoutSetting {
  pub fn from_minutes(minutes: u16) -> Result<Self> {
    match minutes {
      0 => Ok(Self::Never),
      15 => Ok(Self::Minutes15),
      30 => Ok(Self::Minutes30),
      60 => Ok(Self::Minutes60),
      _ => Err(Error::UnsupportedValue {
        kind: "timeout minutes",
        value: minutes.min(u8::MAX as u16) as u8,
      }),
    }
  }

  pub(crate) fn as_byte(self) -> u8 {
    match self {
      Self::Never => 0,
      Self::Minutes15 => 1,
      Self::Minutes30 => 2,
      Self::Minutes60 => 3,
    }
  }
}

impl TryFrom<u8> for TimeoutSetting {
  type Error = Error;

  fn try_from(value: u8) -> Result<Self> {
    match value {
      0 => Ok(Self::Never),
      1 => Ok(Self::Minutes15),
      2 => Ok(Self::Minutes30),
      3 => Ok(Self::Minutes60),
      value => Err(Error::UnsupportedValue {
        kind: "timeout setting",
        value,
      }),
    }
  }
}

impl fmt::Display for TimeoutSetting {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      Self::Never => f.write_str("Never"),
      Self::Minutes15 => f.write_str("15 minutes"),
      Self::Minutes30 => f.write_str("30 minutes"),
      Self::Minutes60 => f.write_str("60 minutes"),
    }
  }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BeepSetting {
  Off,
  On,
}

impl BeepSetting {
  pub(crate) fn as_byte(self) -> u8 {
    match self {
      Self::Off => 0,
      Self::On => 1,
    }
  }
}

impl TryFrom<u8> for BeepSetting {
  type Error = Error;

  fn try_from(value: u8) -> Result<Self> {
    match value {
      0 => Ok(Self::Off),
      1 => Ok(Self::On),
      value => Err(Error::UnsupportedValue {
        kind: "beep setting",
        value,
      }),
    }
  }
}

impl fmt::Display for BeepSetting {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      Self::Off => f.write_str("Off"),
      Self::On => f.write_str("On"),
    }
  }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrinterStatus {
  pub readiness: ReadinessStatus,
  pub label_color: PaperColor,
  pub border_radius: u8,
  pub paper_type: PaperType,
  pub label_length_mm: u8,
  pub maximum_label_width_mm: u8,
  pub label_width_mm: u8,
  pub raw: [u8; 16],
}

impl PrinterStatus {
  pub fn has_readable_label(&self) -> bool {
    self.label_width_mm != 0 || self.label_length_mm != 0
  }
}

impl fmt::Display for PrinterStatus {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    writeln!(f, "{}", self.readiness)?;
    if self.has_readable_label() {
      write!(
        f,
        "Label Type: {}x{}mm ({}, {} color)",
        self.label_width_mm, self.label_length_mm, self.paper_type, self.label_color
      )
    } else {
      f.write_str("The printer found no readable RFID tag.")
    }
  }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceConfig {
  pub protocol_type: u8,
  pub dpi_resolution: u8,
  pub hardware_version: Version,
  pub firmware_version: Version,
  pub timeout: TimeoutSetting,
  pub beep: BeepSetting,
}

impl fmt::Display for DeviceConfig {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    write!(
      f,
      "DPI Resolution: {}\nHardware Version: {}\nFirmware Version: {}\nTimeout: {}\nBeep: {}",
      self.dpi_resolution, self.hardware_version, self.firmware_version, self.timeout, self.beep
    )
  }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Version {
  pub major: u8,
  pub minor: u8,
  pub patch: u8,
}

impl fmt::Display for Version {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
  }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BatteryData {
  pub battery_level_percent: u8,
  pub charging: bool,
}

impl fmt::Display for BatteryData {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    writeln!(f, "Battery Level: {}%", self.battery_level_percent)?;
    write!(
      f,
      "Charging: {}",
      if self.charging {
        "Charging"
      } else {
        "Not Charging"
      }
    )?;
    if self.charging {
      write!(f, "\nUnplug the printer to get a current battery reading.")?;
    }
    Ok(())
  }
}

#[derive(Debug, Clone)]
pub struct PrintOptions {
  pub density: u8,
  pub copies: u16,
  /// Inter-label gap distance in millimetres — the `m` in `GAP m,n`. Local addition
  /// (upstream hardcoded 5 mm); see the crate-level docs.
  pub gap_mm: f32,
  /// Gap offset in millimetres — the `n` in `GAP m,n`, which nudges the label reference
  /// relative to the detected gap. Local addition (upstream hardcoded 0 mm).
  pub gap_offset_mm: f32,
}

impl Default for PrintOptions {
  fn default() -> Self {
    Self {
      density: 15,
      copies: 1,
      gap_mm: 5.0,
      gap_offset_mm: 0.0,
    }
  }
}
