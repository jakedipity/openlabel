use std::collections::VecDeque;
use std::io::{self, Read, Write};

use crate::Result;

/// A byte-oriented Bluetooth transport supplied by the platform.
///
/// The Android side implements this over an RFCOMM `BluetoothSocket`; the protocol
/// crate never sees the socket, only this callback surface. Methods take `&self` so a
/// single connection can be shared across the read/write halves the adapter needs.
pub trait BtTransport {
    /// Writes all `bytes` to the printer.
    ///
    /// # Errors
    /// Returns an error if the underlying socket write fails.
    fn write(&self, bytes: &[u8]) -> Result<()>;
    /// Reads up to `max` bytes, returning what arrived before the transport's read
    /// timeout. An empty vec means the timeout elapsed with no data — the protocol
    /// treats that as the end of a response, so a hung read can never wedge the caller.
    ///
    /// # Errors
    /// Returns an error if the underlying socket read fails.
    fn read(&self, max: usize) -> Result<Vec<u8>>;
}

/// Adapts a [`BtTransport`] to [`std::io::Read`] + [`std::io::Write`] so it can be
/// handed directly to `NelkoP21::new`.
///
/// The protocol reads one byte at a time; this buffers each `BtTransport::read` chunk
/// so those single-byte reads don't each cross the FFI boundary.
///
/// Writes are buffered until [`Write::flush`], which is what makes a command reach the
/// printer as one transport write. A command assembled from several `write` calls (a
/// payload followed by its `\r\n` terminator) would otherwise arrive as separate RFCOMM
/// frames, and the printer answers only a whole command.
pub struct BridgeTransport<T> {
    inner: T,
    buffer: VecDeque<u8>,
    pending: Vec<u8>,
    read_chunk: usize,
}

impl<T: BtTransport> BridgeTransport<T> {
    pub fn new(inner: T) -> Self {
        Self {
            inner,
            buffer: VecDeque::new(),
            pending: Vec::new(),
            read_chunk: 256,
        }
    }
}

impl<T: BtTransport> Read for BridgeTransport<T> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if out.is_empty() {
            return Ok(0);
        }
        if self.buffer.is_empty() {
            let chunk = self.inner.read(self.read_chunk).map_err(io::Error::other)?;
            self.buffer.extend(chunk);
        }
        let count = out.len().min(self.buffer.len());
        for slot in out.iter_mut().take(count) {
            *slot = self.buffer.pop_front().expect("buffer has count bytes");
        }
        Ok(count)
    }
}

impl<T: BtTransport> Write for BridgeTransport<T> {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        self.pending.extend_from_slice(data);
        Ok(data.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        if self.pending.is_empty() {
            return Ok(());
        }
        let payload = std::mem::take(&mut self.pending);
        self.inner.write(&payload).map_err(io::Error::other)
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    /// In-memory transport: serves a canned response and records everything written.
    /// `read_chunk` caps bytes returned per `read` (to simulate fragmented arrival), and
    /// `fail_write` makes `write` error (to simulate a disconnected socket).
    struct MockTransport {
        response: RefCell<VecDeque<u8>>,
        written: RefCell<Vec<u8>>,
        /// Each `write` payload kept separate, so a test can assert how a command was framed.
        writes: RefCell<Vec<Vec<u8>>>,
        read_chunk: usize,
        fail_write: bool,
    }

    impl MockTransport {
        fn new(response: Vec<u8>) -> Self {
            Self {
                response: RefCell::new(response.into()),
                written: RefCell::new(Vec::new()),
                writes: RefCell::new(Vec::new()),
                read_chunk: usize::MAX,
                fail_write: false,
            }
        }

        fn with_read_chunk(mut self, read_chunk: usize) -> Self {
            self.read_chunk = read_chunk;
            self
        }

        fn failing_write() -> Self {
            let mut mock = Self::new(Vec::new());
            mock.fail_write = true;
            mock
        }
    }

    impl BtTransport for MockTransport {
        fn write(&self, bytes: &[u8]) -> Result<()> {
            if self.fail_write {
                return Err(crate::Error::Transport("socket write failed".to_owned()));
            }
            self.written.borrow_mut().extend_from_slice(bytes);
            self.writes.borrow_mut().push(bytes.to_vec());
            Ok(())
        }

        fn read(&self, max: usize) -> Result<Vec<u8>> {
            let mut response = self.response.borrow_mut();
            let count = max.min(self.read_chunk).min(response.len());
            Ok(response.drain(..count).collect())
        }
    }

    #[test]
    fn write_then_buffered_read_roundtrips() {
        let mut bridge = BridgeTransport::new(MockTransport::new(b"\x1b!o".to_vec()));
        bridge.write_all(b"ping").unwrap();

        let mut first = [0_u8; 1];
        assert_eq!(bridge.read(&mut first).unwrap(), 1);
        assert_eq!(first[0], 0x1b);

        let mut rest = [0_u8; 8];
        assert_eq!(bridge.read(&mut rest).unwrap(), 2);
        assert_eq!(&rest[..2], b"!o");
    }

    #[test]
    fn empty_read_reports_zero_bytes() {
        let mut bridge = BridgeTransport::new(MockTransport::new(Vec::new()));
        let mut out = [0_u8; 4];
        assert_eq!(bridge.read(&mut out).unwrap(), 0);
    }

    #[test]
    fn reassembles_a_frame_delivered_one_byte_per_read() {
        // The transport trickles a single byte per underlying read; the buffered adapter
        // must still reconstruct the full sequence in order.
        let payload = b"\x1b!o\r\n".to_vec();
        let mut bridge =
            BridgeTransport::new(MockTransport::new(payload.clone()).with_read_chunk(1));

        let mut collected = Vec::new();
        let mut byte = [0_u8; 1];
        loop {
            match bridge.read(&mut byte).unwrap() {
                0 => break,
                _ => collected.push(byte[0]),
            }
        }
        assert_eq!(collected, payload);
    }

    #[test]
    fn write_error_surfaces_as_io_error() {
        let mut bridge = BridgeTransport::new(MockTransport::failing_write());
        bridge.write_all(b"data").unwrap();
        let error = bridge.flush().unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::Other);
    }

    #[test]
    fn a_command_and_its_terminator_reach_the_transport_as_one_write() {
        // The protocol writes a command and its `\r\n` terminator separately. The printer
        // answers a whole command, so both must leave as a single transport payload.
        let mut bridge = BridgeTransport::new(MockTransport::new(Vec::new()));
        bridge.write_all(b"\x1b!o").unwrap();
        bridge.write_all(b"\r\n").unwrap();
        assert!(
            bridge.inner.writes.borrow().is_empty(),
            "nothing may leave before the flush"
        );

        bridge.flush().unwrap();
        assert_eq!(*bridge.inner.writes.borrow(), vec![b"\x1b!o\r\n".to_vec()]);
    }

    #[test]
    fn flushing_without_pending_bytes_writes_nothing() {
        let mut bridge = BridgeTransport::new(MockTransport::new(Vec::new()));
        bridge.flush().unwrap();
        bridge.write_all(b"cmd").unwrap();
        bridge.flush().unwrap();
        bridge.flush().unwrap();
        assert_eq!(*bridge.inner.writes.borrow(), vec![b"cmd".to_vec()]);
    }
}
