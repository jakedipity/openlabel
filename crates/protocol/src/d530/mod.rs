//! Phomemo D530 Pro — a 300 dpi, mains-powered 4 x 6 in desktop shipping-label printer.
//!
//! Local addition, not part of the vendored upstream (see the crate docs). The command set is
//! plain TSPL, the same language the P21 speaks; what differs is that the geometry is not
//! fixed. The D530 Pro takes label stock from 1 in up to 4.6 in wide and images up to 108 mm
//! of it, so [`Layout`] carries the label size and dot grid for each job rather than baking
//! constants into the command builder.
//!
//! **This printer reports no condition over SPP.** Both candidate protocols were tried against
//! real hardware and answered `Cmd error:` followed by the command echoed back:
//!
//! - TSPL's status polls, `<ESC>!?` and `<ESC>!S`.
//! - Phomemo's device queries, `1F 11 <topic>` — the layer the vendor's app reads battery,
//!   paper, cover, firmware and serial from on its BLE printers. Sent as one 15-byte write so
//!   the bridge's input drain could not discard replies; refused as a single unknown command.
//!
//! So readiness is [`ReadinessStatus::NotReported`]: no fault reporting, rather than a fault.
//! Reviving this needs a transport that can reach the BLE characteristics, not another command
//! to try here. `<ESC>!?` is still sent, purely as a liveness probe — a `Cmd error:` reply is
//! proof a TSPL printer is on the line, which is what the connect handshake rests on, and it
//! returns in tens of milliseconds. The Nelko-only extensions (`BATTERY?`, `CONFIG?`,
//! `TIMEOUT`, `BEEP`, the 16-byte `<ESC>!o` RFID frame) are not sent at all — [`Printer`]'s
//! defaults report them unsupported.

mod commands;

use std::io::{self, Read, Write};

use crate::printer::Printer;
use crate::target::Target;
use crate::types::{PaperColor, PaperType, PrintOptions, PrinterStatus, ReadinessStatus};
use crate::{Error, Result};

/// The head's imageable width in millimetres, from the 4.25 in (108 mm) maximum print width.
pub const MAX_PRINT_WIDTH_MM: f32 = 108.0;
pub const DPI: u16 = 300;

/// Sent to check the printer is there. Not a status query on this firmware — see the module
/// docs — but the reply proves TSPL is listening.
const LIVENESS_PROBE: &[u8] = b"\x1b!?\r\n";

/// How this firmware refuses a command it does not implement: this text, then the offending
/// bytes echoed back. Its first byte is `C`, which is how a refusal once decoded as readiness
/// `Unknown (67)`.
const COMMAND_ERROR: &[u8] = b"Cmd error:";

/// Reads one reply, stopping at the CRLF that ends a `Cmd error:` refusal rather than waiting
/// out the transport's read timeout.
fn read_frame(reader: &mut impl Read) -> Result<Vec<u8>> {
  let mut response = Vec::new();
  let mut byte = [0_u8; 1];
  loop {
    match reader.read(&mut byte) {
      Ok(0) => break,
      Ok(_) => {
        response.push(byte[0]);
        if response.ends_with(b"\r\n") {
          break;
        }
      }
      Err(error) if error.kind() == io::ErrorKind::TimedOut => break,
      Err(error) => return Err(error.into()),
    }
  }

  if response.is_empty() {
    Err(Error::InvalidResponse(response))
  } else {
    Ok(response)
  }
}

/// The geometry of one print job: the physical label loaded in the printer, and the dot grid
/// the payload was packed to. The two differ whenever the stock is wider than the head can
/// image, or taller than the design occupies.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Layout {
  /// `(width, height)` of the physical label in millimetres — the `SIZE` the printer is told
  /// to expect, which is what its gap sensor indexes against.
  pub label_mm: (f32, f32),
  pub target: Target,
}

pub struct PhomemoD530<T> {
  transport: T,
  layout: Layout,
}

impl<T: Read + Write> PhomemoD530<T> {
  pub fn new(transport: T, layout: Layout) -> Self {
    Self { transport, layout }
  }

  pub fn into_inner(self) -> T {
    self.transport
  }

  fn send_command(&mut self, command: &[u8]) -> Result<()> {
    self.transport.write_all(command)?;
    self.transport.flush()?;
    Ok(())
  }

  fn query(&mut self, command: &[u8]) -> Result<Vec<u8>> {
    self.send_command(command)?;
    read_frame(&mut self.transport)
  }
}

/// Wraps a readiness reading as a [`PrinterStatus`]. The D530 Pro has no RFID tag reader, so
/// the stock fields stay zero and only `maximum_label_width_mm` — a property of the head, not
/// of the loaded roll — is filled in.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn status_of(readiness: ReadinessStatus) -> PrinterStatus {
  PrinterStatus {
    readiness,
    label_color: PaperColor::Unknown,
    border_radius: 0,
    paper_type: PaperType::Continuous,
    label_length_mm: 0,
    maximum_label_width_mm: MAX_PRINT_WIDTH_MM as u8,
    label_width_mm: 0,
    raw: [0; 16],
  }
}

impl<T: Read + Write> Printer for PhomemoD530<T> {
  fn target(&self) -> Target {
    self.layout.target
  }

  fn readiness(&mut self) -> Result<ReadinessStatus> {
    // Silence must propagate: it is the only signal the connect handshake has for rejecting
    // a device that is not a printer.
    let response = self.query(LIVENESS_PROBE)?;

    // Returning an undecodable first byte as readiness is how a refusal became `Unknown (67)`.
    response
      .first()
      .copied()
      .map(ReadinessStatus::from)
      .filter(|status| !matches!(status, ReadinessStatus::Unknown(_)))
      .filter(|_| !response.starts_with(COMMAND_ERROR))
      .ok_or(Error::Unsupported {
        operation: "a status query",
      })
  }

  fn status(&mut self) -> Result<PrinterStatus> {
    match self.readiness() {
      Ok(readiness) => Ok(status_of(readiness)),
      // Reached only after the printer replied, so the link is healthy and this is not a
      // failure: surfacing it as one would strand a working printer over a status query.
      Err(Error::Unsupported { .. }) => Ok(status_of(ReadinessStatus::NotReported)),
      Err(error) => Err(error),
    }
  }

  fn print_bitmap(&mut self, bitmap: &[u8], options: &PrintOptions) -> Result<PrinterStatus> {
    let expected = self.layout.target.len();
    if bitmap.len() != expected {
      return Err(Error::InvalidPayload {
        expected,
        actual: bitmap.len(),
      });
    }

    let command = commands::print_job(bitmap, self.layout.label_mm, self.layout.target, options);
    self.send_command(&command)?;

    // Via status(), not readiness(), so a refusal stays NotReported. Only silence becomes Busy:
    // a printer part-way through a label can go quiet past the read timeout.
    Ok(
      self
        .status()
        .unwrap_or_else(|_| status_of(ReadinessStatus::Busy)),
    )
  }
}

#[cfg(test)]
mod tests {
  use std::collections::VecDeque;
  use std::io::{Read, Write};

  use super::*;

  fn layout() -> Layout {
    Layout {
      label_mm: (101.6, 152.4),
      target: Target::new(1200, 1800, DPI),
    }
  }

  /// Verbatim from a D530 Pro over SPP: it refuses TSPL's status polls with this text plus
  /// the command echoed back. Reading its first byte as a status code is what produced
  /// readiness `Unknown (67)` — 67 is `C`.
  fn command_error_reply() -> Vec<u8> {
    b"Cmd error:\x1b!?\r\n".to_vec()
  }

  #[test]
  fn a_refusal_is_a_successful_handshake_reporting_no_status() {
    let mut printer = PhomemoD530::new(MockTransport::new(command_error_reply()), layout());

    let status = printer
      .status()
      .expect("a refused status query is not a connection failure");

    assert_eq!(status.readiness, ReadinessStatus::NotReported);
    assert_ne!(status.readiness, ReadinessStatus::Unknown(b'C'));
    assert_eq!(
      printer.into_inner().writes,
      vec![LIVENESS_PROBE.to_vec()],
      "one probe, no follow-up the printer will only refuse"
    );
  }

  #[test]
  fn a_silent_device_fails_rather_than_reporting_no_status() {
    // The distinction the connect handshake rests on: a printer that refuses the poll is
    // still a printer, whereas one that never answers is not something to connect to.
    let mut printer = PhomemoD530::new(MockTransport::new(Vec::new()), layout());
    assert!(printer.status().is_err());
  }

  #[test]
  fn firmware_that_does_answer_the_poll_is_believed() {
    for (byte, expected) in [
      (0x00, ReadinessStatus::Ready),
      (0x01, ReadinessStatus::LidOpen),
      (0x02, ReadinessStatus::PaperJam),
      (0x04, ReadinessStatus::OutOfPaper),
      (0x10, ReadinessStatus::Paused),
      (0x20, ReadinessStatus::Busy),
    ] {
      let mut printer = PhomemoD530::new(MockTransport::new(vec![byte]), layout());
      assert_eq!(printer.readiness().unwrap(), expected);
    }
  }

  #[test]
  fn an_undecodable_reply_reports_no_status_rather_than_a_number() {
    let mut printer = PhomemoD530::new(MockTransport::new(vec![0x7f]), layout());
    assert_eq!(
      printer.status().unwrap().readiness,
      ReadinessStatus::NotReported
    );
  }

  #[test]
  fn status_reports_the_head_width_and_no_tag_reading() {
    let mut printer = PhomemoD530::new(MockTransport::new(command_error_reply()), layout());
    let status = printer.status().unwrap();
    assert_eq!(status.maximum_label_width_mm, 108);
    assert!(!status.has_readable_label());
  }

  #[test]
  fn print_sends_one_framed_job_and_then_asks_for_readiness() {
    let target = Target::new(1200, 1800, DPI);
    let mut printer = PhomemoD530::new(MockTransport::new(vec![0x20]), layout());

    let status = printer
      .print_bitmap(&vec![0xff; target.len()], &PrintOptions::default())
      .unwrap();
    let transport = printer.into_inner();

    assert_eq!(status.readiness, ReadinessStatus::Busy);
    assert_eq!(transport.writes.len(), 2, "the job leaves as one write");
    assert!(transport.writes[0].starts_with(b"SIZE 101.6 mm,152.4 mm\r\n"));
    assert_eq!(transport.writes[1], LIVENESS_PROBE);
  }

  #[test]
  fn a_print_on_a_printer_that_reports_nothing_does_not_invent_busy() {
    let target = Target::new(1200, 1800, DPI);
    let mut printer = PhomemoD530::new(MockTransport::new(command_error_reply()), layout());

    let status = printer
      .print_bitmap(&vec![0xff; target.len()], &PrintOptions::default())
      .unwrap();

    assert_eq!(status.readiness, ReadinessStatus::NotReported);
  }

  #[test]
  fn a_printer_too_busy_to_answer_reports_busy_rather_than_a_failed_print() {
    let target = Target::new(1200, 1800, DPI);
    let mut printer = PhomemoD530::new(MockTransport::new(Vec::new()), layout());

    let status = printer
      .print_bitmap(&vec![0xff; target.len()], &PrintOptions::default())
      .unwrap();

    assert_eq!(status.readiness, ReadinessStatus::Busy);
  }

  #[test]
  fn a_payload_of_the_wrong_length_is_rejected_before_anything_is_sent() {
    let mut printer = PhomemoD530::new(MockTransport::new(vec![0x00]), layout());

    let error = printer
      .print_bitmap(&[0xff; 10], &PrintOptions::default())
      .unwrap_err();

    assert!(matches!(
      error,
      Error::InvalidPayload {
        expected: 270_000,
        actual: 10
      }
    ));
    assert!(printer.into_inner().writes.is_empty());
  }

  struct MockTransport {
    input: VecDeque<u8>,
    written: Vec<u8>,
    writes: Vec<Vec<u8>>,
  }

  impl MockTransport {
    fn new(input: Vec<u8>) -> Self {
      Self {
        input: input.into(),
        written: Vec::new(),
        writes: Vec::new(),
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
      self.writes.push(buf.to_vec());
      Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
      Ok(())
    }
  }
}
