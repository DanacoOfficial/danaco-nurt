// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-verify/src/project/run_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (run_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use nurt_contracts::record::Exec;

use super::*;
use crate::project::plan::{Plan, PlannedStep};
use crate::project::spec::Options;
use crate::stage::test::support::ctx;

fn command_step(name: &str, program: &str) -> PlannedStep {
    PlannedStep {
        name: name.to_owned(),
        action: Some(Action::Command {
            argv: vec![program.to_owned()],
            parser: "rustc".to_owned(),
        }),
        skip: None,
    }
}

fn spec(never_stop: bool, dir: &std::path::Path) -> CheckSpec {
    CheckSpec {
        id: "ck-1".to_owned(),
        dir: dir.to_string_lossy().into_owned(),
        plan: Plan {
            project: "cargo".to_owned(),
            steps: vec![
                command_step("build", "cargo"),
                command_step("lint", "nurt-no-such-program-for-the-test"),
            ],
        },
        options: Options {
            never_stop,
            changed_only: false,
            timeout_ms: 60_000,
            failures: 10,
            message_lines: 5,
        },
        baseline: None,
        started_ns: 0,
        done: Vec::new(),
    }
}

fn ended(stdout: &str, exit_code: i64) -> ToolResult {
    ToolResult {
        exec: Exec {
            stdout: stdout.to_owned(),
            exit_code,
            ..Exec::default()
        },
        stdout_file: None,
        stderr_file: None,
        op: None,
    }
}

fn statuses(header: &Record) -> Vec<(String, String)> {
    let Some(Value::List(steps)) = header.get("steps") else {
        return Vec::new();
    };
    steps
        .iter()
        .filter_map(|step| {
            let Value::Map(fields) = step else {
                return None;
            };
            Some((
                fields.get("name")?.as_str()?.to_owned(),
                fields.get("status")?.as_str()?.to_owned(),
            ))
        })
        .collect()
}

#[test]
fn a_job_that_ends_with_a_failed_step_skips_the_rest_and_stores_the_verdict() {
    let state = tempfile::tempdir().unwrap();
    let project = tempfile::tempdir().unwrap();
    let ctx = ctx(state.path());
    let spec = spec(false, project.path());
    let data = spec.envelope(0, None);
    let result = ended("src/a.rs:12:5: error[E0308]: mismatched types\n", 101);
    let header = finish_job(&ctx, &result, Some(&data)).unwrap();
    assert_eq!(header.kind, RecordKind::CheckRun);
    assert_eq!(header.get("passed").and_then(Value::as_bool), Some(false));
    assert_eq!(
        header.get("failed_step").and_then(Value::as_str),
        Some("build")
    );
    assert_eq!(
        statuses(&header),
        [
            ("build".to_owned(), "failed".to_owned()),
            ("lint".to_owned(), "skipped".to_owned())
        ]
    );
    let stored = verify_store()
        .load(&ctx, EntryKind::Check, "ck-1")
        .unwrap()
        .unwrap();
    assert_eq!(stored.header, header);
    assert_eq!(latest_check(&ctx, &spec.dir).as_deref(), Some("ck-1"));
}

#[test]
fn a_job_continues_with_the_steps_after_it_when_the_check_does_not_stop() {
    let state = tempfile::tempdir().unwrap();
    let project = tempfile::tempdir().unwrap();
    let ctx = ctx(state.path());
    let data = spec(true, project.path()).envelope(0, None);
    let header = finish_job(&ctx, &ended("", 0), Some(&data)).unwrap();
    assert_eq!(
        header.get("passed").and_then(Value::as_bool),
        Some(false),
        "the step whose program is missing did not run"
    );
    assert_eq!(
        header.get("status").and_then(Value::as_str),
        Some("incomplete")
    );
    let statuses = statuses(&header);
    assert_eq!(statuses[0].1, "passed");
    assert_eq!(statuses[1], ("lint".to_owned(), "skipped".to_owned()));
}

#[test]
fn the_finisher_of_another_command_is_left_to_its_own_finisher() {
    struct Marker;
    impl JobFinisher for Marker {
        fn finish(
            &self,
            _ctx: &ExecCtx,
            _result: &ToolResult,
            _data: Option<&serde_json::Value>,
        ) -> Result<Record> {
            Ok(Record::new(RecordKind::TestRun))
        }
    }
    let state = tempfile::tempdir().unwrap();
    let ctx = ctx(state.path());
    let finisher = check_aware(Arc::new(Marker));
    let other = serde_json::json!({"run_id": "run-1"});
    let record = finisher.finish(&ctx, &ended("", 0), Some(&other)).unwrap();
    assert_eq!(record.kind, RecordKind::TestRun);
    let broken = serde_json::json!({ "project_check": 5 });
    assert!(finisher.finish(&ctx, &ended("", 0), Some(&broken)).is_err());
}

#[test]
fn steps_before_the_resumed_one_keep_their_outcome() {
    let state = tempfile::tempdir().unwrap();
    let project = tempfile::tempdir().unwrap();
    let ctx = ctx(state.path());
    let mut spec = spec(false, project.path());
    spec.done.push(StepResult::passed("format"));
    spec.plan.steps.insert(
        0,
        command_step("format", "nurt-no-such-program-for-the-test"),
    );
    let data = spec.envelope(1, None);
    let header = finish_job(&ctx, &ended("", 0), Some(&data)).unwrap();
    let names: Vec<String> = statuses(&header)
        .into_iter()
        .map(|(name, _)| name)
        .collect();
    assert_eq!(names, ["format", "build", "lint"]);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
