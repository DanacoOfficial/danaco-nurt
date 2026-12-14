// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-verify::tests::verify_progress
// Responsibility:   Progress events and progress lines of the test and analysis commands, with the test program standing in for the tools.
// Dependencies:     analyze_support, nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Progress events and progress lines of the test and analysis commands, with
//! the test program standing in for the tools: a `go` that prints its events
//! one at a time, `tsc`, `prettier` and `gofmt`.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "a failed precondition of a test is reported by a panic"
)]

mod analyze_support;

use std::time::Duration;

use nurt_contracts::value::{Duration as DurationValue, Value};

use analyze_support::{Workspace, apply, args, field, texts};

/// Events of `go test -json` for three tests that pass.
const THREE_TESTS: &str = "\
{\"Action\":\"run\",\"Package\":\"p\",\"Test\":\"TestA\"}
{\"Action\":\"pass\",\"Package\":\"p\",\"Test\":\"TestA\",\"Elapsed\":0.1}
{\"Action\":\"run\",\"Package\":\"p\",\"Test\":\"TestB\"}
{\"Action\":\"pass\",\"Package\":\"p\",\"Test\":\"TestB\",\"Elapsed\":0.1}
{\"Action\":\"run\",\"Package\":\"p\",\"Test\":\"TestC\"}
{\"Action\":\"pass\",\"Package\":\"p\",\"Test\":\"TestC\",\"Elapsed\":0.1}
";

/// Events of `go test -json` for one test that passes.
const ONE_TEST: &str = "\
{\"Action\":\"run\",\"Package\":\"p\",\"Test\":\"TestA\"}
{\"Action\":\"pass\",\"Package\":\"p\",\"Test\":\"TestA\",\"Elapsed\":0.1}
";

const TSC_REPORT: &str =
    "src/types.ts(1,14): error TS2322: Type 'string' is not assignable to type 'number'.\n";

/// The progress lines with every elapsed time of whole seconds written as
/// `0s`: a tool of the test ends at once, but a busy runner can take a second
/// or more to start it.
fn at_start(messages: Vec<String>) -> Vec<String> {
    const MARK: &str = "elapsed ";
    messages
        .into_iter()
        .map(|message| {
            let Some(position) = message.find(MARK) else {
                return message;
            };
            let number = position + MARK.len();
            let digits = message[number..]
                .chars()
                .take_while(char::is_ascii_digit)
                .count();
            format!("{}0{}", &message[..number], &message[number + digits..])
        })
        .collect()
}

fn go_project(report: &str, delay_ms: u64) -> Workspace {
    let workspace = Workspace::new();
    workspace
        .file("go.mod", "module example.com/p\n")
        .file("main.go", "package main\n")
        .file("go.report", report)
        .file("go.exit", "0")
        .file("go.delay", &delay_ms.to_string())
        .install("go")
        .install("gofmt");
    workspace
}

fn millis(value: u64) -> Value {
    Value::Duration(DurationValue::from_millis(i64::try_from(value).unwrap()))
}

fn test_args(workspace: &Workspace, extra: &[(&str, Value)]) -> nurt_contracts::stage::BoundArgs {
    let mut values = vec![(
        "path",
        Value::Path(workspace.project.path().to_string_lossy().into_owned()),
    )];
    values.extend(extra.iter().map(|(name, value)| (*name, value.clone())));
    args("test.run", &values)
}

#[test]
fn a_test_run_reports_the_counts_and_the_second_run_adds_the_total_and_the_estimate() {
    let workspace = go_project(THREE_TESTS, 700);
    let (ctx, log) = workspace.tracked();

    let (output, _) = apply(&ctx, "test.run", &test_args(&workspace, &[])).unwrap();
    assert_eq!(field(&output.header.unwrap(), "status"), Some("passed"));
    let first = log.progress_messages();
    assert!(!first.is_empty() && first.len() <= 3, "{first:?}");
    for message in &first {
        assert!(message.contains(" test"), "{message}");
        assert!(message.contains("elapsed "), "{message}");
        assert!(!message.contains("est."), "{message}");
        assert!(
            !message.contains('/'),
            "no total before the first run: {message}"
        );
    }

    log.clear();
    apply(&ctx, "test.run", &test_args(&workspace, &[])).unwrap();
    let second = log.progress_messages();
    assert!(!second.is_empty() && second.len() <= 3, "{second:?}");
    for message in &second {
        assert!(message.contains("/3 tests"), "{message}");
        assert!(message.contains(" · est. "), "{message}");
    }
}

#[test]
fn a_later_process_reads_the_estimate_of_an_earlier_one_from_the_history_file() {
    let workspace = go_project(THREE_TESTS, 700);
    let (first, first_log) = workspace.tracked();
    apply(&first, "test.run", &test_args(&workspace, &[])).unwrap();
    let before = first_log.progress_messages();
    assert!(
        before.iter().all(|message| !message.contains("est.")),
        "no estimate before the first run ended: {before:?}"
    );
    drop(first);

    // A new context shares nothing with the first one but the state directory,
    // as the next call of the command line does.
    for run in 2..=3 {
        let (next, next_log) = workspace.tracked();
        apply(&next, "test.run", &test_args(&workspace, &[])).unwrap();
        let messages = next_log.progress_messages();
        assert!(!messages.is_empty(), "run {run}: {messages:?}");
        for message in &messages {
            assert!(message.contains("/3 tests"), "run {run}: {message}");
            assert!(message.contains(" · est. "), "run {run}: {message}");
        }
    }
}

#[test]
fn a_test_run_that_moves_to_the_background_carries_the_line_of_its_progress() {
    // The test passes 2 s after the start and the run ends 2 s later; the
    // wait of 3 s falls between, with a second of margin on each side for a
    // busy runner.
    let workspace = go_project(ONE_TEST, 2000);
    let (ctx, _log) = workspace.tracked();
    let values = [("wait", millis(3000))];
    let (output, _) = apply(&ctx, "test.run", &test_args(&workspace, &values)).unwrap();
    let job = &output.records[0];
    let line = field(job, "progress_line").unwrap();
    assert!(line.starts_with("running · 1 test · elapsed "), "{line}");
    assert!(!line.contains("est."), "{line}");
    let progress = job.get("progress").unwrap();
    let Value::Map(fields) = progress else {
        panic!("the progress is not a map: {progress:?}");
    };
    assert_eq!(fields.get("done"), Some(&Value::Int(1)));
    assert_eq!(fields.get("passed"), Some(&Value::Int(1)));
    // The job ends by itself; the project directory stays until then.
    std::thread::sleep(Duration::from_millis(3500));
}

#[test]
fn a_custom_runner_is_counted_from_its_points() {
    let workspace = Workspace::new();
    workspace
        .file("tap.report", "ok 1 - adds\nok 2 - subtracts\n")
        .file("tap.exit", "0")
        .file("tap.delay", "1300")
        .install("tap");
    let (ctx, log) = workspace.tracked();
    let values = [("command", texts(&["tap"]))];
    apply(&ctx, "test.run", &test_args(&workspace, &values)).unwrap();
    let messages = log.progress_messages();
    assert!(!messages.is_empty(), "{messages:?}");
    assert!(
        messages.iter().all(|message| message.contains(" test")),
        "{messages:?}"
    );
}

#[test]
fn analyze_check_reports_each_check_and_adds_the_estimate_from_the_second_run() {
    let workspace = Workspace::new();
    workspace
        .file("tsconfig.json", "{}")
        .file("src/types.ts", "export const a = 1;\n")
        .file("tsc.report", "")
        .install("tsc");
    let (ctx, log) = workspace.tracked();
    let values = [("checks", texts(&["types"]))];
    let check = args("analyze.check", &values);

    apply(&ctx, "analyze.check", &check).unwrap();
    assert_eq!(
        at_start(log.progress_messages()),
        ["types 1/1 checks · elapsed 0s"]
    );

    log.clear();
    apply(&ctx, "analyze.check", &check).unwrap();
    let second = at_start(log.progress_messages());
    assert_eq!(second.len(), 1, "{second:?}");
    assert!(
        second[0].starts_with("types 1/1 checks · elapsed 0s · est. "),
        "{second:?}"
    );
}

#[test]
fn a_failed_check_is_not_added_to_the_history() {
    let workspace = Workspace::new();
    workspace
        .file("tsconfig.json", "{}")
        .file("src/types.ts", "export const a = 1;\n")
        .file("tsc.report", TSC_REPORT)
        .install("tsc");
    let (ctx, log) = workspace.tracked();
    let values = [("checks", texts(&["types"]))];
    let check = args("analyze.check", &values);
    apply(&ctx, "analyze.check", &check).unwrap();
    log.clear();
    apply(&ctx, "analyze.check", &check).unwrap();
    assert_eq!(
        at_start(log.progress_messages()),
        ["types 1/1 checks · elapsed 0s"],
        "a run that failed gives no estimate"
    );
}

#[test]
fn analyze_format_reports_each_formatter_that_rewrote_files() {
    let workspace = Workspace::new();
    workspace
        .file(".prettierrc", "{}")
        .file("src/loose.ts", "let a = 1;   \n")
        .install("prettier");
    let (ctx, log) = workspace.tracked();
    apply(&ctx, "analyze.format", &args("analyze.format", &[])).unwrap();
    assert_eq!(
        at_start(log.progress_messages()),
        ["prettier 1/1 formatters · elapsed 0s"]
    );
}

#[test]
fn a_project_check_names_each_step_and_the_estimate_comes_from_the_second_check() {
    let workspace = go_project(ONE_TEST, 0);
    let (ctx, log) = workspace.tracked();
    let values = [(
        "path",
        Value::Path(workspace.project.path().to_string_lossy().into_owned()),
    )];
    let check = args("project.check", &values);

    apply(&ctx, "project.check", &check).unwrap();
    assert_eq!(
        at_start(log.progress_messages()),
        [
            "project.check step 1/4 format · elapsed 0s",
            "project.check step 2/4 build · elapsed 0s",
            "project.check step 3/4 lint · elapsed 0s",
            "project.check step 4/4 test · elapsed 0s",
        ]
    );

    log.clear();
    apply(&ctx, "project.check", &check).unwrap();
    let second = at_start(log.progress_messages());
    assert_eq!(second.len(), 4, "{second:?}");
    assert!(
        second
            .iter()
            .all(|message| message.contains(" · elapsed 0s · est. ")),
        "{second:?}"
    );
}

#[test]
fn a_project_check_that_moves_to_the_background_shows_its_step_and_the_tests() {
    // The test step passes its test 6 s after it starts and ends 6 s later;
    // the wait of 10 s leaves 4 s for the first three steps, which take more
    // than 2 s on a busy runner, and 2 s before the end.
    let workspace = go_project(ONE_TEST, 6000);
    let (ctx, _log) = workspace.tracked();
    let values = [
        (
            "path",
            Value::Path(workspace.project.path().to_string_lossy().into_owned()),
        ),
        ("wait", millis(10_000)),
    ];
    let (output, _) = apply(&ctx, "project.check", &args("project.check", &values)).unwrap();
    let job = &output.records[0];
    let line = field(job, "progress_line").unwrap();
    assert!(
        line.starts_with("running · project.check step 4/4 test · 1 test · elapsed "),
        "{line}"
    );
    std::thread::sleep(Duration::from_millis(7000));
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
