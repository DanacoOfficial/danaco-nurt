// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-report::tests::render_check
// Responsibility:   Text of the report of project.check through the public renderer.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-11-30
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Text of the report of `project.check` through the public renderer: the
//! two lines of a check that passed, the failed step of a check that failed,
//! and the same verdict as the final record of a job.

// A failed unwrap, expectation or panic is how a test reports a failure.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use nurt_contracts::record::{
    CheckRun, CheckStep, CheckStepStatus, CheckStepSummary, VerdictStatus,
};
use nurt_contracts::report::{RecordsPage, Report, ReportStatus};
use nurt_contracts::value::{Duration, Path, Record, RecordKind};
use nurt_report::{RenderOptions, render};

fn summary(name: &str, status: CheckStepStatus, millis: i64) -> CheckStepSummary {
    CheckStepSummary {
        name: name.to_owned(),
        status,
        duration: Some(Duration::from_millis(millis)),
        ..CheckStepSummary::default()
    }
}

fn passing_run() -> CheckRun {
    let mut lint = summary("lint", CheckStepStatus::Passed, 700);
    lint.warnings = Some(2);
    let mut test = summary("test", CheckStepStatus::Passed, 8000);
    test.detail = Some("118 passed".to_owned());
    CheckRun {
        id: "ck-2".to_owned(),
        passed: true,
        project: "cargo".to_owned(),
        steps: vec![
            summary("format", CheckStepStatus::Passed, 90),
            summary("build", CheckStepStatus::Passed, 6100),
            lint,
            test,
        ],
        duration: Duration::from_millis(14_200),
        ..CheckRun::default()
    }
}

fn failing_run() -> CheckRun {
    let mut build = summary("build", CheckStepStatus::Failed, 6100);
    build.errors = Some(3);
    build.new = Some(2);
    build.output_file = Some(Path::new("/state/verify/checks/ck-5-build.txt"));
    let mut lint = summary("lint", CheckStepStatus::Skipped, 0);
    lint.reason = Some("after_failure".to_owned());
    let mut test = summary("test", CheckStepStatus::Skipped, 0);
    test.reason = Some("after_failure".to_owned());
    CheckRun {
        id: "ck-5".to_owned(),
        passed: false,
        project: "cargo".to_owned(),
        steps: vec![
            summary("format", CheckStepStatus::Passed, 90),
            build,
            lint,
            test,
        ],
        duration: Duration::from_millis(6200),
        failed_step: Some("build".to_owned()),
        first: Some(vec![
            "src/a.rs:12:5  E0308  mismatched types".to_owned(),
            "src/b.rs:40:9  E0425  cannot find value `x`".to_owned(),
        ]),
        rerun: Some("project.check steps: [build]".to_owned()),
        baseline: Some("ck-4".to_owned()),
        ..CheckRun::default()
    }
}

fn step_records(run: &CheckRun) -> Vec<Record> {
    run.steps
        .iter()
        .map(|step| {
            Record::from(CheckStep {
                run: run.id.clone(),
                name: step.name.clone(),
                status: step.status,
                passed: !matches!(
                    step.status,
                    CheckStepStatus::Failed | CheckStepStatus::Error
                ),
                ..CheckStep::default()
            })
        })
        .collect()
}

fn report_of(run: &CheckRun) -> Report {
    let mut report = Report::new(ReportStatus::Ok, "project.check");
    report.records = Some(RecordsPage {
        record_type: RecordKind::CheckStep,
        matched: None,
        header: Some(Record::from(run.clone())),
        rows: step_records(run),
    });
    report
}

fn text_of(report: &Report) -> String {
    render(report, &RenderOptions::default())
}

#[test]
fn a_check_with_a_step_that_did_not_run_is_incomplete_and_says_why_and_how() {
    let mut lint = summary("lint", CheckStepStatus::Skipped, 0);
    lint.reason = Some("tool_missing".to_owned());
    let run = CheckRun {
        id: "ck-3".to_owned(),
        passed: false,
        project: "go".to_owned(),
        steps: vec![summary("format", CheckStepStatus::Passed, 90), lint],
        duration: Duration::from_millis(1200),
        status: Some(VerdictStatus::Incomplete),
        not_run: Some(vec!["lint: tool_missing".to_owned()]),
        hint: Some("install the missing tool or put it on the search path".to_owned()),
        ..CheckRun::default()
    };
    assert_eq!(
        text_of(&report_of(&run)),
        "ERROR project.check \u{b7} incomplete \u{b7} go \u{b7} 1.2s\n\
         format ok \u{b7} lint skipped (tool_missing)\n\
         not run: lint: tool_missing\n\
         hint: install the missing tool or put it on the search path"
    );
}

#[test]
fn a_check_that_passed_is_two_lines() {
    assert_eq!(
        text_of(&report_of(&passing_run())),
        "OK project.check \u{b7} cargo \u{b7} 14.2s\n\
         format ok \u{b7} build ok 6.1s \u{b7} lint ok (2 warnings) \u{b7} test ok 8s 118 passed"
    );
}

#[test]
fn a_check_that_failed_shows_the_failed_step_and_the_way_on() {
    assert_eq!(
        text_of(&report_of(&failing_run())),
        "ERROR project.check \u{b7} failed at build \u{b7} cargo \u{b7} 6.2s\n\
         build: 3 errors (2 new, 1 unchanged since ck-4)\n  \
         src/a.rs:12:5  E0308  mismatched types\n  \
         src/b.rs:40:9  E0425  cannot find value `x`\n\
         skipped: lint, test   full: /state/verify/checks/ck-5-build.txt   rerun: project.check steps: [build]"
    );
}

#[test]
fn the_final_record_of_a_job_reads_the_same_as_the_header() {
    let run = failing_run();
    let mut job_report = Report::new(ReportStatus::Ok, "jobs");
    job_report.records = Some(RecordsPage {
        record_type: RecordKind::CheckRun,
        matched: Some(1),
        header: None,
        rows: vec![Record::from(run.clone())],
    });
    assert_eq!(text_of(&job_report), text_of(&report_of(&run)));
}

#[test]
fn a_report_of_another_command_is_not_changed() {
    let mut report = Report::new(ReportStatus::Ok, "test.run");
    report.records = Some(RecordsPage {
        record_type: RecordKind::TestResult,
        matched: Some(0),
        header: None,
        rows: Vec::new(),
    });
    assert_eq!(
        text_of(&report),
        "OK test.run \u{b7} matched 0 \u{b7} shown 0"
    );
}
