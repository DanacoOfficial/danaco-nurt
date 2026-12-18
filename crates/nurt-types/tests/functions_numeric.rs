// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-types/tests/functions_numeric.rs
// Responsibility:   Numeric functions: remainder, power, quotient, bit operations, `choose` and the conversions to numbers.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Numeric functions: remainder, power, quotient, bit operations, `choose`
//! and the conversions to numbers.

// A failed unwrap, expectation or panic is how a test reports a failure.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use nurt_contracts::bound::BoundExpr;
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

#[test]
fn the_remainder_has_the_sign_of_the_dividend() {
    assert_eq!(value("mod", vec![int(7), int(2)]), Value::Int(1));
    assert_eq!(value("mod", vec![int(-7), int(2)]), Value::Int(-1));
    assert_eq!(value("mod", vec![int(7), int(-2)]), Value::Int(1));
    assert_eq!(value("mod", vec![number(7.5), int(2)]), Value::Number(1.5));
    assert_eq!(value("mod", vec![BoundExpr::Null, int(2)]), Value::Null);
}

#[test]
fn a_remainder_or_quotient_by_zero_is_an_error() {
    for function in ["mod", "quotient"] {
        let error = failure(function, vec![int(1), int(0)]);
        assert_eq!(error.code, ErrorCode::InvalidValue);
        assert_eq!(error.problem.as_deref(), Some("division_by_zero"));
        let error = failure(function, vec![number(1.0), number(0.0)]);
        assert_eq!(error.problem.as_deref(), Some("division_by_zero"));
    }
    let error = failure("mod", vec![int(i64::MIN), int(-1)]);
    assert_eq!(error.problem.as_deref(), Some("overflow"));
}

#[test]
fn the_power_is_an_integer_for_integer_operands() {
    assert_eq!(value("pow", vec![int(2), int(10)]), Value::Int(1024));
    assert_eq!(value("pow", vec![int(-2), int(3)]), Value::Int(-8));
    assert_eq!(value("pow", vec![int(5), int(0)]), Value::Int(1));
    assert_eq!(value("pow", vec![int(2), int(-1)]), Value::Number(0.5));
    assert_eq!(
        value("pow", vec![number(9.0), number(0.5)]),
        Value::Number(3.0)
    );
}

#[test]
fn a_power_that_does_not_fit_is_an_overflow() {
    let error = failure("pow", vec![int(2), int(63)]);
    assert_eq!(error.code, ErrorCode::InvalidValue);
    assert_eq!(error.problem.as_deref(), Some("overflow"));
    let error = failure("pow", vec![int(0), int(-1)]);
    assert_eq!(error.problem.as_deref(), Some("overflow"));
}

#[test]
fn an_integer_result_outside_the_range_of_int_is_an_overflow() {
    const MAX_INT: i64 = 9_007_199_254_740_991;
    assert_eq!(value("pow", vec![int(2), int(52)]), Value::Int(1 << 52));
    assert_eq!(
        value("to_int", vec![text("9007199254740991")]),
        Value::Int(MAX_INT)
    );
    let list = |items: Vec<BoundExpr>| BoundExpr::List { items };
    let cases = [
        ("pow", vec![int(2), int(53)]),
        ("pow", vec![int(3), int(35)]),
        ("shift_left", vec![int(1), int(60)]),
        ("to_int", vec![text("9007199254740992")]),
        ("to_int", vec![number(1e17)]),
        ("quotient", vec![number(1e17), int(1)]),
        ("bit_not", vec![int(MAX_INT)]),
        ("round", vec![number(1e17)]),
        ("sum", vec![list(vec![int(MAX_INT), int(1)])]),
    ];
    for (function, args) in cases {
        let error = failure(function, args);
        assert_eq!(error.code, ErrorCode::InvalidValue, "{function}");
        assert_eq!(error.problem.as_deref(), Some("overflow"), "{function}");
    }
}

#[test]
fn the_quotient_truncates_towards_zero() {
    assert_eq!(value("quotient", vec![int(7), int(2)]), Value::Int(3));
    assert_eq!(value("quotient", vec![int(-7), int(2)]), Value::Int(-3));
    assert_eq!(value("quotient", vec![number(7.9), int(2)]), Value::Int(3));
    assert_eq!(
        value("quotient", vec![int(1), BoundExpr::Null]),
        Value::Null
    );
}

#[test]
fn bit_operations_work_on_integers() {
    assert_eq!(value("bit_and", vec![int(6), int(3)]), Value::Int(2));
    assert_eq!(value("bit_or", vec![int(6), int(3)]), Value::Int(7));
    assert_eq!(value("bit_xor", vec![int(6), int(3)]), Value::Int(5));
    assert_eq!(value("bit_not", vec![int(0)]), Value::Int(-1));
    assert_eq!(value("shift_left", vec![int(1), int(4)]), Value::Int(16));
    assert_eq!(value("shift_right", vec![int(-16), int(2)]), Value::Int(-4));
    assert_eq!(value("bit_and", vec![BoundExpr::Null, int(1)]), Value::Null);
}

#[test]
fn bit_operations_reject_other_types_and_bad_counts() {
    assert_eq!(
        failure("bit_and", vec![text("a"), int(1)]).code,
        ErrorCode::Type
    );
    assert_eq!(
        failure("bit_or", vec![int(1), number(1.5)]).code,
        ErrorCode::Type
    );
    assert_eq!(
        failure("shift_left", vec![int(1), int(64)]).code,
        ErrorCode::InvalidValue
    );
    assert_eq!(
        failure("shift_right", vec![int(1), int(-1)]).code,
        ErrorCode::InvalidValue
    );
    let error = failure("shift_left", vec![int(1), int(63)]);
    assert_eq!(error.problem.as_deref(), Some("overflow"));
}

#[test]
fn choose_picks_by_a_bool_and_treats_null_as_false() {
    let truth = BoundExpr::Bool { v: true };
    let falsehood = BoundExpr::Bool { v: false };
    assert_eq!(
        value("choose", vec![truth, text("yes"), text("no")]),
        Value::from("yes")
    );
    assert_eq!(
        value("choose", vec![falsehood, text("yes"), text("no")]),
        Value::from("no")
    );
    assert_eq!(
        value("choose", vec![BoundExpr::Null, text("yes"), text("no")]),
        Value::from("no")
    );
    assert_eq!(
        failure("choose", vec![text("x"), int(1), int(2)]).code,
        ErrorCode::Type
    );
    assert_eq!(
        failure("choose", vec![int(1), int(2)]).code,
        ErrorCode::Arity
    );
}

#[test]
fn to_int_reads_texts_numbers_and_bools() {
    assert_eq!(value("to_int", vec![text("42")]), Value::Int(42));
    assert_eq!(value("to_int", vec![text(" -7 ")]), Value::Int(-7));
    assert_eq!(value("to_int", vec![text("ff"), int(16)]), Value::Int(255));
    assert_eq!(value("to_int", vec![number(3.9)]), Value::Int(3));
    assert_eq!(value("to_int", vec![number(-3.9)]), Value::Int(-3));
    assert_eq!(
        value("to_int", vec![BoundExpr::Bool { v: true }]),
        Value::Int(1)
    );
    assert_eq!(value("to_int", vec![BoundExpr::Null]), Value::Null);
    assert_eq!(
        failure("to_int", vec![text("abc")]).code,
        ErrorCode::InvalidValue
    );
    assert_eq!(
        failure("to_int", vec![text("1"), int(1)]).code,
        ErrorCode::InvalidValue
    );
}

#[test]
fn to_number_reads_texts_and_integers() {
    assert_eq!(value("to_number", vec![text("2.5")]), Value::Number(2.5));
    assert_eq!(value("to_number", vec![int(3)]), Value::Number(3.0));
    assert_eq!(
        failure("to_number", vec![text("x")]).code,
        ErrorCode::InvalidValue
    );
    assert_eq!(
        failure("to_number", vec![text("inf")]).code,
        ErrorCode::InvalidValue
    );
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
