use crate::types::{BeepSetting, PrintOptions, TimeoutSetting};

pub(crate) fn timeout(timeout: TimeoutSetting) -> Vec<u8> {
  [b"TIMEOUT ".as_slice(), &[timeout.as_byte()]].concat()
}

pub(crate) fn beep(beep: BeepSetting) -> Vec<u8> {
  [b"BEEP ".as_slice(), &[beep.as_byte()]].concat()
}

pub(crate) fn print_job(bitmap: &[u8], options: &PrintOptions) -> Vec<u8> {
  let density = options.density.clamp(1, 15);
  let copies = options.copies.max(1);
  let mut command = Vec::with_capacity(128 + bitmap.len());
  command.extend_from_slice(b"\x1b!o\r\n");
  command.extend_from_slice(b"SIZE 14.0 mm,40.0 mm\r\n");
  command.extend_from_slice(
    format!(
      "GAP {:.1} mm,{:.1} mm\r\n",
      options.gap_mm, options.gap_offset_mm
    )
    .as_bytes(),
  );
  command.extend_from_slice(b"DIRECTION 1,1\r\n");
  command.extend_from_slice(format!("DENSITY {density}\r\n").as_bytes());
  command.extend_from_slice(b"CLS\r\n");
  command.extend_from_slice(b"BITMAP 0,0,12,284,1,");
  command.extend_from_slice(bitmap);
  command.extend_from_slice(format!("\r\nPRINT {copies}\r\n").as_bytes());
  command
}
