// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-verify::tests::project_check
// Responsibility:   The `project.check` command through the public stage list, with the test program standing in for `go`, `gofmt` and `tap`.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-11-30
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `project.check` command through the public stage list, with the test
//! program standing in for the programs of a Go project (`go`, `gofmt`) and
//! for a custom build command (`tap`).

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "a failed precondition of a test is reported by a panic"
)]

mod analyze_support;

use nurt_contracts::error::ErrorCode;
use nurt_contracts::stage::BoundArgs;
use nurt_contracts::value::{Fields, Record, Value};

use analyze_support::{Workspace, apply, args, field, plan, text, texts};

/// Recorded output of `go test -json` with one passing test.
const PASSING_TESTS: &str = "{\"Action\":\"run\",\"Package\":\"p\",\"Test\":\"TestA\"}\n{\"Action\":\"pass\",\"Package\":\"p\",\"Test\":\"TestA\",\"Elapsed\":0.1}\n";

/// Recorded output of `go test -json` with one failing test.
const FAILING_TESTS: &str = "{\"Action\":\"run\",\"Package\":\"p\",\"Test\":\"TestB\"}\n{\"Action\":\"output\",\"Package\":\"p\",\"Test\":\"TestB\",\"Output\":\"    b_test.go:9: want 2\\n\"}\n{\"Action\":\"fail\",\"Package\":\"p\",\"Test\":\"TestB\",\"Elapsed\":0.1}\n";

/// Go project whose programs the test program replays.
fn go_project(build_report: &str, build_exit: u8, test_report: &str, test_exit: u8) -> Workspace {
    let workspace = Workspace::new();
    workspace
        .file("go.mod", "module example.com/p\n")
        .file("main.go", "package main\n")
        .file("go.build.report", build_report)
        .file("go.build.exit", &build_exit.to_string())
        .file("go.report", test_report)
        .file("go.exit", &test_exit.to_string())
        .install("go")
        .install("gofmt");
    workspace
}

fn check_args(workspace: &Workspace, extra: &[(&str, Value)]) -> BoundArgs {
    let mut values = vec![(
        "path",
        Value::Path(workspace.project.path().to_string_lossy().into_owned()),
    )];
    values.extend(extra.iter().map(|(name, value)| (*name, value.clone())));
    args("project.check", &values)
}

fn number(record: &Record, name: &str) -> Option<i64> {
    record.get(name).and_then(Value::as_int)
}

fn step<'a>(records: &'a [Record], name: &str) -> &'a Record {
    records
        .iter()
        .find(|record| field(record, "name") == Some(name))
        .expect("the step is among the records")
}

fn lines(record: &Record, name: &str) -> Vec<String> {
    match record.get(name) {
        Some(Value::List(items)) => items
            .iter()
            .filter_map(|item| item.as_str().map(str::to_owned))
            .collect(),
        _ => Vec::new(),
    }
}

fn flag(record: &Record, name: &str) -> Option<bool> {
    record.get(name).and_then(Value::as_bool)
}

fn commands(entries: &[(&str, &[&str])]) -> Value {
    let mut fields = Fields::new();
    for (name, argv) in entries {
        fields.insert((*name).to_owned(), texts(argv));
    }
    Value::Map(fields)
}

#[test]
fn a_project_that_passes_every_step_gives_a_passed_verdict_and_a_record_per_step() {
    let workspace = go_project("", 0, PASSING_TESTS, 0);
    let ctx = workspace.context();
    let (output, _) = apply(&ctx, "project.check", &check_args(&workspace, &[])).unwrap();
    let header = output.header.unwrap();
    assert_eq!(field(&header, "id"), Some("ck-1"));
    assert_eq!(field(&header, "project"), Some("go"));
    assert_eq!(flag(&header, "passed"), Some(true));
    assert_eq!(field(&header, "failed_step"), None);
    let names: Vec<&str> = output
        .records
        .iter()
        .filter_map(|record| field(record, "name"))
        .collect();
    assert_eq!(names, ["format", "build", "lint", "test"]);
    assert_eq!(
        field(step(&output.records, "format"), "status"),
        Some("passed")
    );
    assert_eq!(
        field(step(&output.records, "build"), "status"),
        Some("passed")
    );
    let tests = step(&output.records, "test");
    assert_eq!(field(tests, "status"), Some("passed"));
    assert_eq!(field(tests, "detail"), Some("1 passed"));
    assert!(
        output
            .records
            .iter()
            .all(|record| flag(record, "passed") == Some(true))
    );
}

#[test]
fn a_failed_build_lists_its_diagnostics_and_skips_the_steps_after_it() {
    let workspace = go_project(
        "./main.go:7:2: undefined: x\n./main.go:9:2: undefined: y\n",
        1,
        PASSING_TESTS,
        0,
    );
    let ctx = workspace.context();
    let (output, _) = apply(&ctx, "project.check", &check_args(&workspace, &[])).unwrap();
    let header = output.header.unwrap();
    assert_eq!(flag(&header, "passed"), Some(false));
    assert_eq!(field(&header, "failed_step"), Some("build"));
    assert_eq!(
        lines(&header, "first"),
        ["main.go:7:2  undefined: x", "main.go:9:2  undefined: y"]
    );
    assert_eq!(
        field(&header, "rerun"),
        Some("project.check steps: [build]")
    );
    let build = step(&output.records, "build");
    assert_eq!(field(build, "status"), Some("failed"));
    assert_eq!(number(build, "errors"), Some(2));
    assert_eq!(flag(build, "passed"), Some(false));
    assert!(field(build, "output_file").is_some_and(|file| std::path::Path::new(file).is_file()));
    for name in ["lint", "test"] {
        let skipped = step(&output.records, name);
        assert_eq!(field(skipped, "status"), Some("skipped"));
        assert_eq!(field(skipped, "reason"), Some("after_failure"));
    }
}

#[test]
fn failures_limits_the_diagnostics_of_the_verdict_and_counts_the_rest() {
    let report = "./a.go:1:1: one\n./a.go:2:1: two\n./a.go:3:1: three\n";
    let workspace = go_project(report, 1, PASSING_TESTS, 0);
    let ctx = workspace.context();
    let extra = [("failures", Value::Int(2))];
    let (output, _) = apply(&ctx, "project.check", &check_args(&workspace, &extra)).unwrap();
    let header = output.header.unwrap();
    assert_eq!(lines(&header, "first").len(), 2);
    assert_eq!(number(&header, "more"), Some(1));
}

#[test]
fn stop_on_never_runs_the_steps_after_a_failure() {
    let workspace = go_project("./main.go:1:1: bad\n", 1, FAILING_TESTS, 1);
    let ctx = workspace.context();
    let extra = [("stop_on", text("never"))];
    let (output, _) = apply(&ctx, "project.check", &check_args(&workspace, &extra)).unwrap();
    let header = output.header.unwrap();
    assert_eq!(field(&header, "failed_step"), Some("build"));
    let tests = step(&output.records, "test");
    assert_eq!(field(tests, "status"), Some("failed"));
    assert_eq!(number(tests, "errors"), Some(1));
    assert!(
        lines(tests, "first")
            .iter()
            .any(|line| line.contains("TestB"))
    );
}

#[test]
fn steps_selects_the_steps_to_run() {
    let workspace = go_project("", 0, PASSING_TESTS, 0);
    let ctx = workspace.context();
    let extra = [("steps", texts(&["test", "build"]))];
    let (output, _) = apply(&ctx, "project.check", &check_args(&workspace, &extra)).unwrap();
    let names: Vec<&str> = output
        .records
        .iter()
        .filter_map(|record| field(record, "name"))
        .collect();
    assert_eq!(names, ["build", "test"]);
}

#[test]
fn commands_replace_a_step_with_the_command_of_the_call() {
    let workspace = go_project("", 0, PASSING_TESTS, 0);
    workspace
        .file("tap.report", "src/x.go:3:1: error: boom\n")
        .file("tap.exit", "1")
        .install("tap");
    let ctx = workspace.context();
    let extra = [
        ("steps", texts(&["build"])),
        ("commands", commands(&[("build", &["tap"])])),
    ];
    let (output, _) = apply(&ctx, "project.check", &check_args(&workspace, &extra)).unwrap();
    let build = step(&output.records, "build");
    assert_eq!(field(build, "status"), Some("failed"));
    assert_eq!(lines(build, "command"), ["tap"]);
    assert_eq!(lines(build, "first"), ["src/x.go:3:1  error: boom"]);
}

#[test]
fn a_step_whose_program_is_not_installed_is_skipped_with_the_reason() {
    let workspace = Workspace::new();
    workspace
        .file("go.mod", "module example.com/p\n")
        .file("main.go", "package main\n")
        .install("gofmt");
    let ctx = workspace.context();
    let (output, _) = apply(&ctx, "project.check", &check_args(&workspace, &[])).unwrap();
    let header = output.header.unwrap();
    assert_eq!(flag(&header, "passed"), Some(false));
    assert_eq!(field(&header, "status"), Some("incomplete"));
    let build = step(&output.records, "build");
    assert_eq!(field(build, "status"), Some("skipped"));
    assert_eq!(field(build, "reason"), Some("tool_missing"));
    assert_eq!(flag(build, "passed"), Some(false));
    assert_eq!(
        field(step(&output.records, "test"), "status"),
        Some("skipped")
    );
}

#[test]
fn since_last_counts_the_new_and_the_fixed_diagnostics_by_key_without_the_line() {
    let workspace = go_project(
        "./main.go:7:2: undefined: x\n./main.go:9:2: undefined: y\n",
        1,
        PASSING_TESTS,
        0,
    );
    let ctx = workspace.context();
    let (first, _) = apply(&ctx, "project.check", &check_args(&workspace, &[])).unwrap();
    assert_eq!(field(&first.header.unwrap(), "baseline"), None);
    assert_eq!(number(step(&first.records, "build"), "new"), None);
    workspace
        .file(
            "go.build.report",
            "./main.go:12:2: undefined: x\n./util.go:1:1: undefined: z\n",
        )
        .file("go.build.exit", "1");
    let (second, _) = apply(&ctx, "project.check", &check_args(&workspace, &[])).unwrap();
    let header = second.header.unwrap();
    assert_eq!(field(&header, "id"), Some("ck-2"));
    assert_eq!(field(&header, "baseline"), Some("ck-1"));
    let build = step(&second.records, "build");
    assert_eq!(number(build, "errors"), Some(2));
    assert_eq!(number(build, "new"), Some(1));
    assert_eq!(number(build, "fixed"), Some(1));
}

#[test]
fn since_none_does_not_compare_with_the_earlier_check() {
    let workspace = go_project("./main.go:7:2: undefined: x\n", 1, PASSING_TESTS, 0);
    let ctx = workspace.context();
    apply(&ctx, "project.check", &check_args(&workspace, &[])).unwrap();
    let extra = [("since", text("none"))];
    let (output, _) = apply(&ctx, "project.check", &check_args(&workspace, &extra)).unwrap();
    assert_eq!(field(&output.header.unwrap(), "baseline"), None);
    assert_eq!(number(step(&output.records, "build"), "new"), None);
}

#[test]
fn a_directory_without_a_project_and_without_commands_is_refused_with_a_fix() {
    let workspace = Workspace::new();
    let ctx = workspace.context();
    let error = plan(&ctx, "project.check", &check_args(&workspace, &[]))
        .err()
        .unwrap();
    assert_eq!(error.code(), ErrorCode::MissingParam);
    let fix = error.data().fix.first().unwrap();
    assert!(
        fix.starts_with("project.check commands: {build: ["),
        "{fix}"
    );
}

#[test]
fn an_unknown_step_or_command_name_is_refused_with_the_valid_names() {
    let workspace = go_project("", 0, PASSING_TESTS, 0);
    let ctx = workspace.context();
    let bad_step = [("steps", texts(&["deploy"]))];
    let error = plan(&ctx, "project.check", &check_args(&workspace, &bad_step))
        .err()
        .unwrap();
    assert_eq!(error.code(), ErrorCode::UnknownValue);
    assert_eq!(
        error.data().fix.first().unwrap(),
        "steps: [format, build, lint, test]"
    );
    let bad_command = [("commands", commands(&[("deploy", &["make"])]))];
    let error = plan(&ctx, "project.check", &check_args(&workspace, &bad_command))
        .err()
        .unwrap();
    assert_eq!(error.code(), ErrorCode::UnknownValue);
    let empty = [("commands", commands(&[("build", &[])]))];
    let error = plan(&ctx, "project.check", &check_args(&workspace, &empty))
        .err()
        .unwrap();
    assert_eq!(error.code(), ErrorCode::InvalidValue);
}

#[test]
fn the_plan_previews_the_steps_without_running_them() {
    let workspace = go_project("./main.go:1:1: bad\n", 1, PASSING_TESTS, 0);
    let ctx = workspace.context();
    let planned = plan(&ctx, "project.check", &check_args(&workspace, &[])).unwrap();
    let preview = &planned.preview[0];
    assert_eq!(field(preview, "project"), Some("go"));
    assert_eq!(lines(preview, "steps").len(), 4);
    assert!(lines(preview, "steps")[1].starts_with("build: go build"));
}
