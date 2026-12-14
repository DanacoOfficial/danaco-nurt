// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-types/tests/functions_process.rs
// Responsibility:   Functions that read facts of the running program: `pid`, `parent_pid`, `hostname`, `elapsed` and `env`.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Functions that read facts of the running program: `pid`, `parent_pid`,
//! `hostname`, `elapsed` and `env`.

// A failed unwrap, expectation or panic is how a test reports a failure.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::time::Duration;

use nurt_contracts::bound::BoundExpr;
use nurt_contracts::error::{Error, ErrorCode};
use nurt_contracts::value::{Duration as ValueDuration, Instant, Value};
use nurt_types::{Evaluator, FixedEnv, FixedFacts};

fn call(function: &str, args: Vec<BoundExpr>) -> BoundExpr {
    BoundExpr::Call {
        function: function.to_owned(),
        args,
    }
}

fn text(value: &str) -> BoundExpr {
    BoundExpr::Text {
        v: value.to_owned(),
    }
}

fn with_facts(facts: FixedFacts) -> FixedEnv {
    FixedEnv::new(Instant::UNIX_EPOCH, 1).with_facts(facts)
}

fn facts() -> FixedFacts {
    FixedFacts::new(4242, "build-1")
        .with_parent(1)
        .with_elapsed(Duration::from_millis(2_500))
        .with_variable("CI", "1")
}

fn value(function: &str, args: Vec<BoundExpr>) -> Value {
    Evaluator::new()
        .eval(&call(function, args), None, &with_facts(facts()))
        .unwrap_or_else(|error| panic!("{function}: {error}"))
}

fn failure(expr: &BoundExpr, env: &FixedEnv) -> Error {
    match Evaluator::new().eval(expr, None, env) {
        Ok(found) => panic!("gave {found:?}"),
        Err(error) => error,
    }
}

#[test]
fn the_process_functions_read_the_facts() {
    assert_eq!(value("pid", vec![]), Value::Int(4242));
    assert_eq!(value("parent_pid", vec![]), Value::Int(1));
    assert_eq!(value("hostname", vec![]), Value::Text("build-1".to_owned()));
    assert_eq!(
        value("elapsed", vec![]),
        Value::Duration(ValueDuration::from_millis(2_500))
    );
}

#[test]
fn env_gives_the_value_or_null() {
    assert_eq!(value("env", vec![text("CI")]), Value::Text("1".to_owned()));
    assert_eq!(value("env", vec![text("MISSING")]), Value::Null);
    assert_eq!(value("env", vec![BoundExpr::Null]), Value::Null);
}

#[test]
fn env_composes_with_default() {
    assert_eq!(
        value(
            "default",
            vec![call("env", vec![text("MISSING")]), text("fallback")]
        ),
        Value::Text("fallback".to_owned())
    );
}

#[test]
fn a_parent_that_the_host_does_not_tell_is_unsupported() {
    let env = with_facts(FixedFacts::new(7, "host"));
    let error = failure(&call("parent_pid", vec![]), &env);
    assert_eq!(error.code, ErrorCode::Unsupported);
}

#[test]
fn an_environment_without_facts_is_unsupported() {
    let env = FixedEnv::new(Instant::UNIX_EPOCH, 1);
    for function in ["pid", "parent_pid", "hostname", "elapsed"] {
        let error = failure(&call(function, vec![]), &env);
        assert_eq!(error.code, ErrorCode::Unsupported, "{function}");
    }
    let error = failure(&call("env", vec![text("CI")]), &env);
    assert_eq!(error.code, ErrorCode::Unsupported);
}

#[test]
fn the_arguments_are_checked() {
    let env = with_facts(facts());
    assert_eq!(
        failure(&call("pid", vec![text("x")]), &env).code,
        ErrorCode::Arity
    );
    assert_eq!(failure(&call("env", vec![]), &env).code, ErrorCode::Arity);
    assert_eq!(
        failure(&call("env", vec![BoundExpr::Int { v: 1 }]), &env).code,
        ErrorCode::Type
    );
}
