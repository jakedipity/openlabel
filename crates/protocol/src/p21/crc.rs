use crate::{Error, Result};

pub fn crc16(data: &[u8]) -> [u8; 2] {
  let mut crc = 0xffff_u16;
  for byte in data {
    crc ^= u16::from(*byte);
    for _ in 0..8 {
      if crc & 1 == 1 {
        crc = (crc >> 1) ^ 0xa001;
      } else {
        crc >>= 1;
      }
    }
  }
  crc.to_be_bytes()
}

pub fn validate_checksum(data: &[u8]) -> Result<()> {
  if data.len() < 2 {
    return Err(Error::InvalidResponse(data.to_vec()));
  }

  let expected = crc16(&data[..data.len() - 2]);
  let actual = [data[data.len() - 2], data[data.len() - 1]];
  if expected == actual {
    Ok(())
  } else {
    Err(Error::InvalidChecksum { expected, actual })
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn crc_matches_reference_data() {
    let data = hex_bytes("200c011203000301121215280f0e");
    assert_eq!(crc16(&data), [0x0d, 0x22]);
  }

  fn hex_bytes(input: &str) -> Vec<u8> {
    input
      .as_bytes()
      .chunks_exact(2)
      .map(|pair| {
        let high = char::from(pair[0]).to_digit(16).unwrap();
        let low = char::from(pair[1]).to_digit(16).unwrap();
        ((high << 4) | low) as u8
      })
      .collect()
  }
}
