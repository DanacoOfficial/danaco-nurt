// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-report/src/check_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (check_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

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

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
