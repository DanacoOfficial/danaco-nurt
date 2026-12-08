// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-report/src/shape_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (shape_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use nurt_contracts::record::{Change, ChangeAction, Hunk};
use nurt_contracts::report::{ReportStatus, Targets, Timing};
use nurt_contracts::value::RecordKind;

use super::*;

fn report_with_changes(count: usize) -> Report {
    let mut report = Report::new(ReportStatus::Ok, "replace");
    report.targets = Some(Targets {
        count: count as u64,
        listed: Some(count as u64),
        ..Targets::default()
    });
    for index in 0..count {
        report.changes.push(Change::new(
            format!("/srv/app/f{index}.txt").as_str(),
            ChangeAction::Modify,
        ));
    }
    report.timing = Some(Timing {
        parse_ms: Some(1),
        ..Timing::default()
    });
    report
}

fn hunk(lines: usize) -> Hunk {
    Hunk {
        path: "/srv/app/a.go".into(),
        lines: vec!["+x".to_owned(); lines],
        ..Hunk::default()
    }
}

fn options(verbosity: Verbosity) -> RenderOptions {
    RenderOptions {
        verbosity,
        ..RenderOptions::default()
    }
}

#[test]
fn quiet_removes_changes_diff_bulk_and_timing() {
    let mut report = report_with_changes(3);
    report.diff.push(hunk(2));
    let shaped = shape(&report, &options(Verbosity::Quiet));
    assert!(shaped.report.changes.is_empty());
    assert!(shaped.report.diff.is_empty());
    assert!(shaped.report.timing.is_none());
    assert_eq!(shaped.omitted.changes, 3);
    assert_eq!(shaped.omitted.hunks, 1);
    assert_eq!(shaped.report.targets.and_then(|t| t.listed), Some(0));
    assert!(shaped.report.validate().is_ok());
}

#[test]
fn normal_limits_changes_and_drops_timing() {
    let report = report_with_changes(5);
    let mut options = options(Verbosity::Normal);
    options.limit = 2;
    let shaped = shape(&report, &options);
    assert_eq!(shaped.report.changes.len(), 2);
    assert_eq!(shaped.omitted.changes, 3);
    assert!(shaped.report.timing.is_none());
    assert_eq!(shaped.report.targets.and_then(|t| t.listed), Some(2));
    assert!(shaped.report.validate().is_ok());
}

#[test]
fn detailed_keeps_timing_and_all_hunks() {
    let mut report = report_with_changes(1);
    report.diff = vec![hunk(1); 30];
    let shaped = shape(&report, &options(Verbosity::Detailed));
    assert!(shaped.report.timing.is_some());
    assert_eq!(shaped.report.diff.len(), 30);
    assert_eq!(shaped.omitted.hunks, 0);
}

#[test]
fn normal_limits_hunks_by_count() {
    let mut report = report_with_changes(1);
    report.diff = vec![hunk(1); 30];
    let shaped = shape(&report, &options(Verbosity::Normal));
    assert_eq!(shaped.report.diff.len(), 20);
    assert_eq!(shaped.omitted.hunks, 10);
}

#[test]
fn normal_limits_hunks_by_lines() {
    let mut report = report_with_changes(1);
    report.diff = vec![hunk(60), hunk(60), hunk(60), hunk(60)];
    let shaped = shape(&report, &options(Verbosity::Normal));
    assert_eq!(shaped.report.diff.len(), 3);
    assert_eq!(shaped.omitted.hunks, 1);
}

#[test]
fn diff_modes_other_than_unified_remove_differences() {
    let mut report = report_with_changes(1);
    report.diff = vec![hunk(1)];
    for mode in [DiffMode::None, DiffMode::Stat] {
        let options = RenderOptions {
            diff: mode,
            ..RenderOptions::default()
        };
        assert!(shape(&report, &options).report.diff.is_empty());
    }
}

fn entry(path: &str, name: &str, note: &str) -> Record {
    Record::new(RecordKind::Entry)
        .with("path", Value::Path(path.to_owned()))
        .with("name", Value::Text(name.to_owned()))
        .with("note", Value::Text(note.to_owned()))
}

fn read_report(rows: Vec<Record>) -> Report {
    let mut report = Report::new(ReportStatus::Ok, "find");
    report.records = Some(RecordsPage {
        record_type: RecordKind::Entry,
        matched: Some(rows.len() as u64),
        header: None,
        rows,
    });
    report
}

#[test]
fn limits_rows_of_a_read() {
    let report = read_report(vec![
        entry("/a", "a", ""),
        entry("/b", "b", ""),
        entry("/c", "c", ""),
    ]);
    let options = RenderOptions {
        limit: 2,
        ..RenderOptions::default()
    };
    let shaped = shape(&report, &options);
    assert_eq!(shaped.report.records.map(|page| page.rows.len()), Some(2));
    assert_eq!(shaped.omitted.rows, 1);
}

#[test]
fn keeps_only_selected_fields_in_the_given_order() {
    let report = read_report(vec![entry("/a", "a", "x")]);
    let options = RenderOptions {
        fields: Some(vec![
            "name".to_owned(),
            "path".to_owned(),
            "missing".to_owned(),
        ]),
        ..RenderOptions::default()
    };
    let shaped = shape(&report, &options);
    let row = &shaped.report.records.unwrap().rows[0];
    assert_eq!(row.field_names().collect::<Vec<_>>(), ["name", "path"]);
}

#[test]
fn shortens_long_texts_and_marks_the_record() {
    let report = read_report(vec![entry("/a", "a", "0123456789"), entry("/b", "b", "01")]);
    let options = RenderOptions {
        max_chars: 4,
        ..RenderOptions::default()
    };
    let rows = shape(&report, &options).report.records.unwrap().rows;
    assert_eq!(rows[0].get("note"), Some(&Value::Text("0123".to_owned())));
    assert_eq!(rows[0].get("truncated"), Some(&Value::Bool(true)));
    assert_eq!(rows[1].get("note"), Some(&Value::Text("01".to_owned())));
    assert_eq!(rows[1].get("truncated"), None);
}

#[test]
fn shortens_by_characters_not_bytes() {
    let report = read_report(vec![entry("/a", "a\u{e9}b\u{e9}", "")]);
    let options = RenderOptions {
        max_chars: 3,
        ..RenderOptions::default()
    };
    let rows = shape(&report, &options).report.records.unwrap().rows;
    assert_eq!(
        rows[0].get("name"),
        Some(&Value::Text("a\u{e9}b".to_owned()))
    );
}

#[test]
fn shortens_texts_nested_in_lists_maps_and_records_of_a_read() {
    let mut inner = Record::new(RecordKind::Entry);
    inner.set("note", Value::Text("abcdef".to_owned()));
    let mut map = Fields::new();
    map.insert("k".to_owned(), Value::Text("abcdef".to_owned()));
    let mut row = Record::new(RecordKind::Entry);
    row.set("list", Value::List(vec![Value::Text("abcdef".to_owned())]));
    row.set("map", Value::Map(map));
    row.set("inner", Value::Record(inner));
    let report = read_report(vec![row]);
    let options = RenderOptions {
        max_chars: 2,
        ..RenderOptions::default()
    };
    let page = shape(&report, &options).report.records.unwrap();
    let row = &page.rows[0];
    assert_eq!(
        row.get("list"),
        Some(&Value::List(vec![Value::Text("ab".to_owned())]))
    );
    assert_eq!(row.get("truncated"), Some(&Value::Bool(true)));
    let Some(Value::Record(inner)) = row.get("inner") else {
        panic!("inner record missing");
    };
    assert_eq!(inner.get("truncated"), Some(&Value::Bool(true)));
}

#[test]
fn marks_the_holder_of_a_nested_record_that_was_already_marked() {
    let mut inner = Record::new(RecordKind::Entry);
    inner.set("note", Value::Text("abcdef".to_owned()));
    inner.set("truncated", Value::Bool(true));
    let mut row = Record::new(RecordKind::Entry);
    row.set("inner", Value::Record(inner));
    let report = read_report(vec![row]);
    let options = RenderOptions {
        max_chars: 2,
        ..RenderOptions::default()
    };
    let page = shape(&report, &options).report.records.unwrap();
    assert_eq!(page.rows[0].get("truncated"), Some(&Value::Bool(true)));
}

#[test]
fn keeps_the_diagnostic_records_unshortened() {
    let long = "0123456789abcdef".to_owned();
    let mut report = Report::new(ReportStatus::Ok, "run");
    report.exec = Some(Record::new(RecordKind::Exec).with("stdout", Value::Text(long.clone())));
    let options = RenderOptions {
        max_chars: 4,
        ..RenderOptions::default()
    };
    let exec = shape(&report, &options).report.exec.unwrap();
    assert_eq!(exec.get("stdout"), Some(&Value::Text(long)));
    assert_eq!(exec.get("truncated"), None);
}

#[test]
fn keeps_texts_that_fit_and_unlimited_texts_unchanged() {
    let report = read_report(vec![entry("/a", "abcd", "xy")]);
    for max_chars in [0, 4] {
        let options = RenderOptions {
            max_chars,
            ..RenderOptions::default()
        };
        let rows = shape(&report, &options).report.records.unwrap().rows;
        assert_eq!(rows[0].get("name"), Some(&Value::Text("abcd".to_owned())));
        assert_eq!(rows[0].get("truncated"), None);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
