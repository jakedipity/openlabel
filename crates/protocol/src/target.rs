use std::fmt;

/// The dot grid one print job is rendered and packed to, at the resolution of the head that
/// will image it.
///
/// Rows are packed most-significant-bit first into whole bytes, so `width_dots` is always a
/// multiple of 8 — [`Target::from_mm`] rounds up to the next whole byte rather than cropping
/// the last few dots off a label.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Target {
  pub width_dots: usize,
  pub height_dots: usize,
  pub dpi: u16,
}

impl Target {
  /// A target with an explicit dot grid. `width_dots` is rounded up to a whole byte.
  #[must_use]
  pub const fn new(width_dots: usize, height_dots: usize, dpi: u16) -> Self {
    Self {
      width_dots: (width_dots + 7) / 8 * 8,
      height_dots,
      dpi,
    }
  }

  /// The grid a `width_mm` x `height_mm` area covers on a `dpi` head, at least one dot on
  /// each axis so a degenerate size can never produce an empty payload.
  #[must_use]
  pub fn from_mm(width_mm: f32, height_mm: f32, dpi: u16) -> Self {
    let dots = |mm: f32| ((mm.max(0.0) * Self::dots_per_mm(dpi)).round() as usize).max(1);
    Self::new(dots(width_mm), dots(height_mm).max(1), dpi)
  }

  /// Dots per millimetre at `dpi`.
  #[must_use]
  pub fn dots_per_mm(dpi: u16) -> f32 {
    f32::from(dpi) / 25.4
  }

  /// Bytes per packed row.
  #[must_use]
  pub const fn width_bytes(&self) -> usize {
    self.width_dots / 8
  }

  /// Length in bytes of a payload packed to this grid.
  #[must_use]
  pub const fn len(&self) -> usize {
    self.width_bytes() * self.height_dots
  }

  /// Whether the grid holds no dots. Never true for a target built through this API —
  /// present so `len` doesn't read as a size without an emptiness test beside it.
  #[must_use]
  pub const fn is_empty(&self) -> bool {
    self.len() == 0
  }

  /// Number of grayscale pixels a render must produce to fill this grid.
  #[must_use]
  pub const fn pixel_count(&self) -> usize {
    self.width_dots * self.height_dots
  }

  /// The grid's physical size in millimetres, `(width, height)`.
  #[must_use]
  #[allow(clippy::cast_precision_loss)]
  pub fn size_mm(&self) -> (f32, f32) {
    let per_mm = Self::dots_per_mm(self.dpi);
    (
      self.width_dots as f32 / per_mm,
      self.height_dots as f32 / per_mm,
    )
  }
}

impl fmt::Display for Target {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    write!(
      f,
      "{}x{} dots @ {} dpi",
      self.width_dots, self.height_dots, self.dpi
    )
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn width_rounds_up_to_a_whole_byte() {
    let target = Target::new(97, 10, 203);
    assert_eq!(target.width_dots, 104);
    assert_eq!(target.width_bytes(), 13);
    assert_eq!(target.len(), 130);
  }

  #[test]
  fn from_mm_uses_the_head_resolution() {
    let p21 = Target::from_mm(12.0, 35.5, 203);
    assert_eq!(p21.width_dots, 96);
    assert_eq!(p21.height_dots, 284);

    let d530 = Target::from_mm(101.6, 152.4, 300);
    assert_eq!(d530.width_dots, 1200);
    assert_eq!(d530.height_dots, 1800);
  }

  #[test]
  fn a_degenerate_size_still_yields_one_row_of_dots() {
    let target = Target::from_mm(0.0, 0.0, 300);
    assert_eq!(target.width_dots, 8);
    assert_eq!(target.height_dots, 1);
    assert!(!target.is_empty());
  }

  #[test]
  fn size_mm_round_trips_the_dot_grid() {
    let (width, height) = Target::new(1200, 1800, 300).size_mm();
    assert!((width - 101.6).abs() < 0.1);
    assert!((height - 152.4).abs() < 0.1);
  }
}
