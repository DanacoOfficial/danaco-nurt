// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-verify/tests/test_repetitions.rs
// Responsibility:   `test.run repetitions` through the public stage list, with the test program replaying another report on each call.
// Dependencies:     analyze_support, nurt_contracts
// Author:           Danaco Official
// Version:          0.1.11, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! `test.run repetitions` through the public stage list, with the test
//! program replaying another report on each call.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "a failed precondition of a test is reported by a panic"
)]

mod analyze_support;

use nurt_contracts::error::ErrorCode;
use nurt_contracts::value::{Record, Value};

use analyze_support::{Workspace, apply, args, field, read};

/// Report of `go test -json` in which `TestA` ends with `action`.
fn report(action: &str) -> String {
    format!(
        "{{\"Action\":\"run\",\"Package\":\"p\",\"Test\":\"TestA\"}}\n{{\"Action\":\"{action}\",\"Package\":\"p\",\"Test\":\"TestA\",\"Elapsed\":0.1}}\n{{\"Action\":\"run\",\"Package\":\"p\",\"Test\":\"TestB\"}}\n{{\"Action\":\"pass\",\"Package\":\"p\",\"Test\":\"TestB\",\"Elapsed\":0.1}}\n"
    )
}

/// Project whose `go` replays the given actions of `TestA`, one per call.
fn project(actions: &[&str]) -> Workspace {
    let workspace = Workspace::new();
    workspace.file("go.mod", "module example.com/p\n");
    for (call, action) in actions.iter().enumerate() {
        workspace
            .file(&format!("go.{call}.report"), &report(action))
            .file(
                &format!("go.{call}.exit"),
                if *action == "pass" { "0" } else { "1" },
            );
    }
    workspace.install("go");
    workspace
}

fn number(record: &Record, name: &str) -> Option<i64> {
    record.get(name).and_then(Value::as_int)
}

/// Arguments of `test.run` in the project with `repetitions`.
fn run_args(workspace: &Workspace, repetitions: i64) -> nurt_contracts::stage::BoundArgs {
    let path = Value::Path(workspace.project.path().to_string_lossy().into_owned());
    args(
        "test.run",
        &[("path", path), ("repetitions", Value::Int(repetitions))],
    )
}

/// A test that failed in one of three runs is unstable, and the three runs are
/// one stored run.
#[test]
fn a_test_with_different_results_is_reported_as_unstable() {
    let workspace = project(&["pass", "fail", "pass"]);
    let ctx = workspace.context();
    let (output, _) = apply(&ctx, "test.run", &run_args(&workspace, 3)).unwrap();
    let header = output.header.unwrap();
    assert_eq!(field(&header, "id"), Some("run-1"));
    assert_eq!(field(&header, "status"), Some("failed"));
    assert_eq!(number(&header, "repetitions"), Some(3));
    assert_eq!(number(&header, "flaky"), Some(1));
    let unstable = header.get("unstable").and_then(Value::as_list).unwrap();
    assert_eq!(unstable.len(), 1);
    let Value::Map(entry) = &unstable[0] else {
        panic!("an unstable test is a map");
    };
    assert_eq!(entry.get("id"), Some(&Value::from("p::TestA")));
    assert_eq!(entry.get("passed"), Some(&Value::Int(2)));
    assert_eq!(entry.get("failed"), Some(&Value::Int(1)));
    assert_eq!(output.records.len(), 2);
    let listed = read(&ctx, "test.list", &args("test.list", &[])).unwrap();
    assert_eq!(listed.records.len(), 1);
}

/// Runs that all pass set no `flaky` and no `unstable`.
#[test]
fn runs_that_all_pass_report_no_unstable_test() {
    let workspace = project(&["pass", "pass"]);
    let ctx = workspace.context();
    let (output, _) = apply(&ctx, "test.run", &run_args(&workspace, 2)).unwrap();
    let header = output.header.unwrap();
    assert_eq!(field(&header, "status"), Some("passed"));
    assert_eq!(number(&header, "repetitions"), Some(2));
    assert!(header.get("flaky").is_none());
    assert!(header.get("unstable").is_none());
}

/// One repetition is a plain run, and a count outside 1 to 100 is refused.
#[test]
fn the_count_of_repetitions_is_checked() {
    let workspace = project(&["pass"]);
    let ctx = workspace.context();
    let (output, _) = apply(&ctx, "test.run", &run_args(&workspace, 1)).unwrap();
    assert!(output.header.unwrap().get("repetitions").is_none());
    for count in [0, 101] {
        let error = apply(&ctx, "test.run", &run_args(&workspace, count))
            .err()
            .unwrap();
        assert_eq!(error.code(), ErrorCode::InvalidValue, "{count}");
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
