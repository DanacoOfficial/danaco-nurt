// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-bind/tests/bind_call_names.rs
// Responsibility:   Binding of named arguments in the call of a defined function inside an expression.
// Dependencies:     bind_support, nurt_contracts, nurt_syntax
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Binding of named arguments in the call of a defined function inside an
//! expression: the order of the parameters, the defaults, and the errors for
//! an unknown name, a name given twice, a missing parameter and a built-in
//! function.

// Tests stop at the first unexpected value by unwrapping or panicking.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod bind_support;

use bind_support::{bound, failed};
use nurt_contracts::ast::AstDocument;
use nurt_contracts::error::ErrorCode;
use nurt_syntax::parse::{ParseOptions, Variant, parse};
use nurt_syntax::validate::validate_bound;
use serde_json::Value;

const DEFINE: &str = "define f(x: int, n: int = 1, m: int = 10): int {\n  return @x * @n + @m\n}\n";

fn tree(text: &str) -> AstDocument {
    parse(text, Variant::A, &ParseOptions::default())
        .unwrap_or_else(|error| panic!("{text}\n{error:?}"))
}

/// The calls of the function `name` in the bound tree of `text`, each as the
/// JSON array of its arguments.
fn calls_of(text: &str, name: &str) -> Vec<Vec<Value>> {
    let document = bound(&tree(text));
    validate_bound(&document).unwrap_or_else(|error| panic!("{text}\n{error:?}"));
    let mut found = Vec::new();
    collect(&serde_json::to_value(&document).unwrap(), name, &mut found);
    found
}

fn collect(value: &Value, name: &str, found: &mut Vec<Vec<Value>>) {
    match value {
        Value::Object(object) => {
            if object.get("t").and_then(Value::as_str) == Some("call")
                && object.get("fn").and_then(Value::as_str) == Some(name)
                && let Some(Value::Array(args)) = object.get("args")
            {
                found.push(args.clone());
            }
            object.values().for_each(|item| collect(item, name, found));
        }
        Value::Array(items) => items.iter().for_each(|item| collect(item, name, found)),
        _ => {}
    }
}

fn ints(args: &[Value]) -> Vec<i64> {
    args.iter()
        .map(|arg| arg["v"].as_i64().unwrap_or_else(|| panic!("{arg}")))
        .collect()
}

fn message(text: &str) -> (ErrorCode, String) {
    let error = failed(&tree(text));
    (error.code(), error.to_string())
}

#[test]
fn a_named_argument_takes_the_place_of_its_parameter() {
    let calls = calls_of(&format!("{DEFINE}evaluate f(3, n: 2)\n"), "f");
    assert_eq!(calls.len(), 1);
    assert_eq!(ints(&calls[0]), [3, 2]);
}

#[test]
fn named_arguments_may_come_in_any_order() {
    let calls = calls_of(&format!("{DEFINE}evaluate f(m: 5, x: 3, n: 2)\n"), "f");
    assert_eq!(ints(&calls[0]), [3, 2, 5]);
}

#[test]
fn a_skipped_parameter_takes_its_default() {
    let calls = calls_of(&format!("{DEFINE}evaluate f(3, m: 5)\n"), "f");
    assert_eq!(ints(&calls[0]), [3, 1, 5]);
}

#[test]
fn a_call_without_names_binds_as_before() {
    let calls = calls_of(&format!("{DEFINE}evaluate f(3, 2)\n"), "f");
    assert_eq!(ints(&calls[0]), [3, 2]);
    let calls = calls_of(&format!("{DEFINE}evaluate f(3)\n"), "f");
    assert_eq!(ints(&calls[0]), [3]);
}

#[test]
fn a_named_call_binds_in_a_condition_and_in_a_return() {
    let program = format!(
        "{DEFINE}when f(3, n: 2) == 16 {{\n  find \"/srv\"\n}}\ndefine g(x: int): int {{\n  return f(@x, n: 2)\n}}\n"
    );
    let calls = calls_of(&program, "f");
    assert_eq!(calls.len(), 2);
}

#[test]
fn an_unknown_name_lists_the_parameters() {
    let (code, text) = message(&format!("{DEFINE}evaluate f(3, k: 2)\n"));
    assert_eq!(code, ErrorCode::UnknownParam);
    assert!(text.contains("`f` has no parameter `k`"), "{text}");
}

#[test]
fn a_parameter_given_by_position_and_by_name_is_a_conflict() {
    let (code, text) = message(&format!("{DEFINE}evaluate f(3, 2, n: 4)\n"));
    assert_eq!(code, ErrorCode::ParamConflict);
    assert!(
        text.contains("the parameter `n` of `f` is given twice"),
        "{text}"
    );
}

#[test]
fn a_parameter_named_twice_is_a_conflict() {
    let (code, text) = message(&format!("{DEFINE}evaluate f(3, n: 2, n: 4)\n"));
    assert_eq!(code, ErrorCode::ParamConflict);
    assert!(
        text.contains("the parameter `n` of `f` is given twice"),
        "{text}"
    );
}

#[test]
fn a_missing_parameter_without_a_default_is_reported() {
    let (code, text) = message(&format!("{DEFINE}evaluate f(n: 2)\n"));
    assert_eq!(code, ErrorCode::MissingParam);
    assert!(text.contains("`f` needs `x: int`"), "{text}");
}

#[test]
fn too_many_arguments_are_reported() {
    let (code, _) = message(&format!("{DEFINE}evaluate f(1, 2, 3, 4)\n"));
    assert_eq!(code, ErrorCode::Arity);
}

#[test]
fn a_built_in_function_refuses_a_named_argument() {
    let (code, text) = message("evaluate lower(\"A\", n: 2)\n");
    assert_eq!(code, ErrorCode::UnknownParam);
    assert!(text.contains("takes positional arguments only"), "{text}");
}

#[test]
fn a_built_in_function_is_called_with_positional_arguments_as_before() {
    let calls = calls_of("evaluate len(\"abc\")\n", "len");
    assert_eq!(calls.len(), 1);
}
