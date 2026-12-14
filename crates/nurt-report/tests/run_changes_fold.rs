// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-report/tests/run_changes_fold.rs
// Responsibility:   Folding of the changes of a run into one line per directory.
// Dependencies:     nurt_report, nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-11-30
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The text of a run reports the files below one directory in one line, and
//! the format `json` and the verbosity `detailed` keep the whole list.

// A failed unwrap, expectation or panic is how a test reports a failure.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use nurt_contracts::envelope::{OutputFormat, Verbosity};
use nurt_contracts::record::{Change, ChangeAction};
use nurt_contracts::report::{Report, ReportStatus};
use nurt_contracts::value::{Record, RecordKind, Size, Value};
use nurt_report::{FOLD_THRESHOLD, RenderOptions, render};

use common::options;

fn created(path: &str, bytes: u64) -> Change {
    let mut change = Change::new(path, ChangeAction::Create);
    change.size_after = Some(Size::from_bytes(bytes));
    change
}

/// A run of `git init` in `/home/user/repo`: 42 files below `.git` and one
/// file of the repository.
fn git_init() -> Report {
    let mut report = Report::new(ReportStatus::Ok, "run");
    report.exec = Some(
        Record::new(RecordKind::Exec)
            .with("cwd", Value::Path("/home/user/repo".to_owned()))
            .with("tracking", Value::from("scan"))
            .with(
                "watch",
                Value::List(vec![Value::Path("/home/user/repo".to_owned())]),
            ),
    );
    for index in 0..42 {
        report.changes.push(created(
            &format!("/home/user/repo/.git/objects/{index:02}/object"),
            100,
        ));
    }
    report.changes.push(created("/home/user/repo/notes.txt", 7));
    report
}

#[test]
fn the_text_reports_a_tool_directory_in_one_line() {
    let text = render(&git_init(), &options(OutputFormat::Text));
    assert!(text.contains(".git/ 42 files created"), "{text}");
    assert!(text.contains("4.1kib"), "{text}");
    assert!(text.contains("43 files"), "{text}");
    assert!(text.contains("+43"), "{text}");
    assert!(text.contains("/home/user/repo/notes.txt"), "{text}");
    assert!(!text.contains("objects/00/object"), "{text}");
}

#[test]
fn the_header_says_what_was_observed_and_not_who_changed_it() {
    let text = render(&git_init(), &options(OutputFormat::Text));
    assert!(
        text.contains("changes observed in /home/user/repo while the program ran (scan)"),
        "{text}"
    );
}

#[test]
fn the_changes_of_other_sessions_are_counted_in_one_line() {
    let mut report = git_init();
    report.changes.truncate(1);
    if let Some(exec) = report.exec.as_mut() {
        exec.set("other_sessions", Value::Int(11));
        exec.set("changes_scope", Value::from("shared"));
    }
    let text = render(&report, &options(OutputFormat::Text));
    assert!(
        text.contains("11 changes by other sessions not shown"),
        "{text}"
    );
    let none = {
        let mut report = git_init();
        report.changes.truncate(1);
        render(&report, &options(OutputFormat::Text))
    };
    assert!(!none.contains("by other sessions"), "{none}");
}

#[test]
fn the_detailed_view_lists_every_file() {
    let detailed = RenderOptions {
        verbosity: Verbosity::Detailed,
        limit: 100,
        ..options(OutputFormat::Text)
    };
    let text = render(&git_init(), &detailed);
    assert!(text.contains(".git/objects/00/object"), "{text}");
    assert!(text.contains(".git/objects/41/object"), "{text}");
    assert!(!text.contains(".git/ 42 files"), "{text}");
}

#[test]
fn the_json_record_keeps_every_change() {
    let json = render(&git_init(), &options(OutputFormat::Json));
    let report: Report = serde_json::from_str(&json).unwrap();
    assert_eq!(report.changes.len(), 43);
}

#[test]
fn a_few_files_below_a_plain_directory_stay_listed() {
    let mut report = git_init();
    report.changes.clear();
    for index in 0..FOLD_THRESHOLD - 1 {
        report
            .changes
            .push(created(&format!("/home/user/repo/src/f{index}.rs"), 1));
    }
    let text = render(&report, &options(OutputFormat::Text));
    assert!(text.contains("/home/user/repo/src/f0.rs"), "{text}");
    assert!(!text.contains("src/ "), "{text}");
}

#[test]
fn a_plain_directory_is_folded_from_the_threshold_on() {
    let mut report = git_init();
    report.changes.clear();
    for index in 0..FOLD_THRESHOLD {
        report
            .changes
            .push(created(&format!("/home/user/repo/src/f{index}.rs"), 1));
    }
    let text = render(&report, &options(OutputFormat::Text));
    assert!(
        text.contains(&format!("src/ {FOLD_THRESHOLD} files created")),
        "{text}"
    );
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
