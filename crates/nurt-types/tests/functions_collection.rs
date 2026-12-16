// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-types/tests/functions_collection.rs
// Responsibility:   Functions of lists and of time: `sum`, `sort`, `reverse`, `at`, `format_time`, `time_parts` and `url_encode`.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.11, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Functions of lists and of time: `sum`, `sort`, `reverse`, `at`,
//! `format_time`, `time_parts` and `url_encode`.

// A failed unwrap, expectation or panic is how a test reports a failure.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use nurt_contracts::bound::{BoundExpr, BoundMapEntry};
use nurt_contracts::error::{Error, ErrorCode};
use nurt_contracts::value::{Instant, Value};
use nurt_types::{Evaluator, FixedEnv};

fn call(function: &str, args: Vec<BoundExpr>) -> BoundExpr {
    BoundExpr::Call {
        function: function.to_owned(),
        args,
    }
}

fn int(value: i64) -> BoundExpr {
    BoundExpr::Int { v: value }
}

fn number(value: f64) -> BoundExpr {
    BoundExpr::Num { v: value }
}

fn text(value: &str) -> BoundExpr {
    BoundExpr::Text {
        v: value.to_owned(),
    }
}

fn list(items: Vec<BoundExpr>) -> BoundExpr {
    BoundExpr::List { items }
}

fn eval(expr: &BoundExpr) -> Result<Value, Error> {
    Evaluator::new().eval(expr, None, &FixedEnv::new(Instant::UNIX_EPOCH, 1))
}

fn value(function: &str, args: Vec<BoundExpr>) -> Value {
    eval(&call(function, args)).unwrap_or_else(|error| panic!("{function}: {error}"))
}

fn failure(function: &str, args: Vec<BoundExpr>) -> Error {
    match eval(&call(function, args)) {
        Ok(found) => panic!("{function} gave {found:?}"),
        Err(error) => error,
    }
}

fn ints(values: &[i64]) -> Value {
    Value::List(values.iter().copied().map(Value::Int).collect())
}

#[test]
fn sum_adds_integers_and_numbers() {
    assert_eq!(
        value("sum", vec![list(vec![int(1), int(2), int(3)])]),
        Value::Int(6)
    );
    assert_eq!(
        value("sum", vec![list(vec![int(1), number(2.5)])]),
        Value::Number(3.5)
    );
    assert_eq!(value("sum", vec![list(vec![])]), Value::Int(0));
    assert_eq!(value("sum", vec![BoundExpr::Null]), Value::Null);
}

#[test]
fn sum_refuses_a_text_and_an_overflow() {
    assert_eq!(
        failure("sum", vec![list(vec![int(1), text("a")])]).code,
        ErrorCode::Type
    );
    assert_eq!(
        failure("sum", vec![list(vec![int(i64::MAX), int(1)])]).code,
        ErrorCode::InvalidValue
    );
}

#[test]
fn sort_orders_ascending_and_descending() {
    let items = list(vec![int(3), int(1), int(2)]);
    assert_eq!(value("sort", vec![items.clone()]), ints(&[1, 2, 3]));
    assert_eq!(
        value("sort", vec![items.clone(), text("desc")]),
        ints(&[3, 2, 1])
    );
    assert_eq!(
        value("sort", vec![list(vec![text("b"), text("a")])]),
        Value::List(vec![
            Value::Text("a".to_owned()),
            Value::Text("b".to_owned())
        ])
    );
    assert_eq!(
        failure("sort", vec![items, text("up")]).code,
        ErrorCode::InvalidValue
    );
}

#[test]
fn sort_refuses_items_of_different_families() {
    assert_eq!(
        failure("sort", vec![list(vec![int(1), text("a")])]).code,
        ErrorCode::Type
    );
}

#[test]
fn reverse_and_at_work_on_a_list() {
    let items = list(vec![int(1), int(2), int(3)]);
    assert_eq!(value("reverse", vec![items.clone()]), ints(&[3, 2, 1]));
    assert_eq!(value("at", vec![items.clone(), int(0)]), Value::Int(1));
    assert_eq!(value("at", vec![items.clone(), int(-1)]), Value::Int(3));
    assert_eq!(value("at", vec![items, int(5)]), Value::Null);
}

#[test]
fn at_with_a_text_key_reads_a_key_that_is_not_a_name() {
    let headers = BoundExpr::Map {
        entries: vec![BoundMapEntry {
            k: "content-type".to_owned(),
            v: text("application/json"),
        }],
    };
    assert_eq!(
        value("at", vec![headers.clone(), text("content-type")]),
        Value::Text("application/json".to_owned())
    );
    assert_eq!(value("at", vec![headers, text("accept")]), Value::Null);
    assert_eq!(
        value("at", vec![BoundExpr::Null, text("accept")]),
        Value::Null
    );
    assert_eq!(
        failure("at", vec![int(1), text("accept")]).code,
        ErrorCode::Type
    );
}

#[test]
fn format_time_writes_an_instant_in_a_layout_and_a_zone() {
    let epoch = text("1970-01-02T03:04:05Z");
    assert_eq!(
        value(
            "format_time",
            vec![epoch.clone(), text("%Y-%m-%d %H:%M:%S")]
        ),
        Value::Text("1970-01-02 03:04:05".to_owned())
    );
    assert_eq!(
        value(
            "format_time",
            vec![epoch, text("%H:%M"), text("Europe/Warsaw")]
        ),
        Value::Text("04:04".to_owned())
    );
    assert_eq!(
        value("format_time", vec![BoundExpr::Null, text("%Y")]),
        Value::Null
    );
}

#[test]
fn format_time_refuses_an_unknown_zone() {
    assert_eq!(
        failure(
            "format_time",
            vec![text("1970-01-02"), text("%Y"), text("Nowhere/Land")]
        )
        .code,
        ErrorCode::InvalidValue
    );
}

#[test]
fn time_parts_gives_a_map() {
    let parts = value("time_parts", vec![text("2026-12-03T10:20:30Z")]);
    let Value::Map(fields) = parts else {
        panic!("not a map: {parts:?}");
    };
    assert_eq!(fields.get("year"), Some(&Value::Int(2026)));
    assert_eq!(fields.get("month"), Some(&Value::Int(12)));
    assert_eq!(fields.get("day"), Some(&Value::Int(3)));
    assert_eq!(fields.get("hour"), Some(&Value::Int(10)));
    assert_eq!(fields.get("minute"), Some(&Value::Int(20)));
    assert_eq!(fields.get("second"), Some(&Value::Int(30)));
    assert_eq!(fields.get("weekday"), Some(&Value::Int(4)));
}

#[test]
fn url_encode_keeps_unreserved_bytes_and_encodes_the_rest() {
    assert_eq!(
        value("url_encode", vec![text("a b/c?d=é~_-.")]),
        Value::Text("a%20b%2Fc%3Fd%3D%C3%A9~_-.".to_owned())
    );
    assert_eq!(value("url_encode", vec![BoundExpr::Null]), Value::Null);
}
