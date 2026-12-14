// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-git::reftable::block
// Responsibility:   Reading of the blocks of a reftable and of the records in them.
// Dependencies:     flate2, crate::reftable::codec, crate::reftable::model
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Reading of the blocks of a reftable.
//!
//! A block starts with a type byte and a length of three bytes, holds records
//! with prefix-compressed keys and ends with the table of its restart points
//! and the count of them. The restart points serve a search; a reader that
//! walks the records in order does not need them, because the first record
//! after a restart point has a prefix of length zero. A log block is deflated
//! after its first four bytes.

use flate2::{Decompress, FlushDecompress};
use nurt_contracts::error::Result;

use super::codec::{be, damaged, read_text, read_varint, take};
use super::model::{LogEntry, LogRecord, ObjectId, RefRecord, RefValue};

/// Type byte of a block of reference records.
pub(crate) const REF_BLOCK: u8 = b'r';

/// Type byte of a block of log records.
pub(crate) const LOG_BLOCK: u8 = b'g';

/// Length of an object name in bytes.
const ID_LEN: usize = 20;

/// Records of one block, as bytes, and the space that the block takes.
pub(crate) struct Block {
    /// Type byte of the block.
    pub(crate) kind: u8,
    /// The records of the block, without the restart points.
    pub(crate) records: Vec<u8>,
    /// Bytes of the file that the block takes, up to its padding.
    pub(crate) used: usize,
}

/// Inflates the zlib stream at the start of `input`; returns the bytes and
/// the number of bytes of `input` that the stream takes.
fn inflate(input: &[u8], expected: usize) -> Result<(Vec<u8>, usize)> {
    let mut decoder = Decompress::new(true);
    let mut output = Vec::with_capacity(expected + 1);
    decoder
        .decompress_vec(input, &mut output, FlushDecompress::Finish)
        .map_err(|_| damaged("a log block is not valid zlib data"))?;
    let used =
        usize::try_from(decoder.total_in()).map_err(|_| damaged("a log block is too large"))?;
    if output.len() != expected {
        return Err(damaged("a log block has another length than it states"));
    }
    Ok((output, used))
}

/// The records of `data`, which ends with the restart points and their count.
fn without_restarts(data: &[u8]) -> Result<Vec<u8>> {
    let count = usize::try_from(be(data, data.len().saturating_sub(2), 2)?)
        .map_err(|_| damaged("a block has too many restart points"))?;
    let tail = count
        .checked_mul(3)
        .and_then(|bytes| bytes.checked_add(2))
        .filter(|tail| *tail <= data.len())
        .ok_or_else(|| damaged("the restart points of a block do not fit"))?;
    Ok(data.get(..data.len() - tail).unwrap_or_default().to_vec())
}

/// Reads the block at `offset` of `file`. `header_off` is the length of the
/// header of the file when the block is the first one (the length of the
/// block then counts the header), and zero otherwise.
pub(crate) fn read_block(file: &[u8], offset: usize, header_off: usize) -> Result<Block> {
    let start = offset + header_off;
    let kind = *file.get(start).ok_or_else(|| damaged("a block is cut"))?;
    let length =
        usize::try_from(be(file, start + 1, 3)?).map_err(|_| damaged("a block is too large"))?;
    if kind == LOG_BLOCK {
        let inflated = length
            .checked_sub(4 + header_off)
            .ok_or_else(|| damaged("a log block is shorter than its header"))?;
        let input = file
            .get(start + 4..)
            .ok_or_else(|| damaged("a log block is cut"))?;
        let (data, used) = inflate(input, inflated)?;
        return Ok(Block {
            kind,
            records: without_restarts(&data)?,
            used: 4 + used,
        });
    }
    let data = file
        .get(start + 4..offset + length)
        .ok_or_else(|| damaged("a block is cut"))?;
    Ok(Block {
        kind,
        records: without_restarts(data)?,
        used: length,
    })
}

/// The object name at `*pos` of `data`.
fn read_id(data: &[u8], pos: &mut usize) -> Result<ObjectId> {
    take(data, pos, ID_LEN)?
        .try_into()
        .map_err(|_| damaged("an object name is cut"))
}

/// One record: its key and the value type and the position of its value.
struct Raw {
    key: Vec<u8>,
    value_type: u8,
}

/// Reads the next key of the records at `*pos`, with the key of the
/// previous record as `previous`.
fn next_key(data: &[u8], pos: &mut usize, previous: &[u8]) -> Result<Raw> {
    let prefix =
        usize::try_from(read_varint(data, pos)?).map_err(|_| damaged("a prefix is too long"))?;
    let tagged = read_varint(data, pos)?;
    let suffix = usize::try_from(tagged >> 3).map_err(|_| damaged("a suffix is too long"))?;
    let kept = previous
        .get(..prefix)
        .ok_or_else(|| damaged("a prefix is longer than the previous key"))?;
    let mut key = kept.to_vec();
    key.extend_from_slice(take(data, pos, suffix)?);
    let value_type = u8::try_from(tagged & 7).map_err(|_| damaged("a value type is invalid"))?;
    Ok(Raw { key, value_type })
}

/// The value of a reference record of the type `value_type`.
fn ref_value(data: &[u8], pos: &mut usize, value_type: u8) -> Result<RefValue> {
    Ok(match value_type {
        0 => RefValue::Deleted,
        1 => RefValue::Id(read_id(data, pos)?),
        2 => RefValue::Peeled {
            id: read_id(data, pos)?,
            peeled: read_id(data, pos)?,
        },
        3 => {
            let length = usize::try_from(read_varint(data, pos)?)
                .map_err(|_| damaged("a target is too long"))?;
            RefValue::Symref(read_text(data, pos, length)?)
        }
        _ => return Err(damaged("a reference record has an unknown value type")),
    })
}

/// The reference records of a block of references. `min_update_index` is the
/// one of the table: a record stores its update index relative to it.
pub(crate) fn ref_records(block: &Block, min_update_index: u64) -> Result<Vec<RefRecord>> {
    let data = block.records.as_slice();
    let (mut pos, mut previous, mut records) = (0, Vec::new(), Vec::new());
    while pos < data.len() {
        let raw = next_key(data, &mut pos, &previous)?;
        let delta = read_varint(data, &mut pos)?;
        let value = ref_value(data, &mut pos, raw.value_type)?;
        let name = String::from_utf8(raw.key.clone())
            .map_err(|_| damaged("a reference name is not UTF-8"))?;
        records.push(RefRecord {
            name,
            update_index: min_update_index.saturating_add(delta),
            value,
        });
        previous = raw.key;
    }
    Ok(records)
}

/// The entry of a log record of the type 1 at `*pos` of `data`.
fn log_entry(data: &[u8], pos: &mut usize) -> Result<LogEntry> {
    let old = read_id(data, pos)?;
    let new = read_id(data, pos)?;
    let text = |data: &[u8], pos: &mut usize| -> Result<String> {
        let length = usize::try_from(read_varint(data, pos)?)
            .map_err(|_| damaged("a log text is too long"))?;
        read_text(data, pos, length)
    };
    let name = text(data, pos)?;
    let email = text(data, pos)?;
    let time = read_varint(data, pos)?;
    let zone = be(data, *pos, 2)?;
    *pos += 2;
    let tz_offset = i16::from_be_bytes(u16::try_from(zone).unwrap_or(0).to_be_bytes());
    let message = text(data, pos)?;
    Ok(LogEntry {
        old,
        new,
        name,
        email,
        time,
        tz_offset,
        message,
    })
}

/// The log records of a block of logs. The key of a record is the name of the
/// reference, a zero byte and the update index, inverted, in eight bytes.
pub(crate) fn log_records(block: &Block) -> Result<Vec<LogRecord>> {
    let data = block.records.as_slice();
    let (mut pos, mut previous, mut records) = (0, Vec::new(), Vec::new());
    while pos < data.len() {
        let raw = next_key(data, &mut pos, &previous)?;
        let split = raw
            .key
            .len()
            .checked_sub(9)
            .filter(|at| raw.key.get(*at) == Some(&0))
            .ok_or_else(|| damaged("a log key has no update index"))?;
        let name = String::from_utf8(raw.key.get(..split).unwrap_or_default().to_vec())
            .map_err(|_| damaged("a reference name is not UTF-8"))?;
        let inverted = be(&raw.key, split + 1, 8)?;
        let entry = match raw.value_type {
            0 => None,
            1 => Some(log_entry(data, &mut pos)?),
            _ => return Err(damaged("a log record has an unknown value type")),
        };
        records.push(LogRecord {
            name,
            update_index: u64::MAX - inverted,
            entry,
        });
        previous = raw.key;
    }
    Ok(records)
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
