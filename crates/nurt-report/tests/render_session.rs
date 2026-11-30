// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-report/tests/render_session.rs
// Responsibility:   The text form of the results of the session commands and of an undo is compact.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.5, 2026-11-30
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The text form of the results of the session commands and of an undo is
//! compact: the first line counts the result, the table has no hashes, and the
//! line of an undo says how to bring it back.

// Test failures report through panics.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use nurt_contracts::record::{Change, ChangeAction, Hunk};
use nurt_contracts::report::{Irreversible, IrreversibleEntry, RecordsPage, Report, ReportStatus};
use nurt_contracts::value::{Fields, Path, Record, RecordKind, Size, Value};
use nurt_report::{RenderOptions, respond};

fn text(report: &Report, options: &RenderOptions) -> String {
    respond(report, options).rendered.unwrap().text
}

fn first_line(report: &Report) -> String {
    text(report, &RenderOptions::default())
        .lines()
        .next()
        .unwrap()
        .to_owned()
}

fn counters(pairs: &[(&str, i64)]) -> Value {
    Value::Map(
        pairs
            .iter()
            .map(|(name, count)| ((*name).to_owned(), Value::Int(*count)))
            .collect::<Fields>(),
    )
}

fn file(path: &str, added: i64) -> Record {
    Record::new(RecordKind::Change)
        .with("path", Value::Path(path.to_owned()))
        .with("action", Value::Enum("create".to_owned()))
        .with("size_after", Value::Size(Size::from_bytes(3)))
        .with(
            "hash_after",
            Value::Text("sha256:7692c3ad3540bb803c020b3aee66cd88".to_owned()),
        )
        .with("added", Value::Int(added))
        .with("removed", Value::Int(0))
        .with("operations", Value::Int(1))
}

fn changes_report() -> Report {
    let header = Record::new(RecordKind::Effect)
        .with("status", Value::Enum("ok".to_owned()))
        .with("kind", Value::Text("session.changes".to_owned()))
        .with(
            "summary",
            counters(&[("files", 2), ("created", 2), ("modified", 0)]),
        )
        .with(
            "after",
            counters(&[("first_op", 22101), ("last_op", 22104)]),
        );
    let mut report = Report::new(ReportStatus::Ok, "session.changes");
    report.records = Some(RecordsPage {
        record_type: RecordKind::Effect,
        matched: Some(2),
        header: Some(header),
        rows: vec![file("/home/user/a.txt", 4), file("/home/user/b.txt", 5)],
    });
    report
}

#[test]
fn the_changes_of_a_session_are_counted_in_the_first_line_and_listed_without_hashes() {
    let report = changes_report();
    assert_eq!(
        first_line(&report),
        "OK session.changes \u{b7} 2 files \u{b7} 2 created \u{b7} +9 \u{2212}0 \u{b7} ops 22101\u{2013}22104"
    );
    let options = RenderOptions {
        base: Some("/home/user".to_owned()),
        ..RenderOptions::default()
    };
    let shown = text(&report, &options);
    assert!(!shown.contains("effect("), "{shown}");
    assert!(!shown.contains("sha256"), "{shown}");
    let header = shown.lines().nth(1).unwrap();
    assert_eq!(
        header.split_whitespace().collect::<Vec<_>>(),
        ["path", "action", "size", "added", "removed", "operations"]
    );
    assert!(
        shown.contains("a.txt") && shown.contains("b.txt"),
        "{shown}"
    );
    assert!(!shown.contains("/home/user"), "{shown}");
}

#[test]
fn the_differences_follow_the_table_as_one_block_of_hunks() {
    let mut report = changes_report();
    let rows = ["/home/user/a.txt", "/home/user/b.txt"].map(|path| {
        let mut change = Change::new(Path::new(path), ChangeAction::Modify);
        change.added = Some(1);
        change.removed = Some(1);
        change.operations = Some(1);
        change.diff = Some(vec![Hunk {
            path: Path::new(path),
            old_start: 1,
            old_len: 1,
            new_start: 1,
            new_len: 1,
            lines: vec!["-old".to_owned(), "+new".to_owned()],
            ..Hunk::default()
        }]);
        Record::from(change)
    });
    report.records.as_mut().unwrap().rows = rows.to_vec();
    let shown = text(&report, &RenderOptions::default());
    assert_eq!(shown.matches("diff (2 hunks)").count(), 1, "{shown}");
    assert!(shown.contains("/home/user/a.txt:1"), "{shown}");
    assert!(
        shown.contains("- old") && shown.contains("+ new"),
        "{shown}"
    );
    assert!(!shown.contains("hunk("), "{shown}");
}

#[test]
fn the_detailed_text_gives_eight_digits_of_the_hash() {
    let options = RenderOptions {
        verbosity: nurt_contracts::envelope::Verbosity::Detailed,
        ..RenderOptions::default()
    };
    let shown = text(&changes_report(), &options);
    assert!(shown.contains("hash_after"), "{shown}");
    assert!(shown.contains("7692c3ad"), "{shown}");
    assert!(!shown.contains("7692c3ad3"), "{shown}");
}

fn mark_report(state: Option<&str>, rows: usize) -> Report {
    let mut report = Report::new(ReportStatus::Ok, "session.mark");
    let rows = (0..rows)
        .map(|index| {
            let row = Record::new(RecordKind::Row)
                .with("name", Value::Text(format!("m{index}")))
                .with("op", Value::Int(7 + i64::try_from(index).unwrap()));
            match state {
                Some(state) => row.with("state", Value::Enum(state.to_owned())),
                None => row,
            }
        })
        .collect();
    report.records = Some(RecordsPage {
        record_type: RecordKind::Row,
        matched: None,
        header: None,
        rows,
    });
    report
}

#[test]
fn the_line_of_a_mark_names_the_mark_and_the_operation_it_follows() {
    assert_eq!(
        first_line(&mark_report(Some("set"), 1)),
        "OK session.mark \u{b7} m0 \u{b7} after op 7"
    );
    assert_eq!(
        first_line(&mark_report(Some("removed"), 1)),
        "OK session.mark \u{b7} m0 \u{b7} removed"
    );
    let listed = mark_report(None, 2);
    assert_eq!(first_line(&listed), "OK session.mark \u{b7} 2 marks");
    assert!(text(&listed, &RenderOptions::default()).contains("m1"));
    let told = text(&mark_report(Some("set"), 1), &RenderOptions::default());
    assert_eq!(told.lines().count(), 1, "{told}");
}

#[test]
fn the_line_of_journal_limits_names_the_limits_and_the_scope() {
    let mut report = Report::new(ReportStatus::Ok, "journal.limits");
    let row = Record::new(RecordKind::Row)
        .with("age", Value::Text("2h".to_owned()))
        .with("scope", Value::Enum("session".to_owned()))
        .with("expiring", Value::Int(0))
        .with("applied", Value::Bool(true));
    report.records = Some(RecordsPage {
        record_type: RecordKind::Row,
        matched: None,
        header: None,
        rows: vec![row.clone()],
    });
    assert_eq!(
        first_line(&report),
        "OK journal.limits \u{b7} age 2h \u{b7} scope session"
    );
    let row = row.with("expiring", Value::Int(3));
    report.records.as_mut().unwrap().rows = vec![row];
    assert_eq!(
        first_line(&report),
        "OK journal.limits \u{b7} age 2h \u{b7} scope session \u{b7} 3 entries expiring"
    );
    let shown = text(&report, &RenderOptions::default());
    assert_eq!(shown.lines().count(), 1, "{shown}");
}

#[test]
fn the_line_of_an_undo_gives_the_entry_and_the_call_that_brings_it_back() {
    let mut report = Report::new(ReportStatus::Ok, "undo");
    report.op = Some(9);
    assert_eq!(first_line(&report), "OK undo \u{b7} redo 9");
    report.irreversible.push(IrreversibleEntry {
        reason: Irreversible::Purged,
        path: None,
        raw_path: None,
        count: Some(1),
        detail: None,
    });
    let line = first_line(&report);
    assert!(!line.contains("redo"), "{line}");
    let mut redo = Report::new(ReportStatus::Ok, "redo");
    redo.op = Some(10);
    assert_eq!(first_line(&redo), "OK redo \u{b7} undo 10");
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
