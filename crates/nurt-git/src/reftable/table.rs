// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-git::reftable::table
// Responsibility:   Reading of one reftable file: the header, the footer and the records of the reference and log sections.
// Dependencies:     crc32fast, crate::reftable
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Reading of one reftable file.
//!
//! The file has a header of 24 bytes, the blocks of the references, optional
//! blocks of objects and of indexes, the blocks of the logs and a footer of 68
//! bytes that repeats the header, names the sections and ends with a CRC-32 of
//! the footer. The reader walks the sections in order and uses no index, so a
//! table with indexes and a table without them read the same.

use nurt_contracts::error::Result;

use super::block::{LOG_BLOCK, REF_BLOCK, log_records, read_block, ref_records};
use super::codec::{be, damaged};
use super::model::{LogRecord, RefRecord};

/// Length of the header of a table.
pub(crate) const HEADER_LEN: usize = 24;

/// Length of the footer of a table.
pub(crate) const FOOTER_LEN: usize = 68;

/// The first four bytes of a table.
pub(crate) const MAGIC: &[u8; 4] = b"REFT";

/// Version of the format that the reader and the writer know: names of 20
/// bytes.
pub(crate) const VERSION: u8 = 1;

/// A table read into memory.
#[derive(Debug, Clone)]
pub(crate) struct Table {
    bytes: Vec<u8>,
    block_size: usize,
    min_update_index: u64,
    max_update_index: u64,
    refs_end: usize,
    logs_start: usize,
    logs_end: usize,
}

impl Table {
    /// Checks the header and the footer of `bytes` and finds the sections.
    ///
    /// # Errors
    ///
    /// Fails with `E_FORMAT` for a file that is not a table of version 1,
    /// whose footer does not repeat the header or does not match its CRC-32.
    pub(crate) fn parse(bytes: Vec<u8>) -> Result<Self> {
        let footer_start = bytes
            .len()
            .checked_sub(FOOTER_LEN)
            .filter(|start| *start >= HEADER_LEN)
            .ok_or_else(|| damaged("the file is shorter than a header and a footer"))?;
        if bytes.get(..4) != Some(&MAGIC[..]) {
            return Err(damaged("the file does not start with REFT"));
        }
        if bytes.get(4) != Some(&VERSION) {
            return Err(damaged("only version 1 (names of 20 bytes) is supported"));
        }
        if bytes.get(..HEADER_LEN) != bytes.get(footer_start..footer_start + HEADER_LEN) {
            return Err(damaged("the footer does not repeat the header"));
        }
        let checked = bytes
            .get(footer_start..footer_start + FOOTER_LEN - 4)
            .unwrap_or_default();
        if be(&bytes, bytes.len() - 4, 4)? != u64::from(crc32fast::hash(checked)) {
            return Err(damaged("the checksum of the footer is wrong"));
        }
        let offset = |index: usize| -> Result<usize> {
            usize::try_from(be(&bytes, footer_start + HEADER_LEN + 8 * index, 8)?)
                .map_err(|_| damaged("an offset is too large"))
        };
        let (ref_index, objects, logs, log_index) =
            (offset(0)?, offset(1)? >> 5, offset(3)?, offset(4)?);
        let refs_end = [ref_index, objects, logs]
            .into_iter()
            .filter(|at| *at != 0)
            .min()
            .unwrap_or(footer_start);
        Ok(Self {
            block_size: usize::try_from(be(&bytes, 5, 3)?)
                .map_err(|_| damaged("the block size is too large"))?,
            min_update_index: be(&bytes, 8, 8)?,
            max_update_index: be(&bytes, 16, 8)?,
            refs_end,
            logs_start: logs,
            logs_end: if log_index == 0 {
                footer_start
            } else {
                log_index
            },
            bytes,
        })
    }

    /// Smallest update index of the table.
    pub(crate) fn min_update_index(&self) -> u64 {
        self.min_update_index
    }

    /// Largest update index of the table.
    pub(crate) fn max_update_index(&self) -> u64 {
        self.max_update_index
    }

    /// The reference records of the table, sorted by name.
    ///
    /// # Errors
    ///
    /// Fails with `E_FORMAT` for a block that is damaged.
    pub(crate) fn refs(&self) -> Result<Vec<RefRecord>> {
        let (mut offset, mut records) = (0, Vec::new());
        while offset < self.refs_end {
            let first = if offset == 0 { HEADER_LEN } else { 0 };
            let block = read_block(&self.bytes, offset, first)?;
            if block.kind != REF_BLOCK {
                break;
            }
            records.extend(ref_records(&block, self.min_update_index)?);
            offset += if self.block_size == 0 {
                block.used
            } else {
                self.block_size
            };
        }
        Ok(records)
    }

    /// The log records of the table, sorted by name and by update index,
    /// newest first.
    ///
    /// # Errors
    ///
    /// Fails with `E_FORMAT` for a block that is damaged.
    pub(crate) fn logs(&self) -> Result<Vec<LogRecord>> {
        let (mut offset, mut records) = (self.logs_start, Vec::new());
        while self.logs_start != 0
            && offset < self.logs_end
            && self
                .bytes
                .get(offset + if offset == 0 { HEADER_LEN } else { 0 })
                == Some(&LOG_BLOCK)
        {
            let first = if offset == 0 { HEADER_LEN } else { 0 };
            let block = read_block(&self.bytes, offset, first)?;
            records.extend(log_records(&block)?);
            offset += block.used;
        }
        Ok(records)
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
