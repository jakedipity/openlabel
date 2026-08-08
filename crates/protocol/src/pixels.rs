pub const LABEL_WIDTH_DOTS: usize = 96;
pub const LABEL_HEIGHT_DOTS: usize = 284;
pub const LABEL_WIDTH_BYTES: usize = LABEL_WIDTH_DOTS / 8;
pub const BITMAP_LEN: usize = LABEL_WIDTH_BYTES * LABEL_HEIGHT_DOTS;

/// Packs one-byte grayscale pixels into the P21's 1-bit bitmap payload.
///
/// The input must be a row-major `LABEL_WIDTH_DOTS * LABEL_HEIGHT_DOTS` pixel buffer where
/// `0` means black/ink and `255` means white/no ink. Values above `127` are packed as white bits,
/// and values at or below `127` are packed as black bits.
pub fn pack_bitmap(pixels: &[u8]) -> Vec<u8> {
  let mut output = vec![0xff; BITMAP_LEN];
  for y in 0..LABEL_HEIGHT_DOTS {
    for byte_x in 0..LABEL_WIDTH_BYTES {
      let mut byte = 0_u8;
      for bit in 0..8 {
        let x = byte_x * 8 + bit;
        let pixel = pixels[y * LABEL_WIDTH_DOTS + x];
        if pixel > 127 {
          byte |= 1 << (7 - bit);
        }
      }
      output[y * LABEL_WIDTH_BYTES + byte_x] = byte;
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
}
