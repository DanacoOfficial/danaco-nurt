// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-verify::project::result
// Responsibility:   Outcome of the steps of a project check and the records of the verdict.
// Dependencies:     nurt_contracts, serde
// Author:           Danaco Official
// Version:          0.1.10, 2026-11-30
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Outcome of the steps of a project check and the records of the verdict.

use nurt_contracts::record::{
    CheckRun, CheckStep, CheckStepStatus, CheckStepSummary, VerdictStatus,
};
use nurt_contracts::value::{Duration, Instant, Path};
use serde::{Deserialize, Serialize};

use super::plan::PlannedStep;
use super::rules::StepName;
use super::spec::CheckSpec;

/// Reason of a step skipped because an earlier step failed.
pub(crate) const REASON_AFTER_FAILURE: &str = "after_failure";

/// Reason of a step skipped because its program is not installed.
pub(crate) const REASON_TOOL_MISSING: &str = "tool_missing";

/// Advice for the steps that did not run.
const NOT_RUN_HINT: &str = "install the missing tool or put it on the search path, or give the step a command with commands: {<step>: [\"<program>\", \"<argument>\"]}; a step without a program, a framework or a script is not a step that passed";

/// Reason of a step that ended by its time limit.
pub(crate) const REASON_TIMEOUT: &str = "timeout";

/// What one step found.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct StepResult {
    /// Name of the step.
    pub(crate) name: String,
    /// Outcome.
    pub(crate) status: CheckStepStatus,
    /// Time taken, in milliseconds.
    pub(crate) duration_ms: u64,
    /// Errors found.
    pub(crate) errors: u64,
    /// Warnings found.
    pub(crate) warnings: u64,
    /// Text of every diagnostic, as `file:line:column  code  message`.
    pub(crate) lines: Vec<String>,
    /// Comparison key of every diagnostic, in the order of `lines`; empty for
    /// a step whose findings are compared by the step itself.
    pub(crate) keys: Vec<String>,
    /// Diagnostics that the earlier check did not report.
    pub(crate) new: Option<u64>,
    /// Diagnostics of the earlier check that are gone.
    pub(crate) fixed: Option<u64>,
    /// Counts of the step in words.
    pub(crate) detail: Option<String>,
    /// Why the step was skipped or could not be carried out.
    pub(crate) reason: Option<String>,
    /// File with the complete output of the step.
    pub(crate) output_file: Option<String>,
    /// Command of the step.
    pub(crate) command: Option<Vec<String>>,
}

impl StepResult {
    /// Step that ran and found nothing that fails it.
    pub(crate) fn passed(name: &str) -> Self {
        Self::of(name, CheckStepStatus::Passed)
    }

    /// Step that did not run.
    pub(crate) fn skipped(name: &str, reason: &str) -> Self {
        Self {
            reason: Some(reason.to_owned()),
            ..Self::of(name, CheckStepStatus::Skipped)
        }
    }

    /// Step that could not be carried out.
    pub(crate) fn errored(name: &str, reason: &str, detail: &str) -> Self {
        Self {
            reason: Some(reason.to_owned()),
            detail: Some(detail.to_owned()),
            ..Self::of(name, CheckStepStatus::Error)
        }
    }

    fn of(name: &str, status: CheckStepStatus) -> Self {
        Self {
            name: name.to_owned(),
            status,
            duration_ms: 0,
            errors: 0,
            warnings: 0,
            lines: Vec::new(),
            keys: Vec::new(),
            new: None,
            fixed: None,
            detail: None,
            reason: None,
            output_file: None,
            command: None,
        }
    }

    /// The step failed or could not be carried out.
    pub(crate) fn is_failure(&self) -> bool {
        matches!(
            self.status,
            CheckStepStatus::Failed | CheckStepStatus::Error
        )
    }

    fn summary(&self) -> CheckStepSummary {
        CheckStepSummary {
            name: self.name.clone(),
            status: self.status,
            duration: Some(millis(self.duration_ms)),
            errors: Some(self.errors),
            warnings: Some(self.warnings),
            new: self.new,
            fixed: self.fixed,
            detail: self.detail.clone(),
            reason: self.reason.clone(),
            output_file: self.output_file.as_deref().map(Path::new),
        }
    }

    fn record(&self, run: &str, shown: usize) -> CheckStep {
        let first: Vec<String> = self.lines.iter().take(shown).cloned().collect();
        CheckStep {
            run: run.to_owned(),
            name: self.name.clone(),
            status: self.status,
            passed: self.status == CheckStepStatus::Passed,
            duration: millis(self.duration_ms),
            errors: self.errors,
            warnings: self.warnings,
            new: self.new,
            fixed: self.fixed,
            detail: self.detail.clone(),
            reason: self.reason.clone(),
            first: (!first.is_empty()).then_some(first),
            command: self.command.clone(),
            output_file: self.output_file.as_deref().map(Path::new),
        }
    }
}

/// Duration of a number of milliseconds.
pub(crate) fn millis(value: u64) -> Duration {
    Duration::from_millis(i64::try_from(value).unwrap_or(i64::MAX))
}

/// Records of a finished check.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Verdict {
    /// Header record.
    pub(crate) header: CheckRun,
    /// One record per step, in the order of the plan.
    pub(crate) steps: Vec<CheckStep>,
}

/// Program that repeats the step `name`: `steps` names a step of the table,
/// and a step of the call is repeated with its command, because only the call
/// holds it.
fn rerun_program(spec: &CheckSpec, name: &str) -> String {
    let own = StepName::from_name(name).is_none();
    let command = spec
        .plan
        .steps
        .iter()
        .find(|step| step.name == name)
        .and_then(PlannedStep::command);
    match command {
        Some(argv) if own => format!(
            "project.check commands: {{{name}: {}}}",
            serde_json::to_string(&argv).unwrap_or_default()
        ),
        _ => format!("project.check steps: [{name}]"),
    }
}

/// Verdict of the steps of a check.
///
/// The check passes only when every planned step ran and none failed. A
/// step that did not run (no tool, no test framework, no script, or skipped
/// after a failure) is not a step that passed: the verdict is `incomplete`.
pub(crate) fn conclude(spec: &CheckSpec, results: &[StepResult]) -> Verdict {
    let shown = spec.options.failures;
    let failed = results.iter().find(|step| step.is_failure());
    let unrun: Vec<String> = results
        .iter()
        .filter(|step| step.status == CheckStepStatus::Skipped)
        .map(|step| {
            format!(
                "{}: {}",
                step.name,
                step.reason.as_deref().unwrap_or("skipped")
            )
        })
        .collect();
    let status = if failed.is_some() {
        VerdictStatus::Failed
    } else if unrun.is_empty() {
        VerdictStatus::Passed
    } else {
        VerdictStatus::Incomplete
    };
    let first: Vec<String> = failed
        .map(|step| step.lines.iter().take(shown).cloned().collect())
        .unwrap_or_default();
    let more = failed.map(|step| step.errors.saturating_sub(first.len() as u64));
    let header = CheckRun {
        id: spec.id.clone(),
        passed: status == VerdictStatus::Passed,
        project: spec.plan.project.clone(),
        cwd: Path::new(&spec.dir),
        steps: results.iter().map(StepResult::summary).collect(),
        started: Instant::from_unix_nanos(spec.started_ns),
        duration: millis(results.iter().map(|step| step.duration_ms).sum()),
        failed_step: failed.map(|step| step.name.clone()),
        first: (!first.is_empty()).then_some(first),
        more: more.filter(|count| *count > 0),
        rerun: failed.map(|step| rerun_program(spec, &step.name)),
        baseline: spec.baseline.clone(),
        op: None,
        status: Some(status),
        hint: (!unrun.is_empty() && failed.is_none()).then(|| NOT_RUN_HINT.to_owned()),
        not_run: (!unrun.is_empty()).then_some(unrun),
    };
    Verdict {
        header,
        steps: results
            .iter()
            .map(|step| step.record(&spec.id, shown))
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::plan::{Action, Plan};
    use crate::project::spec::Options;

    fn spec(failures: usize) -> CheckSpec {
        CheckSpec {
            id: "ck-1".to_owned(),
            dir: "/work/p".to_owned(),
            plan: Plan {
                project: "cargo".to_owned(),
                steps: Vec::new(),
            },
            options: Options {
                never_stop: false,
                changed_only: false,
                timeout_ms: 1000,
                failures,
                message_lines: 5,
            },
            baseline: None,
            started_ns: 0,
            done: Vec::new(),
        }
    }

    fn failed(name: &str, lines: &[&str]) -> StepResult {
        StepResult {
            status: CheckStepStatus::Failed,
            errors: lines.len() as u64,
            lines: lines.iter().map(|line| (*line).to_owned()).collect(),
            ..StepResult::passed(name)
        }
    }

    #[test]
    fn a_check_with_every_step_run_and_clean_passes() {
        let results = [StepResult::passed("format"), StepResult::passed("lint")];
        let verdict = conclude(&spec(10), &results);
        assert!(verdict.header.passed);
        assert_eq!(verdict.header.status, Some(VerdictStatus::Passed));
        assert_eq!(verdict.header.not_run, None);
        assert_eq!(verdict.header.hint, None);
        assert!(verdict.steps.iter().all(|step| step.passed));
    }

    #[test]
    fn a_step_that_did_not_run_makes_the_check_incomplete_and_not_passed() {
        let results = [
            StepResult::passed("format"),
            StepResult::skipped("lint", REASON_TOOL_MISSING),
        ];
        let verdict = conclude(&spec(10), &results);
        assert!(!verdict.header.passed);
        assert_eq!(verdict.header.status, Some(VerdictStatus::Incomplete));
        assert_eq!(verdict.header.failed_step, None);
        assert_eq!(
            verdict.header.not_run.as_deref(),
            Some(&["lint: tool_missing".to_owned()][..])
        );
        assert!(
            verdict
                .header
                .hint
                .is_some_and(|hint| hint.contains("commands:"))
        );
        assert!(verdict.steps[0].passed);
        assert!(!verdict.steps[1].passed, "assert all: passed must fail");
    }

    #[test]
    fn the_first_failed_step_gives_the_diagnostics_and_the_rerun() {
        let results = [
            StepResult::passed("format"),
            failed(
                "build",
                &[
                    "a.rs:1:1  E1  one",
                    "b.rs:2:2  E2  two",
                    "c.rs:3:3  E3  three",
                ],
            ),
            StepResult::skipped("test", REASON_AFTER_FAILURE),
        ];
        let verdict = conclude(&spec(2), &results);
        let header = verdict.header;
        assert!(!header.passed);
        assert_eq!(header.failed_step.as_deref(), Some("build"));
        assert_eq!(header.first.as_ref().map(Vec::len), Some(2));
        assert_eq!(header.more, Some(1));
        assert_eq!(
            header.rerun.as_deref(),
            Some("project.check steps: [build]")
        );
        assert!(!verdict.steps[1].passed);
        assert!(!verdict.steps[2].passed);
        assert_eq!(header.status, Some(VerdictStatus::Failed));
    }

    /// A step of the call is repeated with its command, a step of the table by name.
    #[test]
    fn the_rerun_of_a_custom_step_carries_its_command() {
        let mut call = spec(10);
        call.plan.steps = vec![PlannedStep {
            name: "migrate".to_owned(),
            action: Some(Action::Command {
                argv: vec!["make".to_owned(), "migrate".to_owned()],
                parser: "generic".to_owned(),
            }),
            skip: None,
        }];
        let verdict = conclude(&call, &[failed("migrate", &["one"])]);
        assert_eq!(
            verdict.header.rerun.as_deref(),
            Some("project.check commands: {migrate: [\"make\",\"migrate\"]}")
        );
        let table = conclude(&spec(10), &[failed("build", &["one"])]);
        assert_eq!(
            table.header.rerun.as_deref(),
            Some("project.check steps: [build]")
        );
    }

    #[test]
    fn an_errored_step_fails_the_check() {
        let results = [StepResult::errored(
            "test",
            REASON_TIMEOUT,
            "ended by the limit",
        )];
        let verdict = conclude(&spec(10), &results);
        assert!(!verdict.header.passed);
        assert_eq!(verdict.header.steps[0].reason.as_deref(), Some("timeout"));
    }

    #[test]
    fn the_duration_is_the_sum_of_the_steps() {
        let mut one = StepResult::passed("format");
        one.duration_ms = 1200;
        let mut two = StepResult::passed("build");
        two.duration_ms = 800;
        let verdict = conclude(&spec(10), &[one, two]);
        assert_eq!(verdict.header.duration.as_millis(), 2000);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
