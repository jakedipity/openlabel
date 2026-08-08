use std::io::Read;

use crate::p21::crc::validate_checksum;
use crate::{Error, Result};

pub(crate) fn read_response(reader: &mut impl Read) -> Result<Vec<u8>> {
  let mut response = Vec::new();
  let mut byte = [0_u8; 1];
  loop {
    match reader.read(&mut byte) {
      Ok(0) => break,
      Ok(_) => {
        response.push(byte[0]);
        if response.ends_with(b"\r\n") {
          break;
        }
        if response.len() == 16 && validate_checksum(&response).is_ok() {
          break;
        }
      }
      Err(error) if error.kind() == std::io::ErrorKind::TimedOut => break,
      Err(error) => return Err(error.into()),
    }
  }

  if response.is_empty() {
    Err(Error::InvalidResponse(response))
  } else {
    Ok(response)
  }
}
