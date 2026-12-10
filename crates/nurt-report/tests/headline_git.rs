// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-report/tests/headline_git.rs
// Responsibility:   First line of the result of a repository operation and of a review.
// Dependencies:     nurt_contracts, nurt_report
// Author:           Danaco Official
// Version:          0.1.10, 2026-11-30
// License:          see the LICENSE file or https://www.danaco-group.pl

//! First line of the result of a repository operation and of a review: a
//! merge that stops with conflicts is a decision, a completed merge names its
//! commit, and a review states the number of its findings.

// Tests stop at the first unexpected value by unwrapping or panicking.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use nurt_contracts::envelope::{OutputFormat, Verbosity};
use nurt_contracts::error::{Error, ErrorCode};
use nurt_contracts::report::{Report, ReportStatus};
use nurt_contracts::value::{Record, RecordKind, Value};
use nurt_report::{RenderOptions, render};

const REPO: &str = "/home/user/repo";
const BEFORE: &str = "1111111aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const AFTER: &str = "2222222bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

fn first_line(report: &Report, format: OutputFormat) -> String {
    let options = RenderOptions {
        format,
        ..RenderOptions::default()
    };
    render(report, &options).lines().next().unwrap().to_owned()
}

fn text(report: &Report) -> String {
    first_line(report, OutputFormat::Text)
}

fn conflict_error(applied: bool) -> Error {
    Error::new(
        ErrorCode::GitConflict,
        "automatic merge failed with conflicts in 2 path(s)",
    )
    .with_problem("conflicts")
    .with_effect_applied(applied)
    .with_sample("a.txt (2 hunks)")
    .with_sample("b.txt (1 hunk)")
    .with_fix(format!("git.resolve \"{REPO}\" action: list"))
    .with_fix(format!(
        "git.stage \"{REPO}\" action: add paths: [\"a.txt\"]"
    ))
}

fn git_record(state: &str, before: Option<&str>, after: Option<&str>) -> Record {
    let mut record = Record::new(RecordKind::GitEffect)
        .with("repo", Value::Path(REPO.to_owned()))
        .with("state", Value::Enum(state.to_owned()));
    if let Some(before) = before {
        record = record.with("head_before", Value::Text(before.to_owned()));
    }
    if let Some(after) = after {
        record = record.with("head_after", Value::Text(after.to_owned()));
    }
    record
}

fn finding(severity: &str, path: &str) -> Record {
    Record::new(RecordKind::Finding)
        .with("path", Value::Path(path.to_owned()))
        .with("severity", Value::Enum(severity.to_owned()))
        .with("message", Value::Text("message".to_owned()))
}

fn review(rows: Vec<Record>) -> Report {
    let mut report = Report::new(ReportStatus::Ok, "git.review");
    let matched = rows.len() as u64;
    report.records = Some(nurt_contracts::report::RecordsPage {
        record_type: RecordKind::Finding,
        matched: Some(matched),
        header: None,
        rows,
    });
    report
}

#[test]
fn a_merge_that_stops_with_conflicts_is_a_decision_with_the_next_call() {
    let mut report = Report::new(ReportStatus::Failed, "git.merge");
    report.error = Some(conflict_error(true));
    assert_eq!(
        text(&report),
        format!(
            "DECISION git.merge \u{b7} E_GIT_CONFLICT \u{b7} 2 conflicts \u{b7} next: git.resolve \"{REPO}\" action: list"
        )
    );
    assert_eq!(
        first_line(&report, OutputFormat::Compact).split(' ').next(),
        Some("DECISION")
    );
}

#[test]
fn a_refusal_to_start_with_conflicts_stays_an_error() {
    let mut report = Report::new(ReportStatus::Failed, "git.merge");
    report.error = Some(conflict_error(false));
    assert!(
        text(&report).starts_with("ERROR git.merge"),
        "{}",
        text(&report)
    );
}

#[test]
fn the_conflicts_are_one_list_of_files_with_their_hunks() {
    let mut report = Report::new(ReportStatus::Failed, "git.merge");
    report.error = Some(conflict_error(true));
    let options = RenderOptions {
        format: OutputFormat::Text,
        verbosity: Verbosity::Normal,
        ..RenderOptions::default()
    };
    let body = render(&report, &options);
    assert!(body.contains("sample (2) a.txt (2 hunks)"), "{body}");
    assert!(!body.contains("detail conflicts"), "{body}");
}

#[test]
fn a_completed_merge_names_the_commit_that_it_made() {
    let mut report = Report::new(ReportStatus::Ok, "git.merge");
    report.git = Some(git_record("completed", Some(BEFORE), Some(AFTER)));
    assert_eq!(text(&report), "OK git.merge \u{b7} merged 2222222");
}

#[test]
fn a_completed_rebase_names_the_commit() {
    let mut report = Report::new(ReportStatus::Ok, "git.rebase");
    report.git = Some(git_record("completed", Some(BEFORE), Some(AFTER)));
    assert_eq!(text(&report), "OK git.rebase \u{b7} rebased 2222222");
}

#[test]
fn a_commit_keeps_its_identifier_and_subject_when_the_report_also_has_a_git_record() {
    let mut report = Report::new(ReportStatus::Ok, "git.commit");
    report.git = Some(git_record("completed", None, Some(AFTER)));
    let commit = Record::new(RecordKind::Commit)
        .with("short_id", Value::Text("2222222".to_owned()))
        .with("subject", Value::Text("add g".to_owned()));
    report.records = Some(nurt_contracts::report::RecordsPage {
        record_type: RecordKind::Commit,
        matched: Some(1),
        header: None,
        rows: vec![commit],
    });
    assert_eq!(text(&report), "OK git.commit \u{b7} 2222222 \"add g\"");
}

#[test]
fn a_merge_that_moved_the_head_never_says_nothing_matched() {
    let mut report = Report::new(ReportStatus::Ok, "git.merge");
    report.git = Some(git_record("completed", Some(BEFORE), Some(AFTER)));
    report.targets = Some(nurt_contracts::report::Targets {
        count: 0,
        files: None,
        directories: None,
        ..Default::default()
    });
    assert!(
        !text(&report).contains("nothing matched"),
        "{}",
        text(&report)
    );
}

#[test]
fn another_repository_operation_shows_the_move_of_the_head() {
    let mut report = Report::new(ReportStatus::Ok, "git.switch");
    report.git = Some(git_record("completed", Some(BEFORE), Some(AFTER)));
    assert_eq!(
        text(&report),
        "OK git.switch \u{b7} 1111111 \u{2192} 2222222"
    );
}

#[test]
fn the_record_of_a_repository_is_for_the_detailed_verbosity() {
    let mut report = Report::new(ReportStatus::Ok, "git.merge");
    report.git = Some(git_record("completed", Some(BEFORE), Some(AFTER)));
    let quiet = render(&report, &RenderOptions::default());
    assert!(!quiet.contains("\ngit "), "{quiet}");
    let detailed = render(
        &report,
        &RenderOptions {
            verbosity: Verbosity::Detailed,
            ..RenderOptions::default()
        },
    );
    assert!(detailed.contains("\ngit "), "{detailed}");
}

#[test]
fn a_review_with_errors_states_the_number_of_its_findings() {
    let report = review(vec![
        finding("error", "/home/user/repo/a.txt"),
        finding("error", "/home/user/repo/a.txt"),
        finding("warning", "/home/user/repo/b.txt"),
    ]);
    assert_eq!(
        text(&report),
        "ERROR git.review \u{b7} 2 errors \u{b7} 1 warning"
    );
}

#[test]
fn a_review_without_errors_is_ok_and_counts_what_it_found() {
    let report = review(vec![finding("warning", "/home/user/repo/a.txt")]);
    assert_eq!(
        text(&report),
        "OK git.review \u{b7} 0 errors \u{b7} 1 warning"
    );
    let clean = review(Vec::new());
    assert_eq!(text(&clean), "OK git.review \u{b7} no findings");
}
