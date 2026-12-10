// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-report/tests/defaulted_line.rs
// Responsibility:   The line `defaulted` of the text report.
// Dependencies:     nurt_contracts, nurt_report
// Author:           Danaco Official
// Version:          0.1.10, 2026-11-30
// License:          see the LICENSE file or https://www.danaco-group.pl

// A failed unwrap, expectation or panic is how a test reports a failure.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! The line `defaulted` of the text report: written at verbosity `normal`
//! and `detailed`, left out at `quiet`, and absent when nothing took a
//! default.

use nurt_contracts::envelope::Verbosity;
use nurt_contracts::report::{DefaultedParam, Report, ReportStatus};
use nurt_report::{RenderOptions, render};

fn defaulted(command: &str, param: &str, value: &str) -> DefaultedParam {
    DefaultedParam {
        command: command.to_owned(),
        param: param.to_owned(),
        value: value.to_owned(),
    }
}

fn text(report: &Report, verbosity: Verbosity) -> String {
    render(
        report,
        &RenderOptions {
            verbosity,
            ..RenderOptions::default()
        },
    )
}

#[test]
fn names_the_parameter_and_the_value_it_took() {
    let mut report = Report::new(ReportStatus::Ok, "write");
    report.defaulted = vec![defaulted("write", "mode", "create")];
    let shown = text(&report, Verbosity::Normal);
    assert!(
        shown.lines().any(|line| line == "defaulted mode=create"),
        "{shown}"
    );
    assert!(text(&report, Verbosity::Detailed).contains("defaulted mode=create"));
}

#[test]
fn lists_several_parameters_on_one_line() {
    let mut report = Report::new(ReportStatus::Ok, "run");
    report.defaulted = vec![
        defaulted("write", "mode", "create"),
        defaulted("run", "cwd", "/home/user/app"),
    ];
    let shown = text(&report, Verbosity::Normal);
    assert!(
        shown
            .lines()
            .any(|line| line == "defaulted mode=create, cwd=/home/user/app"),
        "{shown}"
    );
}

#[test]
fn quiet_leaves_the_line_out() {
    let mut report = Report::new(ReportStatus::Ok, "write");
    report.defaulted = vec![defaulted("write", "mode", "create")];
    assert!(!text(&report, Verbosity::Quiet).contains("defaulted"));
}

#[test]
fn a_report_without_defaults_has_no_line() {
    let report = Report::new(ReportStatus::Ok, "write");
    assert!(!text(&report, Verbosity::Normal).contains("defaulted"));
}
