use std::path::Path;

use nelko_p21_graphics::svg::{render, ScaleMode, SvgOptions};
use nelko_p21_rs::pixels::pack_bitmap_for;
use nelko_p21_rs::Target;

use crate::Result;

/// A rendered label: the payload to print plus a preview to show first.
pub struct RenderedLabel {
    /// The packed payload for `print_bitmap`, exactly `target.len()` bytes.
    pub bitmap: Vec<u8>,
    /// A PNG of the label in the printer's portrait frame, for on-screen preview. It is the
    /// same 1-bit black/white result that prints, so the preview matches the output.
    pub preview_png: Vec<u8>,
    pub target: Target,
}

/// Renders an SVG string onto `target`'s dot grid.
///
/// A thin wrapper over the graphics crate's SVG entry point: it supplies the bundled
/// `font_dir` and returns the packed bitmap. [`ScaleMode::Fit`] scales any input SVG to fit
/// and centers it, so arbitrary files render without a dimension mismatch.
///
/// # Errors
/// Returns an error if the SVG can't be parsed, the font directory is missing, or the
/// preview PNG can't be encoded.
pub fn render_svg(svg: &str, target: Target, font_dir: Option<&Path>) -> Result<RenderedLabel> {
    let options = SvgOptions {
        scale_mode: ScaleMode::Fit,
        font_dir: font_dir.map(Path::to_path_buf),
        width_dots: target.width_dots,
        height_dots: target.height_dots,
    };

    let pixels = render(svg, &options)?;

    // Reduce to the printer's 1-bit output (black/white at the same 127 threshold
    // `pack_bitmap_for` uses) and preview from that, so the on-screen label matches the crisp
    // thresholded print rather than showing soft anti-aliased grays.
    let mono: Vec<u8> = pixels
        .iter()
        .map(|&value| if value > 127 { 255 } else { 0 })
        .collect();
    let bitmap = pack_bitmap_for(&mono, target);

    // Label dimensions are bounded by the head's dot count; saturating keeps the cast total
    // without a panic path.
    let width = u32::try_from(target.width_dots).unwrap_or(u32::MAX);
    let height = u32::try_from(target.height_dots).unwrap_or(u32::MAX);
    let preview_png = encode_grayscale_png(&mono, width, height)?;

    Ok(RenderedLabel {
        bitmap,
        preview_png,
        target,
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
    use crate::PrinterModel;
    use nelko_p21_rs::pixels::{BITMAP_LEN, LABEL_HEIGHT_DOTS, LABEL_WIDTH_DOTS, P21_TARGET};

    fn sample_svg(width: usize, height: usize) -> String {
        format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}"><rect width="100%" height="100%" fill="white"/><rect x="2" y="2" width="{bw}" height="{bh}" fill="none" stroke="black" stroke-width="2"/><text x="48" y="146" font-size="18" text-anchor="middle">LABEL</text></svg>"#,
            bw = width - 4,
            bh = height - 4,
        )
    }

    fn p21_svg() -> String {
        sample_svg(LABEL_WIDTH_DOTS, LABEL_HEIGHT_DOTS)
    }

    #[test]
    fn renders_packed_bitmap_of_expected_length() {
        let label = render_svg(&p21_svg(), P21_TARGET, None).unwrap();
        assert_eq!(label.bitmap.len(), BITMAP_LEN);
        assert_eq!(label.target, P21_TARGET);
    }

    #[test]
    fn preview_is_a_png_with_ink() {
        let label = render_svg(&p21_svg(), P21_TARGET, None).unwrap();
        assert_eq!(&label.preview_png[..8], b"\x89PNG\r\n\x1a\n");
        // The border + text must leave some black bits in the packed payload.
        assert!(label.bitmap.iter().any(|byte| *byte != 0xff));
    }

    #[test]
    fn a_d530_target_yields_its_own_payload_length() {
        let target = PrinterModel::PhomemoD530Pro.target_for((50.8, 25.4));
        let label = render_svg(&sample_svg(600, 300), target, None).unwrap();
        assert_eq!(label.bitmap.len(), target.len());
        assert_eq!(label.bitmap.len(), 75 * 300);
        assert!(label.bitmap.iter().any(|byte| *byte != 0xff));
    }

    #[test]
    fn malformed_svg_is_an_error() {
        assert!(render_svg("this is not svg", P21_TARGET, None).is_err());
    }

    #[test]
    fn missing_font_dir_is_an_error() {
        let result = render_svg(
            &p21_svg(),
            P21_TARGET,
            Some(std::path::Path::new("/no/such/font/dir")),
        );
        assert!(result.is_err());
    }
}
