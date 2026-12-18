// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-git::reftable::write
// Responsibility:   Writing of one reftable file from reference records and log records.
// Dependencies:     crc32fast, flate2, crate::reftable
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Writing of one reftable file.
//!
//! The table has the header, the blocks of the references padded to the block
//! size, the blocks of the logs deflated and the footer. It has no index and
//! no block of objects, which the format allows: a reader walks the blocks.
//! A restart point is set every [`RESTART_INTERVAL`] records.

use std::io::Write;

use flate2::Compression;
use flate2::write::ZlibEncoder;
use nurt_contracts::error::{Error, ErrorCode, Result};

use super::block::{LOG_BLOCK, REF_BLOCK};
use super::codec::{put_be, write_varint};
use super::model::{LogEntry, LogRecord, RefRecord, RefValue};
use super::table::{FOOTER_LEN, HEADER_LEN, MAGIC, VERSION};

/// Block size of a table that the caller does not size.
pub(crate) const DEFAULT_BLOCK_SIZE: usize = 4096;

/// Smallest block size that the writer accepts: a block holds the header of
/// the file and at least one record.
const MIN_BLOCK_SIZE: usize = 64;

/// Number of records between two restart points.
const RESTART_INTERVAL: usize = 16;

/// A record ready to be written: its key, the type of its value and the bytes
/// of its value.
type Item = (Vec<u8>, u8, Vec<u8>);

/// Length of the common prefix of two keys.
fn common_prefix(left: &[u8], right: &[u8]) -> usize {
    left.iter().zip(right).take_while(|(a, b)| a == b).count()
}

/// The block being filled.
struct Builder {
    kind: u8,
    header_off: usize,
    block_size: usize,
    records: Vec<u8>,
    restarts: Vec<usize>,
    previous: Vec<u8>,
    count: usize,
}

impl Builder {
    /// A new block of the type `kind`; `first` marks the first block of the
    /// file, which follows the header of the file.
    fn new(kind: u8, first: bool, block_size: usize) -> Self {
        Self {
            kind,
            header_off: if first { HEADER_LEN } else { 0 },
            block_size,
            records: Vec::new(),
            restarts: Vec::new(),
            previous: Vec::new(),
            count: 0,
        }
    }

    /// Adds a record; returns `false` when it does not fit in the block.
    fn push(&mut self, (key, value_type, value): &Item) -> bool {
        let restart = self.count.is_multiple_of(RESTART_INTERVAL);
        let prefix = if restart {
            0
        } else {
            common_prefix(&self.previous, key)
        };
        let suffix = key.get(prefix..).unwrap_or_default();
        let mut encoded = Vec::new();
        write_varint(&mut encoded, prefix as u64);
        write_varint(
            &mut encoded,
            ((suffix.len() as u64) << 3) | u64::from(*value_type),
        );
        encoded.extend_from_slice(suffix);
        encoded.extend_from_slice(value);
        let restarts = self.restarts.len() + usize::from(restart);
        let size = self.header_off + 4 + self.records.len() + encoded.len() + 3 * restarts + 2;
        if size > self.block_size {
            return false;
        }
        if restart {
            self.restarts.push(self.header_off + 4 + self.records.len());
        }
        self.records.extend_from_slice(&encoded);
        self.previous.clone_from(key);
        self.count += 1;
        true
    }

    /// The bytes of the block, after the header of the file when the block is
    /// the first one: a block of references is padded to the block size when
    /// another block of its section follows, and a block of logs is deflated.
    fn finish(self, pad: bool) -> Result<Vec<u8>> {
        let mut body = self.records;
        for restart in &self.restarts {
            put_be(&mut body, *restart as u64, 3);
        }
        put_be(&mut body, self.restarts.len() as u64, 2);
        let mut out = vec![self.kind];
        put_be(&mut out, (self.header_off + 4 + body.len()) as u64, 3);
        if self.kind == LOG_BLOCK {
            let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
            encoder
                .write_all(&body)
                .and_then(|()| encoder.finish())
                .map(|deflated| out.extend_from_slice(&deflated))
                .map_err(|error| Error::new(ErrorCode::Io, format!("reftable: {error}")))?;
        } else {
            out.extend_from_slice(&body);
            if pad {
                out.resize(self.block_size - self.header_off, 0);
            }
        }
        Ok(out)
    }
}

/// Appends the blocks of the type `kind` that hold `items`, in order.
fn write_blocks(
    out: &mut Vec<u8>,
    kind: u8,
    items: &[Item],
    block_size: usize,
    first: bool,
) -> Result<()> {
    let mut block = Builder::new(kind, first, block_size);
    for item in items {
        if !block.push(item) {
            if block.count == 0 {
                return Err(Error::new(
                    ErrorCode::Format,
                    "reftable: a record is larger than a block",
                ));
            }
            let full = std::mem::replace(&mut block, Builder::new(kind, false, block_size));
            out.extend_from_slice(&full.finish(true)?);
            if !block.push(item) {
                return Err(Error::new(
                    ErrorCode::Format,
                    "reftable: a record is larger than a block",
                ));
            }
        }
    }
    out.extend_from_slice(&block.finish(false)?);
    Ok(())
}

/// A string with its length.
fn put_text(out: &mut Vec<u8>, text: &str) {
    write_varint(out, text.len() as u64);
    out.extend_from_slice(text.as_bytes());
}

/// The record of a reference as an item; the update index is stored relative
/// to `min_update_index`.
fn ref_item(record: &RefRecord, min_update_index: u64) -> Item {
    let mut value = Vec::new();
    write_varint(
        &mut value,
        record.update_index.saturating_sub(min_update_index),
    );
    let value_type = match &record.value {
        RefValue::Deleted => 0,
        RefValue::Id(id) => {
            value.extend_from_slice(id);
            1
        }
        RefValue::Peeled { id, peeled } => {
            value.extend_from_slice(id);
            value.extend_from_slice(peeled);
            2
        }
        RefValue::Symref(target) => {
            put_text(&mut value, target);
            3
        }
    };
    (record.name.clone().into_bytes(), value_type, value)
}

/// The bytes of an entry of a log.
fn entry_bytes(entry: &LogEntry) -> Vec<u8> {
    let mut value = Vec::new();
    value.extend_from_slice(&entry.old);
    value.extend_from_slice(&entry.new);
    put_text(&mut value, &entry.name);
    put_text(&mut value, &entry.email);
    write_varint(&mut value, entry.time);
    value.extend_from_slice(&entry.tz_offset.to_be_bytes());
    put_text(&mut value, &entry.message);
    value
}

/// The record of a log as an item.
fn log_item(record: &LogRecord) -> Item {
    let mut key = record.name.clone().into_bytes();
    key.push(0);
    put_be(&mut key, u64::MAX - record.update_index, 8);
    match &record.entry {
        Some(entry) => (key, 1, entry_bytes(entry)),
        None => (key, 0, Vec::new()),
    }
}

/// The header of a table.
fn header(block_size: usize, min_update_index: u64, max_update_index: u64) -> Vec<u8> {
    let mut out = MAGIC.to_vec();
    out.push(VERSION);
    put_be(&mut out, block_size as u64, 3);
    put_be(&mut out, min_update_index, 8);
    put_be(&mut out, max_update_index, 8);
    out
}

/// Writes a table of `refs` and `logs`. The records are sorted here: the
/// references by name, the logs by name and by update index, newest first.
///
/// # Errors
///
/// Fails with `E_FORMAT` when a record is larger than a block and with `E_IO`
/// when a log block cannot be deflated.
pub(crate) fn write_table(
    min_update_index: u64,
    max_update_index: u64,
    refs: &[RefRecord],
    logs: &[LogRecord],
    block_size: usize,
) -> Result<Vec<u8>> {
    if block_size < MIN_BLOCK_SIZE {
        return Err(Error::new(
            ErrorCode::Format,
            "reftable: the block size is too small",
        ));
    }
    let mut ref_items: Vec<Item> = refs
        .iter()
        .map(|record| ref_item(record, min_update_index))
        .collect();
    ref_items.sort_by(|left, right| left.0.cmp(&right.0));
    let mut log_items: Vec<Item> = logs.iter().map(log_item).collect();
    log_items.sort_by(|left, right| left.0.cmp(&right.0));
    let head = header(block_size, min_update_index, max_update_index);
    let mut out = head.clone();
    write_blocks(&mut out, REF_BLOCK, &ref_items, block_size, true)?;
    let log_offset = if log_items.is_empty() { 0 } else { out.len() };
    if !log_items.is_empty() {
        write_blocks(&mut out, LOG_BLOCK, &log_items, block_size, false)?;
    }
    let mut footer = head;
    for offset in [0, 0, 0, log_offset as u64, 0] {
        put_be(&mut footer, offset, 8);
    }
    let checksum = crc32fast::hash(&footer);
    put_be(&mut footer, u64::from(checksum), 4);
    debug_assert_eq!(footer.len(), FOOTER_LEN);
    out.extend_from_slice(&footer);
    Ok(out)
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
