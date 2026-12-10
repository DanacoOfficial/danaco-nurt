// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-log::index
// Responsibility:   Index of the operations of an account (ops.jsonl).
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Index of the operations of an account (`ops.jsonl`).

use std::io::{Read, Seek, SeekFrom};

use nurt_contracts::env::WallTime;
use nurt_contracts::fs::{
    AbsPath, ContentHash, Durability, Fs, FsError, FsErrorKind, FsResult, FsWrite, TxScope,
    VolumeId,
};
use nurt_contracts::log::{OpId, OpKind, SessionId};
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
    /// Empty when the log was inactive on every volume and the
    /// operation is listed for its irreversible markers only.
    pub parts: Vec<IndexPart>,
}

/// One part named by an index row.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IndexPart {
    /// Volume.
    pub vol: VolumeId,
    /// Log directory of the volume.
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
        Some(end) => tail.get(..end).unwrap_or_default(),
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
        Some(end) => bytes.get(..end).unwrap_or_default(),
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

#[cfg(test)]
mod tests {
    use nurt_contracts::env::WallTime;
    use nurt_contracts::fs::{AbsPath, ContentHash, VolumeId};
    use nurt_contracts::log::{OpId, OpKind, SessionId};

    use super::{IndexPart, IndexRow, parse_rows};
    use crate::error::{FormatError, ReadError};

    /// Builds an index part of the test volume with the manifest digest filled by `seed`.
    fn part(seed: u8) -> IndexPart {
        IndexPart {
            vol: VolumeId {
                dev: 2049,
                uuid: Some("uuid-1".to_owned()),
                subvolume: 0,
            },
            dir: AbsPath::for_test("/vol/nurt.trash"),
            manifest_sha256: ContentHash([seed; 32]),
        }
    }

    /// Builds an index row of the test operation with the given parts.
    fn row(op: u64, parts: Vec<IndexPart>) -> IndexRow {
        IndexRow {
            op: OpId(op),
            time: WallTime(1_763_720_047_412_000_000),
            kind: OpKind::command("write"),
            session: Some(SessionId("session-1".to_owned())),
            bulk: false,
            counts_as_step: true,
            parts,
        }
    }

    /// Covers the case: an encoded row is one line that parses back.
    #[test]
    fn an_encoded_row_is_one_line_that_parses_back() {
        let original = row(1, vec![part(7)]);
        let line = original.encode().unwrap();
        assert_eq!(line.last(), Some(&b'\n'));
        assert_eq!(line.iter().filter(|&&byte| byte == b'\n').count(), 1);
        assert_eq!(parse_rows(&line).unwrap(), vec![original]);
    }

    /// Covers the case: rows are read in append order.
    #[test]
    fn rows_are_read_in_append_order() {
        let rows = vec![
            row(1, vec![part(1)]),
            row(2, Vec::new()),
            row(3, vec![part(3)]),
        ];
        let mut bytes = Vec::new();
        for row in &rows {
            bytes.extend(row.encode().unwrap());
        }
        assert_eq!(parse_rows(&bytes).unwrap(), rows);
    }

    /// Covers the case: a torn last line is ignored.
    #[test]
    fn a_torn_last_line_is_ignored() {
        let first = row(1, vec![part(1)]);
        let mut bytes = first.encode().unwrap();
        let second = row(2, vec![part(2)]).encode().unwrap();
        bytes.extend(&second[..second.len() / 2]);
        assert_eq!(parse_rows(&bytes).unwrap(), vec![first]);
    }

    /// Covers the case: a single row without its line end yields no rows.
    #[test]
    fn a_single_row_without_its_line_end_yields_no_rows() {
        let line = row(1, vec![part(1)]).encode().unwrap();
        assert!(parse_rows(&line[..line.len() - 1]).unwrap().is_empty());
    }

    /// Covers the case: an empty index yields no rows.
    #[test]
    fn an_empty_index_yields_no_rows() {
        assert!(parse_rows(b"").unwrap().is_empty());
    }

    /// Covers the case: blank lines are skipped.
    #[test]
    fn blank_lines_are_skipped() {
        let original = row(1, vec![part(1)]);
        let mut bytes = b"\n\n".to_vec();
        bytes.extend(original.encode().unwrap());
        bytes.extend(b"\n");
        assert_eq!(parse_rows(&bytes).unwrap(), vec![original]);
    }

    /// Covers the case: a malformed complete line is a decoding error.
    #[test]
    fn a_malformed_complete_line_is_a_decoding_error() {
        let mut bytes = row(1, vec![part(1)]).encode().unwrap();
        bytes.extend(b"{not json}\n");
        let error = parse_rows(&bytes).unwrap_err();
        assert!(
            matches!(error, ReadError::Format(FormatError::Decoding(_))),
            "{error:?}"
        );
    }

    /// Covers the case: the session and the bulk flag default when a line omits them.
    #[test]
    fn the_session_and_the_bulk_flag_default_when_a_line_omits_them() {
        let mut value = serde_json::to_value(row(4, vec![part(4)])).unwrap();
        let object = value.as_object_mut().unwrap();
        object.remove("session");
        object.remove("bulk");
        let mut bytes = serde_json::to_vec(&value).unwrap();
        bytes.push(b'\n');
        let rows = parse_rows(&bytes).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].session, None);
        assert!(!rows[0].bulk);
    }

    /// Covers the case: the digest of a row is the digest of its first part.
    #[test]
    fn the_digest_of_a_row_is_the_digest_of_its_first_part() {
        let with_parts = row(1, vec![part(5), part(6)]);
        assert_eq!(with_parts.digest(), Some(ContentHash([5; 32])));
        assert_eq!(row(2, Vec::new()).digest(), None);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
