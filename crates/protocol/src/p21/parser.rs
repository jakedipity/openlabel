use crate::p21::crc::validate_checksum;
use crate::types::{BatteryData, DeviceConfig, PrinterStatus, Version};
use crate::{Error, Result};

pub(crate) fn parse_status(response: &[u8]) -> Result<PrinterStatus> {
  validate_checksum(response)?;
  if response.len() != 16 {
    return Err(Error::InvalidResponse(response.to_vec()));
  }

  let mut raw = [0; 16];
  raw.copy_from_slice(response);
  Ok(PrinterStatus {
    readiness: response[0].into(),
    label_color: response[4].into(),
    border_radius: response[6],
    paper_type: response[7].into(),
    label_length_mm: response[11],
    maximum_label_width_mm: response[12],
    label_width_mm: response[13],
    raw,
  })
}

pub(crate) fn parse_config(response: &[u8]) -> Result<DeviceConfig> {
  let data = clean_prefixed_response(response, b"CONFIG ", 10)?;
  Ok(DeviceConfig {
    protocol_type: data[0],
    dpi_resolution: data[1],
    hardware_version: Version {
      major: data[2],
      minor: data[3],
      patch: data[4],
    },
    firmware_version: Version {
      major: data[5],
      minor: data[6],
      patch: data[7],
    },
    timeout: data[8].try_into()?,
    beep: data[9].try_into()?,
  })
}

pub(crate) fn parse_battery(response: &[u8]) -> Result<BatteryData> {
  let data = clean_prefixed_response(response, b"BATTERY ", 2)?;
  Ok(BatteryData {
    battery_level_percent: ((data[0] >> 4) & 0x0f) * 10 + (data[0] & 0x0f),
    charging: data[1] != 0,
  })
}

fn clean_prefixed_response<'a>(
  response: &'a [u8],
  prefix: &[u8],
  expected_len: usize,
) -> Result<&'a [u8]> {
  if !response.starts_with(prefix) || !response.ends_with(b"\r\n") {
    return Err(Error::InvalidResponse(response.to_vec()));
  }
  let data = &response[prefix.len()..response.len() - 2];
  if data.len() != expected_len {
    return Err(Error::InvalidResponse(response.to_vec()));
  }
  Ok(data)
}

#[cfg(test)]
mod tests {
  use crate::types::{BeepSetting, TimeoutSetting};

  use super::*;

  #[test]
  fn parses_config_response() {
    let config = parse_config(&hex_bytes("434f4e4649472000cb00000304020402010d0a")).unwrap();
    assert_eq!(config.dpi_resolution, 203);
    assert_eq!(config.hardware_version.to_string(), "0.0.3");
    assert_eq!(config.firmware_version.to_string(), "4.2.4");
    assert_eq!(config.timeout, TimeoutSetting::Minutes30);
    assert_eq!(config.beep, BeepSetting::On);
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
