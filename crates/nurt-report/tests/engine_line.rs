// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-report/tests/engine_line.rs
// Responsibility:   The engine named in the first line of a rename.
// Dependencies:     nurt_contracts, nurt_report
// Author:           Danaco Official
// Version:          0.1.10, 2026-11-30
// License:          see the LICENSE file or https://www.danaco-group.pl

// A failed unwrap, expectation or panic is how a test reports a failure.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! The first line of the result of `code.rename` names the engine that made
//! the edits: `lsp`, `syntax`, or both with their counts.

use nurt_contracts::report::{Report, ReportStatus, Summary, Targets};
use nurt_report::{RenderOptions, render};

fn rename(lsp: Option<u64>, syntax: Option<u64>) -> Report {
    let mut report = Report::new(ReportStatus::Ok, "code.rename");
    report.op = Some(5);
    report.targets = Some(Targets {
        count: 3,
        files: Some(3),
        ..Targets::default()
    });
    report.summary = Some(Summary {
        files_modified: Some(3),
        replacements: Some(7),
        lsp_edits: lsp,
        syntax_edits: syntax,
        ..Summary::default()
    });
    report
}

fn first_line(report: &Report) -> String {
    render(report, &RenderOptions::default())
        .lines()
        .next()
        .unwrap()
        .to_owned()
}

#[test]
fn names_the_language_server_engine() {
    assert_eq!(
        first_line(&rename(Some(7), None)),
        "OK code.rename \u{b7} 7 repl \u{b7} 3 files \u{b7} engine lsp \u{b7} undo 5"
    );
}

#[test]
fn names_the_syntax_engine() {
    assert_eq!(
        first_line(&rename(None, Some(7))),
        "OK code.rename \u{b7} 7 repl \u{b7} 3 files \u{b7} engine syntax \u{b7} undo 5"
    );
}

#[test]
fn names_both_engines_with_their_counts() {
    assert_eq!(
        first_line(&rename(Some(4), Some(3))),
        "OK code.rename \u{b7} 7 repl \u{b7} 3 files \u{b7} engine lsp 4 + syntax 3 \u{b7} undo 5"
    );
}

#[test]
fn a_report_without_engine_counters_names_no_engine() {
    assert!(!first_line(&rename(None, None)).contains("engine"));
}

#[test]
fn engine_counters_stay_out_of_the_json_when_absent() {
    let json = serde_json::to_string(&rename(None, None)).unwrap();
    assert!(!json.contains("lsp_edits") && !json.contains("syntax_edits"));
    let json = serde_json::to_string(&rename(Some(7), None)).unwrap();
    assert!(json.contains("\"lsp_edits\":7") && !json.contains("syntax_edits"));
}
