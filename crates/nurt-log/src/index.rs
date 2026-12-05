// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-log::index
// Responsibility:   Index of the operations of an account (ops.jsonl).
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.7, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Index of the operations of an account (`ops.jsonl`).

use std::io::{Read, Seek, SeekFrom};

use nurt_contracts::env::WallTime;
use nurt_contracts::fs::{
    AbsPath, ContentHash, Durability, Fs, FsError, FsErrorKind, FsResult, FsWrite, TxScope,
    VolumeId,
};
use nurt_contracts::journal::{OpId, OpKind, SessionId};
use serde::{Deserialize, Serialize};

use crate::error::{FormatError, ReadError};
use crate::files::{read_bytes, write_all};

/// Number of bytes read from the end of the account index to find its last
/// row; rows are far shorter.
const INDEX_TAIL: u64 = 64 * 1024;

/// One row of the account index (`ops.jsonl`), appended when an operation
/// is committed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IndexRow {
    /// Operation number.
    pub op: OpId,
    /// Commit time.
    pub time: WallTime,
    /// Kind.
    pub kind: OpKind,
    /// Session.
    #[serde(default)]
    pub session: Option<SessionId>,
    /// Bulk operation.
    #[serde(default)]
    pub bulk: bool,
    /// The entry counts towards the step limit.
    pub counts_as_step: bool,
    /// Parts of the operation with their manifest digests, ordered by volume.
    /// Empty when the journal was inactive on every volume and the
    /// operation is listed for its irreversible markers only.
    pub parts: Vec<IndexPart>,
}

/// One part named by an index row.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IndexPart {
    /// Volume.
    pub vol: VolumeId,
    /// Journal directory of the volume.
    pub dir: AbsPath,
    /// Digest of the committed manifest of the part.
    pub manifest_sha256: ContentHash,
}

impl IndexRow {
    /// Digest that represents the row in the chain: the digest of the first
    /// part; `None` for a row without parts, which the chain skips.
    #[must_use]
    pub fn digest(&self) -> Option<ContentHash> {
        self.parts.first().map(|part| part.manifest_sha256)
    }

    /// One line of the index, including the line feed.
    ///
    /// # Errors
    ///
    /// Fails with [`FormatError::Encoding`] when the row cannot be
    /// serialized.
    pub fn encode(&self) -> Result<Vec<u8>, FormatError> {
        let mut line =
            serde_json::to_vec(self).map_err(|error| FormatError::Encoding(error.to_string()))?;
        line.push(b'\n');
        Ok(line)
    }
}

/// Appends one row to the account index and flushes it. The caller holds
/// the account lock.
///
/// # Errors
///
/// Returns the encoding error or the error of opening, writing or flushing
/// the index.
pub fn append_index_row(
    fs: &dyn FsWrite,
    scope: &TxScope,
    path: &AbsPath,
    row: &IndexRow,
) -> Result<(), ReadError> {
    let line = row.encode()?;
    let mut handle = match fs.open_in_place(scope, path) {
        Ok(handle) => handle,
        Err(error) if error.kind == FsErrorKind::NotFound => {
            let handle = fs.create_new(scope, path)?;
            if let Some(parent) = path.parent() {
                fs.sync_dir(scope, &parent)?;
            }
            handle
        }
        Err(error) => return Err(error.into()),
    };
    if let Some(complete) = torn_tail(fs, path)? {
        handle.set_length(complete)?;
    }
    handle
        .seek(SeekFrom::End(0))
        .map_err(|_| FsError::new(FsErrorKind::Io, "seek", Some(path.as_path())))?;
    write_all(handle.as_mut(), &line)?;
    handle.sync(Durability::Data)?;
    Ok(())
}

/// Length of the account index without its torn last line, when it has
/// one. A crash during an append can leave a row without its line end; the
/// next row appended after it would form one malformed line.
fn torn_tail(fs: &dyn Fs, path: &AbsPath) -> FsResult<Option<u64>> {
    let io_error = || FsError::new(FsErrorKind::Io, "read", Some(path.as_path()));
    let mut reader = fs.open_read(path)?;
    let length = reader.seek(SeekFrom::End(0)).map_err(|_| io_error())?;
    if length == 0 {
        return Ok(None);
    }
    reader.seek(SeekFrom::End(-1)).map_err(|_| io_error())?;
    let mut last = [0_u8; 1];
    reader.read_exact(&mut last).map_err(|_| io_error())?;
    if last[0] == b'\n' {
        return Ok(None);
    }
    let bytes = read_bytes(fs, path)?;
    let complete = bytes
        .iter()
        .rposition(|&byte| byte == b'\n')
        .map_or(0, |end| end + 1);
    Ok(Some(u64::try_from(complete).unwrap_or(length)))
}

/// Reads every complete row of the account index in append order; a missing
/// index is empty. A torn last line (crash during an append) is ignored.
///
/// # Errors
///
/// Returns the read error, or [`FormatError::Decoding`] for a malformed
/// complete line.
pub fn read_index(fs: &dyn Fs, path: &AbsPath) -> Result<Vec<IndexRow>, ReadError> {
    let bytes = match read_bytes(fs, path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind == FsErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error.into()),
    };
    parse_rows(&bytes)
}

/// Last complete row of the account index, reading only its tail; `None` for
/// a missing or empty index.
///
/// # Errors
///
/// Returns the read error, or [`FormatError::Decoding`] when the last
/// complete line is malformed.
pub fn last_index_row(fs: &dyn Fs, path: &AbsPath) -> Result<Option<IndexRow>, ReadError> {
    let mut handle = match fs.open_read(path) {
        Ok(handle) => handle,
        Err(error) if error.kind == FsErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.into()),
    };
    let io_error = || FsError::new(FsErrorKind::Io, "read", Some(path.as_path()));
    let length = handle.seek(SeekFrom::End(0)).map_err(|_| io_error())?;
    let start = length.saturating_sub(INDEX_TAIL);
    handle
        .seek(SeekFrom::Start(start))
        .map_err(|_| io_error())?;
    let mut tail = Vec::new();
    handle.read_to_end(&mut tail).map_err(|_| io_error())?;
    let complete = match tail.iter().rposition(|&byte| byte == b'\n') {
        Some(end) => &tail[..end],
        None => return Ok(None),
    };
    let last = complete
        .rsplit(|&byte| byte == b'\n')
        .next()
        .unwrap_or_default();
    if last.is_empty() {
        return Ok(None);
    }
    Ok(Some(serde_json::from_slice(last).map_err(|error| {
        FormatError::Decoding(error.to_string())
    })?))
}

/// Rows of the complete lines of an index; a torn last line is ignored.
///
/// # Errors
///
/// Returns [`FormatError::Decoding`] for a malformed complete line.
pub fn parse_rows(bytes: &[u8]) -> Result<Vec<IndexRow>, ReadError> {
    let complete = match bytes.iter().rposition(|&byte| byte == b'\n') {
        Some(end) => &bytes[..end],
        None => return Ok(Vec::new()),
    };
    complete
        .split(|&byte| byte == b'\n')
        .filter(|line| !line.is_empty())
        .map(|line| {
            serde_json::from_slice(line)
                .map_err(|error| FormatError::Decoding(error.to_string()).into())
        })
        .collect()
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
