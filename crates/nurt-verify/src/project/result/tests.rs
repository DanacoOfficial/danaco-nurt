// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-verify::project::result::tests
// Responsibility:   Tests of the module result.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-11-30
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;
use crate::project::plan::{Action, Plan};
use crate::project::spec::Options;

/// Builds the specification of the check for the tests.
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

/// Builds the failed result of the step for the tests.
fn failed(name: &str, lines: &[&str]) -> StepResult {
    StepResult {
        status: CheckStepStatus::Failed,
        errors: lines.len() as u64,
        lines: lines.iter().map(|line| (*line).to_owned()).collect(),
        ..StepResult::passed(name)
    }
}

/// Covers the case: a check with every step run and clean passes.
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

/// Covers the case: a step that did not run makes the check incomplete and not passed.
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

/// Covers the case: the first failed step gives the diagnostics and the rerun.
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

/// Covers the case: an errored step fails the check.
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

/// Covers the case: the duration is the sum of the steps.
#[test]
fn the_duration_is_the_sum_of_the_steps() {
    let mut one = StepResult::passed("format");
    one.duration_ms = 1200;
    let mut two = StepResult::passed("build");
    two.duration_ms = 800;
    let verdict = conclude(&spec(10), &[one, two]);
    assert_eq!(verdict.header.duration.as_millis(), 2000);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
