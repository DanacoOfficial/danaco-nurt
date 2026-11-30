// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-report::check
// Responsibility:   Text rendering of the verdict of a project check (records `check_run` and `check_step`).
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.1, 2026-11-30
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Text rendering of the verdict of a project check.
//!
//! A check that passed is two lines: the verdict with the project and the
//! time, and one line with the outcome of each step. A check that failed
//! gives the verdict, the failed step with its counts, the first diagnostics,
//! the steps that were skipped, the file with the complete output and the
//! program that runs the failed step again. The verdict is read from the
//! header record `check_run` alone, so that the final record of a background
//! job reads the same.

use nurt_contracts::report::Report;
use nurt_contracts::value::{Record, RecordKind, Value};

use crate::facts::{SEPARATOR, field_millis, field_str, field_texts, field_u64};
use crate::lines::{Lines, Style, single_line};
use crate::units::{format_duration, plural};

/// Steps that took less than this are written without their time.
const SHOWN_FROM_MILLIS: i64 = 1_000;

/// Reason of a step skipped because an earlier step failed; it is the default
/// reason and is not repeated.
const AFTER_FAILURE: &str = "after_failure";

/// Separator of the parts of the last line of a failed verdict.
const PART_GAP: &str = "   ";

/// The header record of a project check in the records of a report.
fn verdict_of(report: &Report) -> Option<&Record> {
    let page = report.records.as_ref()?;
    page.header
        .iter()
        .chain(page.rows.iter())
        .find(|record| record.kind == RecordKind::CheckRun)
}

/// The header record of a project check of a report, when it holds one.
pub(crate) fn run_of(report: &Report) -> Option<&Record> {
    verdict_of(report)
}

/// Writes the verdict of a project check when the report holds one; `false`
/// when it does not.
pub(crate) fn render(out: &mut Lines, report: &Report) -> bool {
    let Some(run) = verdict_of(report) else {
        return false;
    };
    for (text, style) in verdict_lines(run) {
        match style {
            Some(style) => out.styled(text, style),
            None => out.plain(text),
        }
    }
    true
}

fn member<'a>(item: &'a Value, name: &str) -> Option<&'a Value> {
    match item {
        Value::Map(fields) => fields.get(name),
        Value::Record(record) => record.get(name),
        _ => None,
    }
}

fn member_str<'a>(item: &'a Value, name: &str) -> Option<&'a str> {
    match member(item, name)? {
        Value::Text(text) | Value::Path(text) | Value::Enum(text) | Value::Key(text) => Some(text),
        _ => None,
    }
}

fn member_count(item: &Value, name: &str) -> Option<u64> {
    match member(item, name)? {
        Value::Int(number) => u64::try_from(*number).ok(),
        _ => None,
    }
}

fn member_millis(item: &Value, name: &str) -> Option<i64> {
    match member(item, name)? {
        Value::Duration(duration) => Some(duration.as_millis()),
        _ => None,
    }
}

fn steps_of(run: &Record) -> Vec<&Value> {
    match run.get("steps") {
        Some(Value::List(items)) => items.iter().collect(),
        _ => Vec::new(),
    }
}

/// Lines of the verdict with the style of each.
pub(crate) fn verdict_lines(run: &Record) -> Vec<(String, Option<Style>)> {
    let passed = matches!(run.get("passed"), Some(Value::Bool(true)));
    let project = field_str(run, "project").unwrap_or_default();
    let time = field_millis(run, "duration").map(format_duration);
    let mut lines = Vec::new();
    if passed {
        let head = join_parts([
            "OK project.check",
            project,
            time.as_deref().unwrap_or_default(),
        ]);
        lines.push((head, Some(Style::Green)));
        let summary: Vec<String> = steps_of(run).into_iter().map(passed_step).collect();
        if !summary.is_empty() {
            lines.push((summary.join(SEPARATOR), None));
        }
        return lines;
    }
    if field_str(run, "status") == Some("incomplete") {
        lines.extend(incomplete_lines(run, project, time.as_deref()));
        return lines;
    }
    lines.extend(failure_lines(run, project, time.as_deref()));
    lines
}

/// A check in which a step did not run is not a check that passed: the steps
/// that ran, the steps that did not and the way to make them run.
fn incomplete_lines(
    run: &Record,
    project: &str,
    time: Option<&str>,
) -> Vec<(String, Option<Style>)> {
    let head = join_parts([
        "ERROR project.check",
        "incomplete",
        project,
        time.unwrap_or_default(),
    ]);
    let mut lines = vec![(head, Some(Style::Yellow))];
    let summary: Vec<String> = steps_of(run).into_iter().map(passed_step).collect();
    if !summary.is_empty() {
        lines.push((summary.join(SEPARATOR), None));
    }
    let not_run = field_texts(run, "not_run");
    if !not_run.is_empty() {
        lines.push((format!("not run: {}", not_run.join("; ")), None));
    }
    if let Some(hint) = field_str(run, "hint") {
        lines.push((format!("hint: {hint}"), None));
    }
    lines
}

fn join_parts<'a>(parts: impl IntoIterator<Item = &'a str>) -> String {
    parts
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(SEPARATOR)
}

/// A step in the summary line of a check that passed.
fn passed_step(item: &Value) -> String {
    let name = member_str(item, "name").unwrap_or_default();
    match member_str(item, "status") {
        Some("skipped") => match member_str(item, "reason") {
            Some(reason) => format!("{name} skipped ({reason})"),
            None => format!("{name} skipped"),
        },
        Some("failed") => format!("{name} failed"),
        Some("error") => format!("{name} error"),
        _ => {
            let mut text = format!("{name} ok");
            if let Some(millis) =
                member_millis(item, "duration").filter(|m| *m >= SHOWN_FROM_MILLIS)
            {
                text.push(' ');
                text.push_str(&format_duration(millis));
            }
            if let Some(detail) = member_str(item, "detail") {
                text.push(' ');
                text.push_str(detail);
            }
            if let Some(extra) = warnings_note(item) {
                text.push(' ');
                text.push_str(&extra);
            }
            text
        }
    }
}

/// `(2 warnings, 1 new)` for a step that passed with warnings.
fn warnings_note(item: &Value) -> Option<String> {
    let warnings = member_count(item, "warnings").filter(|count| *count > 0)?;
    let mut parts = vec![plural(warnings, "warning", "warnings")];
    if let Some(new) = member_count(item, "new").filter(|count| *count > 0) {
        parts.push(format!("{new} new"));
    }
    Some(format!("({})", parts.join(", ")))
}

fn failure_lines(run: &Record, project: &str, time: Option<&str>) -> Vec<(String, Option<Style>)> {
    let failed = field_str(run, "failed_step").unwrap_or_default();
    let baseline = field_str(run, "baseline");
    let head = join_parts([
        &format!("ERROR project.check{SEPARATOR}failed at {failed}"),
        project,
        time.unwrap_or_default(),
    ]);
    let mut lines = vec![(head, Some(Style::Red))];
    let steps = steps_of(run);
    let mut failed_steps = steps.iter().filter(|item| is_failed(item));
    let first = failed_steps.next();
    if let Some(item) = first {
        lines.push((failed_step(item, baseline), None));
    }
    for line in field_texts(run, "first") {
        lines.push((format!("  {}", single_line(&line)), None));
    }
    if let Some(more) = field_u64(run, "more").filter(|count| *count > 0) {
        lines.push((
            format!("  \u{2026} and {} more", crate::units::format_count(more)),
            None,
        ));
    }
    for item in failed_steps {
        lines.push((failed_step(item, baseline), None));
    }
    let mut parts = Vec::new();
    let skipped = skipped_steps(&steps);
    if !skipped.is_empty() {
        parts.push(format!("skipped: {}", skipped.join(", ")));
    }
    if let Some(file) = first.and_then(|item| member_str(item, "output_file")) {
        parts.push(format!("full: {file}"));
    }
    if let Some(rerun) = field_str(run, "rerun") {
        parts.push(format!("rerun: {rerun}"));
    }
    if !parts.is_empty() {
        lines.push((parts.join(PART_GAP), None));
    }
    lines
}

fn is_failed(item: &&Value) -> bool {
    matches!(member_str(item, "status"), Some("failed" | "error"))
}

/// `build: 3 errors (2 new, 1 unchanged since ck-4)` and what the step says
/// besides the counts.
fn failed_step(item: &Value, baseline: Option<&str>) -> String {
    let name = member_str(item, "name").unwrap_or_default();
    let errors = member_count(item, "errors").unwrap_or(0);
    let warnings = member_count(item, "warnings").unwrap_or(0);
    let status = member_str(item, "status").unwrap_or("failed");
    let mut text = if errors > 0 {
        let mut counts = plural(errors, "error", "errors");
        if warnings > 0 {
            counts.push_str(&format!(", {}", plural(warnings, "warning", "warnings")));
        }
        format!("{name}: {counts}")
    } else {
        format!("{name}: {status}")
    };
    if let Some(new) = member_count(item, "new") {
        let unchanged = (errors + warnings).saturating_sub(new);
        let since = match (unchanged, baseline) {
            (0, _) | (_, None) => String::new(),
            (count, Some(id)) => format!(", {count} unchanged since {id}"),
        };
        text.push_str(&format!(" ({new} new{since})"));
    }
    if let Some(reason) = member_str(item, "reason") {
        text.push_str(&format!(" ({reason})"));
    }
    if let Some(detail) = member_str(item, "detail")
        && !(errors > 0 && detail.starts_with("exit "))
    {
        text.push_str(&format!(" \u{b7} {detail}"));
    }
    text
}

fn skipped_steps(steps: &[&Value]) -> Vec<String> {
    steps
        .iter()
        .filter(|item| member_str(item, "status") == Some("skipped"))
        .map(|item| {
            let name = member_str(item, "name").unwrap_or_default();
            match member_str(item, "reason") {
                Some(reason) if reason != AFTER_FAILURE => format!("{name} ({reason})"),
                _ => name.to_owned(),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use nurt_contracts::record::{CheckRun, CheckStepStatus, CheckStepSummary};
    use nurt_contracts::value::{Duration, Path};

    use super::*;

    fn step(name: &str, status: CheckStepStatus, millis: i64) -> CheckStepSummary {
        CheckStepSummary {
            name: name.to_owned(),
            status,
            duration: Some(Duration::from_millis(millis)),
            ..CheckStepSummary::default()
        }
    }

    fn run(passed: bool, steps: Vec<CheckStepSummary>) -> CheckRun {
        CheckRun {
            id: "ck-5".to_owned(),
            passed,
            project: "cargo".to_owned(),
            steps,
            duration: Duration::from_millis(14_200),
            ..CheckRun::default()
        }
    }

    fn text(run: CheckRun) -> String {
        verdict_lines(&Record::from(run))
            .into_iter()
            .map(|(line, _)| line)
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn a_check_that_passed_is_two_lines() {
        let mut lint = step("lint", CheckStepStatus::Passed, 900);
        lint.warnings = Some(2);
        let mut test = step("test", CheckStepStatus::Passed, 3000);
        test.detail = Some("118 passed".to_owned());
        let steps = vec![
            step("format", CheckStepStatus::Passed, 100),
            step("build", CheckStepStatus::Passed, 6100),
            lint,
            test,
        ];
        assert_eq!(
            text(run(true, steps)),
            "OK project.check \u{b7} cargo \u{b7} 14.2s\n\
             format ok \u{b7} build ok 6.1s \u{b7} lint ok (2 warnings) \u{b7} test ok 3s 118 passed"
        );
    }

    #[test]
    fn a_skipped_step_names_its_reason_in_the_summary() {
        let mut lint = step("lint", CheckStepStatus::Skipped, 0);
        lint.reason = Some("tool_missing".to_owned());
        let text = text(run(
            true,
            vec![step("build", CheckStepStatus::Passed, 10), lint],
        ));
        assert!(
            text.ends_with("build ok \u{b7} lint skipped (tool_missing)"),
            "{text}"
        );
    }

    #[test]
    fn a_check_that_failed_shows_the_step_the_diagnostics_and_the_way_on() {
        let mut build = step("build", CheckStepStatus::Failed, 6100);
        build.errors = Some(3);
        build.new = Some(2);
        build.output_file = Some(Path::new("/state/verify/checks/ck-5-build.txt"));
        let mut skipped_lint = step("lint", CheckStepStatus::Skipped, 0);
        skipped_lint.reason = Some("after_failure".to_owned());
        let mut skipped_test = step("test", CheckStepStatus::Skipped, 0);
        skipped_test.reason = Some("after_failure".to_owned());
        let mut failed = run(
            false,
            vec![
                step("format", CheckStepStatus::Passed, 100),
                build,
                skipped_lint,
                skipped_test,
            ],
        );
        failed.duration = Duration::from_millis(6200);
        failed.failed_step = Some("build".to_owned());
        failed.baseline = Some("ck-4".to_owned());
        failed.first = Some(vec![
            "src/a.rs:12:5  E0308  mismatched types".to_owned(),
            "src/b.rs:40:9  E0425  cannot find value `x`".to_owned(),
        ]);
        failed.rerun = Some("project.check steps: [build]".to_owned());
        assert_eq!(
            text(failed),
            "ERROR project.check \u{b7} failed at build \u{b7} cargo \u{b7} 6.2s\n\
             build: 3 errors (2 new, 1 unchanged since ck-4)\n  \
             src/a.rs:12:5  E0308  mismatched types\n  \
             src/b.rs:40:9  E0425  cannot find value `x`\n\
             skipped: lint, test   full: /state/verify/checks/ck-5-build.txt   rerun: project.check steps: [build]"
        );
    }

    #[test]
    fn diagnostics_beyond_the_listed_ones_are_counted() {
        let mut build = step("build", CheckStepStatus::Failed, 10);
        build.errors = Some(12);
        let mut failed = run(false, vec![build]);
        failed.failed_step = Some("build".to_owned());
        failed.first = Some(vec!["a.rs:1:1  boom".to_owned()]);
        failed.more = Some(11);
        let text = text(failed);
        assert!(
            text.contains("\n  a.rs:1:1  boom\n  \u{2026} and 11 more"),
            "{text}"
        );
    }

    #[test]
    fn a_step_that_ended_in_an_error_names_the_reason_and_the_detail() {
        let mut test = step("test", CheckStepStatus::Error, 1);
        test.reason = Some("timeout".to_owned());
        test.detail = Some("ended by the time limit".to_owned());
        let mut failed = run(false, vec![test]);
        failed.failed_step = Some("test".to_owned());
        let text = text(failed);
        assert!(
            text.contains("test: error (timeout) \u{b7} ended by the time limit"),
            "{text}"
        );
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
