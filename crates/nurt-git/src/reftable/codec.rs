// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-git::reftable::codec
// Responsibility:   Integers and strings of the reftable format: varints, big-endian numbers and the error of a damaged table.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Integers and strings of the reftable format.
//!
//! A varint is the one of Git: seven bits per byte, the high bit marks a
//! following byte, and each following byte adds one to the value so that no
//! number has two forms. The other integers are big-endian.

use nurt_contracts::error::{Error, ErrorCode, Result};

/// The error of a table that is damaged or that this reader does not know.
pub(crate) fn damaged(detail: &str) -> Error {
    Error::new(ErrorCode::Format, format!("reftable: {detail}"))
}

/// Reads one varint of `data` at `*pos` and moves `*pos` after it.
pub(crate) fn read_varint(data: &[u8], pos: &mut usize) -> Result<u64> {
    let mut byte = *data.get(*pos).ok_or_else(|| damaged("a varint is cut"))?;
    *pos += 1;
    let mut value = u64::from(byte & 0x7f);
    while byte & 0x80 != 0 {
        byte = *data.get(*pos).ok_or_else(|| damaged("a varint is cut"))?;
        *pos += 1;
        value = value
            .checked_add(1)
            .and_then(|next| next.checked_mul(128))
            .map(|next| next + u64::from(byte & 0x7f))
            .ok_or_else(|| damaged("a varint is too large"))?;
    }
    Ok(value)
}

/// Appends the varint of `value` to `out`.
pub(crate) fn write_varint(out: &mut Vec<u8>, mut value: u64) {
    let low = |number: u64| u8::try_from(number & 0x7f).unwrap_or(0);
    let mut bytes = vec![low(value)];
    value >>= 7;
    while value != 0 {
        value -= 1;
        bytes.push(0x80 | low(value));
        value >>= 7;
    }
    out.extend(bytes.iter().rev());
}

/// The `length` bytes of `data` at `*pos`, moving `*pos` after them.
pub(crate) fn take<'d>(data: &'d [u8], pos: &mut usize, length: usize) -> Result<&'d [u8]> {
    let end = pos
        .checked_add(length)
        .ok_or_else(|| damaged("a record is cut"))?;
    let slice = data
        .get(*pos..end)
        .ok_or_else(|| damaged("a record is cut"))?;
    *pos = end;
    Ok(slice)
}

/// The big-endian number of `width` bytes (at most 8) at `offset` of `data`.
pub(crate) fn be(data: &[u8], offset: usize, width: usize) -> Result<u64> {
    let mut at = offset;
    let bytes = take(data, &mut at, width)?;
    Ok(bytes
        .iter()
        .fold(0_u64, |value, byte| (value << 8) | u64::from(*byte)))
}

/// Appends the big-endian number `value` of `width` bytes to `out`.
pub(crate) fn put_be(out: &mut Vec<u8>, value: u64, width: usize) {
    let bytes = value.to_be_bytes();
    let skip = bytes.len().saturating_sub(width);
    out.extend_from_slice(bytes.get(skip..).unwrap_or_default());
}

/// A string of `length` bytes read from `data` at `*pos`.
pub(crate) fn read_text(data: &[u8], pos: &mut usize, length: usize) -> Result<String> {
    let bytes = take(data, pos, length)?;
    String::from_utf8(bytes.to_vec()).map_err(|_| damaged("a name is not UTF-8"))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "a failed step must fail the test")]
mod tests {
    use super::{be, put_be, read_varint, write_varint};

    /// A varint read back is the value written, for the edges of each width.
    #[test]
    fn varints_round_trip() {
        for value in [
            0_u64,
            1,
            127,
            128,
            129,
            16_511,
            16_512,
            1 << 32,
            u64::MAX >> 1,
        ] {
            let mut bytes = Vec::new();
            write_varint(&mut bytes, value);
            let mut pos = 0;
            assert_eq!(read_varint(&bytes, &mut pos).unwrap(), value);
            assert_eq!(pos, bytes.len());
        }
        let mut pos = 0;
        assert!(read_varint(&[0x80], &mut pos).is_err());
    }

    /// The varints of Git: 128 is `80 00`, and big-endian numbers keep their width.
    #[test]
    fn the_forms_are_those_of_git() {
        let mut bytes = Vec::new();
        write_varint(&mut bytes, 128);
        assert_eq!(bytes, [0x80, 0x00]);
        let mut number = Vec::new();
        put_be(&mut number, 0x0001_0203, 3);
        assert_eq!(number, [1, 2, 3]);
        assert_eq!(be(&number, 0, 3).unwrap(), 0x0001_0203);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
