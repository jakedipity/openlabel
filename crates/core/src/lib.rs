//! UI-agnostic core: rendering plus the Bluetooth transport bridge.
//!
//! This crate wires the reused upstream protocol ([`nelko_p21_rs`]) and graphics
//! ([`nelko_p21_graphics`]) crates to a platform-supplied Bluetooth transport and
//! exposes a small surface the UI layer drives:
//!
//! - [`render_svg`] turns an SVG string into the printer's fixed packed bitmap plus
//!   a human-viewable preview PNG.
//! - [`print_label`], [`fetch_status`], [`fetch_battery`] speak to a printer over any
//!   [`BtTransport`] (the Android JNI bridge implements one; tests use an in-memory one).
//!
//! The printer target geometry is fixed by upstream: a 96 x 284 dot label
//! (`LABEL_WIDTH_DOTS` x `LABEL_HEIGHT_DOTS`), packed to [`BITMAP_LEN`] bytes.

mod render;
mod transport;

#[cfg(target_os = "android")]
pub mod android;

pub use render::{render_svg, RenderedLabel};
pub use transport::{BridgeTransport, BtTransport};

pub use nelko_p21_rs::pixels::{BITMAP_LEN, LABEL_HEIGHT_DOTS, LABEL_WIDTH_DOTS};
pub use nelko_p21_rs::{
    BatteryData, PaperColor, PaperType, PrintOptions, PrinterStatus, ReadinessStatus,
};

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

/// Default runtime print options: mid-range density, a single copy, and the P21's
/// standard 5 mm label gap. Density (1-15), copies, and gap are the runtime knobs.
#[must_use]
pub fn default_print_options() -> PrintOptions {
    PrintOptions {
        density: 8,
        copies: 1,
        gap_mm: 5.0,
        gap_offset_mm: 0.0,
    }
}

/// The P21 print head's fixed resolution in dots per millimetre (203 DPI).
const DOTS_PER_MM: f32 = 203.0 / 25.4;

/// The print head's imageable area in millimetres, `(width, height)`, derived from its
/// fixed dot grid ([`LABEL_WIDTH_DOTS`] x [`LABEL_HEIGHT_DOTS`]) and resolution. The printer
/// accepts label stock larger than this, so the design layer treats it as the true printable
/// area rather than the label's nominal size.
#[must_use]
#[allow(clippy::cast_precision_loss)]
pub fn imageable_mm() -> (f32, f32) {
    (
        LABEL_WIDTH_DOTS as f32 / DOTS_PER_MM,
        LABEL_HEIGHT_DOTS as f32 / DOTS_PER_MM,
    )
}

/// Prints a rendered `bitmap` over `transport`, returning the printer's post-print status.
///
/// # Errors
/// Returns [`Error::InvalidBitmap`] if `bitmap` is not [`BITMAP_LEN`] bytes, or a
/// transport/protocol error if the exchange fails or the response can't be parsed.
pub fn print_label<T: BtTransport>(
    transport: T,
    bitmap: &[u8],
    options: &PrintOptions,
) -> Result<PrinterStatus> {
    if bitmap.len() != BITMAP_LEN {
        return Err(Error::InvalidBitmap {
            expected: BITMAP_LEN,
            actual: bitmap.len(),
        });
    }
    let mut printer = NelkoP21::new(BridgeTransport::new(transport));
    Ok(printer.print_bitmap(bitmap, options)?)
}

/// Fetches the printer's status.
///
/// # Errors
/// Returns an error if the transport fails or the response can't be parsed.
pub fn fetch_status<T: BtTransport>(transport: T) -> Result<PrinterStatus> {
    let mut printer = NelkoP21::new(BridgeTransport::new(transport));
    Ok(printer.status()?)
}

/// Fetches the printer's battery reading.
///
/// # Errors
/// Returns an error if the transport fails or the response can't be parsed.
pub fn fetch_battery<T: BtTransport>(transport: T) -> Result<BatteryData> {
    let mut printer = NelkoP21::new(BridgeTransport::new(transport));
    Ok(printer.battery()?)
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

        let status = fetch_status(transport).unwrap();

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

        let status = print_label(transport, &bitmap, &default_print_options()).unwrap();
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

        print_label(transport, &bitmap, &options).unwrap();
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

        print_label(transport, &bitmap, &options).unwrap();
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

        print_label(transport, &bitmap, &options).unwrap();
        let written = handle.written.borrow();

        assert!(contains(&written, b"GAP 8.0 mm,3.0 mm"));
    }

    #[test]
    fn print_label_rejects_wrong_length_bitmap_without_touching_transport() {
        let transport = ScriptedTransport::new(status_frame());
        let handle = transport.clone();
        let bitmap = vec![0xff_u8; BITMAP_LEN - 1];

        let error = print_label(transport, &bitmap, &default_print_options()).unwrap_err();

        assert!(matches!(
            error,
            Error::InvalidBitmap {
                expected: BITMAP_LEN,
                actual,
            } if actual == BITMAP_LEN - 1
        ));
        assert!(handle.written.borrow().is_empty());
    }
}
