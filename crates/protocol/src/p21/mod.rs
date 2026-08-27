mod commands;
pub(crate) mod crc;
mod parser;

use std::io::{Read, Write};

use crate::Result;
use crate::io::read_response;
use crate::printer::Printer;
use crate::target::Target;
use crate::types::{
  BatteryData, BeepSetting, DeviceConfig, PrintOptions, PrinterStatus, ReadinessStatus,
  TimeoutSetting,
};

pub use crate::pixels::{
  BITMAP_LEN, LABEL_HEIGHT_DOTS, LABEL_WIDTH_BYTES, LABEL_WIDTH_DOTS, P21_TARGET,
};

pub struct NelkoP21<T> {
  transport: T,
}

impl<T: Read + Write> NelkoP21<T> {
  pub fn new(transport: T) -> Self {
    Self { transport }
  }

  pub fn into_inner(self) -> T {
    self.transport
  }

  fn send_ascii_command(&mut self, command: &str) -> Result<Vec<u8>> {
    self.send_command(command.as_bytes(), true)
  }

  fn send_command(&mut self, command: &[u8], append_crlf: bool) -> Result<Vec<u8>> {
    self.transport.write_all(command)?;
    if append_crlf {
      self.transport.write_all(b"\r\n")?;
    }
    self.transport.flush()?;
    read_response(&mut self.transport)
  }
}

impl<T: Read + Write> Printer for NelkoP21<T> {
  fn target(&self) -> Target {
    P21_TARGET
  }

  fn readiness(&mut self) -> Result<ReadinessStatus> {
    let response = self.send_ascii_command("\x1b!?")?;
    response
      .first()
      .copied()
      .map(ReadinessStatus::from)
      .ok_or_else(|| crate::Error::InvalidResponse(response))
  }

  fn status(&mut self) -> Result<PrinterStatus> {
    parser::parse_status(&self.send_ascii_command("\x1b!o")?)
  }

  fn config(&mut self) -> Result<DeviceConfig> {
    parser::parse_config(&self.send_ascii_command("CONFIG?")?)
  }

  fn battery(&mut self) -> Result<BatteryData> {
    parser::parse_battery(&self.send_ascii_command("BATTERY?")?)
  }

  fn set_timeout(&mut self, timeout: TimeoutSetting) -> Result<()> {
    self.send_command(&commands::timeout(timeout), true)?;
    Ok(())
  }

  fn set_beep(&mut self, beep: BeepSetting) -> Result<()> {
    self.send_command(&commands::beep(beep), true)?;
    Ok(())
  }

  fn selftest(&mut self) -> Result<()> {
    self.send_ascii_command("SELFTEST")?;
    Ok(())
  }

  fn print_bitmap(&mut self, bitmap: &[u8], options: &PrintOptions) -> Result<PrinterStatus> {
    let command = commands::print_job(bitmap, options);
    parser::parse_status(&self.send_command(&command, false)?)
  }
}

#[cfg(test)]
mod tests {
  use std::collections::VecDeque;
  use std::io::{Read, Write};

  use super::*;

  #[test]
  fn status_command_writes_crlf_and_parses_response() {
    let response = hex_bytes("200c011203000301121215280f0e0d22");
    let transport = MockTransport::new(response);
    let mut printer = NelkoP21::new(transport);
    let status = printer.status().unwrap();
    let transport = printer.into_inner();

    assert_eq!(transport.written, b"\x1b!o\r\n");
    assert_eq!(status.readiness, ReadinessStatus::Busy);
    assert_eq!(status.label_width_mm, 14);
    assert_eq!(status.label_length_mm, 40);
  }

  struct MockTransport {
    input: VecDeque<u8>,
    written: Vec<u8>,
  }

  impl MockTransport {
    fn new(input: Vec<u8>) -> Self {
      Self {
        input: input.into(),
        written: Vec::new(),
      }
    }
  }

  impl Read for MockTransport {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
      if let Some(byte) = self.input.pop_front() {
        buf[0] = byte;
        Ok(1)
      } else {
        Ok(0)
      }
    }
  }

  impl Write for MockTransport {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
      self.written.extend_from_slice(buf);
      Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
      Ok(())
    }
  }

  fn hex_bytes(input: &str) -> Vec<u8> {
    input
      .as_bytes()
      .chunks_exact(2)
      .map(|pair| {
        let high = char::from(pair[0]).to_digit(16).unwrap();
        let low = char::from(pair[1]).to_digit(16).unwrap();
        ((high << 4) | low) as u8
      })
      .collect()
  }
}
