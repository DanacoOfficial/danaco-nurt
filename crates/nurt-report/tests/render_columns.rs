// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-report::tests::render_columns
// Responsibility:   Columns of the tables of records in the text format: the default columns of test runs and the narrowing to the budget.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Columns of the tables of records in the text format: the default columns
//! of the list of test runs, and the narrowing of a table to the budget of a
//! response so that rows of data are never left out for the sake of columns.

// A failed unwrap, expectation or panic is how a test reports a failure.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use nurt_contracts::envelope::Verbosity;
use nurt_contracts::record::{
    Symbol, SymbolKind, SymbolSource, TestFramework, TestRun, TestRunStatus,
};
use nurt_contracts::report::{RecordsPage, Report, ReportStatus};
use nurt_contracts::value::{Duration, Instant, Path, Record, RecordKind, Value};
use nurt_report::{RenderOptions, render};

fn test_run(number: u64) -> Record {
    Record::from(TestRun {
        id: format!("run-{number}"),
        framework: TestFramework::default(),
        status: TestRunStatus::Passed,
        passed: 118,
        failed: 0,
        skipped: 2,
        errors: 0,
        duration: Duration::from_millis(14_200),
        command: vec![
            "cargo".to_owned(),
            "test".to_owned(),
            "--workspace".to_owned(),
        ],
        started: Instant::UNIX_EPOCH,
        cwd: Path::new("/home/user/project"),
        fingerprint: Some("sha256:0123456789abcdef0123456789abcdef".to_owned()),
        output_file: Some(Path::new("/home/user/.local/state/nurt/spool/run-1.txt")),
        exit_code: Some(0),
        ..TestRun::default()
    })
}

fn listing(rows: Vec<Record>, kind: RecordKind) -> Report {
    let mut report = Report::new(ReportStatus::Ok, "test.list");
    report.records = Some(RecordsPage {
        record_type: kind,
        matched: Some(rows.len() as u64),
        header: None,
        rows,
    });
    report
}

#[test]
fn the_list_of_test_runs_shows_the_columns_that_matter() {
    let report = listing(vec![test_run(2), test_run(1)], RecordKind::TestRun);
    let text = render(&report, &RenderOptions::default());
    let mut lines = text.lines();
    assert_eq!(
        lines.next(),
        Some("OK test.list \u{b7} matched 2 \u{b7} shown 2")
    );
    let header = lines.next().unwrap();
    let columns: Vec<&str> = header.split_whitespace().collect();
    assert_eq!(
        columns,
        [
            "id",
            "framework",
            "status",
            "passed",
            "failed",
            "skipped",
            "errors",
            "duration",
            "started"
        ]
    );
    assert!(lines.next().unwrap().starts_with("run-2"));
    assert!(lines.next().unwrap().starts_with("run-1"));
    assert!(!text.contains("fingerprint") && !text.contains("/home/user"));
}

#[test]
fn the_other_columns_of_a_test_run_stay_available_with_fields() {
    let report = listing(vec![test_run(1)], RecordKind::TestRun);
    let options = RenderOptions {
        fields: Some(vec!["id".to_owned(), "cwd".to_owned()]),
        ..RenderOptions::default()
    };
    let text = render(&report, &options);
    assert!(text.contains("/home/user/project"), "{text}");
}

fn symbol(name: &str, line: u64) -> Record {
    Record::from(Symbol {
        name: name.to_owned(),
        kind: SymbolKind::Function,
        path: Path::new("/srv/app/src/lib.rs"),
        line,
        column: 1,
        end_line: line + 3,
        language: "rust".to_owned(),
        source: SymbolSource::default(),
        etag: "sha256:0123456789abcdef0123456789abcdef".to_owned(),
        ..Symbol::default()
    })
}

#[test]
fn the_table_of_symbols_leaves_out_the_etag() {
    let report = listing(
        vec![symbol("alpha", 3), symbol("beta", 9)],
        RecordKind::Symbol,
    );
    let text = render(&report, &RenderOptions::default());
    assert!(text.contains("alpha") && text.contains("beta"), "{text}");
    assert!(
        !text.contains("etag") && !text.contains("sha256:"),
        "{text}"
    );
}

#[test]
fn the_etag_of_a_symbol_stays_available_with_fields_and_in_detail() {
    let report = listing(vec![symbol("alpha", 3)], RecordKind::Symbol);
    let named = RenderOptions {
        fields: Some(vec!["name".to_owned(), "etag".to_owned()]),
        ..RenderOptions::default()
    };
    assert!(render(&report, &named).contains("sha256:0123"));
    let detailed = RenderOptions {
        verbosity: Verbosity::Detailed,
        ..RenderOptions::default()
    };
    assert!(render(&report, &detailed).contains("sha256:0123"));
}

fn wide_row(number: usize) -> Record {
    let mut record = Record::new(RecordKind::Map);
    for column in 0..12 {
        record.set(
            &format!("column_{column}"),
            Value::Text(format!("row{number}-value-{column}-of-some-length")),
        );
    }
    record
}

#[test]
fn a_wide_table_is_narrowed_so_that_the_rows_fit_the_budget() {
    let rows: Vec<Record> = (1..=6).map(wide_row).collect();
    let report = listing(rows, RecordKind::Map);
    let options = RenderOptions {
        budget_chars: 700,
        ..RenderOptions::default()
    };
    let text = render(&report, &options);
    assert!(text.contains("row1-value-0"), "{text}");
    assert!(text.contains("row3-value-0"), "{text}");
    assert!(
        text.contains("columns left out for the budget: column_"),
        "{text}"
    );
    assert!(text.chars().count() <= 700, "{text}");
}

#[test]
fn a_table_is_not_narrowed_without_a_budget_or_when_the_fields_are_named() {
    let rows: Vec<Record> = (1..=2).map(wide_row).collect();
    let report = listing(rows, RecordKind::Map);
    let plain = render(&report, &RenderOptions::default());
    assert!(plain.contains("column_11"), "{plain}");
    assert!(!plain.contains("left out"), "{plain}");
    let named = RenderOptions {
        budget_chars: 700,
        fields: Some((0..12).map(|column| format!("column_{column}")).collect()),
        ..RenderOptions::default()
    };
    assert!(!render(&report, &named).contains("left out"));
}
