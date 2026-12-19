// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-report::session
// Responsibility:   Compact text of the records of `session.changes` and `session.mark`.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Compact text of the records of `session.changes` and `session.mark`.
//!
//! The first line of `session.changes` carries the counters of the session
//! range (`3 files · 3 created · +9 −0 · ops 22101–22104`), and the table that
//! follows holds the path, the action, the size, the lines added and removed
//! and the number of operations of each file; the hash of the content is left
//! out and the detailed text gives its first digits. The line of
//! `session.mark` names the mark and the operation it follows, and the line of
//! `trash.limits` names the limits it set and their scope. The records
//! themselves, and so the JSON, are not changed.

use nurt_contracts::record::Change;
use nurt_contracts::report::{RecordsPage, Report};
use nurt_contracts::value::{Record, RecordKind, Value};

use crate::facts::{field_str, field_u64, short_hash};
use crate::units::plural;

const CHANGES: &str = "session.changes";
const MARK: &str = "session.mark";
const LIMITS: &str = "trash.limits";
const MINUS: char = '\u{2212}';
const EN_DASH: char = '\u{2013}';

/// Columns of the table of `session.changes`.
const COLUMNS: [&str; 3] = ["path", "action", "size"];

/// Columns after the size that every table has.
const COUNT_COLUMNS: [&str; 3] = ["added", "removed", "operations"];

/// Fields of a file record that the compact table copies when a record has
/// them.
const OPTIONAL_COLUMNS: [&str; 2] = ["flags", "from"];

/// The record that describes the whole result of `session.changes`.
fn changes_header(page: &RecordsPage) -> Option<&Record> {
    page.header.as_ref().filter(|header| {
        header.kind == RecordKind::Effect && field_str(header, "kind") == Some(CHANGES)
    })
}

/// A counter of a map field of a record.
fn counter(record: &Record, field: &str, name: &str) -> Option<u64> {
    let Some(Value::Map(fields)) = record.get(field) else {
        return None;
    };
    match fields.get(name)? {
        Value::Int(number) => u64::try_from(*number).ok(),
        _ => None,
    }
}

/// Whether the report is a result of the command `name`.
fn is_command(report: &Report, name: &str) -> bool {
    report.kind == name
}

/// What the first line of a `session.changes` result says: the files by kind
/// of change, the lines, the files changed outside Nurt, the operations that
/// expired and the range of the operations.
pub(crate) fn changes_parts(report: &Report) -> Option<Vec<String>> {
    counters_of(report.records.as_ref()?)
}

/// [`changes_parts`] of the page of records.
fn counters_of(page: &RecordsPage) -> Option<Vec<String>> {
    let header = changes_header(page)?;
    let files = counter(header, "summary", "files").unwrap_or(page.rows.len() as u64);
    let mut parts = vec![plural(files, "file", "files")];
    for name in ["created", "modified", "deleted", "renamed"] {
        if let Some(count) = counter(header, "summary", name).filter(|count| *count > 0) {
            parts.push(format!("{count} {name}"));
        }
    }
    if page.rows.iter().any(|row| row.get("added").is_some()) {
        let sum = |name: &str| {
            page.rows
                .iter()
                .map(|row| field_u64(row, name).unwrap_or(0))
                .sum::<u64>()
        };
        parts.push(format!("+{} {MINUS}{}", sum("added"), sum("removed")));
    }
    if let Some(count) =
        counter(header, "summary", "changed_outside_nurt").filter(|count| *count > 0)
    {
        parts.push(format!("{count} changed outside nurt"));
    }
    if let Some(count) = counter(header, "summary", "expired_operations").filter(|count| *count > 0)
    {
        parts.push(format!(
            "{} expired",
            plural(count, "operation", "operations")
        ));
    }
    let first = counter(header, "after", "first_op");
    let last = counter(header, "after", "last_op");
    match (first, last) {
        (Some(first), Some(last)) if first != last => {
            parts.push(format!("ops {first}{EN_DASH}{last}"));
        }
        (Some(only), _) | (None, Some(only)) => parts.push(format!("ops {only}")),
        (None, None) => {}
    }
    Some(parts)
}

/// The state that a row of `session.mark` states: `set` or `removed`.
fn mark_state(row: &Record) -> Option<&str> {
    field_str(row, "state")
}

/// What the first line of a `session.mark` result says: the mark and the
/// operation it follows, the removed mark, or the number of the marks that a
/// call without a name lists.
pub(crate) fn mark_parts(report: &Report) -> Option<Vec<String>> {
    if !is_command(report, MARK) {
        return None;
    }
    let rows = &report.records.as_ref()?.rows;
    let name = |row: &Record| field_str(row, "name").unwrap_or_default().to_owned();
    Some(match rows.as_slice() {
        [row] if mark_state(row) == Some("set") => {
            let mut parts = vec![name(row)];
            parts.extend(field_u64(row, "op").map(|op| format!("after op {op}")));
            parts
        }
        [row] if mark_state(row) == Some("removed") => vec![name(row), "removed".to_owned()],
        _ => vec![plural(rows.len() as u64, "mark", "marks")],
    })
}

/// The row of a `trash.limits` call that set limits: the limits it gave, as
/// the configuration writes them, the scope and the entries that expire.
fn limits_row(report: &Report) -> Option<&Record> {
    if !is_command(report, LIMITS) {
        return None;
    }
    match report.records.as_ref()?.rows.as_slice() {
        [row] if row.kind == RecordKind::Row && field_str(row, "scope").is_some() => Some(row),
        _ => None,
    }
}

/// What the first line of a `trash.limits` result says when the call set
/// limits: each limit it gave, the scope and the entries that expire.
pub(crate) fn limits_parts(report: &Report) -> Option<Vec<String>> {
    let row = limits_row(report)?;
    let mut parts: Vec<String> = ["steps", "age", "size"]
        .into_iter()
        .filter_map(|name| field_str(row, name).map(|value| format!("{name} {value}")))
        .collect();
    parts.extend(field_str(row, "scope").map(|scope| format!("scope {scope}")));
    if let Some(count) = field_u64(row, "expiring").filter(|count| *count > 0) {
        parts.push(format!("{} expiring", plural(count, "entry", "entries")));
    }
    Some(parts)
}

/// What the first line of a result of the session and limit commands says, or
/// `None` for another result.
pub(crate) fn told_parts(report: &Report) -> Option<Vec<String>> {
    mark_parts(report)
        .or_else(|| limits_parts(report))
        .or_else(|| changes_parts(report))
}

/// Whether the first line of the result says all that the call did, so that
/// the text lists no table of rows below it: the mark that was set or removed,
/// or the limits that were set.
pub(crate) fn told_by_the_line(report: &Report) -> bool {
    limits_row(report).is_some()
        || (is_command(report, MARK)
            && report.records.as_ref().is_some_and(
                |page| matches!(page.rows.as_slice(), [row] if mark_state(row).is_some()),
            ))
}

/// The table of `session.changes` and the files with a difference.
pub(crate) struct ChangesTable {
    /// The page with the rows to show, without the header.
    pub(crate) page: RecordsPage,
    /// Columns of the table, in order.
    pub(crate) names: Vec<&'static str>,
    /// The files whose difference the text lists below the table.
    pub(crate) diffs: Vec<Change>,
}

/// Row of a file for the compact table: the size is the size after the change
/// (before it, for a file that was deleted) and the hash, shown by the
/// detailed text only, has its first digits.
fn display_row(row: &Record, detailed: bool) -> Record {
    let mut shown = Record::new(RecordKind::Change);
    let deleted = field_str(row, "action") == Some("delete");
    let size = if deleted { "size_before" } else { "size_after" };
    for (from, to) in [("path", "path"), ("action", "action"), (size, "size")] {
        if let Some(value) = row.get(from) {
            shown = shown.with(to, value.clone());
        }
    }
    if detailed && let Some(hash) = field_str(row, "hash_after") {
        shown = shown.with("hash_after", Value::Text(short_hash(hash).to_owned()));
    }
    for name in COUNT_COLUMNS.iter().chain(&OPTIONAL_COLUMNS) {
        if let Some(value) = row.get(name) {
            shown = shown.with(name, value.clone());
        }
    }
    shown
}

/// The compact table of a `session.changes` page, or `None` for another page.
pub(crate) fn changes_table(page: &RecordsPage, detailed: bool) -> Option<ChangesTable> {
    changes_header(page)?;
    let rows: Vec<Record> = page
        .rows
        .iter()
        .map(|row| display_row(row, detailed))
        .collect();
    // A column is shown when a row has its field, so that a `select` that
    // keeps fewer fields gives fewer columns; the path is always shown.
    let any = |name: &str| rows.iter().any(|row| row.get(name).is_some());
    let mut names: Vec<&'static str> = vec!["path"];
    names.extend(COLUMNS.iter().skip(1).filter(|name| any(name)));
    if detailed && any("hash_after") {
        names.push("hash_after");
    }
    names.extend(COUNT_COLUMNS.iter().filter(|name| any(name)));
    names.extend(OPTIONAL_COLUMNS.iter().filter(|name| any(name)));
    let diffs = page
        .rows
        .iter()
        .filter(|row| row.get("diff").is_some())
        .filter_map(|row| Change::try_from(row.clone()).ok())
        .filter(|change| change.diff.as_ref().is_some_and(|hunks| !hunks.is_empty()))
        .collect();
    Some(ChangesTable {
        page: RecordsPage {
            header: None,
            rows,
            ..page.clone()
        },
        names,
        diffs,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Creates a change record for the tests.
    fn file(path: &str, action: &str, added: i64, removed: i64) -> Record {
        Record::new(RecordKind::Change)
            .with("path", Value::Path(path.to_owned()))
            .with("action", Value::Enum(action.to_owned()))
            .with(
                "size_after",
                Value::Size(nurt_contracts::value::Size::from_bytes(3)),
            )
            .with(
                "hash_after",
                Value::Text("sha256:7692c3ad3540bb803c020b3aee66cd88".to_owned()),
            )
            .with("added", Value::Int(added))
            .with("removed", Value::Int(removed))
            .with("operations", Value::Int(1))
    }

    /// Creates a page of records for the tests.
    fn page() -> RecordsPage {
        let header = Record::new(RecordKind::Effect)
            .with("kind", Value::Text(CHANGES.to_owned()))
            .with(
                "summary",
                Value::Map(
                    [
                        ("files", 2),
                        ("created", 1),
                        ("modified", 1),
                        ("deleted", 0),
                        ("changed_outside_nurt", 1),
                        ("expired_operations", 0),
                    ]
                    .into_iter()
                    .map(|(name, count)| (name.to_owned(), Value::Int(count)))
                    .collect(),
                ),
            )
            .with(
                "after",
                Value::Map(
                    [("first_op", 22101), ("last_op", 22104)]
                        .into_iter()
                        .map(|(name, op)| (name.to_owned(), Value::Int(op)))
                        .collect(),
                ),
            );
        RecordsPage {
            record_type: RecordKind::Effect,
            matched: Some(2),
            header: Some(header),
            rows: vec![
                file("/home/user/a.txt", "create", 4, 0),
                file("/home/user/b.txt", "modify", 5, 2),
            ],
        }
    }

    /// Covers the case: the compact table has the columns of the session and no hash.
    #[test]
    fn the_compact_table_has_the_columns_of_the_session_and_no_hash() {
        let page = page();
        let table = changes_table(&page, false).unwrap();
        assert_eq!(
            table.names,
            ["path", "action", "size", "added", "removed", "operations"]
        );
        assert!(table.page.header.is_none());
        assert_eq!(table.page.rows.len(), 2);
        assert!(table.page.rows[0].get("hash_after").is_none());
        assert_eq!(
            table.page.rows[0].get("size"),
            page.rows[0].get("size_after")
        );
    }

    /// Covers the case: the first line counts the files the lines and the operations.
    #[test]
    fn the_first_line_counts_the_files_the_lines_and_the_operations() {
        assert_eq!(
            counters_of(&page()).unwrap(),
            [
                "2 files",
                "1 created",
                "1 modified",
                "+9 \u{2212}2",
                "1 changed outside nurt",
                "ops 22101\u{2013}22104",
            ]
        );
    }

    /// Covers the case: the detailed table shows the first eight digits of the hash.
    #[test]
    fn the_detailed_table_shows_the_first_eight_digits_of_the_hash() {
        let table = changes_table(&page(), true).unwrap();
        assert!(table.names.contains(&"hash_after"));
        assert_eq!(
            table.page.rows[0].get("hash_after"),
            Some(&Value::Text("7692c3ad".to_owned()))
        );
    }

    /// Covers the case: another page is left alone.
    #[test]
    fn another_page_is_left_alone() {
        let mut other = page();
        other.header = None;
        assert!(changes_table(&other, false).is_none());
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
