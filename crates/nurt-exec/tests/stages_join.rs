// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-exec/tests/stages_join.rs
// Responsibility:   Behaviour of the record stage `join` on streams built in the tests.
// Dependencies:     harness, nurt_catalog, nurt_contracts, nurt_testkit
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Behaviour of the record stage `join` on streams built in the tests.

// Tests fail through unwrap, expect and panic by design.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "fixtures/stages/harness.rs"]
mod harness;

use harness::{
    ScriptedRunner, Setup, args, code, context, entry, error_of, line, read, records_of, run, value,
};
use nurt_contracts::bound::{BoundHead, BoundPipeline, BoundStage, Phase};
use nurt_contracts::error::{ErrorCode, Stage};
use nurt_contracts::kinds::EffectKind;
use nurt_contracts::stage::{ArgValue, BoundArgs, CheckCtx, StageImpl, StageInput};
use nurt_contracts::value::{Record, Value};
use nurt_exec::stages::Join;

/// Files `/p/a.rs`, `/p/b.rs` and `/p/c.rs`.
fn files() -> Vec<Record> {
    vec![
        entry("/p/a.rs", 1),
        entry("/p/b.rs", 2),
        entry("/p/c.rs", 3),
    ]
}

/// Right side as a named result: two lines of `a.rs`, one of `c.rs` and one
/// of a file that is not in `files`.
fn right_side() -> Value {
    Value::List(
        [
            line("/p/a.rs", 1, "first"),
            line("/p/c.rs", 7, "third"),
            line("/p/a.rs", 2, "second"),
            line("/p/z.rs", 1, "other"),
        ]
        .into_iter()
        .map(Value::Record)
        .collect(),
    )
}

/// Arguments of `join` on `path` with the given right side and extra
/// parameters.
fn join_args(right: ArgValue, extra: &[(&str, ArgValue)]) -> BoundArgs {
    let mut values = vec![("right", right), ("on", value("path"))];
    values.extend(extra.iter().cloned());
    args("join", &values)
}

fn paths(records: &[Record]) -> Vec<&str> {
    records
        .iter()
        .map(|record| record.get("path").and_then(Value::as_str).unwrap())
        .collect()
}

fn matches<'a>(record: &'a Record, field: &str) -> &'a [Value] {
    record.get(field).and_then(Value::as_list).unwrap()
}

#[test]
fn inner_join_keeps_matched_records_with_all_their_matches_in_input_order() {
    let args = join_args(value(right_side()), &[]);
    let joined = records_of(&Join, &args, files());
    assert_eq!(paths(&joined), ["/p/a.rs", "/p/c.rs"]);
    assert_eq!(matches(&joined[0], "right").len(), 2);
    assert_eq!(matches(&joined[1], "right").len(), 1);
    let Value::Record(second) = &matches(&joined[0], "right")[1] else {
        panic!("a matched record is expected");
    };
    assert_eq!(second.get("text"), Some(&Value::from("second")));
}

#[test]
fn left_join_keeps_unmatched_records_with_an_empty_list() {
    let args = join_args(
        value(right_side()),
        &[("kind", value("left")), ("into", value("lines"))],
    );
    let joined = records_of(&Join, &args, files());
    assert_eq!(paths(&joined), ["/p/a.rs", "/p/b.rs", "/p/c.rs"]);
    assert!(matches(&joined[1], "lines").is_empty());
    assert!(joined[1].get("right").is_none());
}

#[test]
fn right_on_names_the_key_of_the_right_side() {
    let named = Value::List(vec![Value::Record(
        Record::new(nurt_contracts::value::RecordKind::Row)
            .with("file", Value::Path("/p/b.rs".to_owned()))
            .with("owner", Value::from("ada")),
    )]);
    let args = join_args(value(named), &[("right_on", value("file"))]);
    let joined = records_of(&Join, &args, files());
    assert_eq!(paths(&joined), ["/p/b.rs"]);
    assert_eq!(matches(&joined[0], "right").len(), 1);
}

#[test]
fn a_null_key_matches_nothing() {
    let missing = Record::new(nurt_contracts::value::RecordKind::Row).with("path", Value::Null);
    let right = Value::List(vec![Value::Record(missing.clone())]);
    let args = join_args(value(right), &[("kind", value("left"))]);
    let joined = records_of(&Join, &args, vec![missing]);
    assert_eq!(joined.len(), 1);
    assert!(matches(&joined[0], "right").is_empty());
}

#[test]
fn the_right_side_can_be_a_pipeline() {
    let runner = ScriptedRunner::new(Ok(vec![line("/p/b.rs", 1, "only")]));
    let ctx = context(Setup {
        step: Some(Stage::Read),
        runner: Some(runner.clone()),
        ..Setup::default()
    });
    let args = join_args(pipeline(EffectKind::Read), &[]);
    let joined = run(&Join, &args, files(), &ctx).unwrap().records();
    assert_eq!(paths(&joined), ["/p/b.rs"]);
    assert_eq!(runner.calls(), 1);
}

#[test]
fn unknown_key_fields_are_reported_for_both_sides() {
    let left = args(
        "join",
        &[("right", value(right_side())), ("on", value("nope"))],
    );
    assert_eq!(
        code(&error_of(&Join, &left, files())),
        ErrorCode::UnknownField
    );
    let right = join_args(value(right_side()), &[("right_on", value("nope"))]);
    assert_eq!(
        code(&error_of(&Join, &right, files())),
        ErrorCode::UnknownField
    );
}

#[test]
fn an_existing_field_cannot_hold_the_matches() {
    let args = join_args(value(right_side()), &[("into", value("size"))]);
    let error = error_of(&Join, &args, files());
    assert_eq!(code(&error), ErrorCode::InvalidValue);
    assert_eq!(error.details["problem"], "field_exists");
}

#[test]
fn a_right_side_beyond_the_record_limit_fails() {
    let args = join_args(pipeline(EffectKind::Read), &[("kind", value("left"))]);
    let runner = ScriptedRunner::new(Ok(vec![
        line("/p/a.rs", 1, "1"),
        line("/p/a.rs", 2, "2"),
        line("/p/a.rs", 3, "3"),
        line("/p/a.rs", 4, "4"),
    ]));
    let limited = context(Setup {
        step: Some(Stage::Read),
        max_records: Some(3),
        runner: Some(runner),
    });
    let error = run(&Join, &args, files(), &limited).expect_err("the right side is too large");
    assert_eq!(code(&error), ErrorCode::Limit);
}

#[test]
fn the_static_check_requires_a_key_a_known_kind_and_a_read_only_pipeline() {
    let host = nurt_testkit::host::TestHost::native();
    let config = nurt_contracts::config::Config::default();
    let registry = nurt_catalog::Registry::load_embedded().unwrap();
    let spec = registry.command("join").unwrap();
    let check = CheckCtx::new(spec, &host, &config);
    let missing = args("join", &[("right", value(right_side()))]);
    assert_eq!(
        code(&Join.check(&missing, &check).unwrap_err()),
        ErrorCode::MissingParam
    );
    let kind = join_args(value(right_side()), &[("kind", value("outer"))]);
    assert_eq!(
        code(&Join.check(&kind, &check).unwrap_err()),
        ErrorCode::InvalidValue
    );
    let changing = join_args(pipeline(EffectKind::Local), &[]);
    assert_eq!(
        code(&Join.check(&changing, &check).unwrap_err()),
        ErrorCode::Arg
    );
    let reading = join_args(pipeline(EffectKind::Read), &[]);
    assert!(Join.check(&reading, &check).is_ok());
}

#[test]
fn the_output_stays_lazy_on_the_input_side() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let pulled = AtomicUsize::new(0);
    let ctx = harness::ctx(Stage::Read);
    let args = join_args(value(right_side()), &[("kind", value("left"))]);
    let input = StageInput::records(harness::counted(files(), &pulled));
    let output = Join.as_read().unwrap().execute(&args, input, &ctx).unwrap();
    assert_eq!(pulled.load(Ordering::SeqCst), 0);
    assert_eq!(read(output).unwrap().records().len(), 3);
}

/// A pipeline of one stage with the given effect.
fn pipeline(effect: EffectKind) -> ArgValue {
    ArgValue::Pipeline(BoundPipeline {
        head: BoundHead::Stage(BoundStage {
            name: "lines".to_owned(),
            effect,
            phase: Phase::Source,
            waits: false,
            args: Vec::new(),
            span: None,
        }),
        stages: Vec::new(),
        span: None,
    })
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
