// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-log::files
// Responsibility:   Reading a whole file and writing all bytes of a buffer.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Reading a whole file and writing all bytes of a buffer.

use std::io::Read;

use nurt_contracts::fs::{AbsPath, Fs, FsError, FsErrorKind, FsResult};

/// Reads a whole file.
///
/// # Errors
///
/// Returns the error of opening or reading the file.
pub fn read_bytes(fs: &dyn Fs, path: &AbsPath) -> FsResult<Vec<u8>> {
    let mut handle = fs.open_read(path)?;
    let mut bytes = Vec::new();
    handle
        .read_to_end(&mut bytes)
        .map_err(|_| FsError::new(FsErrorKind::Io, "read", Some(path.as_path())))?;
    Ok(bytes)
}

/// Writes all bytes to a handle, mapping the I/O error to [`FsError`].
///
/// # Errors
///
/// Fails with [`FsErrorKind::NoSpace`] when the volume is full and with
/// [`FsErrorKind::Io`] otherwise.
pub fn write_all(handle: &mut dyn nurt_contracts::fs::WriteHandle, bytes: &[u8]) -> FsResult<()> {
    handle.write_all(bytes).map_err(|error| {
        let kind = if error.kind() == std::io::ErrorKind::StorageFull {
            FsErrorKind::NoSpace
        } else {
            FsErrorKind::Io
        };
        FsError::new(kind, "write", Some(handle.path().as_path()))
    })
}

#[cfg(test)]
mod tests {
    use std::io;

    use nurt_contracts::fs::{
        AbsPath, Durability, ExtendedMeta, FsErrorKind, FsResult, MetaTransferReport, WriteHandle,
    };

    use super::write_all;

    /// Handle that keeps what it accepted, takes at most `chunk` bytes per call
    /// and fails every call with `failure` when one is set.
    struct Sink {
        path: AbsPath,
        bytes: Vec<u8>,
        chunk: usize,
        failure: Option<io::ErrorKind>,
    }

    impl Sink {
        /// Creates the sink that takes at most `chunk` bytes per call and fails every call with `failure` when one is set.
        fn new(chunk: usize, failure: Option<io::ErrorKind>) -> Self {
            Self {
                path: AbsPath::for_test("/vol/nurt.log/ops.jsonl"),
                bytes: Vec::new(),
                chunk,
                failure,
            }
        }
    }

    impl io::Write for Sink {
        /// Keeps up to `chunk` bytes or fails with the configured error.
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            if let Some(kind) = self.failure {
                return Err(io::Error::from(kind));
            }
            let taken = buf.len().min(self.chunk);
            self.bytes.extend_from_slice(&buf[..taken]);
            Ok(taken)
        }

        /// Does nothing, because the sink keeps the bytes in memory.
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    impl io::Seek for Sink {
        /// Reports the number of kept bytes as the position.
        fn seek(&mut self, _position: io::SeekFrom) -> io::Result<u64> {
            Ok(self.bytes.len() as u64)
        }
    }

    impl WriteHandle for Sink {
        /// Returns the path of the sink.
        fn path(&self) -> &AbsPath {
            &self.path
        }

        /// Accepts the synchronization without effect.
        fn sync(&mut self, _durability: Durability) -> FsResult<()> {
            Ok(())
        }

        /// Accepts the change of the length without effect.
        fn set_length(&mut self, _length: u64) -> FsResult<()> {
            Ok(())
        }

        /// Accepts the metadata and reports that nothing was transferred.
        fn apply_meta(&mut self, _meta: &ExtendedMeta) -> FsResult<MetaTransferReport> {
            Ok(MetaTransferReport::default())
        }
    }

    /// Covers the case: all bytes reach a handle that accepts few at a time.
    #[test]
    fn all_bytes_reach_a_handle_that_accepts_few_at_a_time() {
        let mut sink = Sink::new(3, None);
        write_all(&mut sink, b"0123456789").unwrap();
        assert_eq!(sink.bytes, b"0123456789");
    }

    /// Covers the case: a full volume is reported as no space.
    #[test]
    fn a_full_volume_is_reported_as_no_space() {
        let mut sink = Sink::new(usize::MAX, Some(io::ErrorKind::StorageFull));
        let error = write_all(&mut sink, b"row\n").unwrap_err();
        assert_eq!(error.kind, FsErrorKind::NoSpace);
        assert_eq!(error.op, "write");
        assert_eq!(error.path.as_deref(), Some(sink.path.as_path()));
    }

    /// Covers the case: another write failure is reported as an input output error.
    #[test]
    fn another_write_failure_is_reported_as_an_input_output_error() {
        let mut sink = Sink::new(usize::MAX, Some(io::ErrorKind::BrokenPipe));
        let error = write_all(&mut sink, b"row\n").unwrap_err();
        assert_eq!(error.kind, FsErrorKind::Io);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
