//! UI-agnostic core: rendering plus the Bluetooth transport bridge.
//!
//! This crate wires the reused upstream protocol ([`nelko_p21_rs`]) and graphics
//! ([`nelko_p21_graphics`]) crates to a platform-supplied Bluetooth transport and
//! exposes a small surface the UI layer drives:
//!
//! - [`render_svg`] turns an SVG string into a printer-ready packed bitmap plus a
//!   human-viewable preview PNG.
//! - [`print_label`], [`fetch_status`], [`fetch_battery`] speak to a printer over any
//!   [`BtTransport`] (the Android JNI bridge implements one; tests use an in-memory one).
//!
//! Target geometry is per-printer, not global: [`PrinterModel`] resolves a design's canvas to
//! the dot grid the connected head expects. The Nelko P21 always images one fixed 96 x 284 dot
//! frame; the Phomemo D530 Pro sizes its raster from the label stock.

mod model;
mod render;
mod transport;

#[cfg(target_os = "android")]
pub mod android;

pub use model::{PrintJob, PrinterModel};
pub use render::{render_svg, RenderedLabel};
pub use transport::{BridgeTransport, BtTransport};

pub use nelko_p21_rs::pixels::{BITMAP_LEN, LABEL_HEIGHT_DOTS, LABEL_WIDTH_DOTS};
pub use nelko_p21_rs::{
    BatteryData, PaperColor, PaperType, PrintOptions, PrinterStatus, ReadinessStatus, Target,
};

use nelko_p21_rs::d530::{Layout, PhomemoD530};
use nelko_p21_rs::{NelkoP21, Printer};

/// A paired printer visible to the app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceInfo {
    pub name: String,
    pub mac: String,
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("protocol error: {0}")]
    Protocol(#[from] nelko_p21_rs::Error),
    #[error("svg render error: {0}")]
    Svg(#[from] nelko_p21_graphics::svg::Error),
    #[error("png encode error: {0}")]
    Png(#[from] png::EncodingError),
    #[error("bluetooth transport error: {0}")]
    Transport(String),
    #[error("invalid bitmap: expected {expected} bytes, got {actual}")]
    InvalidBitmap { expected: usize, actual: usize },
}

pub type Result<T> = std::result::Result<T, Error>;

/// Default runtime print options: mid-range density, a single copy, and a 5 mm label gap.
/// Density (1-15), copies, and gap are the runtime knobs.
#[must_use]
pub fn default_print_options() -> PrintOptions {
    PrintOptions {
        density: 8,
        copies: 1,
        gap_mm: 5.0,
        gap_offset_mm: 0.0,
    }
}

/// The print head's imageable area in millimetres, `(width, height)`. A printer accepts label
/// stock larger than this, so the design layer treats it as the true printable area rather
/// than the label's nominal size.
#[must_use]
pub fn imageable_mm(model: PrinterModel) -> (f32, f32) {
    model.imageable_mm()
}

fn open<T: BtTransport + 'static>(job: PrintJob, transport: T) -> Box<dyn Printer> {
    let transport = BridgeTransport::new(transport);
    match job.model {
        PrinterModel::NelkoP21 => Box::new(NelkoP21::new(transport)),
        PrinterModel::PhomemoD530Pro => Box::new(PhomemoD530::new(
            transport,
            Layout {
                label_mm: job.label_mm,
                target: job.target,
            },
        )),
    }
}

/// Prints a rendered `bitmap` over `transport`, returning the printer's post-print status.
///
/// # Errors
/// Returns [`Error::InvalidBitmap`] if `bitmap` is not `job.target.len()` bytes — the payload
/// must have been packed to the same grid the job names — or a transport/protocol error if the
/// exchange fails or the response can't be parsed.
pub fn print_label<T: BtTransport + 'static>(
    transport: T,
    job: PrintJob,
    bitmap: &[u8],
    options: &PrintOptions,
) -> Result<PrinterStatus> {
    let expected = job.target.len();
    if bitmap.len() != expected {
        return Err(Error::InvalidBitmap {
            expected,
            actual: bitmap.len(),
        });
    }
    Ok(open(job, transport).print_bitmap(bitmap, options)?)
}

/// Fetches the printer's status.
///
/// # Errors
/// Returns an error if the transport fails or the response can't be parsed.
pub fn fetch_status<T: BtTransport + 'static>(
    transport: T,
    model: PrinterModel,
) -> Result<PrinterStatus> {
    open(status_job(model), transport)
        .status()
        .map_err(Error::from)
}

/// Fetches the printer's battery reading.
///
/// # Errors
/// Returns [`nelko_p21_rs::Error::Unsupported`] for a mains-powered printer (see
/// [`PrinterModel::has_battery`]), or an error if the transport fails or the response can't be
/// parsed.
pub fn fetch_battery<T: BtTransport + 'static>(
    transport: T,
    model: PrinterModel,
) -> Result<BatteryData> {
    open(status_job(model), transport)
        .battery()
        .map_err(Error::from)
}

/// A placeholder job for the status-only exchanges, which send no raster and so need no real
/// label geometry.
fn status_job(model: PrinterModel) -> PrintJob {
    PrintJob::new(model, (0.0, 0.0), (0.0, 0.0))
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::VecDeque;
    use std::rc::Rc;

    use super::*;

    /// A [`BtTransport`] that replays a canned response and records every byte written.
    /// Cloneable so a test can hand one clone to the (consuming) API and inspect the
    /// written bytes through another.
    #[derive(Clone)]
    struct ScriptedTransport {
        response: Rc<RefCell<VecDeque<u8>>>,
        written: Rc<RefCell<Vec<u8>>>,
    }

    impl ScriptedTransport {
        fn new(response: Vec<u8>) -> Self {
            Self {
                response: Rc::new(RefCell::new(response.into())),
                written: Rc::new(RefCell::new(Vec::new())),
            }
        }
    }

    impl BtTransport for ScriptedTransport {
        fn write(&self, bytes: &[u8]) -> Result<()> {
            self.written.borrow_mut().extend_from_slice(bytes);
            Ok(())
        }

        fn read(&self, max: usize) -> Result<Vec<u8>> {
            let mut response = self.response.borrow_mut();
            let count = max.min(response.len());
            Ok(response.drain(..count).collect())
        }
    }

    /// A real 16-byte P21 status frame (valid checksum), from the upstream protocol tests:
    /// Busy, a 14x40 mm gapped label.
    fn status_frame() -> Vec<u8> {
        hex("200c011203000301121215280f0e0d22")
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

    /// The P21 job every P21 test prints: the geometry is inert, since the P21 images its
    /// one fixed frame regardless of what the label is.
    fn p21_job() -> PrintJob {
        PrintJob::new(PrinterModel::NelkoP21, (14.0, 40.0), (12.0, 35.5))
    }

    fn d530_job() -> PrintJob {
        PrintJob::new(PrinterModel::PhomemoD530Pro, (101.6, 152.4), (101.6, 152.4))
    }

    fn contains(haystack: &[u8], needle: &[u8]) -> bool {
        haystack
            .windows(needle.len())
            .any(|window| window == needle)
    }

    #[test]
    fn default_print_options_are_density_8_single_copy_5mm_gap() {
        let options = default_print_options();
        assert_eq!(options.density, 8);
        assert_eq!(options.copies, 1);
        assert!((options.gap_mm - 5.0).abs() < f32::EPSILON);
    }

    #[test]
    fn fetch_status_sends_status_command_and_parses_response() {
        let transport = ScriptedTransport::new(status_frame());
        let handle = transport.clone();

        let status = fetch_status(transport, PrinterModel::NelkoP21).unwrap();

        assert_eq!(&*handle.written.borrow(), b"\x1b!o\r\n");
        assert_eq!(status.readiness, nelko_p21_rs::ReadinessStatus::Busy);
        assert_eq!(status.label_width_mm, 14);
        assert_eq!(status.label_length_mm, 40);
    }

    #[test]
    fn print_label_emits_fixed_geometry_command_with_payload() {
        let transport = ScriptedTransport::new(status_frame());
        let handle = transport.clone();
        let bitmap = vec![0xff_u8; BITMAP_LEN];

        let status = print_label(transport, p21_job(), &bitmap, &default_print_options()).unwrap();
        let written = handle.written.borrow();

        assert!(contains(&written, b"SIZE 14.0 mm,40.0 mm"));
        assert!(contains(&written, b"GAP 5.0 mm,0.0 mm"));
        assert!(contains(&written, b"DENSITY 8"));
        assert!(contains(&written, b"BITMAP 0,0,12,284,1,"));
        assert!(contains(&written, b"PRINT 1"));
        assert!(contains(&written, &bitmap));
        assert_eq!(status.readiness, nelko_p21_rs::ReadinessStatus::Busy);
    }

    #[test]
    fn print_label_clamps_and_defaults_are_applied() {
        let transport = ScriptedTransport::new(status_frame());
        let handle = transport.clone();
        let bitmap = vec![0xff_u8; BITMAP_LEN];
        let options = PrintOptions {
            density: 99,
            copies: 3,
            gap_mm: 5.0,
            gap_offset_mm: 0.0,
        };

        print_label(transport, p21_job(), &bitmap, &options).unwrap();
        let written = handle.written.borrow();

        // Density is clamped to 1..=15.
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
            copies: 1,
            gap_mm: 3.0,
            gap_offset_mm: 0.0,
        };

        print_label(transport, p21_job(), &bitmap, &options).unwrap();
        let written = handle.written.borrow();

        assert!(contains(&written, b"GAP 3.0 mm,0.0 mm"));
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

        print_label(transport, p21_job(), &bitmap, &options).unwrap();
        let written = handle.written.borrow();

        assert!(contains(&written, b"GAP 8.0 mm,3.0 mm"));
    }

    #[test]
    fn print_label_rejects_wrong_length_bitmap_without_touching_transport() {
        let transport = ScriptedTransport::new(status_frame());
        let handle = transport.clone();
        let bitmap = vec![0xff_u8; BITMAP_LEN - 1];

        let error =
            print_label(transport, p21_job(), &bitmap, &default_print_options()).unwrap_err();

        assert!(matches!(
            error,
            Error::InvalidBitmap {
                expected: BITMAP_LEN,
                actual,
            } if actual == BITMAP_LEN - 1
        ));
        assert!(handle.written.borrow().is_empty());
    }

    #[test]
    fn a_d530_print_emits_the_label_geometry_rather_than_the_p21_frame() {
        let job = d530_job();
        let transport = ScriptedTransport::new(vec![0x00]);
        let handle = transport.clone();
        let bitmap = vec![0xff_u8; job.target.len()];

        print_label(transport, job, &bitmap, &default_print_options()).unwrap();
        let written = handle.written.borrow();

        assert!(contains(&written, b"SIZE 101.6 mm,152.4 mm"));
        assert!(contains(&written, b"BITMAP 0,0,150,1800,0,"));
        assert!(contains(&written, &bitmap));
        assert!(!contains(&written, b"SIZE 14.0 mm,40.0 mm"));
    }

    #[test]
    fn a_d530_probes_with_one_command_not_the_p21_rfid_frame() {
        let transport = ScriptedTransport::new(vec![0x04]);
        let handle = transport.clone();

        let status = fetch_status(transport, PrinterModel::PhomemoD530Pro).unwrap();

        assert_eq!(&*handle.written.borrow(), b"\x1b!?\r\n");
        assert_eq!(status.readiness, ReadinessStatus::OutOfPaper);
    }

    /// The reply a D530 Pro actually sends for a status poll it does not implement. Connecting
    /// must survive it — treating it as a failure is what left the printer unreachable.
    #[test]
    fn a_d530_that_refuses_status_still_connects() {
        let status = fetch_status(
            ScriptedTransport::new(b"Cmd error:\x1b!?\r\n".to_vec()),
            PrinterModel::PhomemoD530Pro,
        )
        .expect("a refused status query is not a connection failure");

        assert_eq!(status.readiness, ReadinessStatus::NotReported);
    }

    #[test]
    fn a_d530_battery_read_reports_unsupported_without_sending_anything() {
        let transport = ScriptedTransport::new(Vec::new());
        let handle = transport.clone();

        let error = fetch_battery(transport, PrinterModel::PhomemoD530Pro).unwrap_err();

        assert!(matches!(
            error,
            Error::Protocol(nelko_p21_rs::Error::Unsupported { .. })
        ));
        assert!(handle.written.borrow().is_empty());
    }

    #[test]
    fn a_payload_packed_for_the_wrong_printer_is_rejected() {
        let job = d530_job();
        let transport = ScriptedTransport::new(vec![0x00]);
        let handle = transport.clone();

        let error = print_label(
            transport,
            job,
            &vec![0xff; BITMAP_LEN],
            &default_print_options(),
        )
        .unwrap_err();

        assert!(matches!(
            error,
            Error::InvalidBitmap { expected, actual }
                if expected == job.target.len() && actual == BITMAP_LEN
        ));
        assert!(handle.written.borrow().is_empty());
    }
}
