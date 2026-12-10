// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-verify::project::steps
// Responsibility:   Running of one step of a project check: format, build, lint and test.
// Dependencies:     nurt_contracts, nurt_proc
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Running of one step of a project check.
//!
//! Every step goes through a mechanism that exists: the formatters of
//! `analyze.format`, the checks of `analyze.check`, `test.run`, and, for a
//! build, a program run under the rules of `run`. A step whose program is not
//! installed is skipped; a step that cannot be carried out is an error of
//! that step and does not stop the check from giving its verdict.

use std::path::Path;
use std::time::Duration;

use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::record::{
    AnalysisCheck, CheckStatus, CheckStepStatus, FindingKind, Job, TestResult, TestRun,
    TestRunStatus, TestStatus,
};
use nurt_contracts::services::EnvVar;
use nurt_contracts::stage::ExecCtx;
use nurt_contracts::value::Record;
use nurt_proc::{ToolKind, ToolOutcome, ToolResult, ToolRun, run_tool};

use super::diag::{Diagnostic, counts, from_finding};
use super::plan::{Action, PlannedStep};
use super::result::{REASON_TIMEOUT, REASON_TOOL_MISSING, StepResult};
use super::spec::CheckSpec;
use crate::analyze::check::{CheckOutcome, CheckRequest, perform};
use crate::analyze::execute::captured_of;
use crate::analyze::scope::resolve;
use crate::analyze::verdict::FailOn;
use crate::analyze::verdict::not_run;
use crate::complexity::COMPLEXITY_MAX_DEFAULT;
use crate::stage::analyze_format::format_in_place;
use crate::stage::test::{
    CheckLaunch, CheckTest, CheckTestRequest, finish_for_check, run_for_check,
};

/// Reason of a test step whose project has no recognised test framework.
const REASON_NO_FRAMEWORK: &str = "no_framework";

/// Reason of a test step whose run found no tests: nothing was tested.
const REASON_NO_TESTS: &str = "no_tests";

/// Reason of a step that could not be carried out.
const REASON_FAILED_TO_RUN: &str = "could_not_run";

/// Directory of the complete outputs of the steps, inside the history.
const OUTPUT_DIR: &str = "verify/checks";

/// Characters of one line of a message kept in a diagnostic.
const LINE_CHARS: usize = 200;

/// Variables that keep programs from using colors and interactive features.
const QUIET_ENV: [(&str, &str); 2] = [("CI", "1"), ("NO_COLOR", "1")];

/// What running a step led to.
pub(crate) enum Ran {
    /// The step ended.
    Done(Box<StepResult>),
    /// The step continues as a background job.
    Pending(Box<Job>),
}

/// Returns the milliseconds elapsed since the start.
fn elapsed_ms(ctx: &ExecCtx, started: Duration) -> u64 {
    u64::try_from(ctx.clock().monotonic().saturating_sub(started).as_millis()).unwrap_or(u64::MAX)
}

/// Wraps the result as a completed step.
fn done(result: StepResult) -> Result<Ran> {
    Ok(Ran::Done(Box::new(result)))
}

/// Returns the message of the error.
fn describe(error: &Error) -> String {
    error.data().message.clone()
}

/// Runs the step with the index.
///
/// `wait` is the time left of the waiting time of the check; a program that
/// is still running after it continues as a background job.
///
/// # Errors
///
/// Fails only when the plan itself is unusable; a step that cannot be carried
/// out gives a result with the status `error`.
pub(crate) fn run_step(
    ctx: &ExecCtx,
    spec: &CheckSpec,
    index: usize,
    wait: Option<Duration>,
) -> Result<Ran> {
    let step =
        spec.plan.steps.get(index).ok_or_else(|| {
            Error::new(ErrorCode::Internal, "the check has no step with that index")
        })?;
    let Some(action) = &step.action else {
        return Err(Error::new(ErrorCode::Internal, "a skipped step was run"));
    };
    match action {
        Action::Format => done(format_step(ctx, spec, step)),
        Action::Lint { checks } => done(lint_step(ctx, spec, step, checks)),
        Action::Command { argv, .. } => command_step(ctx, spec, index, argv, wait),
        Action::Test { command } => test_step(ctx, spec, index, command.clone(), wait),
    }
}

/// Runs the format step.
fn format_step(ctx: &ExecCtx, spec: &CheckSpec, step: &PlannedStep) -> StepResult {
    let started = ctx.clock().monotonic();
    let dir = spec.dir_path();
    let formatted = resolve(ctx, &dir, &[], spec.options.changed_only)
        .and_then(|scope| format_in_place(ctx, &dir, &scope));
    let mut result = match formatted {
        Ok(found) if found.tools == 0 => StepResult::skipped(&step.name, REASON_TOOL_MISSING),
        Ok(found) => {
            let mut passed = StepResult::passed(&step.name);
            if !found.files.is_empty() {
                passed.detail = Some(format!(
                    "{} formatted: {}",
                    count_of(found.files.len(), "file"),
                    names_of(&found.files)
                ));
            }
            passed
        }
        Err(error) => StepResult::errored(&step.name, REASON_FAILED_TO_RUN, &describe(&error)),
    };
    result.duration_ms = elapsed_ms(ctx, started);
    result
}

/// Files that a step names in its detail.
const NAMED_FILES: usize = 5;

/// The first files, comma separated, and `…` when there are more.
fn names_of(files: &[String]) -> String {
    let mut text = files
        .iter()
        .take(NAMED_FILES)
        .map(String::as_str)
        .collect::<Vec<_>>()
        .join(", ");
    if files.len() > NAMED_FILES {
        text.push_str(", \u{2026}");
    }
    text
}

/// Returns the count with its noun.
fn count_of(count: usize, noun: &str) -> String {
    if count == 1 {
        format!("{count} {noun}")
    } else {
        format!("{count} {noun}s")
    }
}

/// Runs the lint step.
fn lint_step(ctx: &ExecCtx, spec: &CheckSpec, step: &PlannedStep, checks: &[String]) -> StepResult {
    let started = ctx.clock().monotonic();
    let kinds: Vec<FindingKind> = checks.iter().filter_map(|name| name.parse().ok()).collect();
    let request = CheckRequest {
        dir: spec.dir_path(),
        paths: Vec::new(),
        changed_only: spec.options.changed_only,
        checks: Some(kinds),
        include_tests: true,
        complexity_max: COMPLEXITY_MAX_DEFAULT,
        fail_on: FailOn::Error,
        begun: started,
    };
    let outcome = resolve(ctx, &request.dir, &[], request.changed_only)
        .and_then(|scope| perform(ctx, &request, &scope, &spec.id, None));
    let mut result = match outcome {
        Ok(outcome) => lint_result(&step.name, &outcome),
        Err(error) => StepResult::errored(&step.name, REASON_FAILED_TO_RUN, &describe(&error)),
    };
    result.duration_ms = elapsed_ms(ctx, started);
    result
}

/// Converts the outcome of the lint into the result of the step.
fn lint_result(name: &str, outcome: &CheckOutcome) -> StepResult {
    let ran =
        outcome.analysis.checks.iter().any(|check| {
            check.status != CheckStatus::Missing && check.status != CheckStatus::Skipped
        });
    if !ran {
        return StepResult::skipped(name, REASON_TOOL_MISSING);
    }
    let diagnostics: Vec<Diagnostic> = outcome.findings.iter().filter_map(from_finding).collect();
    let (errors, warnings) = counts(&diagnostics);
    let tool_failed = outcome
        .analysis
        .checks
        .iter()
        .any(|check| check.status == CheckStatus::Failed);
    let mut result = StepResult::passed(name);
    result.errors = errors;
    result.warnings = warnings;
    result.lines = diagnostics.iter().map(Diagnostic::text).collect();
    result.keys = diagnostics.iter().map(Diagnostic::key).collect();
    if errors > 0 || (tool_failed && !outcome.analysis.passed) {
        result.status = CheckStepStatus::Failed;
    }
    // A kind of check that the project has no tool for at all (`types` in a
    // Go project) does not apply to it; a detected tool that is not installed
    // is a check that did not run.
    let applicable: Vec<AnalysisCheck> = outcome
        .analysis
        .checks
        .iter()
        .filter(|check| !(check.status == CheckStatus::Missing && check.tool.is_none()))
        .cloned()
        .collect();
    let unrun = not_run(&applicable);
    if result.status == CheckStepStatus::Passed && !unrun.is_empty() {
        result.status = CheckStepStatus::Skipped;
        result.reason = Some(REASON_TOOL_MISSING.to_owned());
        result.detail = Some(format!("not run: {}", unrun.join("; ")));
    }
    if result.status == CheckStepStatus::Failed && errors == 0 {
        result.errors = 1;
        result.detail = Some("a check failed without a finding".to_owned());
    }
    result
}

/// Returns the environment variables that quieten the tools.
fn quiet_env() -> Vec<EnvVar> {
    QUIET_ENV
        .iter()
        .map(|(name, value)| EnvVar {
            name: (*name).to_owned(),
            value: Some((*value).to_owned()),
        })
        .collect()
}

/// Reports whether the error is a missing program.
fn missing_program(error: &Error) -> bool {
    matches!(
        error.code(),
        ErrorCode::ProgramNotFound | ErrorCode::ExternalMissing
    )
}

/// Runs a step that executes a command.
fn command_step(
    ctx: &ExecCtx,
    spec: &CheckSpec,
    index: usize,
    argv: &[String],
    wait: Option<Duration>,
) -> Result<Ran> {
    let name = spec.step(index)?.name.clone();
    let run = ToolRun {
        command: argv.to_vec(),
        cwd: spec.dir_path(),
        env: quiet_env(),
        timeout: spec.timeout(),
        watch: vec![spec.dir_path()],
        exact: None,
        kind: ToolKind::Analyze,
        label: Some(format!("check {name}")),
        finish_data: Some(spec.envelope(index, None)),
    };
    match run_tool(ctx, run, wait) {
        Ok(ToolOutcome::Finished(result)) => done(command_result(ctx, spec, index, &result)),
        Ok(ToolOutcome::Background(job)) => Ok(Ran::Pending(job)),
        Err(error) if missing_program(&error) => {
            done(StepResult::skipped(&name, REASON_TOOL_MISSING))
        }
        Err(error) => done(StepResult::errored(
            &name,
            REASON_FAILED_TO_RUN,
            &describe(&error),
        )),
    }
}

/// Result of a step that ran a program, from the finished run.
pub(crate) fn command_result(
    ctx: &ExecCtx,
    spec: &CheckSpec,
    index: usize,
    result: &ToolResult,
) -> StepResult {
    let Ok(step) = spec.step(index) else {
        return StepResult::errored(
            "check",
            REASON_FAILED_TO_RUN,
            "the plan of the check has no such step",
        );
    };
    let captured = captured_of(result);
    let text = format!("{}\n{}", captured.output.stdout, captured.output.stderr);
    let diagnostics = step.parser().parse(&text);
    let (errors, warnings) = counts(&diagnostics);
    let exit_code = result.exec.exit_code;
    let mut outcome = StepResult::passed(&step.name);
    outcome.duration_ms = u64::try_from(result.exec.elapsed.as_millis()).unwrap_or(0);
    outcome.errors = errors;
    outcome.warnings = warnings;
    outcome.lines = diagnostics.iter().map(Diagnostic::text).collect();
    outcome.keys = diagnostics.iter().map(Diagnostic::key).collect();
    outcome.command = step.command();
    outcome.output_file = write_output(ctx, spec, &step.name, outcome.command.as_deref(), &text);
    if captured.timed_out {
        outcome.status = CheckStepStatus::Error;
        outcome.reason = Some(REASON_TIMEOUT.to_owned());
        outcome.detail = Some("ended by the time limit".to_owned());
    } else if exit_code != 0 || errors > 0 {
        outcome.status = CheckStepStatus::Failed;
        outcome.detail = Some(format!("exit {exit_code}"));
        if errors == 0 {
            outcome.errors = 1;
            outcome.lines.push(last_line(&text, exit_code));
        }
    }
    outcome
}

/// Returns the last non-empty line of the text, or a note of the exit code.
fn last_line(text: &str, exit_code: i64) -> String {
    text.lines()
        .map(str::trim)
        .rfind(|line| !line.is_empty())
        .map_or_else(
            || format!("the program ended with exit code {exit_code}"),
            |line| line.chars().take(LINE_CHARS).collect(),
        )
}

/// Writes the complete output of a step to a file of the history and returns
/// its path; `None` when the file cannot be written.
fn write_output(
    ctx: &ExecCtx,
    spec: &CheckSpec,
    name: &str,
    command: Option<&[String]>,
    text: &str,
) -> Option<String> {
    let base = ctx
        .state_dir()
        .map_or_else(|| ctx.host().info().temp.clone(), Path::to_path_buf);
    let directory = base.join(OUTPUT_DIR);
    std::fs::create_dir_all(&directory).ok()?;
    let file = directory.join(format!("{}-{name}.txt", spec.id));
    let header = command
        .map(|argv| format!("$ {}\n\n", argv.join(" ")))
        .unwrap_or_default();
    std::fs::write(&file, format!("{header}{}", text.trim_matches('\n'))).ok()?;
    Some(file.to_string_lossy().into_owned())
}

/// Runs the test step.
fn test_step(
    ctx: &ExecCtx,
    spec: &CheckSpec,
    index: usize,
    command: Option<Vec<String>>,
    wait: Option<Duration>,
) -> Result<Ran> {
    let name = spec.step(index)?.name.clone();
    let request = CheckTestRequest {
        dir: spec.dir_path(),
        command,
        timeout: spec.timeout(),
        wait,
        failures: spec.options.failures,
        message_lines: spec.options.message_lines,
    };
    let wrap = |data: serde_json::Value| spec.envelope(index, Some(data));
    match run_for_check(ctx, request, &wrap) {
        Ok(CheckLaunch::Finished(finished)) => done(test_result(spec, &name, &finished)),
        Ok(CheckLaunch::Background(job)) => Ok(Ran::Pending(job)),
        Err(error) if error.code() == ErrorCode::TestNoFramework => {
            done(StepResult::skipped(&name, REASON_NO_FRAMEWORK))
        }
        Err(error) if missing_program(&error) => {
            done(StepResult::skipped(&name, REASON_TOOL_MISSING))
        }
        Err(error) => done(StepResult::errored(
            &name,
            REASON_FAILED_TO_RUN,
            &describe(&error),
        )),
    }
}

/// Result of a test step from the data a background job kept and the finished
/// run.
pub(crate) fn finished_test_result(
    ctx: &ExecCtx,
    spec: &CheckSpec,
    index: usize,
    data: Option<&serde_json::Value>,
    result: &ToolResult,
) -> StepResult {
    let Ok(step) = spec.step(index) else {
        return StepResult::errored(
            "check",
            REASON_FAILED_TO_RUN,
            "the plan of the check has no such step",
        );
    };
    let name = &step.name;
    let Some(data) = data else {
        return StepResult::errored(name, REASON_FAILED_TO_RUN, "the job has no test run data");
    };
    match finish_for_check(ctx, data, result) {
        Ok(finished) => test_result(spec, name, &finished),
        Err(error) => StepResult::errored(name, REASON_FAILED_TO_RUN, &describe(&error)),
    }
}

/// Converts the finished test run into the result of the step.
fn test_result(spec: &CheckSpec, name: &str, finished: &CheckTest) -> StepResult {
    let Ok(run) = TestRun::try_from(finished.header.clone()) else {
        return StepResult::errored(
            name,
            REASON_FAILED_TO_RUN,
            "the test run record is unreadable",
        );
    };
    let mut result = StepResult::passed(name);
    result.duration_ms = u64::try_from(run.duration.as_millis()).unwrap_or(0);
    result.errors = run.failed + run.errors;
    result.detail = Some(test_detail(&run));
    result.output_file = run
        .output_file
        .as_ref()
        .map(|file| file.as_str().to_owned());
    result.lines = failed_tests(&finished.items, spec.options.message_lines);
    result.command = Some(run.command.clone());
    if spec.baseline.is_some() && run.baseline.is_some() {
        result.new = Some(run.regressions.as_ref().map_or(0, Vec::len) as u64);
        result.fixed = Some(run.fixed.as_ref().map_or(0, Vec::len) as u64);
    }
    match run.status {
        TestRunStatus::Passed => {}
        TestRunStatus::NoTests => {
            result.status = CheckStepStatus::Skipped;
            result.reason = Some(REASON_NO_TESTS.to_owned());
        }
        TestRunStatus::TimedOut => {
            result.status = CheckStepStatus::Error;
            result.reason = Some(REASON_TIMEOUT.to_owned());
        }
        _ => {
            result.status = if run.failed > 0 {
                CheckStepStatus::Failed
            } else {
                CheckStepStatus::Error
            };
            result.errors = result.errors.max(1);
        }
    }
    result
}

/// Returns the detail of the test run.
fn test_detail(run: &TestRun) -> String {
    if run.status == TestRunStatus::NoTests {
        return "no tests".to_owned();
    }
    let mut parts = Vec::new();
    if run.failed > 0 {
        parts.push(format!("{} failed", run.failed));
    }
    if run.errors > 0 {
        parts.push(format!("{} errors", run.errors));
    }
    parts.push(format!("{} passed", run.passed));
    if run.skipped > 0 {
        parts.push(format!("{} skipped", run.skipped));
    }
    parts.join(", ")
}

/// Text of the failed tests among the records of a run, each as
/// `file:line:column  name  message`.
fn failed_tests(items: &[Record], message_lines: usize) -> Vec<String> {
    items
        .iter()
        .filter_map(|record| TestResult::try_from(record.clone()).ok())
        .filter(|case| matches!(case.status, TestStatus::Failed | TestStatus::Error))
        .map(|case| failed_test(&case, message_lines))
        .collect()
}

/// Returns the text that describes the failed test.
fn failed_test(case: &TestResult, message_lines: usize) -> String {
    let message: Vec<String> = case
        .message
        .as_deref()
        .unwrap_or_default()
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .take(message_lines.max(1))
        .map(|line| line.chars().take(LINE_CHARS).collect())
        .collect();
    let position = match (&case.path, case.line) {
        (Some(path), Some(line)) => {
            format!("{}:{line}:{}", path.as_str(), case.column.unwrap_or(1))
        }
        (Some(path), None) => path.as_str().to_owned(),
        _ => String::new(),
    };
    [position, case.name.clone(), message.join(" | ")]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("  ")
}

/// Waiting time as a step needs it, never longer than the time that is left.
pub(crate) fn time_left(wait: Option<Duration>, spent: Duration) -> Option<Duration> {
    wait.map(|total| total.saturating_sub(spent))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Covers the case: the last non empty line explains a failure without diagnostics.
    #[test]
    fn the_last_non_empty_line_explains_a_failure_without_diagnostics() {
        assert_eq!(last_line("one\n\ntwo error \n\n", 2), "two error");
        assert_eq!(last_line("\n\n", 7), "the program ended with exit code 7");
    }

    /// Covers the case: counts are written with the right number.
    #[test]
    fn counts_are_written_with_the_right_number() {
        assert_eq!(count_of(1, "file"), "1 file");
        assert_eq!(count_of(3, "file"), "3 files");
    }

    /// Covers the case: the time left never goes below zero.
    #[test]
    fn the_time_left_never_goes_below_zero() {
        let wait = Some(Duration::from_secs(5));
        assert_eq!(
            time_left(wait, Duration::from_secs(2)),
            Some(Duration::from_secs(3))
        );
        assert_eq!(
            time_left(wait, Duration::from_secs(9)),
            Some(Duration::ZERO)
        );
        assert_eq!(time_left(None, Duration::from_secs(9)), None);
    }

    /// Covers the case: a failed test is one line with its position and message.
    #[test]
    fn a_failed_test_is_one_line_with_its_position_and_message() {
        let case = TestResult {
            name: "adds".to_owned(),
            status: TestStatus::Failed,
            message: Some("left: 1\n\nright: 2\nthird\n".to_owned()),
            path: Some(nurt_contracts::value::Path::new("src/lib.rs")),
            line: Some(12),
            ..TestResult::default()
        };
        assert_eq!(
            failed_test(&case, 2),
            "src/lib.rs:12:1  adds  left: 1 | right: 2"
        );
        let bare = TestResult {
            name: "subtracts".to_owned(),
            ..TestResult::default()
        };
        assert_eq!(failed_test(&bare, 5), "subtracts");
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
