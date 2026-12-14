// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-proc::stage::run::coproc::tests
// Responsibility:   Tests of a program that stays running between calls.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Tests of a program that stays running between calls. The program is the
//! mode `echo-lines` of the `proc_fixture` example. The registry of the
//! coprocesses belongs to the process, so every test uses names of its own.

use std::path::Path;
use std::sync::Arc;

use nurt_contracts::config::Config;
use nurt_contracts::envelope::RequestOptions;
use nurt_contracts::error::{ErrorCode, Result};
use nurt_contracts::stage::{ArgValue, BoundArgs, EffectStage, ExecCtx, StageData, StageInput};
use nurt_contracts::value::{self, Record, Value};

use crate::spawn::testing::{NullTx, TestClock, TestHost, fixture_path};
use crate::stage::run::RunStage;

fn text(value: &str) -> Value {
    Value::Text(value.to_owned())
}

fn context(state: &Path) -> ExecCtx {
    ExecCtx::builder(Arc::new(TestClock::new()), Arc::new(TestHost::current(&[])))
        .state_dir(state.to_path_buf())
        .config(Arc::new(Config::default()))
        .options(Arc::new(RequestOptions::default()))
        .build()
}

fn millis(value: i64) -> Value {
    Value::Duration(value::Duration::from_millis(value))
}

/// A call of the program under `name`, with a read limit of three seconds.
fn call(cwd: &Path, name: &str, extra: Vec<(&str, Value)>) -> BoundArgs {
    let command = Value::List(vec![
        text(&fixture_path().to_string_lossy()),
        text("echo-lines"),
        text("got:"),
    ]);
    let mut args = BoundArgs::new("run")
        .with("command", ArgValue::Value(command), false)
        .with(
            "cwd",
            ArgValue::Value(Value::Path(cwd.to_string_lossy().into_owned())),
            false,
        )
        .with("track_changes", ArgValue::Value(text("none")), false)
        .with("timeout", ArgValue::Value(millis(3_000)), false)
        .with("coproc", ArgValue::Value(text(name)), false);
    for (key, item) in extra {
        args.insert(key, ArgValue::Value(item), false);
    }
    args
}

fn execute(args: &BoundArgs, ctx: &ExecCtx) -> Result<Record> {
    let stage = RunStage::default();
    let plan = stage.plan(args, StageInput::none(), ctx)?;
    let mut tx = NullTx::default();
    let outcome = stage.apply(args, plan, &mut tx, ctx)?;
    let StageData::Records(stream) = outcome.output.data else {
        panic!("a coprocess returns records");
    };
    Ok(stream.map(|record| record.unwrap()).next().unwrap())
}

fn close(dir: &Path, name: &str, ctx: &ExecCtx) -> Record {
    execute(&call(dir, name, vec![("close", Value::Bool(true))]), ctx).unwrap()
}

fn lines(record: &Record) -> Vec<String> {
    let Some(Value::List(items)) = record.get("lines") else {
        panic!("the record has no lines");
    };
    items
        .iter()
        .map(|item| match item {
            Value::Text(line) => line.clone(),
            other => panic!("a line is text, not {other:?}"),
        })
        .collect()
}

#[test]
fn a_program_answers_the_lines_sent_to_it_across_calls() {
    let dir = tempfile::tempdir().unwrap();
    let state = tempfile::tempdir().unwrap();
    let ctx = context(state.path());
    let first = execute(
        &call(
            dir.path(),
            "echo-across",
            vec![
                ("send", Value::List(vec![text("a"), text("b")])),
                ("receive", Value::Int(2)),
            ],
        ),
        &ctx,
    )
    .unwrap();
    assert_eq!(lines(&first), vec!["got: a", "got: b"]);
    assert_eq!(first.get("started"), Some(&Value::Bool(true)));
    assert_eq!(first.get("sent"), Some(&Value::from(2u64)));
    assert_eq!(first.get("exited"), Some(&Value::Bool(false)));
    let second = execute(
        &call(
            dir.path(),
            "echo-across",
            vec![("send", text("c")), ("receive", Value::Int(1))],
        ),
        &ctx,
    )
    .unwrap();
    assert_eq!(lines(&second), vec!["got: c"]);
    assert_eq!(second.get("started"), Some(&Value::Bool(false)));
    assert_eq!(first.get("pid"), second.get("pid"));
    let closed = close(dir.path(), "echo-across", &ctx);
    assert_eq!(lines(&closed), vec!["bye"]);
    assert_eq!(closed.get("exited"), Some(&Value::Bool(true)));
    assert_eq!(closed.get("exit_code"), Some(&Value::Int(0)));
}

#[test]
fn a_name_that_ended_starts_a_new_program() {
    let dir = tempfile::tempdir().unwrap();
    let state = tempfile::tempdir().unwrap();
    let ctx = context(state.path());
    let first = close(dir.path(), "echo-again", &ctx);
    assert_eq!(first.get("started"), Some(&Value::Bool(true)));
    assert_eq!(first.get("exited"), Some(&Value::Bool(true)));
    let second = close(dir.path(), "echo-again", &ctx);
    assert_eq!(second.get("started"), Some(&Value::Bool(true)));
    assert_ne!(first.get("pid"), second.get("pid"));
}

#[test]
fn until_reads_up_to_the_matching_line_and_leaves_the_rest() {
    let dir = tempfile::tempdir().unwrap();
    let state = tempfile::tempdir().unwrap();
    let ctx = context(state.path());
    let pattern = Value::Regex(value::Regex::new("y$", "").unwrap());
    let first = execute(
        &call(
            dir.path(),
            "echo-until",
            vec![
                ("send", Value::List(vec![text("x"), text("y"), text("z")])),
                ("until", pattern),
            ],
        ),
        &ctx,
    )
    .unwrap();
    assert_eq!(lines(&first), vec!["got: x", "got: y"]);
    assert_eq!(first.get("matched"), Some(&Value::Bool(true)));
    let rest = execute(
        &call(dir.path(), "echo-until", vec![("receive", Value::Int(1))]),
        &ctx,
    )
    .unwrap();
    assert_eq!(lines(&rest), vec!["got: z"]);
    close(dir.path(), "echo-until", &ctx);
}

#[test]
fn a_read_that_waits_too_long_ends_with_the_lines_so_far() {
    let dir = tempfile::tempdir().unwrap();
    let state = tempfile::tempdir().unwrap();
    let ctx = context(state.path());
    let record = execute(
        &call(
            dir.path(),
            "echo-slow",
            vec![
                ("send", text("only")),
                ("receive", Value::Int(2)),
                ("timeout", millis(200)),
            ],
        ),
        &ctx,
    )
    .unwrap();
    assert_eq!(lines(&record), vec!["got: only"]);
    assert_eq!(record.get("timed_out"), Some(&Value::Bool(true)));
    close(dir.path(), "echo-slow", &ctx);
}

#[test]
fn another_command_for_a_used_name_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let state = tempfile::tempdir().unwrap();
    let ctx = context(state.path());
    execute(&call(dir.path(), "echo-other", Vec::new()), &ctx).unwrap();
    let mut other = call(dir.path(), "echo-other", Vec::new());
    other.insert(
        "command",
        ArgValue::Value(Value::List(vec![
            text(&fixture_path().to_string_lossy()),
            text("echo-lines"),
            text("different:"),
        ])),
        false,
    );
    assert_eq!(execute(&other, &ctx).unwrap_err().code(), ErrorCode::Arg);
    close(dir.path(), "echo-other", &ctx);
}

#[test]
fn receive_and_until_together_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let state = tempfile::tempdir().unwrap();
    let ctx = context(state.path());
    let args = call(
        dir.path(),
        "echo-both",
        vec![
            ("receive", Value::Int(1)),
            ("until", Value::Regex(value::Regex::new("x", "").unwrap())),
        ],
    );
    assert_eq!(
        execute(&args, &ctx).unwrap_err().code(),
        ErrorCode::InvalidValue
    );
}

#[test]
fn a_name_with_a_space_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let state = tempfile::tempdir().unwrap();
    let ctx = context(state.path());
    let args = call(dir.path(), "two words", Vec::new());
    assert_eq!(
        execute(&args, &ctx).unwrap_err().code(),
        ErrorCode::InvalidValue
    );
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
