// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-report/tests/verdict.rs
// Responsibility:   Verdict instead of raw output: diagnostics, digest, quiet, budget and the evidence of a failed run.
// Dependencies:     nurt_contracts, nurt_report, serde_json
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Verdict instead of raw output: the counters and the first errors of a known
//! tool, the digest of a successful run, `quiet` as one line, the character
//! budget and the evidence of a failed run in an error.

// A failed unwrap, expectation or panic is how a test reports a failure.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use nurt_contracts::envelope::{OutputFormat, Verbosity};
use nurt_contracts::error::{Error, ErrorCode};
use nurt_contracts::report::{
    Notable, NotableEntry, RecordsPage, Report, ReportStatus, Summary, Targets,
};
use nurt_contracts::value::{Fields, Record, RecordKind, Value};
use nurt_report::{RenderOptions, render, respond};
use serde_json::json;

const SPOOL: &str = "/spool/j2-stderr.txt";

fn entry(index: i64) -> Value {
    let mut fields = Fields::new();
    fields.insert("file".to_owned(), Value::Text(format!("src/mod{index}.rs")));
    fields.insert("line".to_owned(), Value::Int(index));
    fields.insert("col".to_owned(), Value::Int(5));
    fields.insert("code".to_owned(), Value::Text("E0308".to_owned()));
    fields.insert(
        "message".to_owned(),
        Value::Text(format!("mismatched types {index}")),
    );
    Value::Map(fields)
}

/// The field `diagnostics` of a `cargo` run with `errors` errors, the first
/// ten of them listed.
fn cargo(errors: i64, warnings: i64) -> Value {
    let mut fields = Fields::new();
    fields.insert("tool".to_owned(), Value::Text("cargo".to_owned()));
    fields.insert("errors".to_owned(), Value::Int(errors));
    fields.insert("warnings".to_owned(), Value::Int(warnings));
    fields.insert(
        "first".to_owned(),
        Value::List((1..=errors.min(10)).map(entry).collect()),
    );
    Value::Map(fields)
}

fn stderr_of(lines: usize) -> String {
    (1..=lines)
        .map(|index| format!("warning: line {index} of the output"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The record of a run that wrote `lines` lines to standard error.
fn run_record(code: i64, lines: usize) -> Record {
    Record::new(RecordKind::Exec)
        .with("cwd", Value::Path("/srv/app".to_owned()))
        .with(
            "command",
            Value::List(vec![
                Value::Text("cargo".to_owned()),
                Value::Text("build".to_owned()),
            ]),
        )
        .with("exit_code", Value::Int(code))
        .with("stdout", Value::Text(String::new()))
        .with("stderr", Value::Text(stderr_of(lines)))
        .with("stdout_lines", Value::Int(0))
        .with("stderr_lines", Value::Int(i64::try_from(lines).unwrap()))
        .with("output_file", Value::Path(SPOOL.to_owned()))
}

fn report_of(exec: Record) -> Report {
    let mut report = Report::new(ReportStatus::Ok, "run");
    report.targets = Some(Targets::default());
    report.exec = Some(exec);
    report
}

fn failed_build() -> Report {
    report_of(run_record(101, 200).with("diagnostics", cargo(40, 40)))
}

fn with(verbosity: Verbosity, format: OutputFormat) -> RenderOptions {
    RenderOptions {
        verbosity,
        format,
        ..RenderOptions::default()
    }
}

fn text(report: &Report, verbosity: Verbosity) -> String {
    render(report, &with(verbosity, OutputFormat::Text))
}

#[test]
fn a_run_with_diagnostics_shows_the_verdict_and_the_whole_output() {
    let shown = text(&failed_build(), Verbosity::Normal);
    let lines: Vec<&str> = shown.lines().collect();
    assert_eq!(
        lines[0], "ERROR run \u{b7} exit_code 101 \u{b7} cargo: 40 errors, 40 warnings",
        "{shown}"
    );
    let at = lines
        .iter()
        .position(|line| *line == "cargo: 40 errors, 40 warnings")
        .unwrap_or_else(|| panic!("{shown}"));
    assert_eq!(
        lines[at + 1],
        "  src/mod1.rs:1:5  E0308  mismatched types 1"
    );
    assert_eq!(
        lines[at + 10],
        "  src/mod10.rs:10:5  E0308  mismatched types 10"
    );
    assert_eq!(lines[at + 11], "  \u{2026} 30 more errors");
    // Below the verdict the output is whole: the budget of the response is
    // the only cut of the text.
    assert_eq!(lines[at + 12], "  warning: line 1 of the output");
    assert_eq!(lines[at + 211], "  warning: line 200 of the output");
    assert!(!shown.contains("tail 5"), "{shown}");
}

/// The failed build of `failed_build` whose 40 errors have 12 distinct causes.
fn failed_build_with_causes() -> Report {
    let mut diagnostics = cargo(40, 40);
    if let Value::Map(fields) = &mut diagnostics {
        fields.insert("distinct_errors".to_owned(), Value::Int(12));
    }
    report_of(run_record(101, 200).with("diagnostics", diagnostics))
}

/// The verdict names the distinct causes in the text, markdown and compact formats.
#[test]
fn the_verdict_names_the_distinct_causes_in_every_format() {
    let report = failed_build_with_causes();
    let shown = text(&report, Verbosity::Normal);
    assert!(
        shown.contains("cargo: 40 errors (12 distinct), 40 warnings"),
        "{shown}"
    );
    assert!(
        shown.contains("  \u{2026} 30 more errors (2 more distinct)"),
        "{shown}"
    );
    let markdown = render(&report, &with(Verbosity::Normal, OutputFormat::Markdown));
    assert!(
        markdown.contains("cargo: 40 errors (12 distinct), 40 warnings"),
        "{markdown}"
    );
    assert!(
        markdown.contains("- \u{2026} 30 more errors (2 more distinct)"),
        "{markdown}"
    );
    let compact = render(&report, &with(Verbosity::Normal, OutputFormat::Compact));
    assert!(
        compact.contains("diagnostics tool=cargo errors=40 warnings=40 more=30 distinct=12"),
        "{compact}"
    );
}

#[test]
fn a_run_without_diagnostics_is_written_whole() {
    let shown = text(&report_of(run_record(101, 200)), Verbosity::Normal);
    assert!(!shown.contains("head 10 / tail 10"), "{shown}");
    assert!(shown.contains("line 1 of") && shown.contains("line 100 of"));
    assert!(shown.contains("line 200 of"), "{shown}");
    assert!(!shown.contains("cargo:"), "{shown}");
    assert!(!shown.contains("tail 5"), "{shown}");
}

#[test]
fn the_detailed_text_cuts_nothing() {
    let shown = text(&failed_build(), Verbosity::Detailed);
    assert!(shown.contains("line 1 of the output"), "{shown}");
    assert!(shown.contains("cargo: 40 errors, 40 warnings"), "{shown}");
}

#[test]
fn a_successful_run_with_a_digest_names_the_digest_only_when_lines_are_left_out() {
    let digest = "exit 0 in 3.2 s; 120 lines, 3000 bytes of output; cargo: 0 errors, 3 warnings";
    // The record holds 20 lines of the 120 that the run wrote.
    let mut held = run_record(0, 20).with("digest", Value::Text(digest.to_owned()));
    held.set("stderr_lines", Value::Int(120));
    let shown = text(&report_of(held.clone()), Verbosity::Normal);
    assert!(
        shown.contains(&format!("stderr last 20 of 120 lines (full: {SPOOL})")),
        "{shown}"
    );
    assert!(shown.contains(&format!("digest {digest}")), "{shown}");
    // The digest replaces the line with the sizes of the streams.
    assert!(!shown.contains("stderr 120 lines"), "{shown}");
    // A run whose output is whole shows it, and a digest that adds nothing to
    // the first line and the output is not written.
    let whole = run_record(0, 120).with("digest", Value::Text(digest.to_owned()));
    let shown = text(&report_of(whole), Verbosity::Normal);
    assert!(shown.contains("  warning: line 1 of the output"), "{shown}");
    assert!(
        shown.contains("  warning: line 120 of the output"),
        "{shown}"
    );
    assert!(!shown.contains("digest"), "{shown}");
    // A run without the digest keeps its output.
    let plain = text(&report_of(run_record(0, 3)), Verbosity::Normal);
    assert!(plain.contains("line 3 of the output"), "{plain}");
    // A failed run is not a digest.
    let failed = text(
        &report_of(held.with("exit_code", Value::Int(1))),
        Verbosity::Normal,
    );
    assert!(!failed.contains("digest"), "{failed}");
}

#[test]
fn markdown_and_compact_write_the_same_verdict() {
    let report = failed_build();
    let markdown = render(&report, &with(Verbosity::Normal, OutputFormat::Markdown));
    assert!(
        markdown.contains("**diagnostics** cargo: 40 errors, 40 warnings"),
        "{markdown}"
    );
    assert!(
        markdown.contains("- src/mod1.rs:1:5  E0308  mismatched types 1"),
        "{markdown}"
    );
    assert!(markdown.contains("- \u{2026} 30 more errors"), "{markdown}");
    assert!(markdown.contains("**stderr**"), "{markdown}");
    assert!(markdown.contains("line 195 of"), "{markdown}");
    assert!(!markdown.contains("last 5 lines"), "{markdown}");

    let compact = render(&report, &with(Verbosity::Normal, OutputFormat::Compact));
    assert!(
        compact.contains("diagnostics tool=cargo errors=40 warnings=40 more=30"),
        "{compact}"
    );
    assert!(
        compact.contains("diagnostic at=src/mod1.rs:1:5 code=E0308 message=\"mismatched types 1\""),
        "{compact}"
    );
    assert!(compact.contains("line 195 of"), "{compact}");
    assert_eq!(compact.matches("diagnostic ").count(), 10, "{compact}");
}

fn job_record(with_verdict: bool) -> Record {
    let mut job = Record::new(RecordKind::Job)
        .with("id", Value::Text("j7".to_owned()))
        .with("state", Value::Enum("failed".to_owned()))
        .with("exit_code", Value::Int(101))
        .with("stderr", Value::Text(stderr_of(200)))
        .with("output_file", Value::Path(SPOOL.to_owned()));
    if with_verdict {
        job.set("diagnostics", cargo(40, 40));
    }
    job
}

fn job_result(job: Record) -> Report {
    let mut report = Report::new(ReportStatus::Ok, "jobs");
    report.records = Some(RecordsPage {
        record_type: RecordKind::Job,
        matched: Some(1),
        header: None,
        rows: vec![job],
    });
    report
}

#[test]
fn the_result_of_a_job_with_a_verdict_is_written_like_a_run() {
    let shown = text(&job_result(job_record(true)), Verbosity::Normal);
    assert!(shown.contains("cargo: 40 errors, 40 warnings"), "{shown}");
    assert!(
        shown.contains("  src/mod1.rs:1:5  E0308  mismatched types 1"),
        "{shown}"
    );
    assert!(!shown.contains("tail 5"), "{shown}");
    assert!(shown.contains("line 195 of"), "{shown}");
    assert!(!shown.contains("diagnostics"), "{shown}");
}

#[test]
fn the_result_of_a_job_without_the_fields_is_written_as_before() {
    let shown = text(&job_result(job_record(false)), Verbosity::Normal);
    assert!(!shown.contains("cargo:"), "{shown}");
    assert!(!shown.contains("tail 5"), "{shown}");
    assert!(shown.contains("j7"), "{shown}");
    // The record `job` of a running job is not a verdict either.
    let mut running = Report::new(ReportStatus::Running, "run");
    running.job = Some(job_record(false));
    assert!(text(&running, Verbosity::Normal).contains("job j7"));
}

/// Covers the case: reading a job that failed is no failure of `jobs`. The
/// verdict is `OK`, and the first line names the job, its state and its exit
/// code; a run that failed itself keeps the verdict `ERROR`.
#[test]
fn reading_a_failed_job_is_ok_and_the_line_shows_the_failure() {
    let shown = text(&job_result(job_record(false)), Verbosity::Normal);
    let first = shown.lines().next().unwrap_or_default();
    assert!(first.starts_with("OK jobs"), "{shown}");
    assert!(first.contains("job j7"), "{shown}");
    assert!(first.contains("failed"), "{shown}");
    assert!(first.contains("101"), "{shown}");
    let mut run = job_result(job_record(false));
    run.kind = "run".to_owned();
    let shown = text(&run, Verbosity::Normal);
    assert!(shown.starts_with("ERROR run"), "{shown}");
}

#[test]
fn the_output_of_a_finished_job_is_written_below_the_line_and_not_in_a_cell() {
    let job = Record::new(RecordKind::Job)
        .with("id", Value::Text("j7".to_owned()))
        .with("state", Value::Enum("finished".to_owned()))
        .with("exit_code", Value::Int(0))
        .with("stdout", Value::Text("item 1\nitem 2\nitem 3".to_owned()))
        .with("stdout_lines", Value::Int(3));
    let shown = text(&job_result(job), Verbosity::Normal);
    assert!(shown.contains("\n  item 1\n  item 2\n  item 3"), "{shown}");
    assert!(!shown.contains("item 1\\nitem 2"), "{shown}");
}

#[test]
fn the_job_of_a_report_with_a_verdict_is_written_below_its_line() {
    let mut report = Report::new(ReportStatus::Ok, "jobs");
    report.job = Some(job_record(true));
    let shown = text(&report, Verbosity::Normal);
    assert!(shown.contains("job j7"), "{shown}");
    assert!(shown.contains("cargo: 40 errors, 40 warnings"), "{shown}");
}

#[test]
fn quiet_writes_a_failed_run_as_one_line_with_its_first_errors() {
    let shown = text(&failed_build(), Verbosity::Quiet);
    let expected = [
        format!("ERROR run \u{b7} exit_code 101 \u{b7} cargo: 40 errors, 40 warnings \u{b7} full: {SPOOL}"),
        "  src/mod1.rs:1:5  E0308  mismatched types 1".to_owned(),
        "  src/mod2.rs:2:5  E0308  mismatched types 2".to_owned(),
        "  src/mod3.rs:3:5  E0308  mismatched types 3".to_owned(),
        "  \u{2026} 37 more errors".to_owned(),
    ]
    .join("\n");
    assert_eq!(shown, expected);
}

#[test]
fn quiet_writes_a_successful_run_as_exactly_one_line() {
    let digest = "exit 0 in 3.2 s; 120 lines, 3000 bytes of output; cargo: 0 errors, 3 warnings";
    let exec = run_record(0, 120)
        .with("digest", Value::Text(digest.to_owned()))
        .with("diagnostics", cargo(0, 3));
    let shown = text(&report_of(exec), Verbosity::Quiet);
    assert_eq!(
        shown,
        format!(
            "OK run \u{b7} exit_code 0 \u{b7} cargo: 0 errors, 3 warnings \u{b7} full: {SPOOL}"
        )
    );
    let mut quiet_notes = report_of(run_record(0, 1));
    quiet_notes
        .notable
        .push(NotableEntry::new(Notable::DetectionScope));
    assert_eq!(text(&quiet_notes, Verbosity::Quiet).lines().count(), 1);
    // The line of the digest gives the counters of a tool when there is no
    // record `diagnostics`.
    let digest_only = run_record(0, 1).with("digest", Value::Text(digest.to_owned()));
    assert!(
        text(&report_of(digest_only), Verbosity::Quiet).contains("cargo: 0 errors, 3 warnings")
    );
}

#[test]
fn quiet_leaves_the_exit_note_to_the_line_of_the_run_and_the_normal_text_keeps_it() {
    let mut report = report_of(run_record(101, 1));
    report.notable.push(NotableEntry::new(Notable::ExitNonzero));
    let quiet = text(&report, Verbosity::Quiet);
    assert!(!quiet.contains("exit_nonzero"), "{quiet}");
    assert!(
        quiet.starts_with("ERROR run \u{b7} exit_code 101"),
        "{quiet}"
    );
    let normal = text(&report, Verbosity::Normal);
    assert!(normal.contains("exit_nonzero"), "{normal}");
    assert!(!normal.contains("cwd /srv/app"), "{normal}");
    let detailed = text(&report, Verbosity::Detailed);
    assert!(detailed.contains("cwd /srv/app"), "{detailed}");
}

#[test]
fn quiet_writes_a_change_as_one_line_with_the_operation_to_undo() {
    let mut report = Report::new(ReportStatus::Ok, "replace");
    report.op = Some(19775);
    report.targets = Some(Targets {
        count: 1,
        files: Some(1),
        ..Targets::default()
    });
    report.summary = Some(Summary {
        replacements: Some(2),
        ..Summary::default()
    });
    assert_eq!(
        text(&report, Verbosity::Quiet),
        "OK replace \u{b7} 2 repl \u{b7} 1 file \u{b7} undo 19775"
    );
    // The normal text opens with the same line.
    let normal = text(&report, Verbosity::Normal);
    assert_eq!(
        normal,
        "OK replace \u{b7} 2 repl \u{b7} 1 file \u{b7} undo 19775"
    );
}

#[test]
fn quiet_writes_an_identical_note_once_and_folds_the_notes_beyond_three() {
    let mut report = Report::new(ReportStatus::Ok, "remove");
    report.op = Some(5);
    report.targets = Some(Targets {
        count: 9,
        files: Some(9),
        ..Targets::default()
    });
    let same = NotableEntry::new(Notable::ManyPerFile);
    report.notable.push(same.clone());
    report.notable.push(same);
    for index in 0..5 {
        let mut other = NotableEntry::new(Notable::MassDelete);
        other.path = Some(format!("/srv/app/{index}.txt"));
        report.notable.push(other);
    }
    let shown = text(&report, Verbosity::Quiet);
    assert_eq!(shown.matches("many_per_file").count(), 1, "{shown}");
    assert_eq!(shown.matches("mass_delete").count(), 5, "{shown}");
    assert!(shown.contains("mass_delete  +2"), "{shown}");
    assert!(!shown.contains("/srv/app/3.txt"), "{shown}");
    // The normal text lists every note.
    assert_eq!(
        text(&report, Verbosity::Normal)
            .matches("mass_delete")
            .count(),
        6
    );
}

#[test]
fn the_budget_cuts_the_text_on_the_boundary_of_a_line_and_names_the_full_result() {
    let report = failed_build();
    let whole = text(&report, Verbosity::Normal);
    let options = RenderOptions {
        budget_chars: 400,
        ..RenderOptions::default()
    };
    let cut = render(&report, &options);
    assert!(cut.chars().count() <= 400, "{}", cut.chars().count());
    assert!(
        whole.starts_with(&cut[..cut.rfind("\n[cut").unwrap()]),
        "{cut}"
    );
    let last = cut.lines().last().unwrap();
    assert_eq!(
        last,
        format!(
            "[cut to 400 of {} chars; full: {SPOOL}]",
            whole.chars().count()
        )
    );
    // Every line before the note is a whole line of the full text.
    let whole_lines: Vec<&str> = whole.lines().collect();
    for line in cut.lines().take(cut.lines().count() - 1) {
        assert!(whole_lines.contains(&line), "{line}");
    }
}

#[test]
fn a_text_within_the_budget_and_a_budget_of_zero_stay_whole() {
    let report = failed_build();
    let whole = text(&report, Verbosity::Normal);
    for budget_chars in [0, whole.chars().count(), 100_000] {
        let options = RenderOptions {
            budget_chars,
            ..RenderOptions::default()
        };
        assert_eq!(render(&report, &options), whole, "{budget_chars}");
    }
}

#[test]
fn the_budget_without_a_full_result_advises_to_raise_it_and_json_is_never_cut() {
    let mut report = Report::new(ReportStatus::Ok, "tree");
    report.records = Some(RecordsPage {
        record_type: RecordKind::Line,
        matched: Some(60),
        header: None,
        rows: (1..=60)
            .map(|no| {
                Record::new(RecordKind::Line)
                    .with("no", Value::Int(no))
                    .with("text", Value::Text(format!("line {no}")))
            })
            .collect(),
    });
    let options = RenderOptions {
        budget_chars: 120,
        ..RenderOptions::default()
    };
    let cut = render(&report, &options);
    assert!(cut.chars().count() <= 120, "{cut}");
    assert!(cut.ends_with("raise budget_chars for the rest]"), "{cut}");
    let json = RenderOptions {
        format: OutputFormat::Json,
        budget_chars: 120,
        ..RenderOptions::default()
    };
    assert!(render(&report, &json).chars().count() > 120);
    let response = respond(&report, &options);
    assert!(response.rendered.unwrap().text.chars().count() <= 120);
}

#[test]
fn the_budget_cuts_inside_a_first_line_that_alone_is_too_long() {
    let mut report = report_of(run_record(1, 1));
    report.kind = "x".repeat(500);
    let options = RenderOptions {
        budget_chars: 150,
        ..RenderOptions::default()
    };
    let cut = render(&report, &options);
    assert!(cut.chars().count() <= 150, "{}", cut.chars().count());
    assert!(cut.contains('\u{2026}'), "{cut}");
    assert!(cut.lines().last().unwrap().starts_with("[cut to 150 of"));
    // A line that fits is never cut inside: the second line of a text whose
    // budget ends in it is left out whole.
    let report = report_of(run_record(1, 1).with("cwd", Value::Path("x".repeat(500))));
    let cut = render(&report, &options);
    assert!(!cut.contains("xxx"), "{cut}");
    assert!(cut.starts_with("ERROR run \u{b7} exit_code 1\n"), "{cut}");
}

fn assert_failure(with_diagnostics: bool) -> Report {
    let evidence = if with_diagnostics {
        json!({
            "command": ["cargo", "build"],
            "exit_code": 101,
            "diagnostics": {
                "tool": "cargo", "errors": 3, "warnings": 1,
                "first": [
                    {"file": "src/a.rs", "line": 12, "col": 5, "code": "E0308",
                     "message": "mismatched types", "severity": "error"},
                    {"file": "src/b.rs", "line": 3, "message": "unresolved import", "count": 2}
                ]
            },
            "tail": ["error: could not compile `demo`"],
            "output_file": SPOOL
        })
    } else {
        json!({
            "command": ["make"], "exit_code": 2,
            "tail": ["a", "b", "c", "d", "e", "f", "g"],
            "output_file": SPOOL
        })
    };
    let assertion = Error::new(ErrorCode::Assert, "expected exit code 0, found 101")
        .with_detail("condition", json!("exit_code"))
        .with_detail("exec", evidence);
    let rolled_back = Error::new(
        ErrorCode::RolledBack,
        "the verification failed and the effect was rolled back",
    )
    .with_cause(assertion);
    let mut report = Report::new(ReportStatus::RolledBack, "replace");
    report.op = Some(7);
    report.error = Some(rolled_back);
    report
}

#[test]
fn the_error_of_a_failed_run_writes_the_cause_concisely() {
    let shown = text(&assert_failure(true), Verbosity::Normal);
    let expected = [
        "  cause E_ASSERT  expected exit code 0, found 101",
        "    detail condition exit_code",
        "    exec cargo: 3 errors, 1 warning",
        "    exec error src/a.rs:12:5  E0308  mismatched types",
        "    exec error src/b.rs:3  unresolved import (\u{d7}2)",
        "    exec full /spool/j2-stderr.txt",
    ]
    .join("\n");
    assert!(shown.contains(&expected), "{shown}");
    assert!(!shown.contains("detail exec"), "{shown}");
    assert!(!shown.contains("severity"), "{shown}");
}

#[test]
fn the_error_of_a_run_of_an_unknown_tool_writes_the_last_five_lines() {
    let shown = text(&assert_failure(false), Verbosity::Normal);
    assert!(
        shown.contains("    exec tail c\n    exec tail d\n"),
        "{shown}"
    );
    assert!(!shown.contains("exec tail b"), "{shown}");
    assert!(
        shown.contains("    exec full /spool/j2-stderr.txt"),
        "{shown}"
    );
}

#[test]
fn the_first_line_of_a_rolled_back_effect_says_how_many_entries_were_restored() {
    let line = |restored: serde_json::Value| {
        let error = Error::new(
            ErrorCode::RolledBack,
            "the verification failed and the effect was rolled back",
        )
        .with_detail("restored", restored);
        let mut report = Report::new(ReportStatus::RolledBack, "write");
        report.error = Some(error);
        text(&report, Verbosity::Normal)
            .lines()
            .next()
            .unwrap()
            .to_owned()
    };
    let one = line(json!(["/work/a.txt"]));
    assert!(one.starts_with("ERROR write \u{b7} E_ROLLED_BACK"), "{one}");
    assert!(one.contains("restored 1 entry"), "{one}");
    assert!(!one.contains("restored 1 entries"), "{one}");
    assert!(
        line(json!(["/work/a.txt", "/work/dir"])).contains("restored 2 entries"),
        "a file and a directory"
    );
    assert!(!line(json!([])).contains("restored"), "no files");
}

#[test]
fn an_error_detail_exec_that_is_not_the_evidence_of_a_run_is_written_as_json() {
    let error = Error::new(ErrorCode::Assert, "failed").with_detail("exec", json!("text"));
    let mut report = Report::new(ReportStatus::Failed, "assert");
    report.error = Some(error);
    let shown = text(&report, Verbosity::Normal);
    assert!(shown.contains("detail exec text"), "{shown}");
}
