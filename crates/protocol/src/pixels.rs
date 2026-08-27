use crate::target::Target;

pub const LABEL_WIDTH_DOTS: usize = 96;
pub const LABEL_HEIGHT_DOTS: usize = 284;
pub const LABEL_WIDTH_BYTES: usize = LABEL_WIDTH_DOTS / 8;
pub const BITMAP_LEN: usize = LABEL_WIDTH_BYTES * LABEL_HEIGHT_DOTS;

/// The P21's fixed print target: its whole label is one 96 x 284 dot frame at 203 dpi.
pub const P21_TARGET: Target = Target::new(LABEL_WIDTH_DOTS, LABEL_HEIGHT_DOTS, 203);

/// Packs one-byte grayscale pixels into the P21's 1-bit bitmap payload.
///
/// The input must be a row-major `LABEL_WIDTH_DOTS * LABEL_HEIGHT_DOTS` pixel buffer where
/// `0` means black/ink and `255` means white/no ink. Values above `127` are packed as white bits,
/// and values at or below `127` are packed as black bits.
pub fn pack_bitmap(pixels: &[u8]) -> Vec<u8> {
  pack_bitmap_for(pixels, P21_TARGET)
}

/// Packs one-byte grayscale pixels into a 1-bit bitmap payload for an arbitrary [`Target`].
///
/// The input is a row-major `target.pixel_count()` buffer where `0` means black/ink and `255`
/// means white/no ink; values above `127` pack as white bits. Both the Nelko P21 and the
/// Phomemo D530 Pro read this convention — a set bit is a blank dot.
///
/// A short input pads with white rather than panicking, so a render that came back undersized
/// still yields a well-formed payload of `target.len()` bytes.
pub fn pack_bitmap_for(pixels: &[u8], target: Target) -> Vec<u8> {
  let mut output = vec![0xff; target.len()];
  for y in 0..target.height_dots {
    for byte_x in 0..target.width_bytes() {
      let mut byte = 0_u8;
      for bit in 0..8 {
        let x = byte_x * 8 + bit;
        let pixel = pixels
          .get(y * target.width_dots + x)
          .copied()
          .unwrap_or(0xff);
        if pixel > 127 {
          byte |= 1 << (7 - bit);
        }
      }
      output[y * target.width_bytes() + byte_x] = byte;
    }
  }
  output
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn packs_white_bitmap_to_ff() {
    let pixels = vec![255_u8; LABEL_WIDTH_DOTS * LABEL_HEIGHT_DOTS];
    let bitmap = pack_bitmap(&pixels);
    assert_eq!(bitmap.len(), BITMAP_LEN);
    assert!(bitmap.iter().all(|byte| *byte == 0xff));
  }

  #[test]
  fn packs_first_byte_most_significant_bit_first() {
    let mut pixels = vec![255_u8; LABEL_WIDTH_DOTS * LABEL_HEIGHT_DOTS];
    pixels[0] = 0;
    pixels[3] = 0;
    pixels[7] = 0;

    let bitmap = pack_bitmap(&pixels);
    assert_eq!(bitmap[0], 0b0110_1110);
  }

  #[test]
  fn packs_a_wide_target_row_by_row() {
    let target = Target::new(1200, 3, 300);
    let mut pixels = vec![255_u8; target.pixel_count()];
    pixels[target.width_dots] = 0;

    let bitmap = pack_bitmap_for(&pixels, target);
    assert_eq!(bitmap.len(), 150 * 3);
    assert_eq!(bitmap[150], 0b0111_1111);
    assert_eq!(bitmap[0], 0xff);
  }

  #[test]
  fn a_short_input_pads_with_white() {
    let target = Target::new(16, 2, 300);
    let bitmap = pack_bitmap_for(&[0, 0], target);
    assert_eq!(bitmap, vec![0b0011_1111, 0xff, 0xff, 0xff]);
  }
}
