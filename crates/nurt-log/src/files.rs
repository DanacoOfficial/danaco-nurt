// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-log::files
// Responsibility:   Reading a whole file and writing all bytes of a buffer.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.7, 2026-12-05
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

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
