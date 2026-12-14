// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-verify::tests::verdict_incomplete
// Responsibility:   A check that did not run never gives a verdict `passed`: analyze.check, project.check, test.run, analyze.format and analyze.tools.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-11-30
// License:          see the LICENSE file or https://www.danaco-group.pl

//! A check that did not run never gives a verdict `passed`: `analyze.check`
//! and `project.check` give `incomplete` with `passed: false`, `test.run`
//! refuses without a framework or a program, and `analyze.format` and
//! `analyze.tools` give no verdict that could be taken for a pass.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "a failed precondition of a test is reported by a panic"
)]

mod analyze_support;

use nurt_contracts::error::ErrorCode;
use nurt_contracts::value::{Record, Value};

use analyze_support::{Workspace, apply, args, field, read, text, texts};

fn flag(record: &Record, name: &str) -> Option<bool> {
    record.get(name).and_then(Value::as_bool)
}

fn list(record: &Record, name: &str) -> Vec<String> {
    match record.get(name) {
        Some(Value::List(items)) => items
            .iter()
            .filter_map(|item| item.as_str().map(str::to_owned))
            .collect(),
        _ => Vec::new(),
    }
}

fn project_path(workspace: &Workspace) -> Value {
    Value::Path(workspace.project.path().to_string_lossy().into_owned())
}

#[test]
fn analyze_check_without_a_tool_is_incomplete_and_not_passed() {
    let workspace = Workspace::new();
    workspace.file("a.ts", "let a = 1;\n");
    let values = [("checks", texts(&["types"]))];
    let (output, _) = apply(
        &workspace.context(),
        "analyze.check",
        &args("analyze.check", &values),
    )
    .unwrap();
    let header = output.header.unwrap();
    assert_eq!(flag(&header, "passed"), Some(false));
    assert_eq!(field(&header, "status"), Some("incomplete"));
    let unrun = list(&header, "not_run");
    assert!(
        unrun.iter().any(|line| line.starts_with("types")),
        "{unrun:?}"
    );
    let hint = field(&header, "hint").unwrap();
    assert!(
        hint.contains("install") && hint.contains("analyze.tools"),
        "{hint}"
    );
}

#[test]
fn analyze_check_with_a_clean_tool_passes_and_with_an_error_fails() {
    let workspace = Workspace::new();
    workspace
        .file("a.ts", "let a = 1;\n")
        .file("tsconfig.json", "{}")
        .file("tsc.report", "")
        .install("tsc");
    let values = [("checks", texts(&["types"]))];
    let ctx = workspace.context();
    let (clean, _) = apply(&ctx, "analyze.check", &args("analyze.check", &values)).unwrap();
    let header = clean.header.unwrap();
    assert_eq!(flag(&header, "passed"), Some(true));
    assert_eq!(field(&header, "status"), Some("passed"));
    assert!(header.get("not_run").is_none());

    workspace.file(
        "tsc.report",
        "a.ts(1,5): error TS2322: Type 'string' is not assignable.\n",
    );
    let (broken, _) = apply(&ctx, "analyze.check", &args("analyze.check", &values)).unwrap();
    let header = broken.header.unwrap();
    assert_eq!(flag(&header, "passed"), Some(false));
    assert_eq!(field(&header, "status"), Some("failed"));
}

#[test]
fn analyze_check_that_ran_one_check_and_missed_another_is_incomplete() {
    let workspace = Workspace::new();
    workspace
        .file("a.ts", "let a = 1;\n")
        .file("tsconfig.json", "{}")
        .file("tsc.report", "")
        .install("tsc");
    let values = [("checks", texts(&["types", "lint"]))];
    let (output, _) = apply(
        &workspace.context(),
        "analyze.check",
        &args("analyze.check", &values),
    )
    .unwrap();
    let header = output.header.unwrap();
    assert_eq!(flag(&header, "passed"), Some(false));
    assert_eq!(field(&header, "status"), Some("incomplete"));
    let unrun = list(&header, "not_run");
    assert!(
        unrun.iter().any(|line| line.starts_with("lint")),
        "{unrun:?}"
    );
    assert!(
        !unrun.iter().any(|line| line.starts_with("types")),
        "{unrun:?}"
    );
}

#[test]
fn project_check_with_a_step_whose_tool_is_missing_is_incomplete() {
    let workspace = Workspace::new();
    workspace
        .file("go.mod", "module example.com/p\n")
        .file("main.go", "package main\n");
    let (output, _) = apply(
        &workspace.context(),
        "project.check",
        &args(
            "project.check",
            &[
                ("path", project_path(&workspace)),
                ("steps", texts(&["lint"])),
            ],
        ),
    )
    .unwrap();
    let header = output.header.unwrap();
    assert_eq!(flag(&header, "passed"), Some(false));
    assert_eq!(field(&header, "status"), Some("incomplete"));
    assert!(
        list(&header, "not_run")
            .iter()
            .any(|line| line.starts_with("lint"))
    );
    assert!(field(&header, "hint").is_some_and(|hint| hint.contains("commands:")));
    let step = output
        .records
        .iter()
        .find(|record| field(record, "name") == Some("lint"))
        .unwrap();
    assert_eq!(
        flag(step, "passed"),
        Some(false),
        "assert all: passed must fail"
    );
}

#[test]
fn project_check_whose_tests_found_no_tests_did_not_test_anything() {
    let workspace = Workspace::new();
    workspace
        .file("go.mod", "module example.com/p\n")
        .file("go.report", "")
        .file("go.exit", "0")
        .install("go");
    let (output, _) = apply(
        &workspace.context(),
        "project.check",
        &args(
            "project.check",
            &[
                ("path", project_path(&workspace)),
                ("steps", texts(&["test"])),
            ],
        ),
    )
    .unwrap();
    let header = output.header.unwrap();
    assert_eq!(flag(&header, "passed"), Some(false));
    assert_eq!(field(&header, "status"), Some("incomplete"));
    let step = &output.records[0];
    assert_eq!(field(step, "status"), Some("skipped"));
    assert_eq!(field(step, "reason"), Some("no_tests"));
}

#[test]
fn test_run_without_a_framework_or_a_program_is_an_error_and_not_a_pass() {
    let workspace = Workspace::new();
    let ctx = workspace.context();
    let values = [("path", project_path(&workspace))];
    let error = apply(&ctx, "test.run", &args("test.run", &values))
        .err()
        .unwrap();
    assert_eq!(error.code(), ErrorCode::TestNoFramework);

    workspace.file("go.mod", "module example.com/p\n");
    let error = apply(&ctx, "test.run", &args("test.run", &values))
        .err()
        .unwrap();
    assert_eq!(error.code(), ErrorCode::ExternalMissing);
}

#[test]
fn analyze_format_and_tools_give_no_verdict_that_can_be_taken_for_a_pass() {
    let workspace = Workspace::new();
    workspace.file("a.ts", "let a = 1;  \n");
    let ctx = workspace.context();
    let (output, summary) = apply(&ctx, "analyze.format", &args("analyze.format", &[])).unwrap();
    assert!(output.header.is_none() && output.records.is_empty());
    assert!(summary.changes.is_empty());
    assert!(summary.notable.iter().any(|code| code == "nothing_matched"));

    let tools = read(&ctx, "analyze.tools", &args("analyze.tools", &[])).unwrap();
    assert!(tools.header.is_none());
    assert!(
        tools
            .records
            .iter()
            .all(|tool| flag(tool, "found") == Some(false))
    );
    assert!(
        tools
            .records
            .iter()
            .all(|tool| tool.get("passed").is_none())
    );
    let _ = text("unused");
}
