// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-git::reftable::tests
// Responsibility:   Tests of the reftable format: a table written in the test is read back.
// Dependencies:     crate::reftable
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Tests of the reftable format.
//!
//! Each test writes a small table and reads it back, so that the writer and
//! the reader agree on the format and a damaged footer is refused.

#![allow(clippy::unwrap_used, reason = "a failed step must fail the test")]

use super::model::{LogEntry, LogRecord, RefRecord, RefValue};
use super::table::Table;
use super::write::write_table;

/// An object name made of the byte `byte`.
fn id(byte: u8) -> [u8; 20] {
    [byte; 20]
}

/// References that need several blocks of 256 bytes and several restart points:
/// a symbolic `HEAD`, a deleted branch, a peeled tag and many branches.
fn refs() -> Vec<RefRecord> {
    let mut refs = vec![
        RefRecord {
            name: "HEAD".to_owned(),
            update_index: 2,
            value: RefValue::Symref("refs/heads/main".to_owned()),
        },
        RefRecord {
            name: "refs/heads/gone".to_owned(),
            update_index: 3,
            value: RefValue::Deleted,
        },
        RefRecord {
            name: "refs/tags/v1".to_owned(),
            update_index: 2,
            value: RefValue::Peeled {
                id: id(1),
                peeled: id(2),
            },
        },
    ];
    refs.extend((0..40_u8).map(|number| RefRecord {
        name: format!("refs/heads/feature/branch-{number:02}"),
        update_index: 2 + u64::from(number % 2),
        value: RefValue::Id(id(number)),
    }));
    refs
}

/// Two entries of the log of `main`, the newer first.
fn logs() -> Vec<LogRecord> {
    let entry = |old: u8, new: u8, message: &str| LogEntry {
        old: id(old),
        new: id(new),
        name: "Danaco".to_owned(),
        email: "support@danaco-group.pl".to_owned(),
        time: 1_765_000_000,
        tz_offset: -120,
        message: message.to_owned(),
    };
    vec![
        LogRecord {
            name: "refs/heads/main".to_owned(),
            update_index: 3,
            entry: Some(entry(1, 2, "commit: second")),
        },
        LogRecord {
            name: "refs/heads/main".to_owned(),
            update_index: 2,
            entry: Some(entry(0, 1, "commit (initial): first")),
        },
    ]
}

/// The references and the logs of a table written to blocks of 256 bytes are
/// read back, sorted, with the update indexes and the three kinds of value.
#[test]
fn a_table_is_read_back_as_it_was_written() {
    let bytes = write_table(2, 3, &refs(), &logs(), 256).unwrap();
    assert!(bytes.len() > 256 * 3, "the references fill several blocks");
    let table = Table::parse(bytes).unwrap();
    assert_eq!((table.min_update_index(), table.max_update_index()), (2, 3));
    let mut expected = refs();
    expected.sort_by(|left, right| left.name.cmp(&right.name));
    assert_eq!(table.refs().unwrap(), expected);
    assert_eq!(table.logs().unwrap(), logs());
}

/// A table without logs has no log section, and a damaged footer is refused.
#[test]
fn a_table_without_logs_is_read_and_a_damaged_footer_is_refused() {
    let bytes = write_table(1, 1, &refs()[..3], &[], 4096).unwrap();
    let table = Table::parse(bytes.clone()).unwrap();
    assert_eq!(table.refs().unwrap().len(), 3);
    assert!(table.logs().unwrap().is_empty());
    let mut damaged = bytes;
    let last = damaged.len() - 10;
    damaged[last] ^= 1;
    assert!(Table::parse(damaged).is_err());
    assert!(Table::parse(b"REFT".to_vec()).is_err());
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
