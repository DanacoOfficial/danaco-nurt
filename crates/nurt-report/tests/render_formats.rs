// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-report/tests/render_formats.rs
// Responsibility:   Rendering of reports in the four formats, the levels of detail and the response envelope.
// Dependencies:     common, nurt_contracts, serde_json, unicode_width
// Author:           Danaco Official
// Version:          0.1.12, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Rendering of reports in the four formats, the levels of detail and the
//! response envelope.

// A failed unwrap, expectation or panic is how a test reports a failure.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#![allow(
    clippy::indexing_slicing,
    reason = "tests index data whose shape they build or check; an index out of range fails the test"
)]
mod common;

use nurt_contracts::envelope::{OutputFormat, Verbosity};
use nurt_contracts::error::ErrorCode;
use nurt_contracts::record::{Change, ChangeAction, Hunk};
use nurt_contracts::report::{
    Correction, CorrectionClass, Notable, NotableEntry, RecordsPage, Report, ReportStatus, Timing,
};
use nurt_contracts::value::{Range, Record, RecordKind, Size, Value};
use nurt_report::{RenderOptions, render, respond};
use serde_json::json;
use unicode_width::UnicodeWidthStr;

use common::{
    UNDO_WORDS, assert_valid, full_error_report, golden_report, golden_reports, manifest_dir,
    options, read_text, response_validator,
};

fn fixture(name: &str) -> String {
    let path = manifest_dir().join(format!("tests/fixtures/render/{name}.txt"));
    read_text(&path).trim_end_matches('\n').to_owned()
}

fn text_of(report: &Report) -> String {
    render(report, &RenderOptions::default())
}

#[test]
fn text_of_a_replacement_follows_the_specified_layout() {
    assert_eq!(text_of(&golden_report("ok-replace")), fixture("ok-replace"));
}

/// The first line of the removal of a non-empty directory names the files, the
/// directories and the size of the tree that was removed.
#[test]
fn text_of_a_removed_tree_names_its_files_directories_and_size() {
    let report: Report = serde_json::from_value(json!({
        "nurt": "1.0",
        "status": "ok",
        "kind": "remove",
        "op": 7,
        "targets": {"count": 1, "files": 3, "directories": 3, "bytes": 7},
        "summary": {"files_deleted": 3, "directories_deleted": 3, "bytes_freed": 7},
        "notable": [{"code": "delete_tree", "severity": "notice", "path": "/home/user/app/cache"}]
    }))
    .unwrap();
    let text = text_of(&report);
    let first = text.lines().next().unwrap();
    assert!(
        first.starts_with("OK remove \u{b7} 3 files \u{b7} 3 dirs \u{b7} "),
        "{first}"
    );
    assert!(first.contains("freed"), "{first}");
}

#[test]
fn text_of_a_bulk_operation_follows_the_specified_layout() {
    assert_eq!(
        text_of(&golden_report("ok-bulk-remove")),
        fixture("ok-bulk-remove")
    );
}

#[test]
fn text_of_a_program_run_follows_the_specified_layout() {
    assert_eq!(
        text_of(&golden_report("ok-run-irreversible")),
        fixture("ok-run-irreversible")
    );
}

#[test]
fn text_of_a_background_job_follows_the_specified_layout() {
    assert_eq!(
        text_of(&golden_report("running-job")),
        fixture("running-job")
    );
}

#[test]
fn text_of_a_preview_follows_the_specified_layout() {
    assert_eq!(
        text_of(&golden_report("planned-replace")),
        fixture("planned-replace")
    );
}

#[test]
fn the_preview_of_a_critical_command_names_the_approval_of_the_call_that_applies_it() {
    let mut report = golden_report("planned-replace");
    report.kind = "power.shutdown".to_owned();
    report
        .notable
        .push(nurt_contracts::report::NotableEntry::new(
            nurt_contracts::report::Notable::ApprovalNeeded,
        ));
    let first = text_of(&report)
        .lines()
        .next()
        .unwrap_or_default()
        .to_owned();
    assert!(
        first.ends_with("next: preview: false approve: true"),
        "{first}"
    );
}

#[test]
fn text_of_a_read_follows_the_specified_layout() {
    assert_eq!(text_of(&golden_report("ok-read")), fixture("ok-read"));
}

#[test]
fn text_of_a_failed_check_follows_the_specified_layout() {
    assert_eq!(
        text_of(&golden_report("error-assert")),
        fixture("error-assert")
    );
}

#[test]
fn text_of_a_corrected_program_follows_the_specified_layout() {
    assert_eq!(
        text_of(&golden_report("ok-corrected")),
        fixture("ok-corrected")
    );
}

/// The correction that resolves the relative path `from` against `base`.
fn resolution(id: &str, from: &str, to: &str) -> Correction {
    Correction {
        id: id.to_owned(),
        rule: "L23".to_owned(),
        class: CorrectionClass::Certain,
        at: None,
        from: from.to_owned(),
        to: to.to_owned(),
        kind: None,
        alternatives: Vec::new(),
    }
}

#[test]
fn text_leaves_the_resolution_of_a_relative_path_out_and_the_detailed_text_shows_it() {
    let plain = golden_report("ok-read");
    let mut resolved = plain.clone();
    resolved.corrections = vec![resolution("C1", "\"notes.txt\"", "\"/srv/app/notes.txt\"")];
    resolved.ran = Some("read \"/srv/app/notes.txt\"".to_owned());
    assert_eq!(text_of(&resolved), text_of(&plain));

    let detailed = render(&resolved, &with_verbosity(Verbosity::Detailed));
    assert!(
        detailed.contains(
            "\ncorrected: 1\n  C1 L23    \"notes.txt\" \u{2192} \"/srv/app/notes.txt\"\n\
             ran: read \"/srv/app/notes.txt\""
        ),
        "{detailed}"
    );
    let document = render(&resolved, &options(OutputFormat::Json));
    assert!(document.contains("\"L23\""), "{document}");
    assert!(document.contains("\"ran\""), "{document}");
}

#[test]
fn text_shows_the_other_corrections_of_a_program_and_what_ran() {
    let mut report = golden_report("ok-corrected");
    report.corrections.push(resolution(
        "C2",
        "\"build/old.log\"",
        "\"/srv/app/build/old.log\"",
    ));
    assert_eq!(text_of(&report), fixture("ok-corrected"));
}

/// A correction of the rule `rule` that rewrote `from` to `to`.
fn rewrite(rule: &str, from: &str, to: &str) -> Correction {
    Correction {
        rule: rule.to_owned(),
        ..resolution("C1", from, to)
    }
}

#[test]
fn text_is_silent_about_a_correction_that_changed_nothing_the_caller_meant() {
    let plain = golden_report("ok-read");
    let mut quoted = plain.clone();
    quoted.corrections = vec![rewrite(
        "L21",
        "/srv/app/notes.txt",
        "\"/srv/app/notes.txt\"",
    )];
    quoted.ran = Some("read \"/srv/app/notes.txt\"".to_owned());
    assert_eq!(text_of(&quoted), text_of(&plain));

    let detailed = render(&quoted, &with_verbosity(Verbosity::Detailed));
    assert!(detailed.contains("\ncorrected: 1\n"), "{detailed}");
    let document = render(&quoted, &options(OutputFormat::Json));
    assert!(document.contains("\"L21\""), "{document}");
    assert!(document.contains("\"ran\""), "{document}");
}

#[test]
fn text_keeps_a_correction_that_changed_the_program_and_shortens_a_long_one() {
    let mut report = golden_report("ok-read");
    report.corrections = vec![rewrite("L03", "Remove", "remove")];
    assert!(text_of(&report).contains("\ncorrected: 1\n  C1 L03    Remove \u{2192} remove"));

    let from = format!("find {}", "a".repeat(200));
    let to = format!("find {}", "b".repeat(200));
    report.corrections = vec![rewrite("B13", &from, &to)];
    let brief = text_of(&report);
    let line = brief
        .lines()
        .skip_while(|line| !line.starts_with("corrected:"))
        .nth(1)
        .unwrap();
    assert!(line.chars().count() < 160, "{line}");
    assert!(line.contains('\u{2026}'), "{line}");
    let detailed = render(&report, &with_verbosity(Verbosity::Detailed));
    assert!(
        detailed.contains(&from) && detailed.contains(&to),
        "{detailed}"
    );
}

#[test]
fn text_of_an_error_lists_every_field_and_the_cause() {
    let expected = [
        "ERROR replace \u{b7} E_ASSERT \u{b7} at 2:5 \u{b7} message of the error \u{b7} fix: remove \"/srv/app/a.log\" \u{b7} effect applied",
        "  location /srv/app/data.json:4:9",
        "  found remvoe",
        "  problem not_merged",
        "  help remove",
        "  expected 12",
        "  actual {\"files\":14}",
        "  sample (1) /srv/app/a.go",
        "  candidate 1 c1  remove \"/srv/app/a.log\"  (closest command)",
        "  next find \"/srv/app\"",
        "  detail path /srv/app",
        "  cause E_IO  read failed",
        "    detail os_error 13",
    ]
    .join("\n");
    assert_eq!(text_of(&full_error_report(ErrorCode::Assert)), expected);
}

fn replacement_with_timing() -> Report {
    let mut report = golden_report("ok-replace");
    report.timing = Some(Timing {
        parse_ms: Some(1),
        read_ms: Some(14),
        ..Timing::default()
    });
    report
}

fn with_verbosity(verbosity: Verbosity) -> RenderOptions {
    RenderOptions {
        verbosity,
        ..RenderOptions::default()
    }
}

#[test]
fn quiet_level_keeps_summary_and_notable_effects_only() {
    let text = render(
        &replacement_with_timing(),
        &with_verbosity(Verbosity::Quiet),
    );
    assert!(
        text.starts_with(
            "OK replace \u{b7} 7 repl \u{b7} 3 files \u{b7} lines +7 \u{2212}7 \u{b7} 41.2kib \u{2192} 41.3kib \u{b7} undo 18\n"
        ),
        "{text}"
    );
    assert!(!text.contains("targets"), "{text}");
    assert!(text.contains("many_per_file"));
    assert!(!text.contains("repl  "));
    assert!(!text.contains("diff ("));
    assert!(!text.contains("timing"));
}

#[test]
fn quiet_level_leaves_out_the_notes_of_the_severity_info() {
    let mut report = Report::new(ReportStatus::Ok, "run");
    report
        .notable
        .push(NotableEntry::new(Notable::DetectionScope));
    report.notable.push(NotableEntry::new(Notable::SystemPath));
    let quiet = render(&report, &with_verbosity(Verbosity::Quiet));
    assert!(!quiet.contains("detection_scope"), "{quiet}");
    assert!(quiet.contains("system_path"), "{quiet}");
    // The first line names the warning, and the block does not repeat it.
    assert!(
        quiet.lines().next().unwrap().contains("warn: system_path"),
        "{quiet}"
    );
    // Nothing changed that the run could observe, so `detection_scope` is a
    // fact of the detailed text only.
    let normal = render(&report, &with_verbosity(Verbosity::Normal));
    assert!(!normal.contains("detection_scope"), "{normal}");
    let detailed = render(&report, &with_verbosity(Verbosity::Detailed));
    assert!(detailed.contains("detection_scope"), "{detailed}");

    let mut only_info = Report::new(ReportStatus::Ok, "run");
    only_info
        .notable
        .push(NotableEntry::new(Notable::DetectionScope));
    let quiet = render(&only_info, &with_verbosity(Verbosity::Quiet));
    assert!(!quiet.contains("notable"), "{quiet}");
}

#[test]
fn quiet_level_keeps_the_note_about_low_free_space() {
    let mut report = Report::new(ReportStatus::Ok, "copy");
    report.notable.push(NotableEntry::new(Notable::LowSpace));
    report
        .notable
        .push(NotableEntry::new(Notable::DetectionScope));
    let quiet = render(&report, &with_verbosity(Verbosity::Quiet));
    assert!(quiet.contains("low_space"), "{quiet}");
    assert!(!quiet.contains("detection_scope"), "{quiet}");
}

#[test]
fn normal_level_shows_changes_and_differences_without_timing() {
    let text = render(
        &replacement_with_timing(),
        &with_verbosity(Verbosity::Normal),
    );
    assert!(text.contains("3 repl"));
    assert!(text.contains("diff (3 hunks)"));
    assert!(!text.contains("timing"));
}

#[test]
fn detailed_level_adds_the_timing_of_the_steps() {
    let text = render(
        &replacement_with_timing(),
        &with_verbosity(Verbosity::Detailed),
    );
    assert!(text.contains("3 repl"));
    assert!(text.contains("diff (3 hunks)"));
    assert!(text.ends_with("timing parse 1ms \u{b7} read 14ms"));
}

fn removal_of(count: usize) -> Report {
    let mut report = Report::new(ReportStatus::Ok, "remove");
    for index in 0..count {
        report.changes.push(Change::new(
            format!("/srv/app/f{index}.tmp").as_str(),
            ChangeAction::Delete,
        ));
    }
    report
}

#[test]
fn changes_beyond_the_page_limit_are_counted_not_listed() {
    let text = text_of(&removal_of(120));
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 1 + 50 + 1);
    assert!(lines[1].starts_with("  /srv/app/f0.tmp "));
    assert!(lines[1].ends_with("  delete"));
    assert_eq!(lines[51], "  \u{2026} 70 more changes");
}

#[test]
fn the_limit_option_sets_the_page_size() {
    let options = RenderOptions {
        limit: 3,
        ..RenderOptions::default()
    };
    let text = render(&removal_of(5), &options);
    assert_eq!(text.lines().count(), 1 + 3 + 1);
    assert!(text.ends_with("  \u{2026} 2 more changes"));
}

#[test]
fn compact_and_markdown_count_the_changes_beyond_the_page_limit() {
    let report = removal_of(120);
    let compact = render(&report, &options(OutputFormat::Compact));
    assert!(
        compact
            .lines()
            .any(|line| line == "omitted changes=70 hunks=0 rows=0"),
        "{compact}"
    );
    assert_eq!(
        compact
            .lines()
            .filter(|line| line.starts_with("change delete "))
            .count(),
        50
    );
    let markdown = render(&report, &options(OutputFormat::Markdown));
    assert!(markdown.ends_with("70 changes not shown"), "{markdown}");
}

#[test]
fn a_file_name_with_a_line_break_stays_on_one_line_in_text() {
    let mut report = Report::new(ReportStatus::Ok, "remove");
    report
        .changes
        .push(Change::new("/srv/app/a\nb.tmp", ChangeAction::Delete));
    report.notable.push(NotableEntry {
        path: Some("/srv/app/a\nb.tmp".to_owned()),
        ..NotableEntry::new(Notable::SystemPath)
    });
    let text = text_of(&report);
    assert!(text.contains("\n  /srv/app/a\\nb.tmp  delete\n"), "{text}");
    assert!(text.contains("system_path  /srv/app/a\\nb.tmp"), "{text}");
    assert_eq!(text.lines().count(), 4, "{text}");
}

#[test]
fn quiet_level_does_not_mention_the_omitted_changes() {
    let quiet = RenderOptions {
        verbosity: Verbosity::Quiet,
        format: OutputFormat::Compact,
        ..RenderOptions::default()
    };
    let compact = render(&removal_of(120), &quiet);
    assert!(!compact.contains("omitted"), "{compact}");
    let text = render(&removal_of(120), &with_verbosity(Verbosity::Quiet));
    assert!(!text.contains("more changes"), "{text}");
}

#[test]
fn one_change_beyond_the_page_limit_is_counted_in_the_singular() {
    let text = text_of(&removal_of(51));
    assert!(text.ends_with("  \u{2026} 1 more change"), "{text}");
}

fn report_with_output(count: usize) -> Report {
    let lines: Vec<String> = (0..count).map(|index| format!("l{index}")).collect();
    let mut report = Report::new(ReportStatus::Ok, "run");
    report.exec = Some(
        Record::new(RecordKind::Exec)
            .with("stdout", Value::Text(lines.join("\n")))
            .with("exit_code", Value::Int(0)),
    );
    report
}

#[test]
fn long_output_is_written_whole_at_every_level_below_the_budget() {
    let report = report_with_output(30);
    for verbosity in [Verbosity::Normal, Verbosity::Detailed] {
        let text = render(&report, &with_verbosity(verbosity));
        assert!(text.contains("\n  l0\n  l1\n"), "{text}");
        assert!(text.contains("\n  l10\n"), "{text}");
        assert!(text.contains("\n  l28\n  l29"), "{text}");
        assert!(!text.contains("head 10 / tail 10"), "{text}");
        assert!(!text.contains('\u{2026}'), "{text}");
    }
}

#[test]
fn output_of_twenty_lines_is_not_cut() {
    let text = render(&report_with_output(20), &with_verbosity(Verbosity::Normal));
    // A stream that is not cut and is alone has no caption.
    assert!(text.contains("\n  l10\n"), "{text}");
    assert!(!text.contains("stdout"), "{text}");
    assert!(!text.contains('\u{2026}'), "{text}");
}

fn entry(name: &str, depth: i64, directory: bool, size: u64) -> Record {
    let mut record = Record::new(RecordKind::Entry)
        .with("name", Value::Text(name.to_owned()))
        .with("depth", Value::Int(depth))
        .with("size", Value::Size(Size::from_bytes(size)));
    if directory {
        record.set("type", Value::Enum("directory".to_owned()));
    }
    record
}

fn listing(rows: Vec<Record>) -> Report {
    let mut report = Report::new(ReportStatus::Ok, "tree");
    report.records = Some(RecordsPage {
        record_type: RecordKind::Entry,
        matched: Some(rows.len() as u64),
        header: None,
        rows,
    });
    report
}

#[test]
fn entries_with_a_depth_are_drawn_as_a_tree_in_text() {
    let report = listing(vec![
        entry("app", 0, true, 0),
        entry("src", 1, true, 0),
        entry("a.go", 2, false, 1127),
        entry("b.go", 2, false, 8192),
        entry("README", 1, false, 12),
    ]);
    let expected = [
        "OK tree \u{b7} matched 5 \u{b7} shown 5",
        "app/",
        "|-- src/",
        "|   |-- a.go  1.1kib",
        "|   `-- b.go  8.0kib",
        "`-- README  12b",
    ]
    .join("\n");
    assert_eq!(text_of(&report), expected);
}

fn found(path: &str, depth: i64, size: u64) -> Record {
    let name = path.rsplit('/').next().unwrap_or(path);
    entry(name, depth, false, size).with("path", Value::Path(path.to_owned()))
}

#[test]
fn matches_are_drawn_under_the_directories_of_their_paths() {
    let report = listing(vec![
        found("/srv/app/src/a.go", 2, 1127),
        found("/srv/app/src/sub/b.go", 3, 8192),
    ]);
    let expected = [
        "OK tree \u{b7} matched 2 \u{b7} shown 2",
        "`-- src/",
        "    |-- a.go  1.1kib",
        "    `-- sub/",
        "        `-- b.go  8.0kib",
    ]
    .join("\n");
    assert_eq!(text_of(&report), expected);
}

#[test]
fn matches_are_drawn_under_their_directories_in_markdown() {
    let report = listing(vec![found("/srv/app/src/a.go", 2, 1127)]);
    let text = render(&report, &options(OutputFormat::Markdown));
    assert!(
        text.ends_with("```\n`-- src/\n    `-- a.go  1.1kib\n```"),
        "{text}"
    );
}

#[test]
fn a_multi_line_value_stays_inside_its_table_cell_in_text() {
    let row = |name: &str, text: &str| {
        Record::new(RecordKind::Entry)
            .with("name", Value::Text(name.to_owned()))
            .with("text", Value::Text(text.to_owned()))
    };
    let report = listing(vec![row("a.txt", "one\ntwo\r\n"), row("b.txt", "x")]);
    let expected = [
        "OK tree \u{b7} matched 2 \u{b7} shown 2",
        "name   text",
        "a.txt  one\\ntwo\\r\\n",
        "b.txt  x",
    ]
    .join("\n");
    assert_eq!(text_of(&report), expected);
}

#[test]
fn a_multi_line_value_stays_on_one_line_in_compact() {
    let report = listing(vec![
        Record::new(RecordKind::Entry).with("text", Value::Text("one\ntwo".to_owned())),
    ]);
    let text = render(&report, &options(OutputFormat::Compact));
    assert!(
        text.lines().any(|line| line == "entry text=\"one\\ntwo\""),
        "{text}"
    );
}

#[test]
fn a_carriage_return_in_a_hunk_line_is_shown_as_an_escape_in_text() {
    let mut report = Report::new(ReportStatus::Ok, "replace");
    report.diff.push(Hunk {
        path: "/srv/app/a.txt".into(),
        lines: vec!["-old\r".to_owned(), "+\tnew\r".to_owned()],
        ..Hunk::default()
    });
    let text = render(&report, &options(OutputFormat::Text));
    assert!(!text.contains('\r'), "{text:?}");
    assert!(text.contains("- old\\r"), "{text}");
    assert!(text.contains("+ \tnew\\r"), "{text}");
    let compact = render(&report, &options(OutputFormat::Compact));
    assert!(!compact.contains('\r'), "{compact:?}");
    assert!(
        compact.contains("diff /srv/app/a.txt:0 -old\\r"),
        "{compact}"
    );
}

#[test]
fn a_fence_in_a_hunk_does_not_close_the_markdown_block() {
    let mut report = Report::new(ReportStatus::Ok, "replace");
    report.diff.push(Hunk {
        path: "/srv/app/README.md".into(),
        lines: vec![
            "+```rust".to_owned(),
            "+fn main() {}".to_owned(),
            "+```".to_owned(),
        ],
        ..Hunk::default()
    });
    let text = render(&report, &options(OutputFormat::Markdown));
    assert!(
        text.contains("````diff\n+```rust\n+fn main() {}\n+```\n````"),
        "{text}"
    );
}

#[test]
fn a_fence_in_the_output_does_not_close_the_markdown_block() {
    let mut report = Report::new(ReportStatus::Ok, "run");
    report.exec = Some(
        Record::new(RecordKind::Exec).with("stdout", Value::Text("```\ncode\n```\n".to_owned())),
    );
    let text = render(&report, &options(OutputFormat::Markdown));
    assert!(
        text.contains("**stdout**\n````\n```\ncode\n```\n````"),
        "{text}"
    );
}

#[test]
fn directories_between_the_root_and_a_deep_match_are_drawn_in_every_format() {
    let report = listing(vec![found("/abs/a/b/c/d.txt", 3, 1)]);
    let expected = [
        "OK tree \u{b7} matched 1 \u{b7} shown 1",
        "`-- b/",
        "    `-- c/",
        "        `-- d.txt  1b",
    ]
    .join("\n");
    assert_eq!(text_of(&report), expected);
    let markdown = render(&report, &options(OutputFormat::Markdown));
    assert!(
        markdown.ends_with("```\n`-- b/\n    `-- c/\n        `-- d.txt  1b\n```"),
        "{markdown}"
    );
}

#[test]
fn a_directory_with_a_line_break_in_its_path_is_drawn_on_one_line() {
    let report = listing(vec![found("/abs/a/we\nird/d.txt", 2, 1)]);
    let text = text_of(&report);
    assert!(text.contains("`-- we\\nird/\n"), "{text}");
    assert_eq!(text.lines().count(), 3, "{text}");
}

#[test]
fn a_multi_line_value_stays_inside_its_table_cell_in_markdown() {
    let report = listing(vec![
        Record::new(RecordKind::Content)
            .with("path", Value::Path("/abs/multi.txt".to_owned()))
            .with("text", Value::Text("one\ntwo\r\nthree|four".to_owned())),
    ]);
    let markdown = render(&report, &options(OutputFormat::Markdown));
    assert!(
        markdown.contains("| /abs/multi.txt | one\\ntwo\\r\\nthree\\|four |"),
        "{markdown}"
    );
    assert_eq!(
        markdown
            .lines()
            .filter(|line| line.starts_with('|'))
            .count(),
        3,
        "{markdown}"
    );
}

fn report_naming_a_file_with_a_line_break() -> Report {
    let path = "/abs/we\nird.txt";
    let mut report = Report::new(ReportStatus::Ok, "replace");
    report.changes.push(Change::new(path, ChangeAction::Modify));
    report.diff.push(Hunk {
        path: path.into(),
        new_start: 4,
        lines: vec!["+x".to_owned()],
        ..Hunk::default()
    });
    report.notable.push(NotableEntry {
        path: Some(path.to_owned()),
        detail: Some("sample: /abs/a\nb".to_owned()),
        ..NotableEntry::new(Notable::SystemPath)
    });
    report.result_file = Some(path.to_owned());
    report
}

#[test]
fn a_file_name_with_a_line_break_stays_on_one_line_in_markdown() {
    let text = render(
        &report_naming_a_file_with_a_line_break(),
        &options(OutputFormat::Markdown),
    );
    assert!(text.contains("| `/abs/we\\nird.txt` |"), "{text}");
    assert!(text.contains("`/abs/we\\nird.txt:4`\n```diff"), "{text}");
    assert!(
        text.contains("- alert system_path /abs/we\\nird.txt sample: /abs/a\\nb"),
        "{text}"
    );
    assert!(text.contains("result file `/abs/we\\nird.txt`"), "{text}");
    assert!(!text.contains("we\nird"), "{text}");
}

#[test]
fn a_file_name_with_a_line_break_stays_on_one_line_in_compact_and_text() {
    let report = report_naming_a_file_with_a_line_break();
    let compact = render(&report, &options(OutputFormat::Compact));
    assert!(compact.contains("diff /abs/we\\nird.txt:4 +x"), "{compact}");
    assert!(
        compact.contains("change modify \"/abs/we\\nird.txt\""),
        "{compact}"
    );
    assert!(!compact.contains("we\nird"), "{compact}");
    let text = text_of(&report);
    assert!(text.contains("result file /abs/we\\nird.txt"), "{text}");
    assert!(!text.contains("we\nird"), "{text}");
}

#[test]
fn control_characters_of_a_file_name_are_escaped_in_every_format() {
    let mut report = Report::new(ReportStatus::Ok, "remove");
    report
        .changes
        .push(Change::new("/abs/t\tb\u{7}.txt", ChangeAction::Delete));
    let text = text_of(&report);
    assert!(text.contains("  /abs/t\\tb\\u{7}.txt  delete"), "{text}");
    let markdown = render(&report, &options(OutputFormat::Markdown));
    assert!(
        markdown.contains("| `/abs/t\\tb\\u{7}.txt` |"),
        "{markdown}"
    );
    let compact = render(&report, &options(OutputFormat::Compact));
    assert!(
        compact.contains("change delete \"/abs/t\\tb\\u0007.txt\""),
        "{compact}"
    );
}

#[test]
fn a_path_that_is_not_valid_unicode_keeps_its_raw_form_in_json() {
    let raw = nurt_contracts::value::Bytes::new(b"/abs/bad\xffname.txt".to_vec());
    let mut change = Change::new("/abs/bad\u{fffd}name.txt", ChangeAction::Delete);
    change.raw_path = Some(raw.clone());
    let mut report = Report::new(ReportStatus::Ok, "remove");
    report.changes.push(change);
    report.notable.push(NotableEntry {
        path: Some("/abs/bad\u{fffd}name.txt".to_owned()),
        raw_path: Some(raw.clone()),
        ..NotableEntry::new(Notable::Portability)
    });
    let json: serde_json::Value =
        serde_json::from_str(&render(&report, &options(OutputFormat::Json))).unwrap();
    assert_eq!(json["changes"][0]["path"], "/abs/bad\u{fffd}name.txt");
    assert_eq!(json["changes"][0]["raw_path"], raw.to_base64());
    assert_eq!(json["notable"][0]["raw_path"], raw.to_base64());
    let valid = Change::new("/abs/a.txt", ChangeAction::Delete);
    let json = serde_json::to_value(&valid).unwrap();
    assert!(json.get("raw_path").is_none(), "{json}");
}

#[test]
fn entries_with_a_depth_stay_a_flat_list_in_json() {
    let report = listing(vec![entry("app", 0, true, 0), entry("src", 1, true, 0)]);
    let json = render(&report, &options(OutputFormat::Json));
    let value: serde_json::Value = serde_json::from_str(&json).unwrap();
    let rows = value["records"]["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[1]["fields"]["depth"], json!({"t": "int", "v": 1}));
}

#[test]
fn the_fields_option_keeps_the_named_fields_in_the_given_order() {
    let options = RenderOptions {
        fields: Some(vec!["name".to_owned(), "size".to_owned()]),
        ..RenderOptions::default()
    };
    let expected = [
        "OK find \u{b7} matched 148 \u{b7} shown 2",
        "name  size",
        "a.go  1.1kib",
        "b.go  8.0kib",
    ]
    .join("\n");
    assert_eq!(render(&golden_report("ok-read"), &options), expected);
}

#[test]
fn the_max_chars_option_shortens_bulk_record_fields_but_not_diagnostics() {
    // Bulk reading-program rows are shortened and marked.
    let row = Record::new(RecordKind::Entry)
        .with("path", Value::Path("/srv/app/a.txt".to_owned()))
        .with("note", Value::Text("0123456789abcdef".to_owned()));
    let report = read_report("find", RecordKind::Entry, vec![row]);
    let options = RenderOptions {
        max_chars: 10,
        ..RenderOptions::default()
    };
    let response = respond(&report, &options);
    let rows = &response.report.records.as_ref().unwrap().rows;
    assert_eq!(
        rows[0].get("note"),
        Some(&Value::Text("0123456789".to_owned()))
    );
    assert_eq!(rows[0].get("truncated"), Some(&Value::Bool(true)));

    // A diagnostic record (exec) is never shortened, whatever max_chars says.
    let mut run = Report::new(ReportStatus::Ok, "run");
    run.exec = Some(
        Record::new(RecordKind::Exec).with("stdout", Value::Text("0123456789abcdef".to_owned())),
    );
    let exec = respond(&run, &options).report.exec.unwrap();
    assert_eq!(
        exec.get("stdout"),
        Some(&Value::Text("0123456789abcdef".to_owned()))
    );
    assert_eq!(exec.get("truncated"), None);
}

#[test]
fn compact_output_has_one_record_per_line_without_headings() {
    let expected = [
        "OK find \u{b7} matched 148 \u{b7} shown 2",
        "report kind=find status=ok",
        "entry path=/srv/app/src/a.go name=a.go type=file size=1.1kib modified=2026-11-21T09:12:00Z",
        "entry path=/srv/app/src/b.go name=b.go type=file size=8.0kib modified=2026-11-20T17:40:12Z",
        "next cursor=c_91fe",
    ]
    .join("\n");
    let text = render(&golden_report("ok-read"), &options(OutputFormat::Compact));
    assert_eq!(text, expected);
}

#[test]
fn compact_output_writes_a_change_on_one_line() {
    let text = render(
        &golden_report("ok-replace"),
        &options(OutputFormat::Compact),
    );
    let expected = "change modify /srv/app/src/a.go size=1127>1131 hash=1a2b3c4d>9f8e7d6c \
                    repl=3 added=3 removed=3";
    assert!(text.lines().any(|line| line == expected), "{text}");
    assert!(text.contains("\nreport kind=replace status=ok op=18\n"));
}

#[test]
fn compact_output_writes_an_error_with_its_facts() {
    let text = render(
        &full_error_report(ErrorCode::Assert),
        &options(OutputFormat::Compact),
    );
    assert!(text.contains("error code=E_ASSERT stage=3 message=\"message of the error\""));
    assert!(text.contains("error.expected 12"));
    assert!(text.contains("cause code=E_IO message=\"read failed\""));
}

#[test]
fn markdown_output_writes_a_heading_and_a_table_for_a_read() {
    let expected = [
        "OK find \u{b7} matched 148 \u{b7} shown 2",
        "",
        "| path | name | type | size | modified |",
        "|---|---|---|---|---|",
        "| /srv/app/src/a.go | a.go | file | 1.1kib | 2026-11-21T09:12:00Z |",
        "| /srv/app/src/b.go | b.go | file | 8.0kib | 2026-11-20T17:40:12Z |",
    ]
    .join("\n");
    let text = render(&golden_report("ok-read"), &options(OutputFormat::Markdown));
    assert_eq!(text, expected);
}

#[test]
fn markdown_output_fences_each_hunk_as_a_diff() {
    let text = render(
        &golden_report("planned-replace"),
        &options(OutputFormat::Markdown),
    );
    assert!(text.starts_with("DECISION replace \u{b7} "), "{text}");
    assert!(text.contains("```diff\n-func oldName(x int) {\n+func newName(x int) {\n```"));
    assert!(text.contains("| `/srv/app/src/a.go` | 3 repl |  |  |"));
}

#[test]
fn json_output_is_the_report_with_a_fixed_order_of_fields() {
    let text = render(&golden_report("ok-replace"), &options(OutputFormat::Json));
    assert!(text.starts_with(
        "{\"nurt\":\"1.0\",\"status\":\"ok\",\"verdict\":\"OK\",\"kind\":\"replace\",\"op\":18,"
    ));
    assert!(!text.contains('\n'));
}

#[test]
fn json_output_of_every_golden_report_equals_the_report_at_detailed_level() {
    for (name, value) in golden_reports() {
        let report: Report = serde_json::from_value(value.clone()).unwrap();
        let options = RenderOptions {
            format: OutputFormat::Json,
            verbosity: Verbosity::Detailed,
            ..RenderOptions::default()
        };
        let mut rendered: serde_json::Value =
            serde_json::from_str(&render(&report, &options)).unwrap();
        let verdict = rendered.as_object_mut().unwrap().remove("verdict");
        assert!(
            matches!(
                verdict.as_ref().and_then(serde_json::Value::as_str),
                Some("OK" | "ERROR" | "DECISION")
            ),
            "{name}: {verdict:?}"
        );
        assert_eq!(rendered, value, "{name}");
    }
}

#[test]
fn every_golden_report_renders_in_all_formats() {
    for (name, value) in golden_reports() {
        let report: Report = serde_json::from_value(value).unwrap();
        for format in OutputFormat::ALL {
            for verbosity in Verbosity::ALL {
                let options = RenderOptions {
                    format: *format,
                    verbosity: *verbosity,
                    ..RenderOptions::default()
                };
                assert!(!render(&report, &options).is_empty(), "{name}: {format:?}");
            }
        }
    }
}

fn words_of(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split(|character: char| !character.is_alphabetic())
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
        .collect()
}

fn leaked_words(output: &str, input: &str, words: &[&str]) -> Vec<String> {
    let output = words_of(output);
    let input = words_of(input);
    words
        .iter()
        .filter(|word| {
            output.iter().any(|found| found == **word) && !input.iter().any(|found| found == **word)
        })
        .map(|word| (*word).to_owned())
        .collect()
}

/// The text without the part `undo <operation>` of its first line: the one
/// place where the text names the operation number for `undo`.
fn without_undo_hint(text: &str) -> String {
    let (first, rest) = text.split_once('\n').unwrap_or((text, ""));
    let kept: Vec<&str> = first
        .split(" \u{b7} ")
        .filter(|part| {
            part.strip_prefix("undo ").is_none_or(|number| {
                number.is_empty() || !number.bytes().all(|b| b.is_ascii_digit())
            })
        })
        .collect();
    format!("{}\n{rest}", kept.join(" \u{b7} "))
}

#[test]
fn rendered_results_never_add_words_about_undoing() {
    for (name, value) in golden_reports() {
        let input = value.to_string();
        let report: Report = serde_json::from_value(value).unwrap();
        for format in OutputFormat::ALL {
            let output = without_undo_hint(&render(&report, &options(*format)));
            let leaks = leaked_words(&output, &input, &UNDO_WORDS);
            assert!(leaks.is_empty(), "{name}: {format:?}: {leaks:?}");
        }
    }
}

#[test]
fn rendered_text_of_ordinary_effects_has_no_undo_vocabulary() {
    let mut replacement = replacement_with_timing();
    replacement.notable.clear();
    let mut reports = vec![removal_of(3), replacement];
    reports.push(full_error_report(ErrorCode::Stale));
    reports.push(full_error_report(ErrorCode::RolledBack));
    for report in reports {
        for format in OutputFormat::ALL {
            let output = words_of(&without_undo_hint(&render(&report, &options(*format))));
            for word in UNDO_WORDS {
                assert!(
                    !output.iter().any(|found| found == word),
                    "{format:?}: {word}"
                );
            }
        }
    }
}

#[test]
fn rendered_results_do_not_name_the_product() {
    for (name, mut value) in golden_reports() {
        value.as_object_mut().unwrap().remove("nurt");
        let input = value.to_string();
        let report: Report = serde_json::from_value(golden_value_with_version(value)).unwrap();
        for format in [
            OutputFormat::Text,
            OutputFormat::Markdown,
            OutputFormat::Compact,
        ] {
            let output = render(&report, &options(format));
            let leaks = leaked_words(&output, &input, &["nurt"]);
            assert!(leaks.is_empty(), "{name}: {format:?}");
        }
    }
}

fn golden_value_with_version(mut value: serde_json::Value) -> serde_json::Value {
    value["nurt"] = json!("1.0");
    value
}

#[test]
fn the_response_carries_the_report_the_text_and_the_cursor() {
    let response = respond(&golden_report("ok-replace"), &RenderOptions::default());
    assert_eq!(response.nurt, "1.0");
    assert_eq!(response.report.next_cursor.as_deref(), Some("c_5d2e"));
    assert!(response.has_more());
    let rendered = response.rendered.unwrap();
    assert_eq!(rendered.format, OutputFormat::Text);
    assert_eq!(rendered.text, fixture("ok-replace"));
}

#[test]
fn the_response_to_the_json_format_has_no_rendered_text() {
    let response = respond(&golden_report("ok-read"), &options(OutputFormat::Json));
    assert!(response.rendered.is_none());
    assert_eq!(response.report.kind, "find");
}

#[test]
fn every_response_to_a_golden_report_is_valid_against_the_envelope_schema() {
    let validator = response_validator();
    for (name, value) in golden_reports() {
        let report: Report = serde_json::from_value(value).unwrap();
        for format in OutputFormat::ALL {
            let response = respond(&report, &options(*format));
            assert_eq!(response.validate(), Ok(()), "{name}");
            let value = serde_json::to_value(&response).unwrap();
            assert_valid(&validator, &value, &format!("{name}: {format:?}"));
        }
    }
}

#[test]
fn the_response_text_has_no_colors_even_when_the_options_ask_for_them() {
    let options = RenderOptions {
        color: true,
        width: Some(10),
        ..RenderOptions::default()
    };
    let response = respond(&golden_report("ok-replace"), &options);
    let text = response.rendered.unwrap().text;
    assert!(!text.contains('\u{1b}'));
    assert_eq!(text, fixture("ok-replace"));
}

#[test]
fn colors_are_written_only_when_asked() {
    let report = golden_report("ok-replace");
    let plain = render(&report, &RenderOptions::default());
    assert!(!plain.contains('\u{1b}'));
    let options = RenderOptions {
        color: true,
        ..RenderOptions::default()
    };
    let colored = render(&report, &options);
    assert!(
        colored.starts_with("\u{1b}[32mOK replace \u{b7} "),
        "{colored}"
    );
    assert!(colored.contains("\u{1b}[2m  - encoding_preserved"));
}

#[test]
fn the_width_option_shortens_lines_of_the_text_format() {
    let options = RenderOptions {
        width: Some(40),
        ..RenderOptions::default()
    };
    let text = render(&golden_report("ok-replace"), &options);
    assert!(text.lines().all(|line| line.width() <= 40), "{text}");
    assert!(text.contains('\u{2026}'));
}

#[test]
fn a_failed_check_after_the_effect_shows_the_effect_and_the_error() {
    let mut report = golden_report("ok-replace");
    report.error = Some(
        nurt_contracts::error::Error::new(ErrorCode::Assert, "assert failed")
            .with_stage(nurt_contracts::error::Stage::After)
            .with_effect_applied(true),
    );
    let text = text_of(&report);
    assert!(
        text.starts_with(
            "ERROR replace \u{b7} E_ASSERT \u{b7} assert failed \u{b7} effect applied \u{b7} "
        ),
        "{text}"
    );
    // The first line says the code, the message and the applied effect once.
    assert_eq!(text.matches("E_ASSERT").count(), 1, "{text}");
    assert_eq!(text.matches("effect applied").count(), 1, "{text}");
    assert!(text.contains("\n  /srv/app/src/a.go "), "{text}");
}

#[test]
fn a_stopped_run_says_that_the_program_ran_and_not_that_an_effect_applied() {
    let mut report = golden_report("ok-replace");
    report.error = Some(
        nurt_contracts::error::Error::new(ErrorCode::Timeout, "the program reached its time limit")
            .with_effect_applied(true)
            .with_detail("command", serde_json::json!(["sleep", "10"]))
            .with_detail("elapsed", serde_json::json!("1s")),
    );
    let text = text_of(&report);
    assert!(text.contains("the program ran"), "{text}");
    assert!(!text.contains("effect applied"), "{text}");
}

fn report_with_result_file() -> Report {
    let mut report = golden_report("ok-replace");
    report.result_file = Some("/srv/results/work 1.txt".to_owned());
    report.timing = Some(Timing {
        parse_ms: Some(1),
        ..Timing::default()
    });
    report
}

#[test]
fn text_names_the_result_file_before_the_timing() {
    let text = render(
        &report_with_result_file(),
        &with_verbosity(Verbosity::Detailed),
    );
    assert!(text.ends_with("result file /srv/results/work 1.txt\ntiming parse 1ms"));
}

#[test]
fn quiet_level_keeps_the_result_file() {
    let text = render(
        &report_with_result_file(),
        &with_verbosity(Verbosity::Quiet),
    );
    assert!(text.ends_with("result file /srv/results/work 1.txt"));
}

#[test]
fn markdown_and_compact_name_the_result_file() {
    let report = report_with_result_file();
    let markdown = RenderOptions {
        format: OutputFormat::Markdown,
        ..RenderOptions::default()
    };
    let compact = RenderOptions {
        format: OutputFormat::Compact,
        ..RenderOptions::default()
    };
    assert!(render(&report, &markdown).contains("result file `/srv/results/work 1.txt`"));
    assert!(
        render(&report, &compact)
            .lines()
            .any(|line| line == "result file=\"/srv/results/work 1.txt\"")
    );
}

#[test]
fn json_carries_the_result_file_and_validates() {
    let report = report_with_result_file();
    let options = RenderOptions {
        format: OutputFormat::Json,
        ..RenderOptions::default()
    };
    let value: serde_json::Value = serde_json::from_str(&render(&report, &options)).unwrap();
    assert_eq!(value["result_file"], "/srv/results/work 1.txt");
    assert!(common::report_validator().is_valid(&value));
}

/// The rows of two kinds are written as two tables, each with the columns of
/// its own kind.
#[test]
fn rows_of_two_kinds_are_written_as_two_tables() {
    let edit = |line: i64| {
        Record::new(RecordKind::Row)
            .with("line", Value::Int(line))
            .with("new_text", Value::Text("beta".to_owned()))
    };
    let summary = Record::new(RecordKind::Map).with("plan", Value::Text("p1".to_owned()));
    let report = read_report(
        "code.rename",
        RecordKind::Row,
        vec![edit(1), summary, edit(2)],
    );
    let shown = text_of(&report);
    let heads: Vec<&str> = shown
        .lines()
        .filter(|line| line.contains("line") || line.contains("plan"))
        .collect();
    assert_eq!(heads.len(), 2, "{shown}");
    assert!(
        heads
            .iter()
            .all(|line| !(line.contains("line") && line.contains("plan"))),
        "{shown}"
    );
}

/// The first line names the continuation that `next` takes and never the
/// cursor of a page, which `next` does not take.
#[test]
fn the_first_line_names_only_the_continuation_that_next_takes() {
    let mut report = Report::new(ReportStatus::Ok, "find");
    report.next_cursor = Some("c_91fe".to_owned());
    let without = text_of(&report);
    assert!(
        !without.contains("cursor") && !without.contains("c_91fe"),
        "{without}"
    );
    report.continuation = Some(nurt_contracts::continuation::Continuation {
        id: "c3".to_owned(),
        unit: nurt_contracts::continuation::ContinuationUnit::Records,
        shown: 2,
        remaining: 146,
        cut_lines: 0,
        older: false,
    });
    let with = text_of(&report);
    assert!(
        with.contains("more: next") && !with.contains("c_91fe"),
        "{with}"
    );
}

/// The file of the recipes keeps its absolute path under `base`, and the file
/// of another command is written relative to `base`.
#[test]
fn the_file_of_the_recipes_is_written_with_its_absolute_path() {
    let with_base = |kind: &str| {
        let mut report = Report::new(ReportStatus::Ok, kind);
        report.changes.push(Change::new(
            "/srv/app/.nurt.recipes.toml",
            ChangeAction::Create,
        ));
        let options = RenderOptions {
            base: Some("/srv/app".to_owned()),
            ..RenderOptions::default()
        };
        render(&report, &options)
    };
    assert!(with_base("recipe").contains("/srv/app/.nurt.recipes.toml"));
    assert!(!with_base("write").contains("/srv/app/.nurt.recipes.toml"));
}

fn read_report(kind: &str, record_type: RecordKind, rows: Vec<Record>) -> Report {
    let mut report = Report::new(ReportStatus::Ok, kind);
    report.records = Some(RecordsPage {
        record_type,
        matched: Some(rows.len() as u64),
        header: None,
        rows,
    });
    report
}

/// Names in the header row of the table of a text rendering.
fn table_columns(text: &str) -> Vec<String> {
    text.lines()
        .nth(1)
        .unwrap()
        .split_whitespace()
        .map(str::to_owned)
        .collect()
}

/// Names of the fields of one record written as one line per field.
fn field_names(text: &str) -> Vec<String> {
    text.lines()
        .skip(1)
        .filter_map(|line| line.split_whitespace().next())
        .map(str::to_owned)
        .collect()
}

fn operation_row() -> Record {
    Record::new(RecordKind::Operation)
        .with("id", Value::Int(18))
        .with("time", Value::Text("2026-11-21T09:12:00Z".to_owned()))
        .with("kind", Value::Text("replace".to_owned()))
        .with("action", Value::Text("apply".to_owned()))
        .with("summary", Value::Text("3 files".to_owned()))
        .with("state", Value::Enum("available".to_owned()))
        .with("files", Value::Int(3))
        .with("bytes", Value::Size(Size::from_bytes(2048)))
        .with("bulk", Value::Bool(false))
        .with("session", Value::Text("s1".to_owned()))
        .with("ast_hash", Value::Text("sha256:aa".to_owned()))
        .with("manifest_sha256", Value::Text("sha256:bb".to_owned()))
        .with("pinned", Value::Bool(false))
}

#[test]
fn text_of_the_history_shows_the_essential_columns_only() {
    let report = read_report("history", RecordKind::Operation, vec![operation_row()]);
    assert_eq!(
        table_columns(&text_of(&report)),
        ["id", "time", "kind", "state", "files", "bytes", "summary"]
    );
}

#[test]
fn text_of_the_history_shows_when_an_operation_expires_and_why_it_expired() {
    let available = operation_row().with("expires", Value::Text("2026-11-21T09:42:00Z".to_owned()));
    let expired = operation_row()
        .with("state", Value::Enum("expired".to_owned()))
        .with("expired_by", Value::Text("time".to_owned()));
    let report = read_report("history", RecordKind::Operation, vec![available, expired]);
    assert_eq!(
        table_columns(&text_of(&report)),
        [
            "id",
            "time",
            "kind",
            "state",
            "expires",
            "expired_by",
            "files",
            "bytes",
            "summary"
        ]
    );
}

#[test]
fn the_history_shows_every_column_in_detailed_text_and_in_json() {
    let report = read_report("history", RecordKind::Operation, vec![operation_row()]);
    let detailed = RenderOptions {
        verbosity: Verbosity::Detailed,
        ..RenderOptions::default()
    };
    assert!(field_names(&render(&report, &detailed)).contains(&"manifest_sha256".to_owned()));
    let json = RenderOptions {
        format: OutputFormat::Json,
        ..RenderOptions::default()
    };
    let value: serde_json::Value = serde_json::from_str(&render(&report, &json)).unwrap();
    assert!(!value["records"]["rows"][0]["fields"]["manifest_sha256"].is_null());
}

#[test]
fn named_fields_override_the_default_columns() {
    let report = read_report("history", RecordKind::Operation, vec![operation_row()]);
    let options = RenderOptions {
        fields: Some(vec!["id".to_owned(), "pinned".to_owned()]),
        ..RenderOptions::default()
    };
    assert_eq!(table_columns(&render(&report, &options)), ["id", "pinned"]);
}

#[test]
fn text_of_one_value_is_written_as_its_own_lines() {
    let answer = "read — Read a file.\n  read PATH\n\tparams: lines\r";
    let row = Record::new(RecordKind::Value).with("value", Value::Text(answer.to_owned()));
    let report = read_report("help", RecordKind::Value, vec![row]);
    let text = text_of(&report);
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(
        lines[1..],
        ["read — Read a file.", "  read PATH", "\tparams: lines\\r"],
        "{text}"
    );

    let number = Record::new(RecordKind::Value).with("value", Value::Int(42));
    let report = read_report("evaluate", RecordKind::Value, vec![number]);
    assert_eq!(text_of(&report).lines().nth(1), Some("value"));

    let two =
        |text: &str| Record::new(RecordKind::Value).with("value", Value::Text(text.to_owned()));
    let report = read_report("evaluate", RecordKind::Value, vec![two("a\nb"), two("c")]);
    let text = text_of(&report);
    assert_eq!(
        text.lines().skip(1).collect::<Vec<_>>(),
        ["value", "a\\nb", "c"]
    );
}

/// A record of the kind `entry` with `count` fields besides `path`.
fn wide_record(path: &str, count: usize) -> Record {
    let mut record = Record::new(RecordKind::Entry).with("path", Value::Path(path.to_owned()));
    for index in 1..=count {
        record = record.with(
            &format!("field{index}"),
            Value::Int(num_traits::AsPrimitive::<i64>::as_(index)),
        );
    }
    record.with("note", Value::Text(String::new()))
}

#[test]
fn text_of_one_record_with_many_fields_has_one_line_per_field() {
    let report = read_report(
        "info",
        RecordKind::Entry,
        vec![wide_record("/srv/a.txt", 8)],
    );
    let text = text_of(&report);
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 11, "{text}");
    assert_eq!(lines[1], "path    /srv/a.txt");
    assert_eq!(lines[2], "field1  1");
    assert_eq!(lines[9], "field8  8");
    assert_eq!(lines[10], "note");
    let longest = lines.iter().map(|line| line.chars().count()).max().unwrap();
    assert!(longest < 30, "{text}");
}

#[test]
fn text_of_a_record_with_few_fields_and_of_several_records_stays_a_table() {
    let few = read_report(
        "info",
        RecordKind::Entry,
        vec![wide_record("/srv/a.txt", 6)],
    );
    let text = text_of(&few);
    assert_eq!(text.lines().count(), 3, "{text}");
    assert_eq!(table_columns(&text).len(), 8);

    let several = read_report(
        "info",
        RecordKind::Entry,
        vec![wide_record("/srv/a.txt", 8), wide_record("/srv/b.txt", 8)],
    );
    let text = text_of(&several);
    assert_eq!(text.lines().count(), 5, "{text}");
    assert_eq!(text.lines().nth(1), Some("under  /srv"));
    assert_eq!(text.lines().nth(2).unwrap().split_whitespace().count(), 10);
}

#[test]
fn text_of_a_search_shows_the_position_and_the_whole_line() {
    let row = Record::new(RecordKind::Match)
        .with("path", Value::Path("/srv/app/a.go".to_owned()))
        .with("no", Value::Int(12))
        .with("column", Value::Int(5))
        .with("start", Value::Int(240))
        .with("end", Value::Int(247))
        .with("text", Value::Text("oldName".to_owned()))
        .with("line", Value::Text("func oldName() {".to_owned()))
        .with("etag", Value::Text("sha256:cc".to_owned()));
    let report = read_report("search", RecordKind::Match, vec![row]);
    let shown = text_of(&report);
    assert_eq!(table_columns(&shown), ["path", "no", "column", "line"]);
    // The line that holds the match is shown, not the fragment alone.
    assert!(shown.contains("func oldName() {"), "{shown}");
}

#[test]
fn every_default_column_is_a_field_of_the_record() {
    let line = Record::new(RecordKind::Line)
        .with("path", Value::Path("/srv/app/a.txt".to_owned()))
        .with("no", Value::Int(1))
        .with("text", Value::Text("x".to_owned()))
        .with("etag", Value::Text("4b-1-1-1-0".to_owned()));
    let columns = table_columns(&text_of(&read_report(
        "lines",
        RecordKind::Line,
        vec![line],
    )));
    assert_eq!(columns, ["path", "no", "text"]);
}

fn content_row(text: &str) -> Record {
    Record::new(RecordKind::Content)
        .with("path", Value::Path("/srv/app/notes.txt".to_owned()))
        .with("text", Value::Text(text.to_owned()))
        .with("lines", Value::Int(1))
        .with("size", Value::Size(Size::from_bytes(6)))
        .with(
            "etag",
            Value::Text("6-18ec42bd3c9baf39-905-204cb2-0-sha256:4fdbc441".to_owned()),
        )
        .with("encoding", Value::Text("utf-8".to_owned()))
        .with("bom", Value::Bool(false))
        .with("line_ending", Value::Enum("lf".to_owned()))
        .with("total_lines", Value::Int(1))
}

#[test]
fn text_of_a_read_shows_the_content_and_leaves_the_description_of_the_file_out() {
    let report = read_report(
        "read",
        RecordKind::Content,
        vec![content_row("alpha\nbeta\n")],
    );
    let text = text_of(&report);
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines[1..], ["1  alpha", "2  beta"], "{text}");
    assert!(!text.contains("/srv/app/notes.txt"), "{text}");
    assert!(!text.contains("sha256"), "{text}");
    let detailed = RenderOptions {
        verbosity: Verbosity::Detailed,
        ..RenderOptions::default()
    };
    assert!(field_names(&render(&report, &detailed)).contains(&"etag".to_owned()));
    let named = RenderOptions {
        fields: Some(vec!["text".to_owned(), "etag".to_owned()]),
        ..RenderOptions::default()
    };
    assert_eq!(table_columns(&render(&report, &named)), ["text", "etag"]);
}

#[test]
fn a_content_without_text_keeps_all_its_fields() {
    let row = Record::new(RecordKind::Content)
        .with("path", Value::Path("/srv/app/logo.png".to_owned()))
        .with("mime", Value::Text("image/png".to_owned()))
        .with("width", Value::Int(64))
        .with("height", Value::Int(64));
    let report = read_report("read", RecordKind::Content, vec![row]);
    assert_eq!(
        table_columns(&text_of(&report)),
        ["path", "mime", "width", "height"]
    );
}

/// The lines of the text of a report after its first line.
fn body_lines(report: &Report) -> Vec<String> {
    text_of(report).lines().skip(1).map(str::to_owned).collect()
}

#[test]
fn a_content_without_a_line_ending_at_its_end_and_an_empty_content_are_marked() {
    let open = read_report("read", RecordKind::Content, vec![content_row("no end")]);
    assert_eq!(
        body_lines(&open),
        ["1  no end", "[no line ending at the end]"]
    );
    let empty = read_report("read", RecordKind::Content, vec![content_row("")]);
    assert_eq!(body_lines(&empty), ["[empty]"]);
    let windows = read_report(
        "read",
        RecordKind::Content,
        vec![content_row("one\r\ntwo\r\n")],
    );
    assert_eq!(body_lines(&windows), ["1  one", "2  two"]);
}

/// Covers the case: a content cut by `max_chars` is not marked as a file
/// without a line ending at its end, because the cut says nothing about it.
#[test]
fn a_content_cut_by_max_chars_is_not_marked_as_without_a_line_ending() {
    let cut = read_report(
        "read",
        RecordKind::Content,
        vec![content_row("a very long li").with("truncated", Value::Bool(true))],
    );
    assert_eq!(body_lines(&cut), ["1  a very long li"]);
}

fn numbered_row(text: &str, first_line: i64) -> Record {
    content_row(text).with("first_line", Value::Int(first_line))
}

#[test]
fn the_gutter_of_a_range_starts_at_its_first_line() {
    let report = read_report(
        "read",
        RecordKind::Content,
        vec![numbered_row("eight\nnine\nten\n", 8)],
    );
    assert_eq!(body_lines(&report), [" 8  eight", " 9  nine", "10  ten"]);
}

#[test]
fn the_gutter_leaves_the_text_of_the_record_as_it_was() {
    let row = numbered_row("eight\nnine\n", 8);
    let report = read_report("read", RecordKind::Content, vec![row]);
    let _ = text_of(&report);
    let page = report.records.as_ref().expect("the report has records");
    assert_eq!(
        page.rows[0].get("text"),
        Some(&Value::Text("eight\nnine\n".to_owned()))
    );
}

#[test]
fn an_empty_line_has_its_number_without_trailing_spaces() {
    let report = read_report(
        "read",
        RecordKind::Content,
        vec![numbered_row("a\n\nb\n", 1)],
    );
    assert_eq!(body_lines(&report), ["1  a", "2", "3  b"]);
}

#[test]
fn a_text_that_carries_its_numbers_gets_no_gutter() {
    let row = numbered_row(" 9  nine\n10  ten\n", 9);
    let report = read_report("read", RecordKind::Content, vec![row]);
    assert_eq!(body_lines(&report), [" 9  nine", "10  ten"]);
}

fn range_value(start: i64, end: i64) -> Value {
    Value::Range(Range::new(Some(start), Some(end)).expect("start is not after end"))
}

#[test]
fn the_gutter_starts_at_the_range_of_the_content_without_a_first_line_field() {
    let row = content_row("eight\nnine\n").with("range", range_value(8, 9));
    let report = read_report("read", RecordKind::Content, vec![row]);
    assert_eq!(body_lines(&report), ["8  eight", "9  nine"]);
    let several = content_row("five\nsix\none\n").with(
        "ranges",
        Value::List(vec![range_value(5, 6), range_value(1, 1)]),
    );
    let report = read_report("read", RecordKind::Content, vec![several]);
    assert_eq!(body_lines(&report), ["5  five", "6  six", "1  one"]);
}

#[test]
fn the_field_first_line_wins_over_the_range() {
    let row = numbered_row("x\n", 40).with("range", range_value(8, 8));
    let report = read_report("read", RecordKind::Content, vec![row]);
    assert_eq!(body_lines(&report), ["40  x"]);
}

#[test]
fn the_cells_of_a_notebook_get_no_gutter() {
    let row = content_row("cell one\ncell two\n").with("cells", Value::List(Vec::new()));
    let report = read_report("read", RecordKind::Content, vec![row]);
    assert_eq!(body_lines(&report), ["cell one", "cell two"]);
}

#[test]
fn the_outline_of_a_file_gets_no_gutter() {
    let row = content_row("fn a()\n  fn b()\n").with("view", Value::Text("outline".to_owned()));
    let report = read_report("read", RecordKind::Content, vec![row]);
    assert_eq!(body_lines(&report), ["fn a()", "  fn b()"]);
}

#[test]
fn the_lines_of_a_content_keep_tabs_and_show_the_other_control_characters() {
    let report = read_report(
        "read",
        RecordKind::Content,
        vec![content_row("a\tb\nc\u{1b}[0m\n\nlast\n")],
    );
    assert_eq!(
        body_lines(&report),
        ["1  a\tb", "2  c\\u{1b}[0m", "3", "4  last"]
    );
}

#[test]
fn a_content_read_by_a_later_stage_names_its_path_above_the_lines() {
    let report = read_report("find", RecordKind::Content, vec![content_row("alpha\n")]);
    assert_eq!(
        body_lines(&report),
        ["path  /srv/app/notes.txt", "1  alpha"]
    );
}

#[test]
fn the_contents_of_two_files_stay_a_table() {
    let rows = vec![content_row("alpha\n"), {
        let mut row = content_row("beta\n");
        row.set("path", Value::Path("/srv/app/other.txt".to_owned()));
        row
    }];
    let report = read_report("read", RecordKind::Content, rows);
    let text = text_of(&report);
    assert_eq!(text.lines().nth(1), Some("under  /srv/app"));
    let columns: Vec<&str> = text.lines().nth(2).unwrap().split_whitespace().collect();
    assert_eq!(columns, ["path", "text", "lines", "size"]);
    assert!(
        text.contains("alpha\\n") && text.contains("beta\\n"),
        "{text}"
    );
}

#[test]
fn the_lines_of_one_file_name_its_path_once_above_the_table() {
    let rows = (1..=3)
        .map(|no| {
            Record::new(RecordKind::Line)
                .with("path", Value::Path("/srv/app/notes.txt".to_owned()))
                .with("no", Value::Int(no))
                .with("text", Value::Text(format!("line {no}")))
                .with("line_ending", Value::Enum("lf".to_owned()))
                .with("etag", Value::Text("24f-18ec444a2990e0cd".to_owned()))
                .with("start", Value::Int(no * 7))
                .with("end", Value::Int(no * 7 + 6))
                .with("encoding", Value::Text("utf-8".to_owned()))
        })
        .collect();
    let report = read_report("lines", RecordKind::Line, rows);
    let text = text_of(&report);
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines[1], "path  /srv/app/notes.txt");
    assert_eq!(
        lines[2].split_whitespace().collect::<Vec<_>>(),
        ["no", "text"]
    );
    assert_eq!(lines[3], "1   line 1");
    assert_eq!(text.matches("/srv/app/notes.txt").count(), 1);
    assert_eq!(lines.len(), 6, "{text}");
}

#[test]
fn a_directory_setting_equal_to_the_base_of_the_call_is_written_in_full() {
    let row = Record::new(RecordKind::Map)
        .with("session", Value::Text("s-1".to_owned()))
        .with("base", Value::Text("/srv/app".to_owned()))
        .with("venv", Value::Text("/srv/app/.venv".to_owned()))
        .with("changed", Value::Bool(false));
    let report = read_report("session", RecordKind::Map, vec![row]);
    let options = RenderOptions {
        base: Some("/srv/app".to_owned()),
        ..RenderOptions::default()
    };
    let text = render(&report, &options);
    assert!(text.contains("/srv/app"), "{text}");
    assert!(text.contains("/srv/app/.venv"), "{text}");
    assert!(!text.split_whitespace().any(|word| word == "."), "{text}");
}

#[test]
fn archive_entries_keep_their_full_member_paths() {
    let rows = ["proj/src/m.txt", "proj/r.txt"]
        .into_iter()
        .map(|path| {
            Record::new(RecordKind::ArchiveEntry)
                .with("path", Value::Path(path.to_owned()))
                .with("name", Value::Text("x".to_owned()))
        })
        .collect();
    let text = text_of(&read_report("archive.list", RecordKind::ArchiveEntry, rows));
    assert!(!text.contains("under"), "{text}");
    assert!(
        text.contains("proj/src/m.txt") && text.contains("proj/r.txt"),
        "{text}"
    );
}

#[test]
fn rows_of_several_files_keep_the_path_column() {
    let rows = ["/srv/a.txt", "/srv/b.txt"]
        .into_iter()
        .map(|path| {
            Record::new(RecordKind::Line)
                .with("path", Value::Path(path.to_owned()))
                .with("no", Value::Int(1))
                .with("text", Value::Text("x".to_owned()))
        })
        .collect();
    let report = read_report("lines", RecordKind::Line, rows);
    let text = text_of(&report);
    assert_eq!(text.lines().nth(1), Some("under  /srv"));
    let columns: Vec<&str> = text.lines().nth(2).unwrap().split_whitespace().collect();
    assert_eq!(columns, ["path", "no", "text"]);
}

/// A report of the kind `find` whose rows are the entries at `paths`.
fn path_rows_text(paths: &[&str]) -> String {
    let rows = paths
        .iter()
        .map(|path| {
            Record::new(RecordKind::Line)
                .with("path", Value::Path((*path).to_owned()))
                .with("no", Value::Int(1))
                .with("text", Value::Text("x".to_owned()))
        })
        .collect();
    text_of(&read_report("find", RecordKind::Line, rows))
}

#[test]
fn rows_under_a_common_directory_name_it_once_and_show_relative_paths() {
    let text = path_rows_text(&[
        "/srv/app/src/a.rs",
        "/srv/app/src/deep/b.rs",
        "/srv/app/src/c.rs",
    ]);
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines[1], "under  /srv/app/src", "{text}");
    assert_eq!(
        lines[2].split_whitespace().collect::<Vec<_>>(),
        ["path", "no", "text"]
    );
    assert!(lines[3].starts_with("a.rs"), "{text}");
    assert!(lines[4].starts_with("deep/b.rs"), "{text}");
    assert!(lines[5].starts_with("c.rs"), "{text}");
    assert_eq!(text.matches("/srv/app/src").count(), 1, "{text}");
}

#[test]
fn the_common_directory_is_cut_at_a_separator_and_not_inside_a_name() {
    let text = path_rows_text(&["/srv/app/alpha.txt", "/srv/app/alpine.txt"]);
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines[1], "under  /srv/app", "{text}");
    assert!(lines[3].starts_with("alpha.txt"), "{text}");
    assert!(lines[4].starts_with("alpine.txt"), "{text}");

    let text = path_rows_text(&["/srv/app", "/srv/app/b.txt"]);
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines[1], "under  /srv", "{text}");
    assert!(lines[3].starts_with("app "), "{text}");
    assert!(lines[4].starts_with("app/b.txt"), "{text}");
}

#[test]
fn paths_of_different_roots_keep_their_full_paths() {
    let text = path_rows_text(&["/srv/a.txt", "/var/b.txt"]);
    assert!(!text.contains("under"), "{text}");
    assert!(
        text.contains("/srv/a.txt") && text.contains("/var/b.txt"),
        "{text}"
    );

    let text = path_rows_text(&["/a.txt", "/b.txt"]);
    assert!(!text.contains("under"), "{text}");
    assert!(text.contains("/a.txt") && text.contains("/b.txt"), "{text}");
}

#[test]
fn windows_paths_are_shortened_at_their_separators() {
    let text = path_rows_text(&["C:\\logs\\a.log", "C:\\logs\\old\\b.log"]);
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines[1], "under  C:\\logs", "{text}");
    assert!(lines[3].starts_with("a.log"), "{text}");
    assert!(lines[4].starts_with("old\\b.log"), "{text}");
}

#[test]
fn one_row_keeps_its_full_path() {
    let text = path_rows_text(&["/srv/app/src/a.rs"]);
    assert!(!text.contains("under"), "{text}");
    assert!(text.contains("/srv/app/src/a.rs"), "{text}");
}

#[test]
fn the_records_keep_their_paths_when_the_display_is_shortened() {
    let rows: Vec<Record> = ["/srv/app/a.txt", "/srv/app/b.txt"]
        .into_iter()
        .map(|path| {
            Record::new(RecordKind::Line)
                .with("path", Value::Path(path.to_owned()))
                .with("no", Value::Int(1))
                .with("text", Value::Text("x".to_owned()))
        })
        .collect();
    let report = read_report("find", RecordKind::Line, rows);
    let text = text_of(&report);
    assert!(text.contains("under  /srv/app"), "{text}");
    let rows = &report.records.as_ref().unwrap().rows;
    assert_eq!(
        rows.iter().map(|row| row.get("path")).collect::<Vec<_>>(),
        [
            Some(&Value::Path("/srv/app/a.txt".to_owned())),
            Some(&Value::Path("/srv/app/b.txt".to_owned())),
        ]
    );
}

#[test]
fn a_long_cell_does_not_widen_the_header_and_the_other_rows() {
    let long = "x".repeat(300);
    let rows = vec![content_row(&long), {
        let mut row = content_row("short");
        row.set("path", Value::Path("/srv/app/other.txt".to_owned()));
        row
    }];
    let report = read_report("read", RecordKind::Content, rows);
    let text = text_of(&report);
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines[1], "under  /srv/app");
    assert!(lines[2].chars().count() < 80, "{}", lines[2]);
    assert!(lines[3].contains(&long));
    assert!(lines[4].chars().count() < 80, "{}", lines[4]);
}

#[test]
fn text_of_a_document_key_shows_the_key_and_its_value() {
    let row = Record::new(RecordKind::Item)
        .with("path", Value::Path("/srv/app/settings.json".to_owned()))
        .with("format", Value::Text("json".to_owned()))
        .with("key", Value::Text("server.port".to_owned()))
        .with("value", Value::Int(8080))
        .with("value_type", Value::Text("int".to_owned()))
        .with("etag", Value::Text("30-18ec444a29a02308".to_owned()))
        .with("line", Value::Int(1))
        .with("column", Value::Int(21))
        .with("start", Value::Int(20))
        .with("end", Value::Int(24));
    let report = read_report("read", RecordKind::Item, vec![row]);
    assert_eq!(
        table_columns(&text_of(&report)),
        ["path", "key", "value", "value_type", "line"]
    );
}

fn response_row() -> Record {
    Record::new(RecordKind::Response)
        .with("url", Value::Text("https://example.com/a".to_owned()))
        .with("status", Value::Int(200))
        .with("body", Value::Text("BODYTEXT of the page".to_owned()))
        .with("bytes", Value::Size(Size::from_bytes(20)))
        .with("elapsed", Value::Text("35ms".to_owned()))
        .with("content_type", Value::Text("text/html".to_owned()))
        .with("final_url", Value::Text("https://example.com/a".to_owned()))
}

#[test]
fn text_of_a_response_prints_the_body() {
    let report = read_report("http.request", RecordKind::Response, vec![response_row()]);
    let text = text_of(&report);
    assert_eq!(
        table_columns(&text),
        ["url", "status", "bytes", "content_type", "elapsed"]
    );
    assert!(text.contains("BODYTEXT of the page"), "{text}");
}

#[test]
fn a_body_of_several_lines_is_a_block_below_the_metadata() {
    let row = response_row().with(
        "body",
        Value::Text("<html>\n\t<p>one</p>\n</html>\n".to_owned()),
    );
    let report = read_report("http.request", RecordKind::Response, vec![row]);
    let text = text_of(&report);
    assert!(!text.contains("\\n"), "{text}");
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(
        lines[lines.len() - 3..],
        ["<html>", "\t<p>one</p>", "</html>"]
    );
    assert!(lines[lines.len() - 4].contains("200"), "{text}");
}

#[test]
fn a_response_without_a_body_keeps_its_table() {
    let mut row = response_row();
    row.remove("body");
    let report = read_report("http.request", RecordKind::Response, vec![row]);
    assert_eq!(
        table_columns(&text_of(&report)),
        ["url", "status", "bytes", "content_type", "elapsed"]
    );
}

#[test]
fn the_body_of_a_response_is_printed_on_request() {
    let report = read_report("http.request", RecordKind::Response, vec![response_row()]);
    let options = RenderOptions {
        fields: Some(vec!["status".to_owned(), "body".to_owned()]),
        ..RenderOptions::default()
    };
    assert!(render(&report, &options).contains("BODYTEXT of the page"));
    let detailed = RenderOptions {
        verbosity: Verbosity::Detailed,
        ..RenderOptions::default()
    };
    assert!(render(&report, &detailed).contains("BODYTEXT of the page"));
}

#[test]
fn notes_without_a_detail_show_the_message_of_their_code() {
    use nurt_contracts::report::{Notable, NotableEntry};

    let mut report = Report::new(ReportStatus::Ok, "remove");
    report.notable = vec![
        NotableEntry::new(Notable::NothingMatched),
        NotableEntry::new(Notable::DetectionScope),
    ];
    // The first line says `nothing matched`, so the block does not repeat the
    // note, and a run that changed nothing has no use for `detection_scope`.
    let text = text_of(&report);
    assert_eq!(text, "OK remove \u{b7} nothing matched");
    let detailed = render(&report, &with_verbosity(Verbosity::Detailed));
    assert!(
        detailed.contains("nothing_matched  the program had no targets, so nothing was changed"),
        "{detailed}"
    );
    assert!(
        detailed.contains(
            "detection_scope  changes made by the program outside the watched directories are not detected"
        ),
        "{detailed}"
    );
}

#[test]
fn the_notes_that_only_tell_the_context_belong_to_the_detailed_text() {
    use nurt_contracts::report::Severity;

    let mut scope = NotableEntry::new(Notable::DetectionScope);
    scope.detail = Some("changes are detected only in /srv/app".to_owned());
    let mut action = NotableEntry::new(Notable::DetectionScope);
    action.severity = Severity::Notice;
    action.detail = Some("automatic change detection skipped".to_owned());
    let mut report = Report::new(ReportStatus::Ok, "run");
    report
        .changes
        .push(Change::new("/srv/app/a.txt", ChangeAction::Create));
    report.notable = vec![
        scope,
        action,
        NotableEntry::new(Notable::PostStagesDeferred),
    ];
    let normal = render(&report, &with_verbosity(Verbosity::Normal));
    assert!(!normal.contains("detected only in"), "{normal}");
    assert!(!normal.contains("post_stages_deferred"), "{normal}");
    assert!(
        normal.contains("automatic change detection skipped"),
        "{normal}"
    );
    let detailed = render(&report, &with_verbosity(Verbosity::Detailed));
    assert!(detailed.contains("detected only in"), "{detailed}");
    assert!(detailed.contains("post_stages_deferred"), "{detailed}");
}

#[test]
fn a_note_with_a_detail_keeps_its_own_text() {
    use nurt_contracts::report::{Notable, NotableEntry};

    let mut entry = NotableEntry::new(Notable::DetectionScope);
    entry.detail = Some("changes outside /srv/app are not detected".to_owned());
    let mut report = Report::new(ReportStatus::Ok, "run");
    report.notable = vec![entry];
    let text = render(&report, &with_verbosity(Verbosity::Detailed));
    assert!(text.contains("detection_scope  changes outside /srv/app are not detected"));
    assert!(!text.contains("outside the watched directories"));
}

fn continued(older: bool) -> Report {
    let mut report = golden_report("ok-read");
    report.continuation = Some(nurt_contracts::continuation::Continuation {
        id: "c3".to_owned(),
        unit: nurt_contracts::continuation::ContinuationUnit::Records,
        shown: 2,
        remaining: 146,
        cut_lines: 0,
        older,
    });
    report
}

#[test]
fn the_text_of_a_shortened_read_ends_with_the_hint_of_the_latest_continuation() {
    let text = render(&continued(false), &RenderOptions::default());
    let first = text.lines().next().unwrap();
    assert!(first.ends_with("shown 2 \u{b7} more: next"), "{first}");
}

#[test]
fn the_hint_names_the_identifier_when_a_newer_continuation_exists() {
    let text = render(&continued(true), &RenderOptions::default());
    assert!(
        text.lines().next().unwrap().ends_with("more: next c3"),
        "{text}"
    );
}

#[test]
fn a_response_without_records_ends_with_the_hint_on_its_own_line() {
    let mut report = Report::new(ReportStatus::Ok, "run");
    report.continuation = continued(false).continuation;
    let text = render(&report, &RenderOptions::default());
    assert_eq!(text, "OK run \u{b7} more: next");
}

#[test]
fn compact_and_markdown_write_the_continuation_and_the_hint() {
    let compact = render(&continued(false), &options(OutputFormat::Compact));
    assert!(
        compact.contains("continuation id=c3 unit=records shown=2 remaining=146 cut_lines=0"),
        "{compact}"
    );
    assert!(compact.starts_with("OK find \u{b7} "), "{compact}");
    assert!(compact.lines().next().unwrap().ends_with("more: next"));
    let markdown = render(&continued(true), &options(OutputFormat::Markdown));
    assert!(
        markdown.lines().next().unwrap().ends_with("more: next c3"),
        "{markdown}"
    );
}

#[test]
fn with_a_base_the_paths_of_an_error_are_relative_and_the_detailed_text_keeps_them() {
    let report = full_error_report(ErrorCode::Assert);
    let relative = render(
        &report,
        &RenderOptions {
            base: Some("/srv/app".to_owned()),
            ..RenderOptions::default()
        },
    );
    assert!(relative.contains("  location data.json:4:9"), "{relative}");
    assert!(relative.contains("  sample (1) a.go"), "{relative}");
    // A program stays as it is, so that it can be sent again.
    assert!(
        relative.contains("candidate 1 c1  remove \"/srv/app/a.log\""),
        "{relative}"
    );
    let detailed = render(
        &report,
        &RenderOptions {
            base: Some("/srv/app".to_owned()),
            verbosity: Verbosity::Detailed,
            ..RenderOptions::default()
        },
    );
    assert!(
        detailed.contains("  location /srv/app/data.json:4:9"),
        "{detailed}"
    );
    let json = render(
        &report,
        &RenderOptions {
            base: Some("/srv/app".to_owned()),
            ..options(OutputFormat::Json)
        },
    );
    assert!(json.contains("/srv/app/data.json"), "{json}");
}

#[test]
fn a_path_that_holds_the_base_inside_it_stays_whole_in_an_error() {
    let mut report = full_error_report(ErrorCode::Assert);
    if let Some(error) = report.error.as_mut() {
        error.message = "copy /data/app/x.txt to /app/y.txt or `/app/z.txt`".to_owned();
    }
    let text = render(
        &report,
        &RenderOptions {
            base: Some("/app".to_owned()),
            ..RenderOptions::default()
        },
    );
    assert!(
        text.contains("copy /data/app/x.txt to y.txt or `z.txt`"),
        "{text}"
    );
}

#[test]
fn the_english_message_of_a_translated_error_is_in_the_detailed_text_only() {
    let mut report = Report::new(ReportStatus::Failed, "read");
    let mut error = nurt_contracts::error::Error::new(ErrorCode::NotFound, "nie ma takiego pliku");
    error.details.insert(
        "message_en".to_owned(),
        json!("metadata failed (not_found)"),
    );
    report.error = Some(error);
    let normal = render(&report, &RenderOptions::default());
    assert!(!normal.contains("message_en"), "{normal}");
    let detailed = render(&report, &with_verbosity(Verbosity::Detailed));
    assert!(detailed.contains("detail message_en"), "{detailed}");
}

#[test]
fn the_text_of_info_shows_the_path_type_size_and_time_of_change() {
    let row = Record::new(RecordKind::Entry)
        .with("path", Value::Path("/srv/app/a.go".to_owned()))
        .with("type", Value::Enum("file".to_owned()))
        .with("exists", Value::Bool(true))
        .with("size", Value::Size(Size::from_bytes(1127)))
        .with("mode", Value::Text("0644".to_owned()))
        .with("owner", Value::Text("app (1000)".to_owned()))
        .with("file_id", Value::Int(1_446_569))
        .with("etag", Value::Text("1b6-18f1442c94e63db2".to_owned()))
        .with("encoding", Value::Text("utf-8".to_owned()))
        .with("hash", Value::Text("sha256:1a2b3c4d".to_owned()));
    let mut report = listing(vec![row]);
    report.kind = "info".to_owned();
    let text = render(&report, &RenderOptions::default());
    for hidden in ["mode", "owner", "file_id", "etag", "encoding", "exists"] {
        assert!(!text.contains(hidden), "{hidden} in {text}");
    }
    for shown in ["a.go", "file", "1.1kib", "sha256:1a2b3c4d"] {
        assert!(text.contains(shown), "{shown} not in {text}");
    }
    let detailed = render(&report, &with_verbosity(Verbosity::Detailed));
    assert!(detailed.contains("file_id"), "{detailed}");
}

#[test]
fn the_defaults_of_a_change_are_in_the_detailed_text_only() {
    let mut report = golden_report("ok-replace");
    report.defaulted = vec![nurt_contracts::report::DefaultedParam {
        command: "replace".to_owned(),
        param: "mode".to_owned(),
        value: "auto".to_owned(),
    }];
    let normal = render(&report, &RenderOptions::default());
    assert!(!normal.contains("defaulted"), "{normal}");
    let detailed = render(&report, &with_verbosity(Verbosity::Detailed));
    assert!(detailed.contains("defaulted mode="), "{detailed}");
}

#[test]
fn the_results_that_ended_in_the_background_come_before_the_result_of_the_call() {
    let mut report = Report::new(ReportStatus::Ok, "read");
    report.background = vec![nurt_contracts::report::BackgroundResult {
        id: "c1".to_owned(),
        program: r#"run ["cargo", "test"] |> assert exit_code: 0"#.to_owned(),
        kind: "run".to_owned(),
        status: ReportStatus::Ok,
        elapsed_ms: 41_200,
        op: None,
        text: "OK run \u{b7} exit_code 0 \u{b7} 41.2s\nstdout\n  test result: ok".to_owned(),
    }];
    let text = render(&report, &RenderOptions::default());
    let expected = [
        r#"finished in the background: c1 · 41.2s · run ["cargo", "test"] |> assert exit_code: 0"#,
        "  OK run \u{b7} exit_code 0 \u{b7} 41.2s",
        "  stdout",
        "    test result: ok",
        "",
        "OK read",
    ]
    .join("\n");
    assert_eq!(text, expected);
    let json = render(&report, &options(OutputFormat::Json));
    let value: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(value["background"][0]["id"], "c1");
}

#[test]
fn a_running_call_whose_result_comes_with_the_next_answer_says_so() {
    let mut report = Report::new(ReportStatus::Running, "program");
    report.job = Some(
        Record::new(RecordKind::Job)
            .with("id", Value::Text("c1".to_owned()))
            .with("state", Value::Enum("running".to_owned()))
            .with("delivery", Value::Text("next_answer".to_owned())),
    );
    let text = render(&report, &RenderOptions::default());
    let first = text.lines().next().unwrap();
    assert!(first.contains("job c1"), "{text}");
    assert!(first.contains("result with the next answer"), "{text}");
    assert!(!first.contains("next: jobs"), "{text}");
}

#[test]
fn the_continuation_is_a_field_of_the_json_report_without_the_internal_flag() {
    let json = render(&continued(true), &options(OutputFormat::Json));
    let value: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(
        value["continuation"],
        json!({"id": "c3", "unit": "records", "shown": 2, "remaining": 146, "cut_lines": 0})
    );
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
