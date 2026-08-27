//! Black-box tests of the public printer API. These compile as a separate crate, so
//! they see only `openlabel_core`'s public surface — including implementing the public
//! `BtTransport` trait as an external consumer would.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;

use openlabel_core::{
    default_print_options, fetch_battery, fetch_status, print_label, BtTransport, Error, PrintJob,
    PrintOptions, PrinterModel, ReadinessStatus, Result, BITMAP_LEN,
};

/// The P21 job every P21 test prints. Its geometry is inert: the P21 images one fixed frame
/// whatever the label, so only the model selects behaviour here.
fn p21_job() -> PrintJob {
    PrintJob::new(PrinterModel::NelkoP21, (14.0, 40.0), (12.0, 35.5))
}

/// A transport that replays a canned response and records everything written. Cloneable
/// (shared inner state) so a test can inspect the written bytes after the consuming call.
///
/// `read_chunk` caps how many bytes each `read` returns (to simulate a printer that
/// trickles a response); `write_budget` errors the write once total bytes exceed it (to
/// simulate a socket that drops mid-send).
#[derive(Clone)]
struct ScriptedTransport {
    response: Rc<RefCell<VecDeque<u8>>>,
    written: Rc<RefCell<Vec<u8>>>,
    read_chunk: usize,
    write_budget: Rc<Cell<usize>>,
}

impl ScriptedTransport {
    fn new(response: Vec<u8>) -> Self {
        Self {
            response: Rc::new(RefCell::new(response.into())),
            written: Rc::new(RefCell::new(Vec::new())),
            read_chunk: usize::MAX,
            write_budget: Rc::new(Cell::new(usize::MAX)),
        }
    }

    fn with_read_chunk(mut self, read_chunk: usize) -> Self {
        self.read_chunk = read_chunk;
        self
    }

    fn with_write_budget(self, budget: usize) -> Self {
        self.write_budget.set(budget);
        self
    }

    fn written(&self) -> Vec<u8> {
        self.written.borrow().clone()
    }
}

impl BtTransport for ScriptedTransport {
    fn write(&self, bytes: &[u8]) -> Result<()> {
        let remaining = self.write_budget.get();
        if bytes.len() > remaining {
            self.write_budget.set(0);
            return Err(Error::Transport("socket disconnected mid-send".to_owned()));
        }
        self.write_budget.set(remaining - bytes.len());
        self.written.borrow_mut().extend_from_slice(bytes);
        Ok(())
    }

    fn read(&self, max: usize) -> Result<Vec<u8>> {
        let mut response = self.response.borrow_mut();
        let count = max.min(self.read_chunk).min(response.len());
        Ok(response.drain(..count).collect())
    }
}

fn hex(input: &str) -> Vec<u8> {
    input
        .as_bytes()
        .chunks_exact(2)
        .map(|pair| {
            let high = char::from(pair[0]).to_digit(16).unwrap();
            let low = char::from(pair[1]).to_digit(16).unwrap();
            u8::try_from((high << 4) | low).unwrap()
        })
        .collect()
}

/// A real 16-byte P21 status frame (valid checksum): Busy, a 14x40 mm gapped label.
fn status_frame() -> Vec<u8> {
    hex("200c011203000301121215280f0e0d22")
}

/// A `BATTERY?` response: "BATTERY " + [0x85, 0x00] + CRLF → 85%, not charging.
fn battery_frame() -> Vec<u8> {
    let mut frame = b"BATTERY ".to_vec();
    frame.extend_from_slice(&[0x85, 0x00]);
    frame.extend_from_slice(b"\r\n");
    frame
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack
        .windows(needle.len())
        .any(|window| window == needle)
}

#[test]
fn fetch_status_round_trip() {
    let transport = ScriptedTransport::new(status_frame());
    let handle = transport.clone();

    let status = fetch_status(transport, PrinterModel::NelkoP21).expect("status");

    assert_eq!(handle.written(), b"\x1b!o\r\n");
    assert_eq!(status.readiness, ReadinessStatus::Busy);
    assert_eq!(status.label_width_mm, 14);
    assert_eq!(status.label_length_mm, 40);
}

#[test]
fn fetch_battery_round_trip() {
    let transport = ScriptedTransport::new(battery_frame());
    let handle = transport.clone();

    let battery = fetch_battery(transport, PrinterModel::NelkoP21).expect("battery");

    assert_eq!(handle.written(), b"BATTERY?\r\n");
    assert_eq!(battery.battery_level_percent, 85);
    assert!(!battery.charging);
}

#[test]
fn print_label_round_trip_emits_geometry_and_payload() {
    let transport = ScriptedTransport::new(status_frame());
    let handle = transport.clone();
    let bitmap = vec![0xff_u8; BITMAP_LEN];

    let status =
        print_label(transport, p21_job(), &bitmap, &default_print_options()).expect("print");
    let written = handle.written();

    assert!(contains(&written, b"SIZE 14.0 mm,40.0 mm"));
    assert!(contains(&written, b"GAP 5.0 mm,0.0 mm"));
    assert!(contains(&written, b"DENSITY 8"));
    assert!(contains(&written, b"BITMAP 0,0,12,284,1,"));
    assert!(contains(&written, b"PRINT 1"));
    assert!(contains(&written, &bitmap));
    assert_eq!(status.readiness, ReadinessStatus::Busy);
}

#[test]
fn print_label_clamps_density_and_honors_copies() {
    let transport = ScriptedTransport::new(status_frame());
    let handle = transport.clone();
    let bitmap = vec![0xff_u8; BITMAP_LEN];
    let options = PrintOptions {
        density: 99,
        copies: 3,
        gap_mm: 5.0,
        gap_offset_mm: 0.0,
    };

    print_label(transport, p21_job(), &bitmap, &options).expect("print");
    let written = handle.written();

    assert!(contains(&written, b"DENSITY 15"));
    assert!(contains(&written, b"PRINT 3"));
}

#[test]
fn print_label_emits_configured_gap() {
    let transport = ScriptedTransport::new(status_frame());
    let handle = transport.clone();
    let bitmap = vec![0xff_u8; BITMAP_LEN];
    let options = PrintOptions {
        density: 8,
        copies: 2,
        gap_mm: 2.5,
        gap_offset_mm: 0.0,
    };

    print_label(transport, p21_job(), &bitmap, &options).expect("print");
    let written = handle.written();

    assert!(contains(&written, b"GAP 2.5 mm,0.0 mm"));
    assert!(contains(&written, b"PRINT 2"));
}

#[test]
fn print_label_emits_configured_gap_offset() {
    let transport = ScriptedTransport::new(status_frame());
    let handle = transport.clone();
    let bitmap = vec![0xff_u8; BITMAP_LEN];
    let options = PrintOptions {
        density: 8,
        copies: 1,
        gap_mm: 8.0,
        gap_offset_mm: 3.0,
    };

    print_label(transport, p21_job(), &bitmap, &options).expect("print");
    let written = handle.written();

    assert!(contains(&written, b"GAP 8.0 mm,3.0 mm"));
}

#[test]
fn fetch_status_reassembles_a_trickled_response() {
    // The printer returns one byte per read; the buffered adapter must still reassemble
    // and parse the full 16-byte frame.
    let transport = ScriptedTransport::new(status_frame()).with_read_chunk(1);
    let status = fetch_status(transport, PrinterModel::NelkoP21).expect("status");
    assert_eq!(status.readiness, ReadinessStatus::Busy);
    assert_eq!(status.label_width_mm, 14);
}

#[test]
fn status_errors_when_printer_is_silent() {
    // A transport that never returns data: the protocol sees an empty response and the
    // error surfaces through the public Result rather than hanging.
    let transport = ScriptedTransport::new(Vec::new());
    assert!(fetch_status(transport, PrinterModel::NelkoP21).is_err());
}

#[test]
fn status_errors_on_a_truncated_frame() {
    // Only the first half of a status frame arrives, then the stream goes quiet: the
    // partial frame must be rejected, not silently accepted.
    let mut partial = status_frame();
    partial.truncate(8);
    let transport = ScriptedTransport::new(partial).with_read_chunk(3);
    assert!(fetch_status(transport, PrinterModel::NelkoP21).is_err());
}

#[test]
fn print_label_errors_when_the_socket_drops_mid_send() {
    // The write budget is far smaller than the command + payload, so the send fails; the
    // error must surface through the public Result rather than panic or hang.
    let transport = ScriptedTransport::new(status_frame()).with_write_budget(4);
    let bitmap = vec![0xff_u8; BITMAP_LEN];
    assert!(print_label(transport, p21_job(), &bitmap, &default_print_options()).is_err());
}
