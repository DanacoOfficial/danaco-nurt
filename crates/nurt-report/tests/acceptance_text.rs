// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-report/tests/acceptance_text.rs
// Responsibility:   The text of results that the acceptance test found wanting: jobs, runs, tests, decisions, findings and tables.
// Dependencies:     nurt_contracts, nurt_report, serde_json
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The text of a finished job, a cut run, a timeout, a failed test, a request
//! for an approval, the findings of a review, a commit and the tables of jobs,
//! processes and rows with cells.

// A failed unwrap, expectation or panic is how a test reports a failure.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use nurt_contracts::envelope::{OutputFormat, Verbosity};
use nurt_contracts::error::{Error, ErrorCode};
use nurt_contracts::report::{
    DefaultedParam, Irreversible, IrreversibleEntry, Notable, NotableEntry, RecordsPage, Report,
    ReportStatus, Severity, Targets,
};
use nurt_contracts::value::{Fields, Record, RecordKind, Value};
use nurt_report::{RenderOptions, render};
use serde_json::json;

const BASE: &str = "/home/user/project";

fn options(verbosity: Verbosity) -> RenderOptions {
    RenderOptions {
        verbosity,
        format: OutputFormat::Text,
        base: Some(BASE.to_owned()),
        ..RenderOptions::default()
    }
}

fn text(report: &Report, verbosity: Verbosity) -> String {
    render(report, &options(verbosity))
}

fn text_of(value: &str) -> Value {
    Value::Text(value.to_owned())
}

fn failed(kind: &str, error: Error) -> Report {
    let mut report = Report::new(ReportStatus::Failed, kind);
    report.error = Some(error);
    report
}

fn page(record_type: RecordKind, rows: Vec<Record>) -> RecordsPage {
    RecordsPage {
        record_type,
        matched: Some(rows.len() as u64),
        header: None,
        rows,
    }
}

fn job(id: &str, stdout: &str, lines: i64) -> Record {
    Record::new(RecordKind::Job)
        .with("id", text_of(id))
        .with("state", text_of("exited"))
        .with("pid", Value::Int(4242))
        .with(
            "command",
            Value::List(vec![text_of("bash"), text_of("-c"), text_of("seq 1 50")]),
        )
        .with("cwd", Value::Path(BASE.to_owned()))
        .with("exit_code", Value::Int(0))
        .with("stdout", text_of(stdout))
        .with("stdout_lines", Value::Int(lines))
        .with(
            "stdout_file",
            Value::Path("/spool/j6-stdout.txt".to_owned()),
        )
        .with("output_cursor", text_of("c_1.141.50.0.0"))
}

fn job_report(row: Record) -> Report {
    let mut report = Report::new(ReportStatus::Ok, "jobs");
    report.records = Some(page(RecordKind::Job, vec![row]));
    report
}

#[test]
fn a_finished_job_shows_its_output_and_not_its_metadata() {
    let shown = text(
        &job_report(job("j4", "step1\nstep2\ndone\n", 3)),
        Verbosity::Normal,
    );
    assert_eq!(
        shown.lines().collect::<Vec<_>>(),
        [
            "OK jobs \u{b7} job j4 \u{b7} exit_code 0",
            "  step1",
            "  step2",
            "  done"
        ],
        "{shown}"
    );
}

#[test]
fn a_cut_output_names_the_file_with_all_of_it_and_no_page_after_the_end() {
    let shown = text(
        &job_report(job("j6", "46\n47\n48\n49\n50\n", 50)),
        Verbosity::Normal,
    );
    assert!(
        shown.contains("  stdout last 5 of 50 lines (full: /spool/j6-stdout.txt)"),
        "{shown}"
    );
    assert!(!shown.contains("next page"), "{shown}");
}

#[test]
fn the_detailed_job_keeps_its_table() {
    let shown = text(&job_report(job("j4", "step1\n", 1)), Verbosity::Detailed);
    assert!(shown.contains("stdout_file"), "{shown}");
}

fn timeout() -> Report {
    let error = Error::new(
        ErrorCode::Timeout,
        "the program reached its time limit of 1s",
    )
    .with_detail("reason", json!("timeout"))
    .with_detail("command", json!(["sleep", "6"]))
    .with_detail("pid", json!(4242))
    .with_detail("exit_code", json!(-1))
    .with_detail("stdout_lines", json!(0));
    failed("run", error)
}

#[test]
fn a_timeout_leaves_out_the_fields_of_the_run() {
    let shown = text(&timeout(), Verbosity::Normal);
    assert_eq!(shown.lines().count(), 1, "{shown}");
    let detailed = text(&timeout(), Verbosity::Detailed);
    assert!(detailed.contains("detail pid 4242"), "{detailed}");
}

fn result(status: &str, name: &str, message: &str) -> Record {
    Record::new(RecordKind::TestResult)
        .with("id", text_of(name))
        .with("name", text_of(name))
        .with("status", text_of(status))
        .with("message", text_of(message))
}

fn test_report(status: &str, failed: i64, errors: i64, rows: Vec<Record>) -> Report {
    let header = Record::new(RecordKind::TestRun)
        .with("id", text_of("run-1"))
        .with("status", text_of(status))
        .with("passed", Value::Int(0))
        .with("failed", Value::Int(failed))
        .with("skipped", Value::Int(0))
        .with("errors", Value::Int(errors));
    let mut report = Report::new(ReportStatus::Ok, "test.run");
    report.records = Some(RecordsPage {
        record_type: RecordKind::TestRun,
        matched: Some(rows.len() as u64),
        header: Some(header),
        rows,
    });
    report
}

#[test]
fn a_failed_test_names_the_place_and_the_assertion() {
    let message = "thread 'tests::bad_one' (7) panicked at src/lib.rs:8:9:\nassertion `left == right` failed: total broke\n  left: 2\n right: 3\nnote: run with `RUST_BACKTRACE=1`";
    let report = test_report(
        "failed",
        1,
        0,
        vec![result("failed", "tests::bad_one", message)],
    );
    let shown = text(&report, Verbosity::Normal);
    let lines: Vec<&str> = shown.lines().collect();
    assert_eq!(
        lines[1], "src/lib.rs:8:9 tests::bad_one: assertion `left == right` failed: total broke",
        "{shown}"
    );
    assert_eq!(lines[2], "    left: 2", "{shown}");
    assert!(!shown.contains("test_run("), "{shown}");
}

#[test]
fn reading_a_failed_run_with_test_show_is_not_an_error() {
    let mut report = test_report(
        "failed",
        1,
        0,
        vec![result("failed", "tests::bad_one", "assertion failed")],
    );
    report.kind = "test.show".to_owned();
    let shown = text(&report, Verbosity::Normal);
    assert!(shown.starts_with("OK test.show"), "{shown}");
    let ran = test_report("failed", 1, 0, Vec::new());
    assert!(text(&ran, Verbosity::Normal).starts_with("ERROR test.run"));
}

#[test]
fn a_build_that_failed_names_the_place_the_code_and_the_text_of_the_error() {
    let message = "   Compiling proj2 v0.1.0 (/x/proj2)\nerror[E0308]: mismatched types\n --> src/lib.rs:1:38\n  |\nerror: could not compile `proj2`";
    let report = test_report("error", 0, 1, vec![result("error", "(run)", message)]);
    let shown = text(&report, Verbosity::Normal);
    assert_eq!(
        shown.lines().nth(1),
        Some("src/lib.rs:1:38 E0308 mismatched types"),
        "{shown}"
    );
    assert_eq!(shown.lines().count(), 2, "{shown}");
}

fn approval(code: ErrorCode, details: serde_json::Value) -> Report {
    let mut error = Error::new(code, "`git.push` needs approval");
    for (name, value) in details.as_object().unwrap() {
        error = error.with_detail(name, value.clone());
    }
    let mut report = failed("git.push", error);
    report.status = ReportStatus::Planned;
    report
}

#[test]
fn a_request_for_an_approval_says_why_and_how_to_give_it_in_one_line() {
    let report = approval(
        ErrorCode::ApprovalRequired,
        json!({
            "reason": "critical command `git.push`",
            "targets": 0,
            "approve": {"option": {"approve": true}},
            "zone": "approval",
            "outside": 0
        }),
    );
    let shown = text(&report, Verbosity::Normal);
    assert_eq!(
        shown.lines().collect::<Vec<_>>(),
        [
            "DECISION git.push \u{b7} E_APPROVAL_REQUIRED \u{b7} critical command `git.push` \u{b7} next: approve: true"
        ],
        "{shown}"
    );
    let detailed = text(&report, Verbosity::Detailed);
    assert!(detailed.contains("detail zone approval"), "{detailed}");
}

#[test]
fn a_confirmation_lists_the_files_relative_to_the_base() {
    let mut error = Error::new(ErrorCode::Confirm, "`erase` would remove 1 files")
        .with_detail("files", json!(1))
        .with_detail("bytes", json!(14))
        .with_detail("token", json!("fca3e83b"))
        .with_sample(format!("{BASE}/a.txt"));
    error = error.with_problem("confirmation_required");
    let report = failed("erase", error);
    let shown = text(&report, Verbosity::Normal);
    assert_eq!(
        shown.lines().collect::<Vec<_>>(),
        [
            "DECISION erase \u{b7} E_CONFIRM \u{b7} 1 file \u{b7} 14b \u{b7} confirm: \"fca3e83b\"",
            "  sample (1) a.txt"
        ],
        "{shown}"
    );
}

#[test]
fn an_effect_that_cannot_be_undone_has_no_undo_in_the_first_line() {
    let mut report = Report::new(ReportStatus::Ok, "stop");
    report.op = Some(8);
    report.targets = Some(Targets {
        count: 1,
        ..Targets::default()
    });
    report
        .irreversible
        .push(IrreversibleEntry::new(Irreversible::ProcessStopped));
    let shown = text(&report, Verbosity::Normal);
    assert!(!shown.lines().next().unwrap().contains("undo"), "{shown}");
    report.irreversible.clear();
    let shown = text(&report, Verbosity::Normal);
    assert!(shown.lines().next().unwrap().contains("undo 8"), "{shown}");
}

#[test]
fn a_missing_entry_of_info_shows_only_its_path_and_exists() {
    let present = Record::new(RecordKind::Entry)
        .with("path", Value::Path(format!("{BASE}/notes.txt")))
        .with("name", text_of("notes.txt"))
        .with("type", Value::Enum("file".to_owned()))
        .with("exists", Value::Bool(true))
        .with("size", Value::Int(12))
        .with("modified", Value::Text("2026-11-21T09:12:00Z".to_owned()));
    let missing = Record::new(RecordKind::Entry)
        .with("path", Value::Path(format!("{BASE}/gone.txt")))
        .with("name", text_of("gone.txt"))
        .with("exists", Value::Bool(false));
    let mut report = Report::new(ReportStatus::Ok, "info");
    report.records = Some(page(RecordKind::Entry, vec![present, missing]));
    let shown = text(&report, Verbosity::Normal);
    let row = shown
        .lines()
        .find(|line| line.contains("gone.txt"))
        .unwrap_or_default();
    for absent in ["1970", "file", "0b"] {
        assert!(!row.contains(absent), "{absent}: {shown}");
    }
    assert!(row.contains("false"), "{shown}");
}

fn lost_content(name: &str) -> IrreversibleEntry {
    IrreversibleEntry {
        path: Some(format!("{BASE}/{name}")),
        detail: Some(format!(
            "The operation changed {BASE}/{name} without any possibility of undo: \
             the previous content was not preserved because the program changed it."
        )),
        ..IrreversibleEntry::new(Irreversible::PreviousContentNotKept)
    }
}

#[test]
fn many_files_without_kept_content_are_one_line_with_their_number() {
    let mut report = Report::new(ReportStatus::Ok, "run");
    report.irreversible = ["a.txt", "b.txt", "c.txt"].map(lost_content).to_vec();
    let shown = text(&report, Verbosity::Normal);
    let lines: Vec<&str> = shown
        .lines()
        .filter(|line| line.starts_with("irreversible"))
        .collect();
    assert_eq!(
        lines,
        ["irreversible  previous_content_not_kept  3 files  (first: a.txt)"],
        "{shown}"
    );
    assert!(!shown.contains("without any possibility"), "{shown}");
    let detailed = text(&report, Verbosity::Detailed);
    assert!(
        detailed.contains("without any possibility of undo"),
        "{detailed}"
    );
    assert_eq!(
        detailed.matches("without any possibility of undo").count(),
        3,
        "{detailed}"
    );
}

#[test]
fn a_total_and_the_named_files_of_one_reason_are_one_line() {
    let mut report = Report::new(ReportStatus::Ok, "erase");
    let mut entries = vec![IrreversibleEntry {
        count: Some(2),
        detail: Some("`erase` removes 2 files permanently".to_owned()),
        ..IrreversibleEntry::new(Irreversible::PreviousContentNotKept)
    }];
    entries.extend(["a.txt", "b.txt"].map(lost_content));
    report.irreversible = entries;
    let shown = text(&report, Verbosity::Normal);
    assert_eq!(
        shown
            .lines()
            .filter(|line| line.starts_with("irreversible"))
            .count(),
        1,
        "{shown}"
    );
    assert!(shown.contains("2 files"), "{shown}");
}

#[test]
fn an_effect_without_a_target_keeps_its_short_description() {
    let mut report = Report::new(ReportStatus::Ok, "stop");
    report.irreversible = vec![IrreversibleEntry {
        detail: Some("process 42".to_owned()),
        ..IrreversibleEntry::new(Irreversible::ProcessStopped)
    }];
    let shown = text(&report, Verbosity::Normal);
    assert!(
        shown.contains("irreversible  process_stopped  (process 42)"),
        "{shown}"
    );
}

fn finding(severity: &str, rule: &str) -> Record {
    Record::new(RecordKind::Finding)
        .with("path", Value::Path(format!("{BASE}/s.txt")))
        .with("kind", text_of("secrets"))
        .with("severity", text_of(severity))
        .with("message", text_of("a secret is in an added line"))
        .with("line", Value::Int(1))
        .with("rule", text_of(rule))
        .with("hunk", text_of("s.txt#1:690c6d"))
        .with("target", text_of("file"))
}

#[test]
fn findings_of_the_severity_error_make_the_review_an_error_with_counts() {
    let mut report = Report::new(ReportStatus::Ok, "git.review");
    report.records = Some(page(
        RecordKind::Finding,
        vec![
            finding("error", "aws_access_key_id"),
            finding("warning", "secret_assignment"),
            finding("error", "conflict_markers"),
        ],
    ));
    let shown = text(&report, Verbosity::Normal);
    let lines: Vec<&str> = shown.lines().collect();
    assert_eq!(
        lines[0], "ERROR git.review \u{b7} 2 errors \u{b7} 1 warning",
        "{shown}"
    );
    assert!(lines[1].starts_with("path"), "{shown}");
    assert!(!shown.contains("hunk"), "{shown}");
    let clean = Report::new(ReportStatus::Ok, "git.review");
    assert!(
        text(&clean, Verbosity::Normal).starts_with("OK git.review"),
        "a review without findings is not an error"
    );
}

#[test]
fn an_analysis_that_failed_without_an_error_names_the_check_that_did_not_run() {
    let check = |name: &str, status: &str| {
        let mut fields = Fields::new();
        fields.insert("check".to_owned(), text_of(name));
        fields.insert("status".to_owned(), text_of(status));
        Value::Map(fields)
    };
    let analysis = Record::new(RecordKind::Analysis)
        .with("id", text_of("an-1"))
        .with("passed", Value::Bool(false))
        .with("errors", Value::Int(0))
        .with("warnings", Value::Int(0))
        .with(
            "checks",
            Value::List(vec![check("lint", "missing"), check("complexity", "ok")]),
        );
    let mut report = Report::new(ReportStatus::Ok, "analyze.check");
    report.analysis = Some(analysis);
    let shown = text(&report, Verbosity::Normal);
    assert_eq!(
        shown.lines().next(),
        Some(
            "ERROR analyze.check \u{b7} 0 errors \u{b7} 0 warnings \u{b7} lint missing \u{b7} an-1"
        ),
        "{shown}"
    );
}

#[test]
fn a_commit_is_one_line_with_its_identifier_and_subject() {
    let mut stats = Fields::new();
    stats.insert("files".to_owned(), Value::Int(2));
    stats.insert("added".to_owned(), Value::Int(6));
    stats.insert("removed".to_owned(), Value::Int(0));
    let commit = Record::new(RecordKind::Commit)
        .with("id", text_of("4a2da36f432870aaf24b78e6fabfd8986389f630"))
        .with("short_id", text_of("4a2da36"))
        .with("subject", text_of("feat: add files"))
        .with("branch", text_of("master"))
        .with("stats", Value::Map(stats));
    let mut report = Report::new(ReportStatus::Ok, "git.commit");
    report.records = Some(page(RecordKind::Commit, vec![commit]));
    let shown = text(&report, Verbosity::Normal);
    assert_eq!(
        shown,
        "OK git.commit \u{b7} 4a2da36 \"feat: add files\" \u{b7} master \u{b7} 2 files \u{b7} lines +6 \u{2212}0",
    );
}

#[test]
fn quiet_leaves_out_the_notes_of_the_severity_info() {
    let mut report = Report::new(ReportStatus::Ok, "run");
    report.notable.push(NotableEntry {
        severity: Severity::Info,
        ..NotableEntry::new(Notable::DetectionScope)
    });
    assert!(!text(&report, Verbosity::Quiet).contains("notable"));
}

#[test]
fn the_jobs_table_has_five_columns_and_the_paths_are_relative() {
    let row = |id: &str| {
        job(id, "", 0)
            .with("label", text_of("build"))
            .with("started", text_of("2026-11-30T03:31:26Z"))
    };
    let mut report = Report::new(ReportStatus::Ok, "jobs");
    let mut rows = vec![row("j1"), row("j2")];
    for row in &mut rows {
        row.remove("stdout");
        row.remove("exit_code");
    }
    report.records = Some(page(RecordKind::Job, rows));
    let shown = text(&report, Verbosity::Normal);
    assert!(shown.lines().nth(1).unwrap().starts_with("id"), "{shown}");
    assert!(shown.contains("label"), "{shown}");
    assert!(!shown.contains("pid"), "{shown}");
    assert!(!shown.contains(BASE), "{shown}");
}

#[test]
fn a_projection_shows_every_field_it_names() {
    let mut report = Report::new(ReportStatus::Ok, "processes");
    let row = Record::new(RecordKind::Process)
        .with("pid", Value::Int(7))
        .with("name", text_of("nginx"))
        .with("cpu", Value::Number(12.5))
        .with("threads", Value::Int(31));
    report.records = Some(page(RecordKind::Process, vec![row]));
    let unprojected = text(&report, Verbosity::Normal);
    assert!(unprojected.contains("12.5"), "{unprojected}");
    assert!(!unprojected.contains("threads"), "{unprojected}");
    report.projected = true;
    let shown = text(&report, Verbosity::Normal);
    assert!(shown.contains("threads"), "{shown}");
    assert!(shown.contains("12.5"), "{shown}");
}

#[test]
fn the_cells_of_a_parsed_row_are_columns() {
    let cells = |first: &str, second: &str| {
        let mut fields = Fields::new();
        fields.insert("x".to_owned(), text_of(first));
        fields.insert("y".to_owned(), text_of(second));
        Value::Map(fields)
    };
    let row = |number: i64, first: &str, second: &str| {
        Record::new(RecordKind::Row)
            .with("no", Value::Int(number))
            .with("cells", cells(first, second))
    };
    let mut report = Report::new(ReportStatus::Ok, "lines");
    report.records = Some(page(
        RecordKind::Row,
        vec![row(1, "a", "b"), row(2, "c", "d")],
    ));
    let shown = text(&report, Verbosity::Normal);
    assert!(shown.contains("no  x  y"), "{shown}");
    assert!(!shown.contains('{'), "{shown}");
}

#[test]
fn a_default_working_directory_equal_to_the_base_is_not_repeated() {
    let mut report = Report::new(ReportStatus::Ok, "run");
    report.defaulted.push(DefaultedParam {
        command: "run".to_owned(),
        param: "cwd".to_owned(),
        value: BASE.to_owned(),
    });
    assert!(!text(&report, Verbosity::Normal).contains("defaulted"));
    assert!(text(&report, Verbosity::Detailed).contains("defaulted cwd="));
}

fn hunk(path: &str, old: (i64, i64), new: (i64, i64), lines: &[&str]) -> Record {
    Record::new(RecordKind::Hunk)
        .with("path", Value::Path(path.to_owned()))
        .with("old_start", Value::Int(old.0))
        .with("old_len", Value::Int(old.1))
        .with("new_start", Value::Int(new.0))
        .with("new_len", Value::Int(new.1))
        .with(
            "lines",
            Value::List(lines.iter().map(|line| text_of(line)).collect()),
        )
        .with("id", text_of(&format!("{path}#1")))
        .with("fingerprint", text_of("a1b2c3"))
}

fn diff_report(rows: Vec<Record>) -> Report {
    let mut report = Report::new(ReportStatus::Ok, "git.diff");
    report.records = Some(page(RecordKind::Hunk, rows));
    report
}

fn diff_rows() -> Vec<Record> {
    vec![
        hunk(
            "/home/user/project/src/a.rs",
            (3, 4),
            (3, 5),
            &[" keep", "-old", "+new", "+more", " tail"],
        )
        .with("header", text_of("fn run()")),
        hunk(
            "/home/user/project/src/a.rs",
            (40, 1),
            (41, 1),
            &["-x", "+y"],
        ),
        hunk("/home/user/project/src/b.rs", (0, 0), (1, 1), &["+born"])
            .with("status", Value::Enum("added".to_owned())),
        hunk("/home/user/project/src/c.rs", (1, 1), (0, 0), &["-gone"])
            .with("status", Value::Enum("deleted".to_owned())),
    ]
}

const UNIFIED: [&str; 17] = [
    "--- a/src/a.rs",
    "+++ b/src/a.rs",
    "@@ -3,4 +3,5 @@ fn run()",
    " keep",
    "-old",
    "+new",
    "+more",
    " tail",
    "@@ -40 +41 @@",
    "-x",
    "+y",
    "--- /dev/null",
    "+++ b/src/b.rs",
    "@@ -0,0 +1 @@",
    "+born",
    "--- a/src/c.rs",
    "+++ /dev/null",
];

#[test]
fn a_difference_is_written_as_a_unified_difference_in_the_text() {
    let shown = text(&diff_report(diff_rows()), Verbosity::Normal);
    let lines: Vec<&str> = shown.lines().skip(1).collect();
    assert_eq!(&lines[..UNIFIED.len()], UNIFIED, "{shown}");
    assert_eq!(
        &lines[UNIFIED.len()..],
        ["@@ -1 +0,0 @@", "-gone"],
        "{shown}"
    );
    assert!(!shown.contains("fingerprint"), "{shown}");
    assert!(!shown.contains("a1b2c3"), "{shown}");
}

#[test]
fn a_difference_is_written_as_a_unified_difference_in_markdown() {
    let report = diff_report(diff_rows());
    let shown = render(
        &report,
        &RenderOptions {
            format: OutputFormat::Markdown,
            ..options(Verbosity::Normal)
        },
    );
    let lines: Vec<&str> = shown.lines().collect();
    let open = lines
        .iter()
        .position(|line| *line == "```diff")
        .unwrap_or_else(|| panic!("{shown}"));
    assert_eq!(
        &lines[open + 1..open + 1 + UNIFIED.len()],
        UNIFIED,
        "{shown}"
    );
    assert_eq!(lines.last(), Some(&"```"), "{shown}");
    assert!(!shown.contains("| path"), "{shown}");
}

#[test]
fn a_binary_file_and_a_change_of_mode_have_their_own_lines() {
    let rows = vec![
        Record::new(RecordKind::Hunk)
            .with(
                "path",
                Value::Path("/home/user/project/logo.png".to_owned()),
            )
            .with("binary", Value::Bool(true)),
        hunk("/home/user/project/run.sh", (1, 1), (1, 1), &["-a", "+b"])
            .with("old_mode", text_of("100644"))
            .with("new_mode", text_of("100755")),
    ];
    let shown = text(&diff_report(rows), Verbosity::Normal);
    assert_eq!(
        shown.lines().skip(1).collect::<Vec<_>>(),
        [
            "Binary files a/logo.png and b/logo.png differ",
            "old mode 100644",
            "new mode 100755",
            "--- a/run.sh",
            "+++ b/run.sh",
            "@@ -1 +1 @@",
            "-a",
            "+b",
        ],
        "{shown}"
    );
}

#[test]
fn an_unchanged_mode_has_no_mode_lines() {
    let rows = vec![
        hunk("/home/user/project/run.sh", (1, 1), (1, 1), &["-a", "+b"])
            .with("old_mode", text_of("100644"))
            .with("new_mode", text_of("100644")),
    ];
    let shown = text(&diff_report(rows), Verbosity::Normal);
    assert!(!shown.contains("old mode"), "{shown}");
    assert!(!shown.contains("new mode"), "{shown}");
}

#[test]
fn the_detailed_text_and_named_fields_keep_the_table_of_hunks() {
    let report = diff_report(diff_rows());
    let detailed = text(&report, Verbosity::Detailed);
    assert!(detailed.contains("fingerprint"), "{detailed}");
    let named = render(
        &report,
        &RenderOptions {
            fields: Some(vec!["path".to_owned(), "old_start".to_owned()]),
            ..options(Verbosity::Normal)
        },
    );
    assert!(!named.contains("--- a/"), "{named}");
}
