use std::path::Path;

use nelko_p21_graphics::svg::{render, ScaleMode, SvgOptions};
use nelko_p21_graphics::{LABEL_HEIGHT_DOTS, LABEL_WIDTH_DOTS};
use nelko_p21_rs::pixels::pack_bitmap;

use crate::Result;

/// A rendered label: the payload to print plus a preview to show first.
pub struct RenderedLabel {
    /// The [`nelko_p21_rs::pixels::BITMAP_LEN`]-byte packed payload for `print_bitmap`.
    pub bitmap: Vec<u8>,
    /// A PNG of the label in the printer's portrait frame
    /// (`LABEL_WIDTH_DOTS` x `LABEL_HEIGHT_DOTS` = 96 x 284), for on-screen preview. It is
    /// the same 1-bit black/white result that prints, so the preview matches the output.
    pub preview_png: Vec<u8>,
}

/// Renders an SVG string to the fixed P21 label target.
///
/// A thin wrapper over the graphics crate's SVG entry point: it supplies the bundled
/// `font_dir` and returns the packed bitmap. It takes no geometry arguments — the
/// target is the fixed 96 x 284 dot bitmap. [`ScaleMode::Fit`] scales any input SVG to
/// fit and centers it, so arbitrary files render without a dimension mismatch.
///
/// # Errors
/// Returns an error if the SVG can't be parsed, the font directory is missing, or the
/// preview PNG can't be encoded.
pub fn render_svg(svg: &str, font_dir: Option<&Path>) -> Result<RenderedLabel> {
    let options = SvgOptions {
        scale_mode: ScaleMode::Fit,
        font_dir: font_dir.map(Path::to_path_buf),
    };

    // Portrait grayscale, row-major LABEL_WIDTH_DOTS x LABEL_HEIGHT_DOTS.
    let pixels = render(svg, &options)?;

    // Reduce to the printer's 1-bit output (black/white at the same 127 threshold
    // `pack_bitmap` uses) and preview from that, so the on-screen label matches the crisp
    // thresholded print rather than showing soft anti-aliased grays.
    let mono: Vec<u8> = pixels
        .iter()
        .map(|&value| if value > 127 { 255 } else { 0 })
        .collect();
    let bitmap = pack_bitmap(&mono);

    // The label dimensions are fixed small constants; saturating keeps the cast total
    // without a panic path (the saturation branch is unreachable for the P21 target).
    let width = u32::try_from(LABEL_WIDTH_DOTS).unwrap_or(u32::MAX);
    let height = u32::try_from(LABEL_HEIGHT_DOTS).unwrap_or(u32::MAX);
    let preview_png = encode_grayscale_png(&mono, width, height)?;

    Ok(RenderedLabel {
        bitmap,
        preview_png,
    })
}

fn encode_grayscale_png(data: &[u8], width: u32, height: u32) -> Result<Vec<u8>> {
    let mut output = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut output, width, height);
        encoder.set_color(png::ColorType::Grayscale);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header()?;
        writer.write_image_data(data)?;
    }
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;
    use nelko_p21_rs::pixels::BITMAP_LEN;

    fn sample_svg() -> String {
        format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}"><rect width="100%" height="100%" fill="white"/><rect x="2" y="2" width="{bw}" height="{bh}" fill="none" stroke="black" stroke-width="2"/><text x="48" y="146" font-size="18" text-anchor="middle">LABEL</text></svg>"#,
            w = LABEL_WIDTH_DOTS,
            h = LABEL_HEIGHT_DOTS,
            bw = LABEL_WIDTH_DOTS - 4,
            bh = LABEL_HEIGHT_DOTS - 4,
        )
    }

    #[test]
    fn renders_packed_bitmap_of_expected_length() {
        let label = render_svg(&sample_svg(), None).unwrap();
        assert_eq!(label.bitmap.len(), BITMAP_LEN);
    }

    #[test]
    fn preview_is_a_png_with_ink() {
        let label = render_svg(&sample_svg(), None).unwrap();
        assert_eq!(&label.preview_png[..8], b"\x89PNG\r\n\x1a\n");
        // The border + text must leave some black bits in the packed payload.
        assert!(label.bitmap.iter().any(|byte| *byte != 0xff));
    }

    #[test]
    fn malformed_svg_is_an_error() {
        assert!(render_svg("this is not svg", None).is_err());
    }

    #[test]
    fn missing_font_dir_is_an_error() {
        let result = render_svg(
            &sample_svg(),
            Some(std::path::Path::new("/no/such/font/dir")),
        );
        assert!(result.is_err());
    }
}
