// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-log::sequence
// Responsibility:   Content of the sequence file of the command log.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Content of the sequence file of the command log.
//!
//! The file `seq` holds the last assigned operation number as eight
//! little-endian bytes followed by the CRC-32 of those bytes in little-endian
//! order.

use nurt_contracts::log::OpId;

/// Length of the sequence file.
const SEQ_LEN: usize = 12;
/// Length of the number part of the sequence file.
const NUMBER_LEN: usize = 8;

/// Content of the sequence file for `op`.
#[must_use]
pub fn encode(op: OpId) -> [u8; SEQ_LEN] {
    let number = op.0.to_le_bytes();
    let crc = crc32fast::hash(&number).to_le_bytes();
    let mut bytes = [0_u8; SEQ_LEN];
    bytes[..NUMBER_LEN].copy_from_slice(&number);
    bytes[NUMBER_LEN..].copy_from_slice(&crc);
    bytes
}

/// Number recorded in a sequence file; `None` for a wrong length or a
/// checksum mismatch.
#[must_use]
pub fn decode(bytes: &[u8]) -> Option<OpId> {
    let bytes: &[u8; SEQ_LEN] = bytes.try_into().ok()?;
    let (number, crc) = bytes.split_at(NUMBER_LEN);
    let number: [u8; NUMBER_LEN] = number.try_into().ok()?;
    let crc: [u8; SEQ_LEN - NUMBER_LEN] = crc.try_into().ok()?;
    (crc32fast::hash(&number) == u32::from_le_bytes(crc)).then(|| OpId(u64::from_le_bytes(number)))
}

#[cfg(test)]
mod tests {
    use nurt_contracts::log::OpId;

    use super::{decode, encode};

    /// Covers the case: a number survives encoding and decoding.
    #[test]
    fn a_number_survives_encoding_and_decoding() {
        for number in [0, 1, 255, 1 << 40, u64::MAX] {
            assert_eq!(decode(&encode(OpId(number))), Some(OpId(number)));
        }
    }

    /// Covers the case: a damaged or short file names no number.
    #[test]
    fn a_damaged_or_short_file_names_no_number() {
        let mut bytes = encode(OpId(7));
        bytes[11] ^= 0x01;
        assert_eq!(decode(&bytes), None);
        assert_eq!(decode(&encode(OpId(7))[..11]), None);
        assert_eq!(decode(&[]), None);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
