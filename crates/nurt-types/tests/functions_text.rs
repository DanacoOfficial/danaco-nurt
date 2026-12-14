// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-types/tests/functions_text.rs
// Responsibility:   Text functions: slices, prefixes and suffixes, splitting, joining, padding, searching, defaults, `to_text` and `format`.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Text functions: slices, prefixes and suffixes, splitting, joining,
//! padding, searching, defaults, `to_text` and `format`.

// A failed unwrap, expectation or panic is how a test reports a failure.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use nurt_contracts::bound::BoundExpr;
use nurt_contracts::error::{Error, ErrorCode};
use nurt_contracts::value::{Instant, Record, RecordKind, Value};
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

fn regex(pattern: &str) -> BoundExpr {
    BoundExpr::Regex {
        v: pattern.to_owned(),
        flags: String::new(),
    }
}

fn glob(pattern: &str) -> BoundExpr {
    call("glob", vec![text(pattern)])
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

fn texts(items: &[&str]) -> Value {
    Value::List(items.iter().map(|item| Value::from(*item)).collect())
}

#[test]
fn substring_counts_characters_and_accepts_negative_positions() {
    let cases = [
        (vec![text("hello"), int(1), int(3)], "ell"),
        (vec![text("hello"), int(1)], "ello"),
        (vec![text("hello"), int(-3)], "llo"),
        (vec![text("hello"), int(0), int(-1)], "hell"),
        (vec![text("hello"), int(10)], ""),
        (vec![text("h\u{e9}llo"), int(1), int(2)], "\u{e9}l"),
    ];
    for (args, expected) in cases {
        assert_eq!(value("substring", args), Value::from(expected));
    }
    assert_eq!(
        value("substring", vec![BoundExpr::Null, int(1)]),
        Value::Null
    );
    assert_eq!(
        failure("substring", vec![text("a"), text("b")]).code,
        ErrorCode::Type
    );
}

#[test]
fn a_text_prefix_and_suffix_is_removed_once() {
    assert_eq!(
        value("strip_prefix", vec![text("/a/b/c"), text("/a")]),
        Value::from("/b/c")
    );
    assert_eq!(
        value("strip_suffix", vec![text("file.txt"), text(".txt")]),
        Value::from("file")
    );
    assert_eq!(
        value("strip_prefix", vec![text("abc"), text("x")]),
        Value::from("abc")
    );
}

#[test]
fn a_glob_removes_the_shortest_or_the_longest_match() {
    let path = || text("a/b/c");
    assert_eq!(
        value("strip_prefix", vec![path(), glob("*/")]),
        Value::from("b/c")
    );
    assert_eq!(
        value(
            "strip_prefix",
            vec![path(), glob("*/"), BoundExpr::Bool { v: true }]
        ),
        Value::from("c")
    );
    let archive = || text("file.tar.gz");
    assert_eq!(
        value("strip_suffix", vec![archive(), glob(".*")]),
        Value::from("file.tar")
    );
    assert_eq!(
        value(
            "strip_suffix",
            vec![archive(), glob(".*"), BoundExpr::Bool { v: true }]
        ),
        Value::from("file")
    );
    assert_eq!(
        value("strip_prefix", vec![text("abc"), glob("?")]),
        Value::from("bc")
    );
    assert_eq!(
        value("strip_prefix", vec![text("b1"), glob("[abc]")]),
        Value::from("1")
    );
    assert_eq!(
        failure("strip_prefix", vec![text("a"), glob("[")]).code,
        ErrorCode::InvalidValue
    );
}

#[test]
fn a_regular_expression_removes_a_match_of_the_whole_part() {
    let name = || text("img_001.png");
    assert_eq!(
        value("strip_suffix", vec![name(), regex("[0-9]+\\.png")]),
        Value::from("img_00")
    );
    assert_eq!(
        value(
            "strip_suffix",
            vec![name(), regex("[0-9]+\\.png"), BoundExpr::Bool { v: true }]
        ),
        Value::from("img_")
    );
    assert_eq!(
        value("strip_prefix", vec![name(), regex("[a-z]+_")]),
        Value::from("001.png")
    );
}

#[test]
fn a_regular_expression_replaces_every_match_with_groups() {
    assert_eq!(
        value(
            "regex_replace",
            vec![text("a1b22"), regex("[0-9]+"), text("#")]
        ),
        Value::from("a#b#")
    );
    assert_eq!(
        value(
            "regex_replace",
            vec![
                text("2026-12-03"),
                text("(\\d+)-(\\d+)-(\\d+)"),
                text("$3/$2/$1")
            ]
        ),
        Value::from("03/12/2026")
    );
    assert_eq!(
        value("regex_escape", vec![text("a.b*c")]),
        Value::from("a\\.b\\*c")
    );
    assert_eq!(
        failure("regex_replace", vec![text("a"), text("("), text("b")]).code,
        ErrorCode::Regex
    );
}

#[test]
fn the_first_occurrence_is_replaced() {
    assert_eq!(
        value("replace_first", vec![text("a-b-c"), text("-"), text("+")]),
        Value::from("a+b-c")
    );
    assert_eq!(
        failure("replace_first", vec![text("a"), text(""), text("b")]).code,
        ErrorCode::InvalidValue
    );
}

#[test]
fn split_cuts_at_white_space_a_text_or_a_regular_expression() {
    assert_eq!(
        value("split", vec![text("a b  c")]),
        texts(&["a", "b", "c"])
    );
    assert_eq!(
        value("split", vec![text("a,b,c"), text(",")]),
        texts(&["a", "b", "c"])
    );
    assert_eq!(
        value("split", vec![text("a,b,c"), text(","), int(2)]),
        texts(&["a", "b,c"])
    );
    assert_eq!(
        value("split", vec![text("abc"), text("")]),
        texts(&["a", "b", "c"])
    );
    assert_eq!(
        value("split", vec![text("abcd"), text(""), int(2)]),
        texts(&["a", "bcd"])
    );
    assert_eq!(
        value("split", vec![text("a1b22c"), regex("[0-9]+")]),
        texts(&["a", "b", "c"])
    );
    assert_eq!(value("split", vec![BoundExpr::Null]), Value::Null);
    assert_eq!(
        failure("split", vec![text("a"), text(","), int(0)]).code,
        ErrorCode::InvalidValue
    );
}

#[test]
fn join_writes_the_items_as_text() {
    assert_eq!(
        value("join", vec![list(vec![text("a"), text("b")]), text("-")]),
        Value::from("a-b")
    );
    assert_eq!(
        value("join", vec![list(vec![int(1), int(2), number(2.5)])]),
        Value::from("122.5")
    );
    assert_eq!(
        value(
            "join",
            vec![list(vec![text("a"), BoundExpr::Null, text("b")]), text(",")]
        ),
        Value::from("a,,b")
    );
    assert_eq!(failure("join", vec![text("a")]).code, ErrorCode::Type);
}

#[test]
fn padding_widens_a_text_or_a_number() {
    assert_eq!(
        value("pad_left", vec![text("5"), int(3), text("0")]),
        Value::from("005")
    );
    assert_eq!(
        value("pad_right", vec![text("ab"), int(4), text(".")]),
        Value::from("ab..")
    );
    assert_eq!(value("pad_left", vec![int(7), int(3)]), Value::from("  7"));
    assert_eq!(
        value("pad_left", vec![text("abcd"), int(2)]),
        Value::from("abcd")
    );
    assert_eq!(
        failure("pad_left", vec![text("a"), int(3), text("ab")]).code,
        ErrorCode::InvalidValue
    );
}

#[test]
fn repeat_text_repeats_within_a_limit() {
    assert_eq!(
        value("repeat_text", vec![text("ab"), int(3)]),
        Value::from("ababab")
    );
    assert_eq!(
        value("repeat_text", vec![text("ab"), int(0)]),
        Value::from("")
    );
    assert_eq!(
        failure("repeat_text", vec![text("a"), int(-1)]).code,
        ErrorCode::InvalidValue
    );
    assert_eq!(
        failure("repeat_text", vec![text("abc"), int(1_000_000)]).code,
        ErrorCode::InvalidValue
    );
}

#[test]
fn index_of_gives_a_position_or_minus_one() {
    assert_eq!(
        value("index_of", vec![text("hello"), text("ll")]),
        Value::Int(2)
    );
    assert_eq!(
        value("index_of", vec![text("h\u{e9}llo"), text("l")]),
        Value::Int(2)
    );
    assert_eq!(
        value("index_of", vec![text("abc"), text("x")]),
        Value::Int(-1)
    );
    assert_eq!(
        value(
            "index_of",
            vec![list(vec![text("a"), text("b")]), text("b")]
        ),
        Value::Int(1)
    );
}

#[test]
fn the_first_letter_changes_its_case() {
    assert_eq!(
        value("upper_first", vec![text("hello")]),
        Value::from("Hello")
    );
    assert_eq!(
        value("lower_first", vec![text("Hello")]),
        Value::from("hello")
    );
    assert_eq!(value("upper_first", vec![text("")]), Value::from(""));
}

#[test]
fn default_replaces_a_blank_value_and_require_rejects_it() {
    assert_eq!(
        value("default", vec![BoundExpr::Null, text("x")]),
        Value::from("x")
    );
    assert_eq!(
        value("default", vec![text(""), text("x")]),
        Value::from("x")
    );
    assert_eq!(
        value("default", vec![text("v"), text("x")]),
        Value::from("v")
    );
    assert_eq!(
        value("require", vec![text("a"), text("needs a value")]),
        Value::from("a")
    );
    let error = failure("require", vec![BoundExpr::Null, text("needs a value")]);
    assert_eq!(error.code, ErrorCode::InvalidValue);
    assert_eq!(error.problem.as_deref(), Some("required_value"));
    assert!(error.message.contains("needs a value"));
}

#[test]
fn to_text_writes_a_single_value() {
    assert_eq!(value("to_text", vec![int(5)]), Value::from("5"));
    assert_eq!(value("to_text", vec![number(1.5)]), Value::from("1.5"));
    assert_eq!(
        value("to_text", vec![BoundExpr::Bool { v: true }]),
        Value::from("true")
    );
    assert_eq!(value("to_text", vec![BoundExpr::Null]), Value::Null);
    assert_eq!(
        failure("to_text", vec![list(vec![int(1), int(2)])]).code,
        ErrorCode::Type
    );
}

#[test]
fn format_fills_placeholders_in_order_or_by_number() {
    assert_eq!(
        value("format", vec![text("{}/{}"), text("a"), text("b")]),
        Value::from("a/b")
    );
    assert_eq!(
        value("format", vec![text("{1}{0}"), text("a"), text("b")]),
        Value::from("ba")
    );
    assert_eq!(value("format", vec![text("{{}}")]), Value::from("{}"));
    assert_eq!(
        value("format", vec![text("{}"), BoundExpr::Null]),
        Value::from("")
    );
}

#[test]
fn format_lays_out_numbers_and_texts() {
    let cases = [
        ("{:05}", int(42), "00042"),
        ("{:05}", int(-42), "-0042"),
        ("{:>6}", text("ab"), "    ab"),
        ("{:<4}|", text("ab"), "ab  |"),
        ("{:*^7}", text("ab"), "**ab***"),
        ("{:.2}", number(2.34567), "2.35"),
        ("{:6.2}", number(2.34567), "  2.35"),
        ("{:x}", int(255), "ff"),
        ("{:X}", int(255), "FF"),
        ("{:08b}", int(5), "00000101"),
        ("{:o}", int(8), "10"),
        ("{:.3}", text("abcdef"), "abc"),
    ];
    for (template, argument, expected) in cases {
        assert_eq!(
            value("format", vec![text(template), argument]),
            Value::from(expected),
            "{template}"
        );
    }
}

#[test]
fn format_reports_a_bad_template() {
    for template in ["{", "}", "{:q}", "{x}"] {
        assert_eq!(
            failure("format", vec![text(template), int(1)]).code,
            ErrorCode::InvalidValue,
            "{template}"
        );
    }
    assert_eq!(
        failure("format", vec![text("{}")]).code,
        ErrorCode::InvalidValue
    );
    assert_eq!(
        failure("format", vec![text("{:x}"), text("a")]).code,
        ErrorCode::Type
    );
    assert_eq!(
        failure("format", vec![text("{}"), list(vec![int(1), int(2)])]).code,
        ErrorCode::Type
    );
}

#[test]
fn a_record_that_holds_one_value_is_that_value_in_a_function() {
    let record = Record::new(RecordKind::Value).with("value", Value::Int(7));
    let single = Value::List(vec![Value::Record(record)]);
    let env = FixedEnv::new(Instant::UNIX_EPOCH, 1).with_name("n", single);
    let reference = BoundExpr::Ref(nurt_contracts::bound::BoundRef {
        name: "n".to_owned(),
        fields: Vec::new(),
    });
    let expr = call("format", vec![text("n={}"), reference.clone()]);
    assert_eq!(
        Evaluator::new().eval(&expr, None, &env).unwrap(),
        Value::from("n=7")
    );
    let expr = call("to_text", vec![reference]);
    assert_eq!(
        Evaluator::new().eval(&expr, None, &env).unwrap(),
        Value::from("7")
    );
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
