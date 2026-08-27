//! Black-box render tests against the real bundled fixtures (the sample SVG and the
//! Fira Code faces shipped in `app/assets/`), exercised through the public API.
//!
//! These decode the preview PNG and assert on layout — the border is present on all
//! four edges, text renders in the interior, and that interior ink is horizontally
//! centered — rather than merely "some ink exists". That guards the render's
//! contribution to a correctly centered label (the physical centering also depends on
//! the loaded roll, which no host test can cover).

use std::path::PathBuf;

use openlabel_core::{render_svg, PrinterModel, BITMAP_LEN};

/// The P21's fixed frame — the geometry these fixtures were authored against.
fn p21_target() -> openlabel_core::Target {
    PrinterModel::NelkoP21.target_for((12.0, 35.5))
}

fn asset(relative: &str) -> PathBuf {
    // CARGO_MANIFEST_DIR is crates/core; the app assets live at the repo root.
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../app")
        .join(relative)
}

fn sample_svg() -> String {
    std::fs::read_to_string(asset("assets/test/sample.svg")).expect("read sample.svg")
}

struct Gray {
    width: usize,
    height: usize,
    pixels: Vec<u8>,
}

impl Gray {
    fn is_ink(&self, x: usize, y: usize) -> bool {
        self.pixels[y * self.width + x] < 128
    }

    fn region_has_ink(&self, x_range: (usize, usize), y_range: (usize, usize)) -> bool {
        (y_range.0..y_range.1).any(|y| (x_range.0..x_range.1).any(|x| self.is_ink(x, y)))
    }
}

/// Decodes the 8-bit grayscale preview PNG the renderer produces.
fn decode_preview(png_bytes: &[u8]) -> Gray {
    let decoder = png::Decoder::new(std::io::Cursor::new(png_bytes));
    let mut reader = decoder.read_info().expect("png header");
    let mut pixels = vec![0_u8; reader.output_buffer_size()];
    let info = reader.next_frame(&mut pixels).expect("png frame");
    assert_eq!(info.color_type, png::ColorType::Grayscale);
    pixels.truncate(info.buffer_size());
    Gray {
        width: info.width as usize,
        height: info.height as usize,
        pixels,
    }
}

#[test]
fn sample_svg_renders_to_the_fixed_label() {
    let label =
        render_svg(&sample_svg(), p21_target(), Some(&asset("assets/fonts"))).expect("render");

    assert_eq!(label.bitmap.len(), BITMAP_LEN);
    assert_eq!(&label.preview_png[..8], b"\x89PNG\r\n\x1a\n");
    assert!(label.bitmap.iter().any(|byte| *byte != 0xff));
}

#[test]
fn preview_is_96x284_portrait() {
    let label =
        render_svg(&sample_svg(), p21_target(), Some(&asset("assets/fonts"))).expect("render");
    let gray = decode_preview(&label.preview_png);
    assert_eq!((gray.width, gray.height), (96, 284));
}

#[test]
fn border_is_present_on_all_four_edges() {
    let label =
        render_svg(&sample_svg(), p21_target(), Some(&asset("assets/fonts"))).expect("render");
    let gray = decode_preview(&label.preview_png);
    let (w, h) = (gray.width, gray.height);

    assert!(gray.region_has_ink((0, w), (0, 6)), "no top border");
    assert!(gray.region_has_ink((0, w), (h - 6, h)), "no bottom border");
    assert!(gray.region_has_ink((0, 6), (0, h)), "no left border");
    assert!(gray.region_has_ink((w - 6, w), (0, h)), "no right border");
}

#[test]
fn interior_text_renders_and_is_horizontally_centered() {
    let label =
        render_svg(&sample_svg(), p21_target(), Some(&asset("assets/fonts"))).expect("render");
    let gray = decode_preview(&label.preview_png);
    let (w, h) = (gray.width, gray.height);

    // Exclude a margin so the border doesn't count — interior ink is the centered text.
    let margin = 8;
    let mut min_x = w;
    let mut max_x = 0;
    let mut ink = 0_usize;
    for y in margin..h - margin {
        for x in margin..w - margin {
            if gray.is_ink(x, y) {
                ink += 1;
                min_x = min_x.min(x);
                max_x = max_x.max(x);
            }
        }
    }

    assert!(ink > 50, "expected interior text ink, found {ink}");
    let text_center = usize::midpoint(min_x, max_x);
    let image_center = w / 2;
    let offset = text_center.abs_diff(image_center);
    assert!(
        offset <= 24,
        "interior text not centered: center={text_center}, image_center={image_center}"
    );
}

#[test]
fn sample_svg_renders_without_a_font_dir() {
    // Falls back to system fonts; the border alone guarantees ink on all edges.
    let label = render_svg(&sample_svg(), p21_target(), None).expect("render");
    let gray = decode_preview(&label.preview_png);
    assert!(
        gray.region_has_ink((0, gray.width), (0, 6)),
        "no top border"
    );
    assert_eq!(label.bitmap.len(), BITMAP_LEN);
}

#[test]
fn malformed_svg_surfaces_an_error() {
    assert!(render_svg("definitely not svg", p21_target(), None).is_err());
}
