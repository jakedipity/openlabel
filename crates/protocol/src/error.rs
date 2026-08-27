#[derive(Debug, thiserror::Error)]
pub enum Error {
  #[error("io error: {0}")]
  Io(#[from] std::io::Error),
  #[error("invalid checksum: expected {expected:02x?}, got {actual:02x?}")]
  InvalidChecksum { expected: [u8; 2], actual: [u8; 2] },
  #[error("invalid response: {0:02x?}")]
  InvalidResponse(Vec<u8>),
  #[error("unsupported value {value} for {kind}")]
  UnsupportedValue { kind: &'static str, value: u8 },
  #[error("invalid payload: expected {expected} bytes, got {actual}")]
  InvalidPayload { expected: usize, actual: usize },
  #[error("this printer does not support {operation}")]
  Unsupported { operation: &'static str },
}

pub type Result<T> = std::result::Result<T, Error>;
