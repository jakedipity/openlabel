use crate::target::Target;
use crate::types::PrintOptions;

/// `DIRECTION n,m` — feed direction and mirroring. `1,0` prints upright with the top of the
/// design leaving the printer first, which is how a desktop unit presents a label face-up.
/// If output comes out rotated 180°, this is the value to change (to `0,0`); `m` stays `0`
/// because nothing here wants a mirror image.
const DIRECTION: &str = "1,0";

/// `SPEED` in inches per second. The head is rated to ~150 mm/s (about 6 ips); 4 leaves
/// headroom, which matters most on dense full-label rasters.
const SPEED: u8 = 4;

/// `BITMAP` mode 0 (OVERWRITE), not the P21's mode 1 (OR): equivalent after the preceding
/// `CLS`, and it stays correct if a second bitmap is ever layered into the same buffer.
const BITMAP_MODE: u8 = 0;

/// The raster is placed at the label origin. That is exact while the stock fits within the
/// head's imageable width, which is the case the caller's geometry produces: the target is
/// then the whole label. On stock wider than the head the design sits flush against the
/// origin rather than centred, because which edge of the paper path the head aligns to is
/// unverified — an offset guessed wrong would clip content off the far edge instead.
const ORIGIN: (u16, u16) = (0, 0);

pub(crate) fn print_job(
  bitmap: &[u8],
  label_mm: (f32, f32),
  target: Target,
  options: &PrintOptions,
) -> Vec<u8> {
  let density = options.density.min(15);
  let copies = options.copies.max(1);
  let (label_width_mm, label_height_mm) = label_mm;

  let mut command = Vec::with_capacity(160 + bitmap.len());
  command.extend_from_slice(
    format!("SIZE {label_width_mm:.1} mm,{label_height_mm:.1} mm\r\n").as_bytes(),
  );
  command.extend_from_slice(
    format!(
      "GAP {:.1} mm,{:.1} mm\r\n",
      options.gap_mm, options.gap_offset_mm
    )
    .as_bytes(),
  );
  command.extend_from_slice(format!("DIRECTION {DIRECTION}\r\n").as_bytes());
  command.extend_from_slice(format!("DENSITY {density}\r\n").as_bytes());
  command.extend_from_slice(format!("SPEED {SPEED}\r\n").as_bytes());
  command.extend_from_slice(b"CLS\r\n");
  command.extend_from_slice(
    format!(
      "BITMAP {},{},{},{},{BITMAP_MODE},",
      ORIGIN.0,
      ORIGIN.1,
      target.width_bytes(),
      target.height_dots
    )
    .as_bytes(),
  );
  command.extend_from_slice(bitmap);
  command.extend_from_slice(format!("\r\nPRINT {copies}\r\n").as_bytes());
  command
}

#[cfg(test)]
mod tests {
  use super::*;

  fn text_of(command: &[u8]) -> String {
    String::from_utf8_lossy(command).into_owned()
  }

  #[test]
  fn emits_the_label_size_gap_and_raster_geometry() {
    let target = Target::new(1200, 1800, 300);
    let bitmap = vec![0xff; target.len()];
    let options = PrintOptions {
      density: 8,
      copies: 2,
      gap_mm: 3.0,
      gap_offset_mm: 0.0,
    };

    let command = print_job(&bitmap, (101.6, 152.4), target, &options);
    let text = text_of(&command);

    assert!(text.starts_with("SIZE 101.6 mm,152.4 mm\r\n"));
    assert!(text.contains("GAP 3.0 mm,0.0 mm\r\n"));
    assert!(text.contains("DENSITY 8\r\n"));
    assert!(text.contains("CLS\r\n"));
    assert!(text.contains("BITMAP 0,0,150,1800,0,"));
    assert!(text.ends_with("\r\nPRINT 2\r\n"));
  }

  #[test]
  fn density_clamps_to_the_tspl_range_and_copies_never_reach_zero() {
    let target = Target::new(8, 1, 300);
    let options = PrintOptions {
      density: 200,
      copies: 0,
      gap_mm: 0.0,
      gap_offset_mm: 0.0,
    };

    let text = text_of(&print_job(&[0xff], (10.0, 10.0), target, &options));
    assert!(text.contains("DENSITY 15\r\n"));
    assert!(text.contains("PRINT 1\r\n"));
  }

  #[test]
  fn continuous_stock_asks_for_a_zero_gap() {
    let target = Target::new(8, 1, 300);
    let options = PrintOptions {
      density: 8,
      copies: 1,
      gap_mm: 0.0,
      gap_offset_mm: 0.0,
    };

    let text = text_of(&print_job(&[0xff], (50.0, 25.0), target, &options));
    assert!(text.contains("GAP 0.0 mm,0.0 mm\r\n"));
  }

  #[test]
  fn the_raster_payload_is_sent_verbatim_between_the_header_and_the_print() {
    let target = Target::new(16, 2, 300);
    let bitmap = vec![0x0f, 0xf0, 0xaa, 0x55];

    let command = print_job(&bitmap, (10.0, 10.0), target, &PrintOptions::default());
    let header_end = command
      .windows(b"BITMAP 0,0,2,2,0,".len())
      .position(|window| window == b"BITMAP 0,0,2,2,0,")
      .expect("bitmap header")
      + b"BITMAP 0,0,2,2,0,".len();

    assert_eq!(&command[header_end..header_end + bitmap.len()], &bitmap[..]);
  }
}
