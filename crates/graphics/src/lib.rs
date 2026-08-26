pub mod svg;
pub mod text;

pub const LABEL_WIDTH_DOTS: usize = 96;
pub const LABEL_HEIGHT_DOTS: usize = 284;
pub const LABEL_WIDTH_BYTES: usize = LABEL_WIDTH_DOTS / 8;
pub const BITMAP_LEN: usize = LABEL_WIDTH_BYTES * LABEL_HEIGHT_DOTS;

pub(crate) const LANDSCAPE_WIDTH_DOTS: usize = LABEL_HEIGHT_DOTS;
pub(crate) const LANDSCAPE_HEIGHT_DOTS: usize = LABEL_WIDTH_DOTS;

pub(crate) fn rotate_clockwise(pixels: &[u8], width: usize, height: usize) -> Vec<u8> {
  let mut output = vec![255_u8; pixels.len()];
  for y in 0..height {
    for x in 0..width {
      let dst_x = height - 1 - y;
      let dst_y = x;
      output[dst_y * height + dst_x] = pixels[y * width + x];
    }
  }
  output
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn rotates_pixels_clockwise() {
    let pixels = vec![1, 2, 3, 4, 5, 6];
    assert_eq!(rotate_clockwise(&pixels, 3, 2), vec![4, 1, 5, 2, 6, 3]);
  }
}
