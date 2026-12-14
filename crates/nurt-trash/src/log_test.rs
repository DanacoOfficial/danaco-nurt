// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-trash::log_tests
// Responsibility:   Tests of the file access of the command log (`nurt-log`) over a file system.
// Dependencies:     nurt_contracts, nurt_log, store
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Tests of the file access of the command log (`nurt-log`) over a file
//! system.
//!
//! The crate `nurt-log` has no file system of its own to test with, so the
//! functions that read and append the index of the operations (`ops.jsonl`)
//! run here over the test file system of this crate: appending a row, reading
//! the rows, a torn last line and a malformed line.

use nurt_contracts::env::WallTime;
use nurt_contracts::fs::{AbsPath, ContentHash, FsErrorKind, ScopePurpose, TxScope, VolumeId};
use nurt_contracts::log::{OpId, OpKind};
use nurt_log::error::{FormatError, ReadError};
use nurt_log::files::read_bytes;
use nurt_log::index::{IndexPart, IndexRow, append_index_row, last_index_row, read_index};

use crate::store::scope;
use crate::store::test_support::Fixture;

/// Number of rows that makes the index longer than the tail that
/// `last_index_row` reads.
const ROWS_BEYOND_THE_TAIL: u64 = 400;

/// Builds the index row of the operation.
fn row(op: u64) -> IndexRow {
    IndexRow {
        op: OpId(op),
        time: WallTime(1_763_720_047_412_000_000),
        kind: OpKind::command("write"),
        session: None,
        bulk: false,
        counts_as_step: true,
        parts: vec![IndexPart {
            vol: VolumeId {
                dev: 2049,
                uuid: Some("uuid-1".to_owned()),
                subvolume: 0,
            },
            dir: AbsPath::for_test("/vol/nurt.trash"),
            manifest_sha256: ContentHash([7; 32]),
        }],
    }
}

/// Returns the scope of a maintenance operation.
fn maintenance() -> TxScope {
    scope(OpId(0), ScopePurpose::Maintenance)
}

/// Path of the index in the state directory of the fixture.
fn index_path(fixture: &Fixture) -> AbsPath {
    fixture.fs.path("vol-a/state/ops.jsonl")
}

/// Appends the row to the index of the fixture.
fn append(fixture: &Fixture, row: &IndexRow) {
    append_index_row(&fixture.fs, &maintenance(), &index_path(fixture), row).unwrap();
}

/// Covers the case: a missing file is not found and a present file is read whole.
#[test]
fn a_missing_file_is_not_found_and_a_present_file_is_read_whole() {
    let fixture = Fixture::new();
    let path = fixture.fs.path("vol-a/state/seq");
    let error = read_bytes(&fixture.fs, &path).unwrap_err();
    assert_eq!(error.kind, FsErrorKind::NotFound);
    fixture.write(&path, b"content\nof two lines");
    assert_eq!(
        read_bytes(&fixture.fs, &path).unwrap(),
        b"content\nof two lines"
    );
}

/// Covers the case: a missing index has no rows and no last row.
#[test]
fn a_missing_index_has_no_rows_and_no_last_row() {
    let fixture = Fixture::new();
    let path = index_path(&fixture);
    assert!(read_index(&fixture.fs, &path).unwrap().is_empty());
    assert_eq!(last_index_row(&fixture.fs, &path).unwrap(), None);
}

/// Covers the case: an empty index has no rows and no last row.
#[test]
fn an_empty_index_has_no_rows_and_no_last_row() {
    let fixture = Fixture::new();
    let path = index_path(&fixture);
    fixture.write(&path, b"");
    assert!(read_index(&fixture.fs, &path).unwrap().is_empty());
    assert_eq!(last_index_row(&fixture.fs, &path).unwrap(), None);
}

/// Covers the case: appended rows are read back in order.
#[test]
fn appended_rows_are_read_back_in_order() {
    let fixture = Fixture::new();
    for op in 1..=3 {
        append(&fixture, &row(op));
    }
    let path = index_path(&fixture);
    assert_eq!(
        read_index(&fixture.fs, &path).unwrap(),
        vec![row(1), row(2), row(3)]
    );
    assert_eq!(last_index_row(&fixture.fs, &path).unwrap(), Some(row(3)));
}

/// Covers the case: the first append creates the index with one line.
#[test]
fn the_first_append_creates_the_index_with_one_line() {
    let fixture = Fixture::new();
    let path = index_path(&fixture);
    assert!(!fixture.exists(&path));
    append(&fixture, &row(1));
    assert_eq!(fixture.read(&path), row(1).encode().unwrap());
}

/// Covers the case: an append drops the torn last line of an earlier crash.
#[test]
fn an_append_drops_the_torn_last_line_of_an_earlier_crash() {
    let fixture = Fixture::new();
    let path = index_path(&fixture);
    let mut bytes = row(1).encode().unwrap();
    let torn = row(2).encode().unwrap();
    bytes.extend(&torn[..torn.len() / 2]);
    fixture.write(&path, &bytes);

    append(&fixture, &row(3));

    assert_eq!(
        read_index(&fixture.fs, &path).unwrap(),
        vec![row(1), row(3)]
    );
}

/// Covers the case: an append to an index that is only a torn line leaves the new row alone.
#[test]
fn an_append_to_an_index_that_is_only_a_torn_line_leaves_the_new_row_alone() {
    let fixture = Fixture::new();
    let path = index_path(&fixture);
    let torn = row(1).encode().unwrap();
    fixture.write(&path, &torn[..torn.len() - 1]);

    append(&fixture, &row(2));

    assert_eq!(fixture.read(&path), row(2).encode().unwrap());
}

/// Covers the case: the last row ignores a torn line after it.
#[test]
fn the_last_row_ignores_a_torn_line_after_it() {
    let fixture = Fixture::new();
    let path = index_path(&fixture);
    let mut bytes = row(1).encode().unwrap();
    bytes.extend(row(2).encode().unwrap());
    let torn = row(3).encode().unwrap();
    bytes.extend(&torn[..torn.len() / 2]);
    fixture.write(&path, &bytes);

    assert_eq!(last_index_row(&fixture.fs, &path).unwrap(), Some(row(2)));
}

/// Covers the case: an index that is only a torn line has no last row.
#[test]
fn an_index_that_is_only_a_torn_line_has_no_last_row() {
    let fixture = Fixture::new();
    let path = index_path(&fixture);
    let torn = row(1).encode().unwrap();
    fixture.write(&path, &torn[..torn.len() - 1]);

    assert_eq!(last_index_row(&fixture.fs, &path).unwrap(), None);
}

/// Covers the case: the last row is found in an index longer than the tail that is read.
#[test]
fn the_last_row_is_found_in_an_index_longer_than_the_tail_that_is_read() {
    let fixture = Fixture::new();
    let path = index_path(&fixture);
    let mut bytes = Vec::new();
    for op in 1..=ROWS_BEYOND_THE_TAIL {
        bytes.extend(row(op).encode().unwrap());
    }
    assert!(bytes.len() > 64 * 1024);
    fixture.write(&path, &bytes);

    assert_eq!(
        last_index_row(&fixture.fs, &path).unwrap(),
        Some(row(ROWS_BEYOND_THE_TAIL))
    );
    assert_eq!(
        read_index(&fixture.fs, &path).unwrap().len() as u64,
        ROWS_BEYOND_THE_TAIL
    );
}

/// Covers the case: a malformed complete line is a decoding error when reading and for the last row.
#[test]
fn a_malformed_complete_line_is_a_decoding_error_when_reading_and_for_the_last_row() {
    let fixture = Fixture::new();
    let path = index_path(&fixture);
    let mut bytes = row(1).encode().unwrap();
    bytes.extend(b"{not json}\n");
    fixture.write(&path, &bytes);

    let all = read_index(&fixture.fs, &path).unwrap_err();
    assert!(
        matches!(all, ReadError::Format(FormatError::Decoding(_))),
        "{all:?}"
    );
    let last = last_index_row(&fixture.fs, &path).unwrap_err();
    assert!(
        matches!(last, ReadError::Format(FormatError::Decoding(_))),
        "{last:?}"
    );
}

/// Covers the case: a malformed line before the last row does not stop the last row.
#[test]
fn a_malformed_line_before_the_last_row_does_not_stop_the_last_row() {
    let fixture = Fixture::new();
    let path = index_path(&fixture);
    let mut bytes = b"{not json}\n".to_vec();
    bytes.extend(row(2).encode().unwrap());
    fixture.write(&path, &bytes);

    assert_eq!(last_index_row(&fixture.fs, &path).unwrap(), Some(row(2)));
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
