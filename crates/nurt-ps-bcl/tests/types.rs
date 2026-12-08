// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-bcl::tests::types
// Responsibility:   Behaviour of the emulated types against the documented results of .NET.
// Dependencies:     nurt-ps-bcl, nurt-ps-runtime
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Behaviour tests of the emulated types. Each row names the call, gives
//! the arguments and the text the call yields in PowerShell 7.5.
//!
//! Script blocks cannot be invoked by the stand-in context, so members that
//! take a delegate are not covered here.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    dead_code,
    unreachable_pub,
    missing_docs,
    reason = "the tests assert on results and share a context module with the unit tests"
)]
#![allow(
    unused_imports,
    clippy::cognitive_complexity,
    clippy::result_large_err,
    clippy::large_enum_variant,
    clippy::approx_constant,
    reason = "the tests of the PowerShell crates share fixtures and compare the full error record"
)]

#[path = "../src/testing.rs"]
mod testing;

use nurt_ps_runtime::context::CallContext as _;
use nurt_ps_runtime::error::RuntimeError;
use nurt_ps_runtime::instance::NetInstance;
use nurt_ps_runtime::value::{EnumValue, PsReference, Value, ValueCell, new_cell};
use rust_decimal::Decimal;
use testing::TestContext;

fn ctx() -> TestContext {
    TestContext::new(nurt_ps_bcl::provider())
}

/// The line terminator of the platform, `Environment.NewLine`.
const NL: &str = if cfg!(windows) { "\r\n" } else { "\n" };

fn s(text: &str) -> Value {
    Value::string(text)
}

fn i(n: i32) -> Value {
    Value::Int32(n)
}

fn l(n: i64) -> Value {
    Value::Int64(n)
}

fn d(n: f64) -> Value {
    Value::Double(n)
}

fn b(v: bool) -> Value {
    Value::Bool(v)
}

fn ch(c: char) -> Value {
    Value::Char(c as u16)
}

fn bytes(items: &[u8]) -> Value {
    Value::array(items.iter().map(|x| Value::Byte(*x)).collect())
}

fn arr(items: Vec<Value>) -> Value {
    Value::array(items)
}

fn ints(items: &[i32]) -> Value {
    Value::array(items.iter().map(|x| Value::Int32(*x)).collect())
}

fn out() -> (Value, ValueCell) {
    let cell = new_cell(Value::Null);
    (Value::Reference(PsReference { cell: cell.clone() }), cell)
}

fn show(c: &mut TestContext, value: &Value) -> String {
    match value {
        Value::Null | Value::AutomationNull => "$null".to_owned(),
        Value::Array(a) => {
            let items = a.to_vec();
            let parts: Vec<String> = items.iter().map(|x| show(c, x)).collect();
            format!("[{}]", parts.join(","))
        }
        Value::Instance(instance) => match instance.enumerate(c) {
            Some(items) => {
                let parts: Vec<String> = items.iter().map(|x| show(c, x)).collect();
                format!("[{}]", parts.join(","))
            }
            None => c.text(value),
        },
        other => c.text(other),
    }
}

fn check(
    c: &mut TestContext,
    label: &str,
    result: Result<Value, RuntimeError>,
    expected: &str,
) -> bool {
    match result {
        Ok(value) => {
            let actual = show(c, &value);
            assert_eq!(actual, expected, "{label}");
        }
        Err(e) => panic!(
            "{label}: unexpected error {}: {}",
            e.exception_type, e.message
        ),
    }
    true
}

fn check_err(label: &str, result: Result<Value, RuntimeError>, exception: &str) -> bool {
    match result {
        Ok(_) => panic!("{label}: expected {exception}"),
        Err(e) => assert!(
            e.exception_type.contains(exception),
            "{label}: expected {exception}, got {} ({})",
            e.exception_type,
            e.message
        ),
    }
    true
}

macro_rules! assert_value {
    ($c:expr, $label:expr, $actual:expr, $expected:expr) => {{
        let result = $actual;
        assert!(check(&mut $c, $label, result, $expected));
    }};
}

macro_rules! assert_error {
    ($label:expr, $actual:expr, $exception:expr) => {{
        let result = $actual;
        assert!(check_err($label, result, $exception));
    }};
}

fn must(result: Result<Value, RuntimeError>) -> Value {
    match result {
        Ok(v) => v,
        Err(e) => panic!("unexpected error {}: {}", e.exception_type, e.message),
    }
}

fn en(c: &mut TestContext, ty: &str, name: &str) -> Value {
    must(c.static_get(ty, name))
}

fn idx(c: &mut TestContext, target: &Value, index: Value) -> Result<Value, RuntimeError> {
    match target {
        Value::Instance(instance) => match instance.index_get(&index, c)? {
            Some(v) => Ok(v),
            None => Err(RuntimeError::runtime("no indexer")),
        },
        _ => Err(RuntimeError::runtime("not an object")),
    }
}

fn set_idx(
    c: &mut TestContext,
    target: &Value,
    index: Value,
    value: Value,
) -> Result<Value, RuntimeError> {
    match target {
        Value::Instance(instance) => {
            instance.index_set(&index, value, c)?;
            Ok(Value::AutomationNull)
        }
        _ => Err(RuntimeError::runtime("not an object")),
    }
}

fn date(c: &mut TestContext, y: i32, m: i32, day: i32, h: i32, mi: i32, sec: i32) -> Value {
    must(c.new_object(
        "System.DateTime",
        &[i(y), i(m), i(day), i(h), i(mi), i(sec)],
    ))
}

fn invariant(c: &mut TestContext) -> Value {
    en(c, "System.Globalization.CultureInfo", "InvariantCulture")
}

fn polish(c: &mut TestContext) -> Value {
    must(c.new_object("System.Globalization.CultureInfo", &[s("pl-PL")]))
}

fn utf8(c: &mut TestContext) -> Value {
    en(c, "System.Text.Encoding", "UTF8")
}

#[test]
fn string_instance_members() {
    let mut c = ctx();
    let hello = s("Hello");
    assert_value!(c, "Length", c.prop(&hello, "Length"), "5");
    assert_value!(
        c,
        "Substring(1)",
        c.call(&hello, "Substring", &[i(1)]),
        "ello"
    );
    assert_value!(
        c,
        "Substring(1,3)",
        c.call(&hello, "Substring", &[i(1), i(3)]),
        "ell"
    );
    assert_value!(c, "Substring(5)", c.call(&hello, "Substring", &[i(5)]), "");
    assert_error!(
        "Substring(6)",
        c.call(&hello, "Substring", &[i(6)]),
        "ArgumentOutOfRangeException"
    );
    assert_error!(
        "Substring(2,10)",
        c.call(&hello, "Substring", &[i(2), i(10)]),
        "ArgumentOutOfRangeException"
    );
    assert_value!(
        c,
        "IndexOf string",
        c.call(&hello, "IndexOf", &[s("l")]),
        "2"
    );
    assert_value!(
        c,
        "IndexOf char",
        c.call(&hello, "IndexOf", &[ch('l')]),
        "2"
    );
    assert_value!(
        c,
        "IndexOf missing",
        c.call(&hello, "IndexOf", &[s("z")]),
        "-1"
    );
    assert_value!(
        c,
        "IndexOf from",
        c.call(&hello, "IndexOf", &[s("l"), i(3)]),
        "3"
    );
    let ignore = en(&mut c, "System.StringComparison", "OrdinalIgnoreCase");
    assert_value!(
        c,
        "IndexOf ignore case",
        c.call(&hello, "IndexOf", &[s("L"), ignore.clone()]),
        "2"
    );
    assert_value!(
        c,
        "LastIndexOf",
        c.call(&hello, "LastIndexOf", &[s("l")]),
        "3"
    );
    assert_value!(
        c,
        "IndexOfAny",
        c.call(&hello, "IndexOfAny", &[arr(vec![ch('x'), ch('e')])]),
        "1"
    );
    assert_value!(
        c,
        "Replace strings",
        c.call(&hello, "Replace", &[s("l"), s("L")]),
        "HeLLo"
    );
    assert_value!(
        c,
        "Replace chars",
        c.call(&hello, "Replace", &[ch('l'), ch('x')]),
        "Hexxo"
    );
    assert_value!(
        c,
        "Replace ignore case",
        c.call(&hello, "Replace", &[s("L"), s("x"), ignore.clone()]),
        "Hexxo"
    );
    assert_error!(
        "Replace empty",
        c.call(&hello, "Replace", &[s(""), s("x")]),
        "ArgumentException"
    );
    let csv = s("a,b,c");
    assert_value!(
        c,
        "Split char",
        c.call(&csv, "Split", &[ch(',')]),
        "[a,b,c]"
    );
    assert_value!(
        c,
        "Split string",
        c.call(&s("a, b"), "Split", &[s(", ")]),
        "[a,b]"
    );
    assert_value!(
        c,
        "Split whitespace",
        c.call(&s("a b  c"), "Split", &[]),
        "[a,b,,c]"
    );
    let remove_empty = en(&mut c, "System.StringSplitOptions", "RemoveEmptyEntries");
    assert_value!(
        c,
        "Split remove empty",
        c.call(&s("a,,b"), "Split", &[ch(','), remove_empty]),
        "[a,b]"
    );
    assert_value!(
        c,
        "Split count",
        c.call(&s("a;b;c"), "Split", &[ch(';'), i(2)]),
        "[a,b;c]"
    );
    assert_value!(
        c,
        "Split many",
        c.call(&s("a,b;c"), "Split", &[arr(vec![ch(','), ch(';')])]),
        "[a,b,c]"
    );
    let trim_entries = en(&mut c, "System.StringSplitOptions", "TrimEntries");
    assert_value!(
        c,
        "Split trim",
        c.call(&s("a , b"), "Split", &[ch(','), trim_entries]),
        "[a,b]"
    );
    let padded = s("  x  ");
    assert_value!(c, "Trim", c.call(&padded, "Trim", &[]), "x");
    assert_value!(c, "TrimStart", c.call(&padded, "TrimStart", &[]), "x  ");
    assert_value!(c, "TrimEnd", c.call(&padded, "TrimEnd", &[]), "  x");
    assert_value!(c, "Trim char", c.call(&s("xxaxx"), "Trim", &[ch('x')]), "a");
    assert_value!(
        c,
        "Trim chars",
        c.call(&s("xyaxy"), "Trim", &[arr(vec![ch('x'), ch('y')])]),
        "a"
    );
    assert_value!(c, "PadLeft", c.call(&s("ab"), "PadLeft", &[i(5)]), "   ab");
    assert_value!(
        c,
        "PadLeft char",
        c.call(&s("ab"), "PadLeft", &[i(5), ch('0')]),
        "000ab"
    );
    assert_value!(
        c,
        "PadRight char",
        c.call(&s("ab"), "PadRight", &[i(5), ch('.')]),
        "ab..."
    );
    assert_value!(
        c,
        "PadLeft short",
        c.call(&s("ab"), "PadLeft", &[i(1)]),
        "ab"
    );
    assert_value!(c, "ToUpper", c.call(&s("abc"), "ToUpper", &[]), "ABC");
    assert_value!(c, "ToLower", c.call(&s("ABC"), "ToLower", &[]), "abc");
    assert_value!(
        c,
        "ToUpperInvariant",
        c.call(&s("abc"), "ToUpperInvariant", &[]),
        "ABC"
    );
    assert_value!(
        c,
        "StartsWith",
        c.call(&hello, "StartsWith", &[s("He")]),
        "True"
    );
    assert_value!(
        c,
        "StartsWith case",
        c.call(&hello, "StartsWith", &[s("he")]),
        "False"
    );
    assert_value!(
        c,
        "StartsWith ignore",
        c.call(&hello, "StartsWith", &[s("he"), ignore.clone()]),
        "True"
    );
    assert_value!(
        c,
        "EndsWith",
        c.call(&hello, "EndsWith", &[s("lo")]),
        "True"
    );
    assert_value!(
        c,
        "Contains",
        c.call(&hello, "Contains", &[s("ell")]),
        "True"
    );
    assert_value!(
        c,
        "Contains case",
        c.call(&hello, "Contains", &[s("ELL")]),
        "False"
    );
    assert_value!(
        c,
        "Contains ignore",
        c.call(&hello, "Contains", &[s("ELL"), ignore]),
        "True"
    );
    assert_value!(
        c,
        "Contains char",
        c.call(&hello, "Contains", &[ch('e')]),
        "True"
    );
    assert_value!(
        c,
        "Insert",
        c.call(&s("abcd"), "Insert", &[i(2), s("X")]),
        "abXcd"
    );
    assert_value!(
        c,
        "Remove(1,2)",
        c.call(&s("abcd"), "Remove", &[i(1), i(2)]),
        "ad"
    );
    assert_value!(c, "Remove(2)", c.call(&s("abcd"), "Remove", &[i(2)]), "ab");
    assert_value!(
        c,
        "ToCharArray",
        c.call(&s("abc"), "ToCharArray", &[]),
        "[a,b,c]"
    );
    assert_value!(c, "Equals", c.call(&hello, "Equals", &[s("Hello")]), "True");
    assert_value!(
        c,
        "Equals case",
        c.call(&hello, "Equals", &[s("hello")]),
        "False"
    );
    assert_value!(
        c,
        "CompareTo equal",
        c.call(&hello, "CompareTo", &[s("Hello")]),
        "0"
    );
    assert_value!(
        c,
        "CompareTo less",
        c.call(&hello, "CompareTo", &[s("Help")]),
        "-1"
    );
    assert_value!(c, "ToString", c.call(&hello, "ToString", &[]), "Hello");
    let normalized = must(c.call(&s("e\u{301}"), "Normalize", &[]));
    assert_value!(c, "Normalize length", c.prop(&normalized, "Length"), "1");
    assert_value!(
        c,
        "Surrogate length",
        c.prop(&s("\u{1F600}"), "Length"),
        "2"
    );
}

#[test]
fn string_static_members() {
    let mut c = ctx();
    assert_value!(
        c,
        "Join array",
        c.static_call(
            "System.String",
            "Join",
            &[s(","), arr(vec![s("a"), s("b"), s("c")])]
        ),
        "a,b,c"
    );
    assert_value!(
        c,
        "Join params",
        c.static_call("System.String", "Join", &[s("-"), i(1), i(2), i(3)]),
        "1-2-3"
    );
    assert_value!(
        c,
        "Join empty",
        c.static_call("System.String", "Join", &[s(", "), arr(vec![])]),
        ""
    );
    assert_value!(
        c,
        "IsNullOrEmpty null",
        c.static_call("System.String", "IsNullOrEmpty", &[Value::Null]),
        "True"
    );
    assert_value!(
        c,
        "IsNullOrEmpty empty",
        c.static_call("System.String", "IsNullOrEmpty", &[s("")]),
        "True"
    );
    assert_value!(
        c,
        "IsNullOrEmpty text",
        c.static_call("System.String", "IsNullOrEmpty", &[s("a")]),
        "False"
    );
    assert_value!(
        c,
        "IsNullOrWhiteSpace",
        c.static_call("System.String", "IsNullOrWhiteSpace", &[s("  ")]),
        "True"
    );
    assert_value!(
        c,
        "IsNullOrWhiteSpace text",
        c.static_call("System.String", "IsNullOrWhiteSpace", &[s("a")]),
        "False"
    );
    assert_value!(
        c,
        "Compare less",
        c.static_call("System.String", "Compare", &[s("a"), s("b")]),
        "-1"
    );
    assert_value!(
        c,
        "Compare greater",
        c.static_call("System.String", "Compare", &[s("b"), s("a")]),
        "1"
    );
    assert_value!(
        c,
        "Compare ignore case",
        c.static_call("System.String", "Compare", &[s("a"), s("A"), b(true)]),
        "0"
    );
    assert_value!(
        c,
        "Compare case",
        c.static_call("System.String", "Compare", &[s("a"), s("A")]),
        "-1"
    );
    let ordinal_ignore = en(&mut c, "System.StringComparison", "OrdinalIgnoreCase");
    assert_value!(
        c,
        "Compare ordinal ignore",
        c.static_call(
            "System.String",
            "Compare",
            &[s("a"), s("B"), ordinal_ignore.clone()]
        ),
        "-1"
    );
    assert_value!(
        c,
        "CompareOrdinal",
        c.static_call("System.String", "CompareOrdinal", &[s("a"), s("c")]),
        "-2"
    );
    assert_value!(
        c,
        "Concat",
        c.static_call("System.String", "Concat", &[s("a"), s("b")]),
        "ab"
    );
    assert_value!(
        c,
        "Concat three",
        c.static_call("System.String", "Concat", &[i(1), i(2), i(3)]),
        "123"
    );
    assert_value!(
        c,
        "Equals ignore",
        c.static_call("System.String", "Equals", &[s("a"), s("A"), ordinal_ignore]),
        "True"
    );
    assert_value!(c, "Empty", c.static_get("System.String", "Empty"), "");
    assert_value!(
        c,
        "ctor repeat",
        c.new_object("System.String", &[ch('a'), i(3)]),
        "aaa"
    );
    assert_value!(
        c,
        "ctor chars",
        c.new_object("System.String", &[arr(vec![ch('a'), ch('b'), ch('c')])]),
        "abc"
    );
}

#[test]
fn composite_formatting() {
    let mut c = ctx();
    let f = |c: &mut TestContext, args: Vec<Value>| c.static_call("System.String", "Format", &args);
    let r = f(&mut c, vec![s("{0}-{1}"), i(1), s("x")]);
    assert!(check(&mut c, "two items", r, "1-x"));
    let r = f(&mut c, vec![s("{0:N2}"), d(1234.5)]);
    assert!(check(&mut c, "N2", r, "1,234.50"));
    let r = f(&mut c, vec![s("{0,5}|"), s("ab")]);
    assert!(check(&mut c, "right align", r, "   ab|"));
    let r = f(&mut c, vec![s("{0,-5}|"), s("ab")]);
    assert!(check(&mut c, "left align", r, "ab   |"));
    let r = f(&mut c, vec![s("{{0}}"), i(1)]);
    assert!(check(&mut c, "escaped braces", r, "{0}"));
    let r = f(&mut c, vec![s("{0:D3}"), i(7)]);
    assert!(check(&mut c, "D3", r, "007"));
    let r = f(&mut c, vec![s("{0:X}"), i(255)]);
    assert!(check(&mut c, "X", r, "FF"));
    let r = f(&mut c, vec![s("{0:P1}"), d(0.256)]);
    assert!(check(&mut c, "P1", r, "25.6%"));
    let r = f(&mut c, vec![s("{0:C}"), d(1234.5)]);
    assert!(check(&mut c, "C", r, "$1,234.50"));
    let r = f(&mut c, vec![s("{0:0.00}"), d(3.14159)]);
    assert!(check(&mut c, "custom", r, "3.14"));
    let when = date(&mut c, 2024, 1, 15, 0, 0, 0);
    let r = f(&mut c, vec![s("{0:yyyy-MM-dd}"), when]);
    assert!(check(&mut c, "date", r, "2024-01-15"));
    let r = f(&mut c, vec![s("{1}{0}"), s("a"), s("b")]);
    assert!(check(&mut c, "reorder", r, "ba"));
    let r = f(&mut c, vec![s("[{0}]"), Value::Null]);
    assert!(check(&mut c, "null", r, "[]"));
    let r = f(&mut c, vec![s("{0}+{1}"), ints(&[1, 2])]);
    assert!(check(&mut c, "array arguments", r, "1+2"));
    let r = f(&mut c, vec![s("{2}"), s("a")]);
    assert!(check_err("index out of range", r, "FormatException"));
    let r = f(&mut c, vec![s("{0"), s("a")]);
    assert!(check_err("unclosed", r, "FormatException"));
    let pl = polish(&mut c);
    let r = f(&mut c, vec![pl, s("{0:N1}"), d(1234.5)]);
    assert!(check(&mut c, "polish provider", r, "1\u{a0}234,5"));
}

#[test]
fn number_to_string() {
    let mut c = ctx();
    assert_value!(c, "double", c.call(&d(2.5), "ToString", &[]), "2.5");
    assert_value!(
        c,
        "N2",
        c.call(&d(1234.5), "ToString", &[s("N2")]),
        "1,234.50"
    );
    assert_value!(c, "F1", c.call(&d(3.14159), "ToString", &[s("F1")]), "3.1");
    assert_value!(c, "X", c.call(&i(255), "ToString", &[s("X")]), "FF");
    assert_value!(c, "x2", c.call(&i(10), "ToString", &[s("x2")]), "0a");
    assert_value!(c, "P", c.call(&d(0.256), "ToString", &[s("P")]), "25.60%");
    assert_value!(c, "P0", c.call(&d(0.256), "ToString", &[s("P0")]), "26%");
    assert_value!(
        c,
        "C",
        c.call(&d(1234.567), "ToString", &[s("C")]),
        "$1,234.57"
    );
    assert_value!(
        c,
        "E2",
        c.call(&d(12345.6789), "ToString", &[s("E2")]),
        "1.23E+004"
    );
    assert_value!(
        c,
        "0.00",
        c.call(&d(1234.5), "ToString", &[s("0.00")]),
        "1234.50"
    );
    assert_value!(
        c,
        "#,##0",
        c.call(&d(1_234_567.891), "ToString", &[s("#,##0")]),
        "1,234,568"
    );
    assert_value!(c, "D3", c.call(&i(5), "ToString", &[s("D3")]), "005");
    assert_value!(
        c,
        "D2 negative",
        c.call(&i(-5), "ToString", &[s("D2")]),
        "-05"
    );
    assert_value!(c, "0%", c.call(&d(0.5), "ToString", &[s("0%")]), "50%");
    assert_value!(c, "1e15", c.call(&d(1e15), "ToString", &[]), "1E+15");
    assert_value!(
        c,
        "sum",
        c.call(&d(0.1 + 0.2), "ToString", &[]),
        "0.30000000000000004"
    );
    assert_value!(
        c,
        "third",
        c.call(&d(1.0 / 3.0), "ToString", &[]),
        "0.3333333333333333"
    );
    assert_value!(c, "G", c.call(&i(100), "ToString", &[s("G")]), "100");
    assert_value!(
        c,
        "long N0",
        c.call(&l(1_234_567_890_123), "ToString", &[s("N0")]),
        "1,234,567,890,123"
    );
    assert_value!(
        c,
        "decimal",
        c.call(&Value::Decimal(Decimal::new(150, 2)), "ToString", &[]),
        "1.50"
    );
    assert_value!(c, "#,#", c.call(&i(1234), "ToString", &[s("#,#")]), "1,234");
    assert_value!(
        c,
        "single",
        c.call(&Value::Single(2.5), "ToString", &[]),
        "2.5"
    );
    assert_value!(
        c,
        "byte X2",
        c.call(&Value::Byte(255), "ToString", &[s("X2")]),
        "FF"
    );
    assert_value!(
        c,
        "long min",
        c.call(&l(i64::MIN), "ToString", &[]),
        "-9223372036854775808"
    );
    assert_value!(
        c,
        "epsilon",
        c.call(&d(f64::from_bits(1)), "ToString", &[]),
        "5E-324"
    );
    let pl = polish(&mut c);
    assert_value!(
        c,
        "polish N2",
        c.call(&d(1234.5), "ToString", &[s("N2"), pl.clone()]),
        "1\u{a0}234,50"
    );
    assert_value!(
        c,
        "polish default",
        c.call(&d(1.5), "ToString", &[pl]),
        "1,5"
    );
    assert_value!(
        c,
        "invariant",
        {
            let inv = invariant(&mut c);
            c.call(&d(1234.5), "ToString", &[s("N1"), inv])
        },
        "1,234.5"
    );
}

#[test]
fn number_parsing() {
    let mut c = ctx();
    assert_value!(
        c,
        "Parse",
        c.static_call("System.Int32", "Parse", &[s("42")]),
        "42"
    );
    assert_value!(
        c,
        "Parse spaces",
        c.static_call("System.Int32", "Parse", &[s(" 42 ")]),
        "42"
    );
    assert_value!(
        c,
        "Parse negative",
        c.static_call("System.Int32", "Parse", &[s("-7")]),
        "-7"
    );
    assert_error!(
        "Parse text",
        c.static_call("System.Int32", "Parse", &[s("abc")]),
        "FormatException"
    );
    assert_error!(
        "Parse empty",
        c.static_call("System.Int32", "Parse", &[s("")]),
        "FormatException"
    );
    assert_error!(
        "Parse overflow",
        c.static_call("System.Int32", "Parse", &[s("2147483648")]),
        "OverflowException"
    );
    assert_error!(
        "Parse fraction",
        c.static_call("System.Int32", "Parse", &[s("1.5")]),
        "FormatException"
    );
    assert_error!(
        "Parse null",
        c.static_call("System.Int32", "Parse", &[Value::Null]),
        "ArgumentNullException"
    );
    let (r, cell) = out();
    assert_value!(
        c,
        "TryParse",
        c.static_call("System.Int32", "TryParse", &[s("12"), r]),
        "True"
    );
    assert_eq!(show(&mut c, &cell.read().clone()), "12");
    let (r, cell) = out();
    assert_value!(
        c,
        "TryParse text",
        c.static_call("System.Int32", "TryParse", &[s("x"), r]),
        "False"
    );
    assert_eq!(show(&mut c, &cell.read().clone()), "0");
    assert_value!(
        c,
        "Int64",
        c.static_call("System.Int64", "Parse", &[s("9999999999")]),
        "9999999999"
    );
    assert_value!(
        c,
        "Double",
        c.static_call("System.Double", "Parse", &[s("3.14")]),
        "3.14"
    );
    assert_value!(
        c,
        "Double thousands",
        c.static_call("System.Double", "Parse", &[s("1,234.5")]),
        "1234.5"
    );
    assert_value!(
        c,
        "Double exponent",
        c.static_call("System.Double", "Parse", &[s("1e3")]),
        "1000"
    );
    assert_value!(
        c,
        "Double infinity",
        c.static_call("System.Double", "Parse", &[s("-Infinity")]),
        "-inf"
    );
    let (r, cell) = out();
    assert_value!(
        c,
        "Double TryParse text",
        c.static_call("System.Double", "TryParse", &[s("abc"), r]),
        "False"
    );
    assert_eq!(show(&mut c, &cell.read().clone()), "0");
    assert_value!(
        c,
        "Decimal",
        c.static_call("System.Decimal", "Parse", &[s("1.50")]),
        "1.50"
    );
    assert_value!(
        c,
        "Byte",
        c.static_call("System.Byte", "Parse", &[s("255")]),
        "255"
    );
    assert_error!(
        "Byte overflow",
        c.static_call("System.Byte", "Parse", &[s("256")]),
        "OverflowException"
    );
    let hex = en(&mut c, "System.Globalization.NumberStyles", "HexNumber");
    assert_value!(
        c,
        "Hex",
        c.static_call("System.Int32", "Parse", &[s("ff"), hex]),
        "255"
    );
    assert_value!(
        c,
        "Int32.MaxValue",
        c.static_get("System.Int32", "MaxValue"),
        "2147483647"
    );
    assert_value!(
        c,
        "Int32.MinValue",
        c.static_get("System.Int32", "MinValue"),
        "-2147483648"
    );
    assert_value!(
        c,
        "Int64.MaxValue",
        c.static_get("System.Int64", "MaxValue"),
        "9223372036854775807"
    );
    assert_value!(
        c,
        "Byte.MaxValue",
        c.static_get("System.Byte", "MaxValue"),
        "255"
    );
    assert_value!(
        c,
        "Int16.MinValue",
        c.static_get("System.Int16", "MinValue"),
        "-32768"
    );
    assert_value!(
        c,
        "IsNaN",
        c.static_call("System.Double", "IsNaN", &[d(f64::NAN)]),
        "True"
    );
    assert_value!(
        c,
        "IsInfinity",
        c.static_call("System.Double", "IsInfinity", &[d(f64::INFINITY)]),
        "True"
    );
    let pl = polish(&mut c);
    assert_value!(
        c,
        "polish Parse",
        c.static_call("System.Double", "Parse", &[s("1,5"), pl]),
        "1.5"
    );
}

#[test]
fn math_functions() {
    let mut c = ctx();
    let m = "System.Math";
    assert_value!(c, "Round 2.5", c.static_call(m, "Round", &[d(2.5)]), "2");
    assert_value!(c, "Round 3.5", c.static_call(m, "Round", &[d(3.5)]), "4");
    assert_value!(c, "Round -2.5", c.static_call(m, "Round", &[d(-2.5)]), "-2");
    let away = en(&mut c, "System.MidpointRounding", "AwayFromZero");
    assert_value!(
        c,
        "Round away",
        c.static_call(m, "Round", &[d(2.5), away]),
        "3"
    );
    assert_value!(
        c,
        "Round digits",
        c.static_call(m, "Round", &[d(1.2345), i(2)]),
        "1.23"
    );
    assert_value!(c, "Round 0.5", c.static_call(m, "Round", &[d(0.5)]), "0");
    assert_value!(c, "Round 1.5", c.static_call(m, "Round", &[d(1.5)]), "2");
    assert_value!(
        c,
        "Round 2.675",
        c.static_call(m, "Round", &[d(2.675), i(2)]),
        "2.68"
    );
    assert_value!(
        c,
        "Round decimal",
        c.static_call(m, "Round", &[Value::Decimal(Decimal::new(25, 1))]),
        "2"
    );
    assert_value!(
        c,
        "Round decimal digits",
        c.static_call(m, "Round", &[Value::Decimal(Decimal::new(2345, 3)), i(2)]),
        "2.34"
    );
    assert_value!(c, "Floor", c.static_call(m, "Floor", &[d(2.7)]), "2");
    assert_value!(
        c,
        "Floor negative",
        c.static_call(m, "Floor", &[d(-2.1)]),
        "-3"
    );
    assert_value!(c, "Ceiling", c.static_call(m, "Ceiling", &[d(2.1)]), "3");
    assert_value!(
        c,
        "Ceiling negative",
        c.static_call(m, "Ceiling", &[d(-2.9)]),
        "-2"
    );
    assert_value!(
        c,
        "Truncate",
        c.static_call(m, "Truncate", &[d(-2.7)]),
        "-2"
    );
    assert_value!(
        c,
        "Truncate decimal",
        c.static_call(m, "Truncate", &[Value::Decimal(Decimal::new(29, 1))]),
        "2"
    );
    assert_value!(c, "Abs int", c.static_call(m, "Abs", &[i(-5)]), "5");
    assert_value!(c, "Abs double", c.static_call(m, "Abs", &[d(-2.5)]), "2.5");
    assert_error!(
        "Abs min",
        c.static_call(m, "Abs", &[i(i32::MIN)]),
        "OverflowException"
    );
    assert_value!(c, "Max ints", c.static_call(m, "Max", &[i(3), i(7)]), "7");
    assert_value!(c, "Min ints", c.static_call(m, "Min", &[i(3), i(7)]), "3");
    assert_value!(
        c,
        "Max mixed",
        c.static_call(m, "Max", &[i(2), d(3.5)]),
        "3.5"
    );
    assert_value!(
        c,
        "Max negative",
        c.static_call(m, "Max", &[i(-1), i(-5)]),
        "-1"
    );
    assert_value!(c, "Pow", c.static_call(m, "Pow", &[i(2), i(10)]), "1024");
    assert_value!(c, "Sqrt", c.static_call(m, "Sqrt", &[i(16)]), "4");
    assert_value!(c, "Sign negative", c.static_call(m, "Sign", &[i(-3)]), "-1");
    assert_value!(c, "Sign zero", c.static_call(m, "Sign", &[i(0)]), "0");
    assert_value!(c, "Log10", c.static_call(m, "Log10", &[i(1000)]), "3");
    assert_value!(c, "Log2", c.static_call(m, "Log2", &[i(8)]), "3");
    assert_value!(c, "PI", c.static_get(m, "PI"), "3.141592653589793");
    assert_value!(c, "E", c.static_get(m, "E"), "2.718281828459045");
    assert_value!(c, "Sin", c.static_call(m, "Sin", &[i(0)]), "0");
    assert_value!(c, "Cos", c.static_call(m, "Cos", &[i(0)]), "1");
    assert_value!(c, "Exp", c.static_call(m, "Exp", &[i(0)]), "1");
    assert_value!(
        c,
        "Log e",
        c.static_call(m, "Log", &[d(std::f64::consts::E)]),
        "1"
    );
    assert_value!(
        c,
        "Clamp high",
        c.static_call(m, "Clamp", &[i(15), i(0), i(10)]),
        "10"
    );
    assert_value!(
        c,
        "Clamp low",
        c.static_call(m, "Clamp", &[i(-5), i(0), i(10)]),
        "0"
    );
    assert_value!(c, "Cbrt", c.static_call(m, "Cbrt", &[i(27)]), "3");
}

#[test]
fn char_functions() {
    let mut c = ctx();
    let t_ = "System.Char";
    assert_value!(
        c,
        "IsDigit",
        c.static_call(t_, "IsDigit", &[ch('5')]),
        "True"
    );
    assert_value!(
        c,
        "IsLetter",
        c.static_call(t_, "IsLetter", &[ch('a')]),
        "True"
    );
    assert_value!(
        c,
        "IsLetter digit",
        c.static_call(t_, "IsLetter", &[ch('1')]),
        "False"
    );
    assert_value!(
        c,
        "IsUpper",
        c.static_call(t_, "IsUpper", &[ch('A')]),
        "True"
    );
    assert_value!(
        c,
        "IsLower",
        c.static_call(t_, "IsLower", &[ch('A')]),
        "False"
    );
    assert_value!(
        c,
        "IsWhiteSpace",
        c.static_call(t_, "IsWhiteSpace", &[ch(' ')]),
        "True"
    );
    assert_value!(
        c,
        "IsPunctuation",
        c.static_call(t_, "IsPunctuation", &[ch('!')]),
        "True"
    );
    assert_value!(
        c,
        "IsLetterOrDigit",
        c.static_call(t_, "IsLetterOrDigit", &[ch('_')]),
        "False"
    );
    assert_value!(c, "ToUpper", c.static_call(t_, "ToUpper", &[ch('a')]), "A");
    assert_value!(c, "ToLower", c.static_call(t_, "ToLower", &[ch('A')]), "a");
    assert_value!(c, "Parse", c.static_call(t_, "Parse", &[s("x")]), "x");
    assert_value!(
        c,
        "GetNumericValue",
        c.static_call(t_, "GetNumericValue", &[ch('7')]),
        "7"
    );
    assert_value!(
        c,
        "ConvertFromUtf32",
        c.static_call(t_, "ConvertFromUtf32", &[i(65)]),
        "A"
    );
    assert_value!(
        c,
        "ConvertToUtf32",
        c.static_call(t_, "ConvertToUtf32", &[s("A"), i(0)]),
        "65"
    );
    assert_value!(
        c,
        "IsDigit in string",
        c.static_call(t_, "IsDigit", &[s("a1"), i(1)]),
        "True"
    );
}

#[test]
fn convert_functions() {
    let mut c = ctx();
    let cv = "System.Convert";
    let utf = utf8(&mut c);
    let a_bytes = must(c.call(&utf, "GetBytes", &[s("a")]));
    assert_value!(
        c,
        "Base64 of a",
        c.static_call(cv, "ToBase64String", &[a_bytes]),
        "YQ=="
    );
    assert_value!(
        c,
        "Base64 bytes",
        c.static_call(cv, "ToBase64String", &[bytes(&[1, 2, 3])]),
        "AQID"
    );
    assert_value!(
        c,
        "FromBase64",
        c.static_call(cv, "FromBase64String", &[s("YQ==")]),
        "[97]"
    );
    assert_error!(
        "FromBase64 invalid",
        c.static_call(cv, "FromBase64String", &[s("!!")]),
        "FormatException"
    );
    assert_value!(
        c,
        "ToInt32 text",
        c.static_call(cv, "ToInt32", &[s("42")]),
        "42"
    );
    assert_value!(
        c,
        "ToInt32 hex",
        c.static_call(cv, "ToInt32", &[s("ff"), i(16)]),
        "255"
    );
    assert_value!(
        c,
        "ToInt32 prefixed hex",
        c.static_call(cv, "ToInt32", &[s("0xFF"), i(16)]),
        "255"
    );
    assert_value!(
        c,
        "ToInt32 binary",
        c.static_call(cv, "ToInt32", &[s("101"), i(2)]),
        "5"
    );
    assert_value!(
        c,
        "ToInt32 octal",
        c.static_call(cv, "ToInt32", &[s("777"), i(8)]),
        "511"
    );
    assert_value!(
        c,
        "ToInt32 2.5",
        c.static_call(cv, "ToInt32", &[d(2.5)]),
        "2"
    );
    assert_value!(
        c,
        "ToInt32 3.5",
        c.static_call(cv, "ToInt32", &[d(3.5)]),
        "4"
    );
    assert_value!(
        c,
        "ToInt32 -2.5",
        c.static_call(cv, "ToInt32", &[d(-2.5)]),
        "-2"
    );
    assert_value!(
        c,
        "ToInt32 bool",
        c.static_call(cv, "ToInt32", &[b(true)]),
        "1"
    );
    assert_value!(
        c,
        "ToInt32 null",
        c.static_call(cv, "ToInt32", &[Value::Null]),
        "0"
    );
    assert_error!(
        "ToInt32 text error",
        c.static_call(cv, "ToInt32", &[s("abc")]),
        "FormatException"
    );
    assert_error!(
        "ToInt32 overflow",
        c.static_call(cv, "ToInt32", &[d(3_000_000_000.0)]),
        "OverflowException"
    );
    assert_value!(
        c,
        "ToString hex",
        c.static_call(cv, "ToString", &[i(255), i(16)]),
        "ff"
    );
    assert_value!(
        c,
        "ToString binary",
        c.static_call(cv, "ToString", &[i(255), i(2)]),
        "11111111"
    );
    assert_value!(
        c,
        "ToString negative hex",
        c.static_call(cv, "ToString", &[i(-1), i(16)]),
        "ffffffff"
    );
    assert_value!(
        c,
        "ToString octal",
        c.static_call(cv, "ToString", &[i(8), i(8)]),
        "10"
    );
    assert_value!(
        c,
        "ToString bool",
        c.static_call(cv, "ToString", &[b(true)]),
        "True"
    );
    assert_value!(
        c,
        "ToString null",
        c.static_call(cv, "ToString", &[Value::Null]),
        ""
    );
    assert_value!(
        c,
        "ToDouble",
        c.static_call(cv, "ToDouble", &[s("1.5")]),
        "1.5"
    );
    assert_value!(
        c,
        "ToBoolean text",
        c.static_call(cv, "ToBoolean", &[s("true")]),
        "True"
    );
    assert_value!(
        c,
        "ToBoolean upper",
        c.static_call(cv, "ToBoolean", &[s("FALSE")]),
        "False"
    );
    assert_value!(
        c,
        "ToBoolean zero",
        c.static_call(cv, "ToBoolean", &[i(0)]),
        "False"
    );
    assert_value!(
        c,
        "ToBoolean two",
        c.static_call(cv, "ToBoolean", &[i(2)]),
        "True"
    );
    assert_error!(
        "ToBoolean error",
        c.static_call(cv, "ToBoolean", &[s("x")]),
        "FormatException"
    );
    assert_value!(
        c,
        "ToChar number",
        c.static_call(cv, "ToChar", &[i(65)]),
        "A"
    );
    assert_value!(
        c,
        "ToChar text",
        c.static_call(cv, "ToChar", &[s("z")]),
        "z"
    );
    assert_value!(c, "ToByte", c.static_call(cv, "ToByte", &[i(255)]), "255");
    assert_error!(
        "ToByte overflow",
        c.static_call(cv, "ToByte", &[i(256)]),
        "OverflowException"
    );
    assert_value!(
        c,
        "ToHexString",
        c.static_call(cv, "ToHexString", &[bytes(&[1, 171])]),
        "01AB"
    );
    assert_value!(
        c,
        "FromHexString",
        c.static_call(cv, "FromHexString", &[s("01AB")]),
        "[1,171]"
    );
    assert_value!(
        c,
        "ToInt64",
        c.static_call(cv, "ToInt64", &[s("9999999999")]),
        "9999999999"
    );
    assert_value!(
        c,
        "ToDecimal",
        c.static_call(cv, "ToDecimal", &[s("1.25")]),
        "1.25"
    );
    assert_error!(
        "ToUInt16 overflow",
        c.static_call(cv, "ToUInt16", &[i(70000)]),
        "OverflowException"
    );
    let int_type = Value::Type(must(c.ty("System.Int32").map(Value::Type)).clone_type());
    assert_value!(
        c,
        "ChangeType",
        c.static_call(cv, "ChangeType", &[s("5"), int_type]),
        "5"
    );
}

trait CloneType {
    fn clone_type(&self) -> nurt_ps_runtime::types::TypeRef;
}

impl CloneType for Value {
    fn clone_type(&self) -> nurt_ps_runtime::types::TypeRef {
        match self {
            Value::Type(t) => t.clone(),
            _ => panic!("not a type"),
        }
    }
}

#[test]
fn text_encodings() {
    let mut c = ctx();
    let utf = utf8(&mut c);
    assert_value!(c, "UTF8 a", c.call(&utf, "GetBytes", &[s("a")]), "[97]");
    assert_value!(
        c,
        "UTF8 e acute",
        c.call(&utf, "GetBytes", &[s("\u{e9}")]),
        "[195,169]"
    );
    assert_value!(
        c,
        "UTF8 GetString",
        c.call(&utf, "GetString", &[bytes(&[72, 105])]),
        "Hi"
    );
    assert_value!(
        c,
        "UTF8 invalid",
        c.call(&utf, "GetString", &[bytes(&[255])]),
        "\u{fffd}"
    );
    assert_value!(c, "UTF8 WebName", c.prop(&utf, "WebName"), "utf-8");
    assert_value!(c, "UTF8 CodePage", c.prop(&utf, "CodePage"), "65001");
    assert_value!(
        c,
        "UTF8 preamble",
        c.call(&utf, "GetPreamble", &[]),
        "[239,187,191]"
    );
    assert_value!(
        c,
        "UTF8 count",
        c.call(&utf, "GetByteCount", &[s("a\u{e9}")]),
        "3"
    );
    let ascii = en(&mut c, "System.Text.Encoding", "ASCII");
    assert_value!(c, "ASCII", c.call(&ascii, "GetBytes", &[s("A")]), "[65]");
    assert_value!(
        c,
        "ASCII replacement",
        c.call(&ascii, "GetBytes", &[s("\u{e9}")]),
        "[63]"
    );
    let unicode = en(&mut c, "System.Text.Encoding", "Unicode");
    assert_value!(
        c,
        "Unicode",
        c.call(&unicode, "GetBytes", &[s("A")]),
        "[65,0]"
    );
    let big = en(&mut c, "System.Text.Encoding", "BigEndianUnicode");
    assert_value!(
        c,
        "BigEndianUnicode",
        c.call(&big, "GetBytes", &[s("A")]),
        "[0,65]"
    );
    let utf32 = en(&mut c, "System.Text.Encoding", "UTF32");
    assert_value!(
        c,
        "UTF32",
        c.call(&utf32, "GetBytes", &[s("A")]),
        "[65,0,0,0]"
    );
    let latin = en(&mut c, "System.Text.Encoding", "Latin1");
    assert_value!(
        c,
        "Latin1 bytes",
        c.call(&latin, "GetBytes", &[s("\u{e9}")]),
        "[233]"
    );
    assert_value!(
        c,
        "Latin1 string",
        c.call(&latin, "GetString", &[bytes(&[233])]),
        "\u{e9}"
    );
    let cp1252 = must(c.static_call("System.Text.Encoding", "GetEncoding", &[i(1252)]));
    assert_value!(
        c,
        "cp1252 euro",
        c.call(&cp1252, "GetBytes", &[s("\u{20ac}")]),
        "[128]"
    );
    assert_value!(c, "cp1252 code page", c.prop(&cp1252, "CodePage"), "1252");
    let by_name = must(c.static_call("System.Text.Encoding", "GetEncoding", &[s("utf-8")]));
    assert_value!(c, "GetEncoding name", c.prop(&by_name, "CodePage"), "65001");
    assert_error!(
        "GetEncoding unknown",
        c.static_call("System.Text.Encoding", "GetEncoding", &[s("nope")]),
        "ArgumentException"
    );
    let plain = must(c.new_object("System.Text.UTF8Encoding", &[b(false)]));
    assert_value!(
        c,
        "no BOM preamble",
        c.call(&plain, "GetPreamble", &[]),
        "[]"
    );
}

#[test]
fn date_members_and_formats() {
    let mut c = ctx();
    let dt = date(&mut c, 2024, 1, 15, 10, 20, 30);
    assert_value!(c, "Year", c.prop(&dt, "Year"), "2024");
    assert_value!(c, "Month", c.prop(&dt, "Month"), "1");
    assert_value!(c, "Day", c.prop(&dt, "Day"), "15");
    assert_value!(c, "Hour", c.prop(&dt, "Hour"), "10");
    assert_value!(c, "Minute", c.prop(&dt, "Minute"), "20");
    assert_value!(c, "Second", c.prop(&dt, "Second"), "30");
    assert_value!(c, "DayOfWeek", c.prop(&dt, "DayOfWeek"), "Monday");
    assert_value!(c, "DayOfYear", c.prop(&dt, "DayOfYear"), "15");
    assert_value!(
        c,
        "yyyy-MM-dd",
        c.call(&dt, "ToString", &[s("yyyy-MM-dd")]),
        "2024-01-15"
    );
    assert_value!(
        c,
        "MMMM d, yyyy",
        c.call(&dt, "ToString", &[s("MMMM d, yyyy")]),
        "January 15, 2024"
    );
    assert_value!(c, "ddd", c.call(&dt, "ToString", &[s("ddd")]), "Mon");
    assert_value!(c, "dddd", c.call(&dt, "ToString", &[s("dddd")]), "Monday");
    assert_value!(
        c,
        "hh:mm tt",
        c.call(&dt, "ToString", &[s("hh:mm tt")]),
        "10:20 AM"
    );
    assert_value!(
        c,
        "o",
        c.call(&dt, "ToString", &[s("o")]),
        "2024-01-15T10:20:30.0000000"
    );
    assert_value!(c, "d", c.call(&dt, "ToString", &[s("d")]), "1/15/2024");
    assert_value!(
        c,
        "D",
        c.call(&dt, "ToString", &[s("D")]),
        "Monday, January 15, 2024"
    );
    assert_value!(c, "t", c.call(&dt, "ToString", &[s("t")]), "10:20 AM");
    assert_value!(c, "T", c.call(&dt, "ToString", &[s("T")]), "10:20:30 AM");
    assert_value!(
        c,
        "g",
        c.call(&dt, "ToString", &[s("g")]),
        "1/15/2024 10:20 AM"
    );
    assert_value!(
        c,
        "default",
        c.call(&dt, "ToString", &[]),
        "1/15/2024 10:20:30 AM"
    );
    assert_value!(
        c,
        "literal T",
        c.call(&dt, "ToString", &[s("yyyy-MM-ddTHH:mm:ss")]),
        "2024-01-15T10:20:30"
    );
    assert_value!(
        c,
        "ToShortDateString",
        c.call(&dt, "ToShortDateString", &[]),
        "1/15/2024"
    );
    assert_value!(
        c,
        "ToLongTimeString",
        c.call(&dt, "ToLongTimeString", &[]),
        "10:20:30 AM"
    );
    let pl = polish(&mut c);
    assert_value!(
        c,
        "polish d",
        c.call(&dt, "ToString", &[s("d"), pl.clone()]),
        "15.01.2024"
    );
    assert_value!(
        c,
        "polish month",
        c.call(&dt, "ToString", &[s("MMMM"), pl.clone()]),
        "stycze\u{144}"
    );
    assert_value!(
        c,
        "polish genitive",
        c.call(&dt, "ToString", &[s("dd MMMM yyyy"), pl]),
        "15 stycznia 2024"
    );
    let date_only = must(c.prop(&dt, "Date"));
    assert_value!(
        c,
        "Date",
        c.call(&date_only, "ToString", &[s("yyyy-MM-dd HH:mm")]),
        "2024-01-15 00:00"
    );
    let tod = must(c.prop(&dt, "TimeOfDay"));
    assert_value!(c, "TimeOfDay", c.call(&tod, "ToString", &[]), "10:20:30");
    assert_value!(c, "Kind", c.prop(&dt, "Kind"), "Unspecified");
}

#[test]
fn date_arithmetic_and_parsing() {
    let mut c = ctx();
    let dt = date(&mut c, 2024, 1, 15, 10, 20, 30);
    let add =
        |c: &mut TestContext, name: &str, arg: Value, fmt: &str| -> Result<Value, RuntimeError> {
            let moved = c.call(&dt, name, &[arg])?;
            c.call(&moved, "ToString", &[s(fmt)])
        };
    let r = add(&mut c, "AddDays", d(1.0), "yyyy-MM-dd");
    check(&mut c, "AddDays", r, "2024-01-16");
    let r = add(&mut c, "AddDays", d(-15.0), "yyyy-MM-dd");
    check(&mut c, "AddDays negative", r, "2023-12-31");
    let r = add(&mut c, "AddHours", d(25.0), "yyyy-MM-dd HH:mm");
    check(&mut c, "AddHours", r, "2024-01-16 11:20");
    let r = add(&mut c, "AddMinutes", d(90.0), "HH:mm");
    check(&mut c, "AddMinutes", r, "11:50");
    let r = add(&mut c, "AddSeconds", d(30.0), "mm:ss");
    check(&mut c, "AddSeconds", r, "21:00");
    let jan31 = date(&mut c, 2024, 1, 31, 0, 0, 0);
    let moved = must(c.call(&jan31, "AddMonths", &[i(1)]));
    assert_value!(
        c,
        "AddMonths clamps",
        c.call(&moved, "ToString", &[s("yyyy-MM-dd")]),
        "2024-02-29"
    );
    let leap = date(&mut c, 2024, 2, 29, 0, 0, 0);
    let moved = must(c.call(&leap, "AddYears", &[i(1)]));
    assert_value!(
        c,
        "AddYears clamps",
        c.call(&moved, "ToString", &[s("yyyy-MM-dd")]),
        "2025-02-28"
    );
    let a = date(&mut c, 2024, 1, 15, 0, 0, 0);
    let bdate = date(&mut c, 2024, 1, 10, 0, 0, 0);
    let diff = must(c.call(&a, "Subtract", &[bdate]));
    assert_value!(c, "Subtract TotalDays", c.prop(&diff, "TotalDays"), "5");
    let hour = must(c.static_call("System.TimeSpan", "FromHours", &[d(1.0)]));
    let earlier = must(c.call(&a, "Subtract", &[hour]));
    assert_value!(
        c,
        "Subtract TimeSpan",
        c.call(&earlier, "ToString", &[s("HH:mm")]),
        "23:00"
    );
    assert_value!(
        c,
        "DaysInMonth",
        c.static_call("System.DateTime", "DaysInMonth", &[i(2024), i(2)]),
        "29"
    );
    assert_value!(
        c,
        "DaysInMonth common",
        c.static_call("System.DateTime", "DaysInMonth", &[i(2023), i(2)]),
        "28"
    );
    assert_value!(
        c,
        "IsLeapYear",
        c.static_call("System.DateTime", "IsLeapYear", &[i(2024)]),
        "True"
    );
    assert_value!(
        c,
        "IsLeapYear 1900",
        c.static_call("System.DateTime", "IsLeapYear", &[i(1900)]),
        "False"
    );
    assert_value!(
        c,
        "IsLeapYear 2000",
        c.static_call("System.DateTime", "IsLeapYear", &[i(2000)]),
        "True"
    );
    let parsed = must(c.static_call("System.DateTime", "Parse", &[s("2024-01-15")]));
    assert_value!(c, "Parse year", c.prop(&parsed, "Year"), "2024");
    let parsed = must(c.static_call("System.DateTime", "Parse", &[s("2024-01-15 10:20:30")]));
    assert_value!(c, "Parse seconds", c.prop(&parsed, "Second"), "30");
    let parsed = must(c.static_call("System.DateTime", "Parse", &[s("January 15, 2024")]));
    assert_value!(c, "Parse long", c.prop(&parsed, "Day"), "15");
    let inv = invariant(&mut c);
    let exact = must(c.static_call(
        "System.DateTime",
        "ParseExact",
        &[s("15/01/2024"), s("dd/MM/yyyy"), inv.clone()],
    ));
    assert_value!(c, "ParseExact month", c.prop(&exact, "Month"), "1");
    let exact = must(c.static_call(
        "System.DateTime",
        "ParseExact",
        &[s("2024-01-15 10:20"), s("yyyy-MM-dd HH:mm"), inv.clone()],
    ));
    assert_value!(c, "ParseExact minute", c.prop(&exact, "Minute"), "20");
    assert_error!(
        "ParseExact mismatch",
        c.static_call(
            "System.DateTime",
            "ParseExact",
            &[s("2024-01-15"), s("dd/MM/yyyy"), inv]
        ),
        "FormatException"
    );
    let (r, _cell) = out();
    assert_value!(
        c,
        "TryParse garbage",
        c.static_call("System.DateTime", "TryParse", &[s("garbage"), r]),
        "False"
    );
    let (r, _cell) = out();
    assert_value!(
        c,
        "TryParse impossible",
        c.static_call("System.DateTime", "TryParse", &[s("2024-02-30"), r]),
        "False"
    );
    let (r, cell) = out();
    assert_value!(
        c,
        "TryParse ok",
        c.static_call("System.DateTime", "TryParse", &[s("2024-03-05"), r]),
        "True"
    );
    let stored = cell.read().clone();
    assert_value!(c, "TryParse month", c.prop(&stored, "Month"), "3");
    let epoch = en(&mut c, "System.DateTime", "UnixEpoch");
    assert_value!(
        c,
        "UnixEpoch ticks",
        c.prop(&epoch, "Ticks"),
        "621355968000000000"
    );
    let min = en(&mut c, "System.DateTime", "MinValue");
    assert_value!(c, "MinValue ticks", c.prop(&min, "Ticks"), "0");
    let max = en(&mut c, "System.DateTime", "MaxValue");
    assert_value!(c, "MaxValue year", c.prop(&max, "Year"), "9999");
    let utc_kind = en(&mut c, "System.DateTimeKind", "Utc");
    let utc = must(c.new_object(
        "System.DateTime",
        &[i(2024), i(1), i(1), i(0), i(0), i(0), utc_kind],
    ));
    assert_value!(c, "Utc kind", c.prop(&utc, "Kind"), "Utc");
    assert_value!(
        c,
        "Utc round trip",
        c.call(&utc, "ToString", &[s("o")]),
        "2024-01-01T00:00:00.0000000Z"
    );
    let filetime = must(c.static_call("System.DateTime", "FromFileTimeUtc", &[l(0)]));
    assert_value!(c, "FromFileTimeUtc", c.prop(&filetime, "Year"), "1601");
    let oa = must(c.static_call("System.DateTime", "FromOADate", &[d(0.0)]));
    assert_value!(
        c,
        "FromOADate",
        c.call(&oa, "ToString", &[s("yyyy-MM-dd")]),
        "1899-12-30"
    );
    let jan1 = date(&mut c, 2024, 1, 1, 0, 0, 0);
    assert_value!(c, "ToOADate", c.call(&jan1, "ToOADate", &[]), "45292");
    assert_error!(
        "bad month",
        c.new_object("System.DateTime", &[i(2024), i(13), i(1)]),
        "ArgumentOutOfRangeException"
    );
    let later = date(&mut c, 2024, 1, 16, 0, 0, 0);
    assert_value!(
        c,
        "Compare",
        c.static_call("System.DateTime", "Compare", &[a.clone(), later]),
        "-1"
    );
    assert_value!(
        c,
        "CompareTo",
        c.call(&a, "CompareTo", std::slice::from_ref(&a)),
        "0"
    );
}

#[test]
fn date_time_offsets() {
    let mut c = ctx();
    let zero = must(c.static_call("System.DateTimeOffset", "FromUnixTimeSeconds", &[l(0)]));
    assert_value!(
        c,
        "epoch o",
        c.call(&zero, "ToString", &[s("o")]),
        "1970-01-01T00:00:00.0000000+00:00"
    );
    let stamp = must(c.static_call(
        "System.DateTimeOffset",
        "FromUnixTimeSeconds",
        &[l(1_700_000_000)],
    ));
    assert_value!(
        c,
        "ToUnixTimeSeconds",
        c.call(&stamp, "ToUnixTimeSeconds", &[]),
        "1700000000"
    );
    let millis = must(c.static_call(
        "System.DateTimeOffset",
        "FromUnixTimeMilliseconds",
        &[l(1500)],
    ));
    assert_value!(
        c,
        "ToUnixTimeMilliseconds",
        c.call(&millis, "ToUnixTimeMilliseconds", &[]),
        "1500"
    );
    let offset = must(c.static_call("System.TimeSpan", "FromHours", &[d(2.0)]));
    let local = must(c.new_object(
        "System.DateTimeOffset",
        &[i(2024), i(1), i(15), i(10), i(0), i(0), offset],
    ));
    assert_value!(
        c,
        "zzz",
        c.call(&local, "ToString", &[s("yyyy-MM-dd HH:mm:ss zzz")]),
        "2024-01-15 10:00:00 +02:00"
    );
    let utc = must(c.prop(&local, "UtcDateTime"));
    assert_value!(c, "UtcDateTime hour", c.prop(&utc, "Hour"), "8");
    let off = must(c.prop(&local, "Offset"));
    assert_value!(c, "Offset hours", c.prop(&off, "TotalHours"), "2");
    let universal = must(c.call(&local, "ToUniversalTime", &[]));
    assert_value!(
        c,
        "ToUniversalTime",
        c.call(&universal, "ToString", &[s("HH")]),
        "08"
    );
    let parsed = must(c.static_call(
        "System.DateTimeOffset",
        "Parse",
        &[s("2024-01-15T10:00:00+02:00")],
    ));
    let parsed_offset = must(c.prop(&parsed, "Offset"));
    assert_value!(c, "Parse offset", c.prop(&parsed_offset, "TotalHours"), "2");
    let epoch = en(&mut c, "System.DateTimeOffset", "UnixEpoch");
    assert_value!(c, "UnixEpoch year", c.prop(&epoch, "Year"), "1970");
    assert_value!(
        c,
        "Equals by instant",
        c.call(&local, "Equals", &[universal]),
        "True"
    );
}

#[test]
fn time_spans() {
    let mut c = ctx();
    let ts = "System.TimeSpan";
    let ninety = must(c.static_call(ts, "FromSeconds", &[d(90.0)]));
    assert_value!(c, "ToString", c.call(&ninety, "ToString", &[]), "00:01:30");
    assert_value!(
        c,
        "ToString g",
        c.call(&ninety, "ToString", &[s("g")]),
        "0:01:30"
    );
    assert_value!(
        c,
        "ToString custom",
        c.call(&ninety, "ToString", &[s("hh\\:mm")]),
        "00:01"
    );
    let day_and_half = must(c.static_call(ts, "FromDays", &[d(1.5)]));
    assert_value!(c, "TotalHours", c.prop(&day_and_half, "TotalHours"), "36");
    let full = must(c.new_object(ts, &[i(1), i(2), i(3), i(4)]));
    assert_value!(
        c,
        "ctor ToString",
        c.call(&full, "ToString", &[]),
        "1.02:03:04"
    );
    assert_value!(c, "Days", c.prop(&full, "Days"), "1");
    assert_value!(c, "Hours", c.prop(&full, "Hours"), "2");
    assert_value!(c, "Minutes", c.prop(&full, "Minutes"), "3");
    assert_value!(c, "Seconds", c.prop(&full, "Seconds"), "4");
    let short = must(c.new_object(ts, &[i(0), i(1), i(30)]));
    assert_value!(c, "TotalSeconds", c.prop(&short, "TotalSeconds"), "90");
    let parsed = must(c.static_call(ts, "Parse", &[s("01:02:03")]));
    assert_value!(c, "Parse seconds", c.prop(&parsed, "TotalSeconds"), "3723");
    let parsed = must(c.static_call(ts, "Parse", &[s("1.02:03:04")]));
    assert_value!(c, "Parse days", c.prop(&parsed, "Days"), "1");
    let parsed = must(c.static_call(ts, "Parse", &[s("-00:00:05")]));
    assert_value!(c, "Parse negative", c.prop(&parsed, "TotalSeconds"), "-5");
    assert_error!(
        "Parse error",
        c.static_call(ts, "Parse", &[s("x")]),
        "FormatException"
    );
    let (r, _cell) = out();
    assert_value!(
        c,
        "TryParse",
        c.static_call(ts, "TryParse", &[s("x"), r]),
        "False"
    );
    let thirty = must(c.static_call(ts, "FromSeconds", &[d(30.0)]));
    let fifteen = must(c.static_call(ts, "FromSeconds", &[d(15.0)]));
    let sum = must(c.call(&thirty, "Add", std::slice::from_ref(&fifteen)));
    assert_value!(c, "Add", c.prop(&sum, "TotalSeconds"), "45");
    let rest = must(c.call(&thirty, "Subtract", &[fifteen]));
    assert_value!(c, "Subtract", c.prop(&rest, "TotalSeconds"), "15");
    let negated = must(c.call(&thirty, "Negate", &[]));
    assert_value!(c, "Negate", c.prop(&negated, "TotalSeconds"), "-30");
    let duration = must(c.call(&negated, "Duration", &[]));
    assert_value!(c, "Duration", c.prop(&duration, "TotalSeconds"), "30");
    let doubled = must(c.call(&thirty, "Multiply", &[d(2.0)]));
    assert_value!(c, "Multiply", c.prop(&doubled, "TotalSeconds"), "60");
    let millis = must(c.static_call(ts, "FromMilliseconds", &[d(1500.0)]));
    assert_value!(
        c,
        "FromMilliseconds",
        c.prop(&millis, "TotalSeconds"),
        "1.5"
    );
    assert_value!(
        c,
        "ToString c fraction",
        c.call(&millis, "ToString", &[]),
        "00:00:01.5000000"
    );
    assert_value!(
        c,
        "Zero",
        {
            let z = en(&mut c, ts, "Zero");
            c.prop(&z, "Ticks")
        },
        "0"
    );
    let two_hours = must(c.static_call(ts, "FromHours", &[d(2.0)]));
    assert_value!(c, "Ticks", c.prop(&two_hours, "Ticks"), "72000000000");
    assert_value!(
        c,
        "TicksPerSecond",
        c.static_get(ts, "TicksPerSecond"),
        "10000000"
    );
    let fifteen_again = fifteen_or(&mut c);
    assert_value!(
        c,
        "Compare",
        c.static_call(ts, "Compare", &[fifteen_again, thirty.clone()]),
        "-1"
    );
    let ticks = must(c.static_call(ts, "FromTicks", &[l(5)]));
    assert_value!(c, "FromTicks", c.prop(&ticks, "Ticks"), "5");
    let minutes = must(c.static_call(ts, "FromMinutes", &[d(1.5)]));
    assert_value!(c, "FromMinutes", c.prop(&minutes, "TotalSeconds"), "90");
}

fn fifteen_or(c: &mut TestContext) -> Value {
    must(c.static_call("System.TimeSpan", "FromSeconds", &[d(15.0)]))
}

#[test]
fn guids_and_versions() {
    let mut c = ctx();
    let g = "System.Guid";
    let empty = en(&mut c, g, "Empty");
    assert_value!(
        c,
        "Empty",
        c.call(&empty, "ToString", &[]),
        "00000000-0000-0000-0000-000000000000"
    );
    let parsed = must(c.static_call(g, "Parse", &[s("D3B07384-D9A0-4C36-A1F4-5E3F1D6A4A1B")]));
    assert_value!(
        c,
        "Parse lower case",
        c.call(&parsed, "ToString", &[]),
        "d3b07384-d9a0-4c36-a1f4-5e3f1d6a4a1b"
    );
    assert_value!(
        c,
        "N",
        c.call(&parsed, "ToString", &[s("N")]),
        "d3b07384d9a04c36a1f45e3f1d6a4a1b"
    );
    assert_value!(
        c,
        "B",
        c.call(&parsed, "ToString", &[s("B")]),
        "{d3b07384-d9a0-4c36-a1f4-5e3f1d6a4a1b}"
    );
    assert_value!(
        c,
        "P",
        c.call(&parsed, "ToString", &[s("P")]),
        "(d3b07384-d9a0-4c36-a1f4-5e3f1d6a4a1b)"
    );
    let again = must(c.static_call(g, "Parse", &[s("d3b07384d9a04c36a1f45e3f1d6a4a1b")]));
    assert_value!(c, "Equals", c.call(&parsed, "Equals", &[again]), "True");
    let fresh = must(c.static_call(g, "NewGuid", &[]));
    let text = must(c.call(&fresh, "ToString", &[]));
    assert_eq!(c.text(&text).len(), 36);
    let version_digit = must(c.call(&text, "Substring", &[i(14), i(1)]));
    assert_eq!(c.text(&version_digit), "4");
    assert_value!(
        c,
        "ToByteArray length",
        {
            let a = must(c.call(&fresh, "ToByteArray", &[]));
            c.prop(&a, "Length")
        },
        "16"
    );
    let (r, _cell) = out();
    assert_value!(
        c,
        "TryParse",
        c.static_call(g, "TryParse", &[s("nope"), r]),
        "False"
    );
    assert_error!(
        "Parse error",
        c.static_call(g, "Parse", &[s("nope")]),
        "FormatException"
    );
    let converted = must(c.convert_to(&s("d3b07384-d9a0-4c36-a1f4-5e3f1d6a4a1b"), "System.Guid"));
    assert_value!(
        c,
        "convert",
        c.call(&converted, "ToString", &[s("N")]),
        "d3b07384d9a04c36a1f45e3f1d6a4a1b"
    );

    let v = must(c.new_object("System.Version", &[s("1.2.3")]));
    assert_value!(c, "Major", c.prop(&v, "Major"), "1");
    assert_value!(c, "Minor", c.prop(&v, "Minor"), "2");
    assert_value!(c, "Build", c.prop(&v, "Build"), "3");
    assert_value!(c, "Revision", c.prop(&v, "Revision"), "-1");
    assert_value!(c, "Version text", c.call(&v, "ToString", &[]), "1.2.3");
    assert_value!(c, "Version fields", c.call(&v, "ToString", &[i(2)]), "1.2");
    let two = must(c.new_object("System.Version", &[i(1), i(2)]));
    assert_value!(c, "Version ctor", c.call(&two, "ToString", &[]), "1.2");
    let ten = must(c.new_object("System.Version", &[s("1.10")]));
    let nine = must(c.new_object("System.Version", &[s("1.9")]));
    assert_value!(c, "CompareTo", c.call(&ten, "CompareTo", &[nine]), "1");
    let four = must(c.static_call("System.Version", "Parse", &[s("2.0.0.1")]));
    assert_value!(c, "Revision parsed", c.prop(&four, "Revision"), "1");
    let (r, _cell) = out();
    assert_value!(
        c,
        "Version TryParse",
        c.static_call("System.Version", "TryParse", &[s("x"), r]),
        "False"
    );
    assert_error!(
        "Version one part",
        c.new_object("System.Version", &[s("1")]),
        "ArgumentException"
    );

    let sem = must(c.new_object(
        "System.Management.Automation.SemanticVersion",
        &[s("1.2.3-beta.1+build5")],
    ));
    assert_value!(c, "SemVer Major", c.prop(&sem, "Major"), "1");
    assert_value!(c, "SemVer pre", c.prop(&sem, "PreReleaseLabel"), "beta.1");
    assert_value!(c, "SemVer build", c.prop(&sem, "BuildLabel"), "build5");
    assert_value!(
        c,
        "SemVer text",
        c.call(&sem, "ToString", &[]),
        "1.2.3-beta.1+build5"
    );
    let release = must(c.new_object(
        "System.Management.Automation.SemanticVersion",
        &[s("1.2.3")],
    ));
    assert_value!(
        c,
        "SemVer precedence",
        c.call(&sem, "CompareTo", &[release]),
        "-1"
    );
}

#[test]
fn uris() {
    let mut c = ctx();
    let u = must(c.new_object("System.Uri", &[s("https://example.com:8080/a/b?x=1#f")]));
    assert_value!(c, "Scheme", c.prop(&u, "Scheme"), "https");
    assert_value!(c, "Host", c.prop(&u, "Host"), "example.com");
    assert_value!(c, "Port", c.prop(&u, "Port"), "8080");
    assert_value!(c, "AbsolutePath", c.prop(&u, "AbsolutePath"), "/a/b");
    assert_value!(c, "Query", c.prop(&u, "Query"), "?x=1");
    assert_value!(c, "Fragment", c.prop(&u, "Fragment"), "#f");
    assert_value!(c, "PathAndQuery", c.prop(&u, "PathAndQuery"), "/a/b?x=1");
    assert_value!(c, "Authority", c.prop(&u, "Authority"), "example.com:8080");
    assert_value!(
        c,
        "AbsoluteUri",
        c.prop(&u, "AbsoluteUri"),
        "https://example.com:8080/a/b?x=1#f"
    );
    assert_value!(c, "Segments", c.prop(&u, "Segments"), "[/,a/,b]");
    let plain = must(c.new_object("System.Uri", &[s("http://example.com")]));
    assert_value!(
        c,
        "root path",
        c.prop(&plain, "AbsoluteUri"),
        "http://example.com/"
    );
    assert_value!(c, "default port", c.prop(&plain, "Port"), "80");
    assert_value!(c, "IsDefaultPort", c.prop(&plain, "IsDefaultPort"), "True");
    let relative_kind = en(&mut c, "System.UriKind", "Relative");
    let rel = must(c.new_object("System.Uri", &[s("/x/y"), relative_kind]));
    assert_value!(c, "IsAbsoluteUri", c.prop(&rel, "IsAbsoluteUri"), "False");
    assert_error!(
        "invalid",
        c.new_object("System.Uri", &[s("not a uri")]),
        "UriFormatException"
    );
    let base = must(c.new_object("System.Uri", &[s("http://h/a/b/")]));
    let joined = must(c.new_object("System.Uri", &[base, s("../c")]));
    assert_value!(
        c,
        "relative resolution",
        c.prop(&joined, "AbsoluteUri"),
        "http://h/a/c"
    );
    assert_value!(
        c,
        "EscapeDataString",
        c.static_call("System.Uri", "EscapeDataString", &[s("a b&c/d")]),
        "a%20b%26c%2Fd"
    );
    assert_value!(
        c,
        "EscapeDataString utf8",
        c.static_call("System.Uri", "EscapeDataString", &[s("\u{e9}")]),
        "%C3%A9"
    );
    assert_value!(
        c,
        "UnescapeDataString",
        c.static_call("System.Uri", "UnescapeDataString", &[s("a%20b")]),
        "a b"
    );
    let absolute = en(&mut c, "System.UriKind", "Absolute");
    assert_value!(
        c,
        "IsWellFormedUriString",
        c.static_call(
            "System.Uri",
            "IsWellFormedUriString",
            &[s("http://a.b"), absolute.clone()]
        ),
        "True"
    );
    assert_value!(
        c,
        "IsWellFormedUriString space",
        c.static_call(
            "System.Uri",
            "IsWellFormedUriString",
            &[s("http://a b"), absolute.clone()]
        ),
        "False"
    );
    let (r, _cell) = out();
    assert_value!(
        c,
        "TryCreate invalid",
        c.static_call("System.Uri", "TryCreate", &[s("not a uri"), absolute, r]),
        "False"
    );
    assert_value!(
        c,
        "scheme constant",
        c.static_get("System.Uri", "UriSchemeHttps"),
        "https"
    );
    let builder = must(c.new_object(
        "System.UriBuilder",
        &[s("https"), s("example.com"), i(443), s("/x")],
    ));
    assert_value!(
        c,
        "builder default port",
        c.call(&builder, "ToString", &[]),
        "https://example.com/x"
    );
    let builder = must(c.new_object("System.UriBuilder", &[s("http://h/p")]));
    assert_value!(c, "builder path", c.prop(&builder, "Path"), "/p");
    if let Value::Instance(instance) = &builder {
        must(
            instance
                .set_property("Query", s("a=1"), &mut c)
                .map(|_| Value::Null),
        );
        must(
            instance
                .set_property("Port", i(8080), &mut c)
                .map(|_| Value::Null),
        );
    }
    assert_value!(
        c,
        "builder query",
        c.call(&builder, "ToString", &[]),
        "http://h:8080/p?a=1"
    );
    let built = must(c.prop(&builder, "Uri"));
    assert_value!(c, "builder Uri", c.prop(&built, "Host"), "h");
}

#[test]
fn regular_expressions() {
    let mut c = ctx();
    let rx = "System.Text.RegularExpressions.Regex";
    assert_value!(
        c,
        "IsMatch",
        c.static_call(rx, "IsMatch", &[s("abc123"), s("\\d+")]),
        "True"
    );
    let m = must(c.static_call(rx, "Match", &[s("abc123"), s("\\d+")]));
    assert_value!(c, "Match Value", c.prop(&m, "Value"), "123");
    assert_value!(c, "Match Index", c.prop(&m, "Index"), "3");
    assert_value!(c, "Match Length", c.prop(&m, "Length"), "3");
    assert_value!(c, "Match Success", c.prop(&m, "Success"), "True");
    let none = must(c.static_call(rx, "Match", &[s("abc"), s("\\d+")]));
    assert_value!(c, "no match", c.prop(&none, "Success"), "False");
    let all = must(c.static_call(rx, "Matches", &[s("a1b22c333"), s("\\d+")]));
    assert_value!(c, "Matches count", c.prop(&all, "Count"), "3");
    assert_value!(
        c,
        "Matches values",
        {
            let first = idx(&mut c, &all, i(2)).unwrap();
            c.prop(&first, "Value")
        },
        "333"
    );
    assert_value!(
        c,
        "Replace",
        c.static_call(rx, "Replace", &[s("hello world"), s("o"), s("0")]),
        "hell0 w0rld"
    );
    assert_value!(
        c,
        "Replace groups",
        c.static_call(
            rx,
            "Replace",
            &[s("John Smith"), s("(\\w+) (\\w+)"), s("$2, $1")]
        ),
        "Smith, John"
    );
    assert_value!(
        c,
        "Replace braces",
        c.static_call(rx, "Replace", &[s("abc"), s("(b)"), s("[${1}]")]),
        "a[b]c"
    );
    assert_value!(
        c,
        "Replace whole",
        c.static_call(rx, "Replace", &[s("abc"), s("b"), s("[$0]")]),
        "a[b]c"
    );
    assert_value!(
        c,
        "Split",
        c.static_call(rx, "Split", &[s("a1b2c3"), s("\\d")]),
        "[a,b,c,]"
    );
    assert_value!(
        c,
        "Split captures",
        c.static_call(rx, "Split", &[s("a-b"), s("(-)")]),
        "[a,-,b]"
    );
    let named = must(c.static_call(
        rx,
        "Match",
        &[s("2024-01-15"), s("(?<y>\\d{4})-(?<m>\\d{2})")],
    ));
    let groups = must(c.prop(&named, "Groups"));
    assert_value!(
        c,
        "named group",
        {
            let g = idx(&mut c, &groups, s("y")).unwrap();
            c.prop(&g, "Value")
        },
        "2024"
    );
    assert_value!(
        c,
        "numbered group",
        {
            let g = idx(&mut c, &groups, i(2)).unwrap();
            c.prop(&g, "Value")
        },
        "01"
    );
    assert_value!(
        c,
        "group zero",
        {
            let g = idx(&mut c, &groups, i(0)).unwrap();
            c.prop(&g, "Value")
        },
        "2024-01"
    );
    assert_value!(c, "Groups count", c.prop(&groups, "Count"), "3");
    let ignore = en(
        &mut c,
        "System.Text.RegularExpressions.RegexOptions",
        "IgnoreCase",
    );
    assert_value!(
        c,
        "IgnoreCase",
        c.static_call(rx, "IsMatch", &[s("ABC"), s("abc"), ignore]),
        "True"
    );
    assert_value!(
        c,
        "Escape",
        c.static_call(rx, "Escape", &[s("a.b*c")]),
        "a\\.b\\*c"
    );
    assert_value!(
        c,
        "Unescape",
        c.static_call(rx, "Unescape", &[s("a\\.b")]),
        "a.b"
    );
    assert_value!(
        c,
        "dollar before newline",
        c.static_call(rx, "IsMatch", &[s("abc\n"), s("c$")]),
        "True"
    );
    let multiline = en(
        &mut c,
        "System.Text.RegularExpressions.RegexOptions",
        "Multiline",
    );
    let lines = must(c.static_call(rx, "Matches", &[s("a\nb"), s("^\\w$"), multiline]));
    assert_value!(c, "Multiline", c.prop(&lines, "Count"), "2");
    assert_value!(
        c,
        "lookahead",
        c.static_call(rx, "Replace", &[s("foobar"), s("foo(?=bar)"), s("X")]),
        "Xbar"
    );
    assert_value!(
        c,
        "backreference",
        c.static_call(rx, "IsMatch", &[s("aa"), s("(\\w)\\1")]),
        "True"
    );
    let single = en(
        &mut c,
        "System.Text.RegularExpressions.RegexOptions",
        "Singleline",
    );
    assert_value!(
        c,
        "Singleline",
        {
            let r = must(c.static_call(rx, "Match", &[s("a\nb"), s("a.b"), single]));
            c.prop(&r, "Success")
        },
        "True"
    );
    let explicit = en(
        &mut c,
        "System.Text.RegularExpressions.RegexOptions",
        "ExplicitCapture",
    );
    let capture = must(c.static_call(rx, "Match", &[s("ab"), s("(a)(?<n>b)"), explicit]));
    let capture_groups = must(c.prop(&capture, "Groups"));
    assert_value!(c, "ExplicitCapture", c.prop(&capture_groups, "Count"), "2");
    let compiled = must(c.new_object(rx, &[s("b+")]));
    let found = must(c.call(&compiled, "Match", &[s("abbbc")]));
    assert_value!(c, "instance Match", c.prop(&found, "Length"), "3");
    let next = must(c.call(&found, "NextMatch", &[]));
    assert_value!(c, "NextMatch", c.prop(&next, "Success"), "False");
    let names_regex = must(c.new_object(rx, &[s("(a)(?<n>b)")]));
    assert_value!(
        c,
        "GetGroupNames",
        c.call(&names_regex, "GetGroupNames", &[]),
        "[0,1,n]"
    );
    assert_value!(
        c,
        "instance Replace",
        c.call(&compiled, "Replace", &[s("abbc"), s("-")]),
        "a-c"
    );
    let single_a = must(c.new_object(rx, &[s("a")]));
    assert_value!(
        c,
        "instance Replace count",
        c.call(&single_a, "Replace", &[s("aaa"), s("b"), i(2)]),
        "bba"
    );
    assert_value!(c, "ToString", c.call(&compiled, "ToString", &[]), "b+");
    assert_value!(c, "Match ToString", c.call(&found, "ToString", &[]), "bbb");
    assert_error!(
        "invalid pattern",
        c.new_object(rx, &[s("(")]),
        "ArgumentException"
    );
    let cast = must(c.convert_to(&s("a+"), "System.Text.RegularExpressions.Regex"));
    assert_value!(c, "cast", c.call(&cast, "IsMatch", &[s("caat")]), "True");
}

#[test]
fn lists() {
    let mut c = ctx();
    let list_type = "System.Collections.Generic.List`1";
    let list = must(c.new_generic(list_type, &["System.Int32"], &[]));
    for n in [3, 1, 2] {
        must(c.call(&list, "Add", &[i(n)]));
    }
    assert_value!(c, "Count", c.prop(&list, "Count"), "3");
    assert_value!(
        c,
        "enumeration",
        Ok::<Value, RuntimeError>(list.clone()),
        "[3,1,2]"
    );
    assert_value!(c, "Contains", c.call(&list, "Contains", &[i(2)]), "True");
    assert_value!(
        c,
        "Contains missing",
        c.call(&list, "Contains", &[i(5)]),
        "False"
    );
    assert_value!(c, "IndexOf", c.call(&list, "IndexOf", &[i(2)]), "2");
    assert_value!(c, "indexer", idx(&mut c, &list, i(0)), "3");
    must(set_idx(&mut c, &list, i(0), i(7)));
    assert_value!(c, "indexer set", idx(&mut c, &list, i(0)), "7");
    assert_error!(
        "indexer range",
        idx(&mut c, &list, i(9)),
        "ArgumentOutOfRangeException"
    );
    must(c.call(&list, "Sort", &[]));
    assert_value!(
        c,
        "Sort",
        Ok::<Value, RuntimeError>(list.clone()),
        "[1,2,7]"
    );
    must(c.call(&list, "Reverse", &[]));
    assert_value!(
        c,
        "Reverse",
        Ok::<Value, RuntimeError>(list.clone()),
        "[7,2,1]"
    );
    must(c.call(&list, "Insert", &[i(1), i(9)]));
    assert_value!(
        c,
        "Insert",
        Ok::<Value, RuntimeError>(list.clone()),
        "[7,9,2,1]"
    );
    must(c.call(&list, "RemoveAt", &[i(0)]));
    assert_value!(
        c,
        "RemoveAt",
        Ok::<Value, RuntimeError>(list.clone()),
        "[9,2,1]"
    );
    assert_value!(c, "Remove", c.call(&list, "Remove", &[i(2)]), "True");
    assert_value!(
        c,
        "Remove missing",
        c.call(&list, "Remove", &[i(42)]),
        "False"
    );
    must(c.call(&list, "AddRange", &[ints(&[4, 5])]));
    assert_value!(
        c,
        "AddRange",
        Ok::<Value, RuntimeError>(list.clone()),
        "[9,1,4,5]"
    );
    assert_value!(
        c,
        "GetRange",
        c.call(&list, "GetRange", &[i(1), i(2)]),
        "[1,4]"
    );
    assert_value!(c, "ToArray", c.call(&list, "ToArray", &[]), "[9,1,4,5]");
    must(c.call(&list, "Clear", &[]));
    assert_value!(c, "Clear", c.prop(&list, "Count"), "0");
    let strings = must(c.new_generic(list_type, &["System.String"], &[]));
    must(c.call(&strings, "Add", &[i(5)]));
    assert_value!(c, "converted element", idx(&mut c, &strings, i(0)), "5");
    let from_array = must(c.new_generic(list_type, &["System.Int32"], &[ints(&[1, 2, 3])]));
    assert_value!(c, "ctor from array", c.prop(&from_array, "Count"), "3");
    let with_capacity = must(c.new_generic(list_type, &["System.Int32"], &[i(10)]));
    assert_value!(c, "ctor capacity", c.prop(&with_capacity, "Count"), "0");
    let found = must(c.call(&from_array, "BinarySearch", &[i(2)]));
    assert_eq!(c.text(&found), "1");
}

#[test]
fn dictionaries_and_sets() {
    let mut c = ctx();
    let dict_type = "System.Collections.Generic.Dictionary`2";
    let dict = must(c.new_generic(dict_type, &["System.String", "System.Int32"], &[]));
    must(c.call(&dict, "Add", &[s("a"), i(1)]));
    assert_value!(
        c,
        "ContainsKey",
        c.call(&dict, "ContainsKey", &[s("a")]),
        "True"
    );
    assert_value!(
        c,
        "ContainsKey case",
        c.call(&dict, "ContainsKey", &[s("A")]),
        "False"
    );
    assert_value!(c, "indexer", idx(&mut c, &dict, s("a")), "1");
    must(set_idx(&mut c, &dict, s("b"), i(2)));
    assert_value!(c, "Count", c.prop(&dict, "Count"), "2");
    assert_value!(c, "Keys", c.prop(&dict, "Keys"), "[a,b]");
    assert_value!(c, "Values", c.prop(&dict, "Values"), "[1,2]");
    let (r, cell) = out();
    assert_value!(
        c,
        "TryGetValue",
        c.call(&dict, "TryGetValue", &[s("b"), r]),
        "True"
    );
    assert_eq!(show(&mut c, &cell.read().clone()), "2");
    let (r, _cell) = out();
    assert_value!(
        c,
        "TryGetValue missing",
        c.call(&dict, "TryGetValue", &[s("z"), r]),
        "False"
    );
    assert_error!(
        "duplicate Add",
        c.call(&dict, "Add", &[s("a"), i(9)]),
        "ArgumentException"
    );
    assert_error!(
        "missing key",
        idx(&mut c, &dict, s("zzz")),
        "KeyNotFoundException"
    );
    assert_value!(c, "Remove", c.call(&dict, "Remove", &[s("a")]), "True");
    assert_value!(c, "Count after Remove", c.prop(&dict, "Count"), "1");
    let comparer = en(&mut c, "System.StringComparer", "OrdinalIgnoreCase");
    let folded = must(c.new_generic(dict_type, &["System.String", "System.Int32"], &[comparer]));
    must(c.call(&folded, "Add", &[s("Key"), i(1)]));
    assert_value!(
        c,
        "ignore case ContainsKey",
        c.call(&folded, "ContainsKey", &[s("KEY")]),
        "True"
    );

    let set_type = "System.Collections.Generic.HashSet`1";
    let set = must(c.new_generic(set_type, &["System.Int32"], &[]));
    assert_value!(c, "Add new", c.call(&set, "Add", &[i(1)]), "True");
    assert_value!(c, "Add duplicate", c.call(&set, "Add", &[i(1)]), "False");
    assert_value!(c, "set Count", c.prop(&set, "Count"), "1");
    must(c.call(&set, "UnionWith", &[ints(&[2, 3])]));
    assert_value!(c, "UnionWith", c.prop(&set, "Count"), "3");
    must(c.call(&set, "IntersectWith", &[ints(&[2, 3, 4])]));
    assert_value!(c, "IntersectWith", c.prop(&set, "Count"), "2");
    must(c.call(&set, "ExceptWith", &[ints(&[2])]));
    assert_value!(
        c,
        "ExceptWith",
        Ok::<Value, RuntimeError>(set.clone()),
        "[3]"
    );
    assert_value!(
        c,
        "SetEquals",
        c.call(&set, "SetEquals", &[ints(&[3])]),
        "True"
    );
    assert_value!(c, "set Contains", c.call(&set, "Contains", &[i(3)]), "True");
    let distinct = must(c.new_generic(set_type, &["System.Int32"], &[ints(&[1, 2, 2, 3])]));
    assert_value!(c, "ctor dedupes", c.prop(&distinct, "Count"), "3");
    assert_value!(
        c,
        "set Remove",
        c.call(&distinct, "Remove", &[i(1)]),
        "True"
    );
}

#[test]
fn queues_stacks_and_others() {
    let mut c = ctx();
    let queue = must(c.new_generic("System.Collections.Generic.Queue`1", &["System.Int32"], &[]));
    for n in [1, 2, 3] {
        must(c.call(&queue, "Enqueue", &[i(n)]));
    }
    assert_value!(c, "Dequeue", c.call(&queue, "Dequeue", &[]), "1");
    assert_value!(c, "Peek", c.call(&queue, "Peek", &[]), "2");
    assert_value!(c, "queue Count", c.prop(&queue, "Count"), "2");
    must(c.call(&queue, "Clear", &[]));
    assert_error!(
        "Dequeue empty",
        c.call(&queue, "Dequeue", &[]),
        "InvalidOperationException"
    );
    let (r, _cell) = out();
    assert_value!(
        c,
        "TryDequeue empty",
        c.call(&queue, "TryDequeue", &[r]),
        "False"
    );

    let stack = must(c.new_generic("System.Collections.Generic.Stack`1", &["System.Int32"], &[]));
    for n in [1, 2, 3] {
        must(c.call(&stack, "Push", &[i(n)]));
    }
    assert_value!(c, "Pop", c.call(&stack, "Pop", &[]), "3");
    assert_value!(c, "stack Peek", c.call(&stack, "Peek", &[]), "2");
    assert_value!(c, "stack ToArray", c.call(&stack, "ToArray", &[]), "[2,1]");
    assert_value!(
        c,
        "stack enumeration",
        Ok::<Value, RuntimeError>(stack.clone()),
        "[2,1]"
    );

    let arraylist = must(c.new_object("System.Collections.ArrayList", &[]));
    assert_value!(
        c,
        "ArrayList Add index",
        c.call(&arraylist, "Add", &[s("x")]),
        "0"
    );
    assert_value!(
        c,
        "ArrayList Add second",
        c.call(&arraylist, "Add", &[s("y")]),
        "1"
    );
    assert_value!(
        c,
        "ArrayList Contains",
        c.call(&arraylist, "Contains", &[s("y")]),
        "True"
    );
    assert_value!(c, "ArrayList Count", c.prop(&arraylist, "Count"), "2");
    let unsorted = must(c.new_object("System.Collections.ArrayList", &[ints(&[3, 1, 2])]));
    must(c.call(&unsorted, "Sort", &[]));
    assert_value!(
        c,
        "ArrayList Sort",
        Ok::<Value, RuntimeError>(unsorted),
        "[1,2,3]"
    );

    let table = must(c.new_object("System.Collections.Hashtable", &[]));
    must(c.call(&table, "Add", &[s("a"), i(1)]));
    // `[Hashtable]::new()` compares keys with case, unlike `@{}`.
    assert_value!(
        c,
        "Hashtable ContainsKey with case",
        c.call(&table, "ContainsKey", &[s("A")]),
        "False"
    );
    assert_value!(c, "Hashtable Count", c.prop(&table, "Count"), "1");
    assert_error!(
        "Hashtable duplicate",
        c.call(&table, "Add", &[s("a"), i(2)]),
        "ArgumentException"
    );
    must(c.call(&table, "Remove", &[s("a")]));
    assert_value!(c, "Hashtable Remove", c.prop(&table, "Count"), "0");

    let ordered = must(c.new_object("System.Collections.Specialized.OrderedDictionary", &[]));
    must(c.call(&ordered, "Add", &[s("b"), i(2)]));
    must(c.call(&ordered, "Insert", &[i(0), s("a"), i(1)]));
    assert_value!(
        c,
        "OrderedDictionary Keys",
        c.prop(&ordered, "Keys"),
        "[a,b]"
    );

    let sorted = must(c.new_generic(
        "System.Collections.Generic.SortedDictionary`2",
        &["System.String", "System.Int32"],
        &[],
    ));
    for (k, v) in [("b", 2), ("a", 1), ("c", 3)] {
        must(c.call(&sorted, "Add", &[s(k), i(v)]));
    }
    assert_value!(
        c,
        "SortedDictionary Keys",
        c.prop(&sorted, "Keys"),
        "[a,b,c]"
    );
    let sorted_list = must(c.new_object("System.Collections.SortedList", &[]));
    must(c.call(&sorted_list, "Add", &[s("z"), i(1)]));
    must(c.call(&sorted_list, "Add", &[s("m"), i(2)]));
    assert_value!(c, "SortedList Keys", c.prop(&sorted_list, "Keys"), "[m,z]");

    let linked = must(c.new_generic(
        "System.Collections.Generic.LinkedList`1",
        &["System.Int32"],
        &[],
    ));
    must(c.call(&linked, "AddLast", &[i(1)]));
    must(c.call(&linked, "AddFirst", &[i(0)]));
    assert_value!(
        c,
        "LinkedList",
        Ok::<Value, RuntimeError>(linked.clone()),
        "[0,1]"
    );
    must(c.call(&linked, "RemoveFirst", &[]));
    assert_value!(c, "LinkedList RemoveFirst", c.prop(&linked, "Count"), "1");

    let pair = must(c.new_generic(
        "System.Collections.Generic.KeyValuePair`2",
        &["System.String", "System.Int32"],
        &[s("a"), i(1)],
    ));
    assert_value!(c, "KeyValuePair Key", c.prop(&pair, "Key"), "a");
    assert_value!(c, "KeyValuePair Value", c.prop(&pair, "Value"), "1");
    let collection = must(c.new_generic(
        "System.Collections.ObjectModel.Collection`1",
        &["System.Int32"],
        &[],
    ));
    must(c.call(&collection, "Add", &[i(1)]));
    assert_value!(c, "Collection Count", c.prop(&collection, "Count"), "1");
}

#[cfg(unix)]
#[test]
fn path_functions() {
    let mut c = ctx();
    let p = "System.IO.Path";
    assert_value!(
        c,
        "Combine",
        c.static_call(p, "Combine", &[s("a"), s("b")]),
        "a/b"
    );
    assert_value!(
        c,
        "Combine rooted",
        c.static_call(p, "Combine", &[s("/a"), s("/b")]),
        "/b"
    );
    assert_value!(
        c,
        "Combine three",
        c.static_call(p, "Combine", &[s("a"), s("b"), s("c")]),
        "a/b/c"
    );
    assert_value!(
        c,
        "GetFileName",
        c.static_call(p, "GetFileName", &[s("/a/b.txt")]),
        "b.txt"
    );
    assert_value!(
        c,
        "GetExtension",
        c.static_call(p, "GetExtension", &[s("/a/b.txt")]),
        ".txt"
    );
    assert_value!(
        c,
        "GetFileNameWithoutExtension",
        c.static_call(p, "GetFileNameWithoutExtension", &[s("/a/b.txt")]),
        "b"
    );
    assert_value!(
        c,
        "GetDirectoryName",
        c.static_call(p, "GetDirectoryName", &[s("/a/b.txt")]),
        "/a"
    );
    assert_value!(
        c,
        "GetDirectoryName root",
        c.static_call(p, "GetDirectoryName", &[s("/")]),
        "$null"
    );
    assert_value!(
        c,
        "IsPathRooted",
        c.static_call(p, "IsPathRooted", &[s("/a")]),
        "True"
    );
    assert_value!(
        c,
        "IsPathRooted relative",
        c.static_call(p, "IsPathRooted", &[s("a")]),
        "False"
    );
    assert_value!(
        c,
        "ChangeExtension",
        c.static_call(p, "ChangeExtension", &[s("a.txt"), s(".md")]),
        "a.md"
    );
    assert_value!(
        c,
        "HasExtension",
        c.static_call(p, "HasExtension", &[s("a.txt")]),
        "True"
    );
    assert_value!(
        c,
        "GetRelativePath",
        c.static_call(p, "GetRelativePath", &[s("/a/b"), s("/a/c/d")]),
        "../c/d"
    );
    assert_value!(
        c,
        "DirectorySeparatorChar",
        c.static_get(p, "DirectorySeparatorChar"),
        "/"
    );
    assert_value!(
        c,
        "TrimEndingDirectorySeparator",
        c.static_call(p, "TrimEndingDirectorySeparator", &[s("/a/b/")]),
        "/a/b"
    );
    assert_value!(
        c,
        "Join",
        c.static_call(p, "Join", &[s("a"), s("b")]),
        "a/b"
    );
    assert_value!(
        c,
        "GetFullPath absolute",
        c.static_call(p, "GetFullPath", &[s("/a/../b")]),
        "/b"
    );
    // The process directory may end with a separator, as `TMPDIR` on macOS.
    let dir = c.process_directory_text();
    let full = must(c.static_call(p, "GetFullPath", &[s("x")]));
    assert_eq!(c.text(&full), format!("{}/x", dir.trim_end_matches('/')));
    let temp = must(c.static_call(p, "GetTempPath", &[]));
    assert!(c.text(&temp).ends_with('/'));
    let random = must(c.static_call(p, "GetRandomFileName", &[]));
    assert_eq!(c.text(&random).len(), 12);
}

trait DirectoryText {
    fn process_directory_text(&self) -> String;
}

impl DirectoryText for TestContext {
    fn process_directory_text(&self) -> String {
        use nurt_ps_runtime::context::CallContext;
        self.process_directory().to_string_lossy().into_owned()
    }
}

#[cfg(unix)]
#[test]
fn file_and_directory_operations() {
    let temp = tempfile::tempdir().unwrap();
    let mut c = ctx();
    c.set_dir(temp.path().to_path_buf());
    let f = "System.IO.File";
    let dir = "System.IO.Directory";
    must(c.static_call(f, "WriteAllText", &[s("a.txt"), s("hello")]));
    assert_value!(
        c,
        "ReadAllText",
        c.static_call(f, "ReadAllText", &[s("a.txt")]),
        "hello"
    );
    assert_value!(
        c,
        "Exists",
        c.static_call(f, "Exists", &[s("a.txt")]),
        "True"
    );
    assert_value!(
        c,
        "Exists missing",
        c.static_call(f, "Exists", &[s("nope.txt")]),
        "False"
    );
    assert_error!(
        "ReadAllText missing",
        c.static_call(f, "ReadAllText", &[s("nope.txt")]),
        "FileNotFoundException"
    );
    must(c.static_call(f, "WriteAllText", &[s("b.txt"), s("x\ny\r\nz")]));
    assert_value!(
        c,
        "ReadAllLines",
        c.static_call(f, "ReadAllLines", &[s("b.txt")]),
        "[x,y,z]"
    );
    must(c.static_call(f, "WriteAllLines", &[s("c.txt"), arr(vec![s("p"), s("q")])]));
    assert_value!(
        c,
        "WriteAllLines",
        c.static_call(f, "ReadAllText", &[s("c.txt")]),
        "p\nq\n"
    );
    must(c.static_call(f, "AppendAllText", &[s("a.txt"), s(" world")]));
    assert_value!(
        c,
        "AppendAllText",
        c.static_call(f, "ReadAllText", &[s("a.txt")]),
        "hello world"
    );
    assert_value!(
        c,
        "ReadAllBytes",
        {
            let data = must(c.static_call(f, "ReadAllBytes", &[s("a.txt")]));
            c.prop(&data, "Length")
        },
        "11"
    );
    must(c.static_call(f, "WriteAllBytes", &[s("raw.bin"), bytes(&[1, 2, 255])]));
    assert_value!(
        c,
        "WriteAllBytes",
        c.static_call(f, "ReadAllBytes", &[s("raw.bin")]),
        "[1,2,255]"
    );
    must(c.static_call(f, "Copy", &[s("a.txt"), s("copy.txt")]));
    assert_value!(
        c,
        "Copy",
        c.static_call(f, "Exists", &[s("copy.txt")]),
        "True"
    );
    assert_error!(
        "Copy over existing",
        c.static_call(f, "Copy", &[s("a.txt"), s("copy.txt")]),
        "IOException"
    );
    must(c.static_call(f, "Copy", &[s("a.txt"), s("copy.txt"), b(true)]));
    must(c.static_call(f, "Move", &[s("copy.txt"), s("moved.txt")]));
    assert_value!(
        c,
        "Move source",
        c.static_call(f, "Exists", &[s("copy.txt")]),
        "False"
    );
    assert_value!(
        c,
        "Move target",
        c.static_call(f, "Exists", &[s("moved.txt")]),
        "True"
    );
    must(c.static_call(f, "Delete", &[s("moved.txt")]));
    assert_value!(
        c,
        "Delete",
        c.static_call(f, "Exists", &[s("moved.txt")]),
        "False"
    );
    must(c.static_call(f, "Delete", &[s("never-existed.txt")]));
    let bom = utf8(&mut c);
    must(c.static_call(f, "WriteAllText", &[s("bom.txt"), s("x"), bom]));
    assert_value!(
        c,
        "BOM bytes",
        c.static_call(f, "ReadAllBytes", &[s("bom.txt")]),
        "[239,187,191,120]"
    );
    assert_value!(
        c,
        "BOM stripped",
        c.static_call(f, "ReadAllText", &[s("bom.txt")]),
        "x"
    );
    assert_value!(
        c,
        "Directory missing",
        c.static_call(dir, "Exists", &[s("sub")]),
        "False"
    );
    let created = must(c.static_call(dir, "CreateDirectory", &[s("sub")]));
    assert_value!(c, "CreateDirectory", c.prop(&created, "Name"), "sub");
    assert_value!(
        c,
        "Directory exists",
        c.static_call(dir, "Exists", &[s("sub")]),
        "True"
    );
    must(c.static_call(f, "WriteAllText", &[s("sub/x.log"), s("1")]));
    must(c.static_call(f, "WriteAllText", &[s("sub/y.txt"), s("2")]));
    assert_value!(
        c,
        "GetFiles pattern",
        c.static_call(dir, "GetFiles", &[s("sub"), s("*.log")]),
        "[sub/x.log]"
    );
    assert_value!(
        c,
        "GetFiles all",
        c.static_call(dir, "GetFiles", &[s("sub")]),
        "[sub/x.log,sub/y.txt]"
    );
    let all_dirs = en(&mut c, "System.IO.SearchOption", "AllDirectories");
    must(c.static_call(dir, "CreateDirectory", &[s("sub/deep")]));
    must(c.static_call(f, "WriteAllText", &[s("sub/deep/z.txt"), s("3")]));
    assert_value!(
        c,
        "GetFiles recursive",
        {
            let r = must(c.static_call(dir, "GetFiles", &[s("sub"), s("*.txt"), all_dirs]));
            c.prop(&r, "Length")
        },
        "2"
    );
    assert_value!(
        c,
        "GetDirectories",
        c.static_call(dir, "GetDirectories", &[s("sub")]),
        "[sub/deep]"
    );
    assert_error!(
        "Delete non-empty",
        c.static_call(dir, "Delete", &[s("sub")]),
        "IOException"
    );
    must(c.static_call(dir, "Delete", &[s("sub"), b(true)]));
    assert_value!(
        c,
        "Delete recursive",
        c.static_call(dir, "Exists", &[s("sub")]),
        "False"
    );

    let info = must(c.new_object("System.IO.FileInfo", &[s("a.txt")]));
    assert_value!(c, "FileInfo Name", c.prop(&info, "Name"), "a.txt");
    assert_value!(c, "FileInfo Extension", c.prop(&info, "Extension"), ".txt");
    assert_value!(c, "FileInfo Exists", c.prop(&info, "Exists"), "True");
    assert_value!(c, "FileInfo Length", c.prop(&info, "Length"), "11");
    assert_value!(
        c,
        "FileInfo ToString",
        c.call(&info, "ToString", &[]),
        "a.txt"
    );
    let full = must(c.prop(&info, "FullName"));
    assert_eq!(
        c.text(&full),
        format!("{}/a.txt", temp.path().to_string_lossy())
    );
    let parent = must(c.prop(&info, "DirectoryName"));
    assert_eq!(c.text(&parent), temp.path().to_string_lossy());
    let written = must(c.prop(&info, "LastWriteTimeUtc"));
    let year = must(c.prop(&written, "Year"));
    assert!(c.text(&year).parse::<i32>().unwrap() >= 2024);
    let missing = must(c.new_object("System.IO.FileInfo", &[s("ghost.txt")]));
    assert_value!(c, "FileInfo missing", c.prop(&missing, "Exists"), "False");
    assert_error!(
        "FileInfo missing Length",
        c.prop(&missing, "Length"),
        "FileNotFoundException"
    );
    let dir_info = must(c.new_object("System.IO.DirectoryInfo", &[s(".")]));
    assert_value!(
        c,
        "DirectoryInfo Exists",
        c.prop(&dir_info, "Exists"),
        "True"
    );
}

#[test]
fn streams_and_readers() {
    let temp = tempfile::tempdir().unwrap();
    let mut c = ctx();
    c.set_dir(temp.path().to_path_buf());
    let ms = must(c.new_object("System.IO.MemoryStream", &[]));
    must(c.call(&ms, "Write", &[bytes(&[1, 2, 3]), i(0), i(3)]));
    assert_value!(c, "MemoryStream Length", c.prop(&ms, "Length"), "3");
    assert_value!(c, "MemoryStream Position", c.prop(&ms, "Position"), "3");
    let begin = en(&mut c, "System.IO.SeekOrigin", "Begin");
    assert_value!(c, "Seek", c.call(&ms, "Seek", &[l(0), begin.clone()]), "0");
    assert_value!(c, "ReadByte", c.call(&ms, "ReadByte", &[]), "1");
    let buffer = bytes(&[0, 0, 0]);
    assert_value!(
        c,
        "Read",
        c.call(&ms, "Read", &[buffer.clone(), i(0), i(3)]),
        "2"
    );
    assert_eq!(show(&mut c, &buffer), "[2,3,0]");
    assert_value!(c, "ToArray", c.call(&ms, "ToArray", &[]), "[1,2,3]");
    assert_value!(c, "CanSeek", c.prop(&ms, "CanSeek"), "True");
    must(c.call(&ms, "SetLength", &[l(1)]));
    assert_value!(c, "SetLength", c.prop(&ms, "Length"), "1");

    let reader = must(c.new_object("System.IO.StringReader", &[s("a\nb\r\nc")]));
    assert_value!(c, "ReadLine 1", c.call(&reader, "ReadLine", &[]), "a");
    assert_value!(c, "ReadLine 2", c.call(&reader, "ReadLine", &[]), "b");
    assert_value!(c, "Peek", c.call(&reader, "Peek", &[]), "99");
    assert_value!(c, "ReadToEnd", c.call(&reader, "ReadToEnd", &[]), "c");
    assert_value!(c, "ReadLine end", c.call(&reader, "ReadLine", &[]), "$null");
    assert_value!(c, "Peek end", c.call(&reader, "Peek", &[]), "-1");

    let writer = must(c.new_object("System.IO.StringWriter", &[]));
    must(c.call(&writer, "WriteLine", &[s("a")]));
    must(c.call(&writer, "Write", &[s("b")]));
    assert_value!(
        c,
        "StringWriter",
        c.call(&writer, "ToString", &[]),
        &format!("a{NL}b")
    );
    must(c.call(&writer, "WriteLine", &[s("{0}-{1}"), i(1), i(2)]));
    assert_value!(
        c,
        "StringWriter format",
        c.call(&writer, "ToString", &[]),
        &format!("a{NL}b1-2{NL}")
    );

    let file_writer = must(c.new_object("System.IO.StreamWriter", &[s("w.txt")]));
    must(c.call(&file_writer, "WriteLine", &[s("hi")]));
    must(c.call(&file_writer, "Close", &[]));
    assert_value!(
        c,
        "StreamWriter content",
        c.static_call("System.IO.File", "ReadAllText", &[s("w.txt")]),
        &format!("hi{NL}")
    );
    let file_reader = must(c.new_object("System.IO.StreamReader", &[s("w.txt")]));
    assert_value!(
        c,
        "StreamReader line",
        c.call(&file_reader, "ReadLine", &[]),
        "hi"
    );
    assert_value!(
        c,
        "EndOfStream",
        c.prop(&file_reader, "EndOfStream"),
        "True"
    );
    must(c.call(&file_reader, "Close", &[]));

    let create = en(&mut c, "System.IO.FileMode", "Create");
    let stream = must(c.new_object("System.IO.FileStream", &[s("f.bin"), create]));
    must(c.call(&stream, "WriteByte", &[i(1)]));
    must(c.call(&stream, "Write", &[bytes(&[2, 3]), i(0), i(2)]));
    must(c.call(&stream, "Close", &[]));
    assert_value!(
        c,
        "FileStream bytes",
        c.static_call("System.IO.File", "ReadAllBytes", &[s("f.bin")]),
        "[1,2,3]"
    );
    let reopened = must(c.static_call("System.IO.File", "OpenRead", &[s("f.bin")]));
    assert_value!(
        c,
        "OpenRead ReadByte",
        c.call(&reopened, "ReadByte", &[]),
        "1"
    );
    assert_value!(c, "OpenRead Length", c.prop(&reopened, "Length"), "3");

    let backing = must(c.new_object("System.IO.MemoryStream", &[]));
    let binary = must(c.new_object("System.IO.BinaryWriter", std::slice::from_ref(&backing)));
    must(c.call(&binary, "Write", &[i(258)]));
    must(c.call(&binary, "Write", &[s("hi")]));
    assert_value!(
        c,
        "BinaryWriter",
        c.call(&backing, "ToArray", &[]),
        "[2,1,0,0,2,104,105]"
    );
    must(c.call(&backing, "Seek", &[l(0), begin]));
    let binary_reader = must(c.new_object("System.IO.BinaryReader", &[backing]));
    assert_value!(
        c,
        "BinaryReader int",
        c.call(&binary_reader, "ReadInt32", &[]),
        "258"
    );
    assert_value!(
        c,
        "BinaryReader string",
        c.call(&binary_reader, "ReadString", &[]),
        "hi"
    );
    assert_error!(
        "BinaryReader end",
        c.call(&binary_reader, "ReadByte", &[]),
        "EndOfStreamException"
    );
}

/// The variables of the test context (`HOME`, `USER`) are those of a Unix
/// account, and the paths of the special folders and the platform follow
/// them; on Windows the line terminator is checked by
/// `the_line_terminator_of_windows_is_crlf`.
#[cfg(unix)]
#[test]
fn environment_and_console() {
    let mut c = ctx();
    let env = "System.Environment";
    assert_value!(c, "NewLine", c.static_get(env, "NewLine"), "\n");
    assert_value!(
        c,
        "GetEnvironmentVariable",
        c.static_call(env, "GetEnvironmentVariable", &[s("HOME")]),
        "/home/user"
    );
    must(c.static_call(env, "SetEnvironmentVariable", &[s("NURT_TEST"), s("1")]));
    assert_value!(
        c,
        "Set and Get",
        c.static_call(env, "GetEnvironmentVariable", &[s("NURT_TEST")]),
        "1"
    );
    must(c.static_call(
        env,
        "SetEnvironmentVariable",
        &[s("NURT_TEST"), Value::Null],
    ));
    assert_value!(
        c,
        "Removed",
        c.static_call(env, "GetEnvironmentVariable", &[s("NURT_TEST")]),
        "$null"
    );
    assert_value!(
        c,
        "Missing",
        c.static_call(env, "GetEnvironmentVariable", &[s("NURT_MISSING")]),
        "$null"
    );
    assert_value!(
        c,
        "ExpandEnvironmentVariables",
        c.static_call(env, "ExpandEnvironmentVariables", &[s("%USER%!")]),
        "user!"
    );
    let cores = must(c.static_get(env, "ProcessorCount"));
    assert!(c.text(&cores).parse::<i32>().unwrap() > 0);
    assert_value!(
        c,
        "Is64BitOperatingSystem",
        c.static_get(env, "Is64BitOperatingSystem"),
        "True"
    );
    let home = en(&mut c, "System.Environment+SpecialFolder", "UserProfile");
    assert_value!(
        c,
        "GetFolderPath",
        c.static_call(env, "GetFolderPath", &[home]),
        "/home/user"
    );
    let app = en(
        &mut c,
        "System.Environment+SpecialFolder",
        "ApplicationData",
    );
    assert_value!(
        c,
        "ApplicationData",
        c.static_call(env, "GetFolderPath", &[app]),
        "/home/user/.config"
    );
    let name = must(c.static_get(env, "MachineName"));
    assert!(!c.text(&name).is_empty());
    let table = must(c.static_call(env, "GetEnvironmentVariables", &[]));
    if let Value::Hashtable(t) = &table {
        assert!(t.len() >= 3);
    } else {
        panic!("expected a hashtable");
    }
    let platform = must(c.static_get(env, "OSVersion"));
    assert_value!(
        c,
        "OSVersion platform",
        c.prop(&platform, "Platform"),
        "Unix"
    );

    let console = "System.Console";
    must(c.static_call(console, "WriteLine", &[s("x")]));
    assert_eq!(c.host.output, "x\n");
    must(c.static_call(console, "Write", &[s("a")]));
    must(c.static_call(console, "Write", &[s("b")]));
    assert_eq!(c.host.output, "x\nab");
    must(c.static_call(console, "WriteLine", &[]));
    must(c.static_call(console, "WriteLine", &[s("{0}-{1}"), i(1), i(2)]));
    assert_eq!(c.host.output, "x\nab\n1-2\n");
    c.host.input.push("typed".to_owned());
    assert_value!(
        c,
        "ReadLine",
        c.static_call(console, "ReadLine", &[]),
        "typed"
    );
    assert_value!(
        c,
        "ReadLine end",
        c.static_call(console, "ReadLine", &[]),
        "$null"
    );
    let red = en(&mut c, "System.ConsoleColor", "Red");
    assert_value!(
        c,
        "ConsoleColor",
        Ok::<Value, RuntimeError>(red.clone()),
        "Red"
    );
    let console_type = must(c.ty(console).map(Value::Type));
    if let Value::Type(ty) = &console_type {
        let _ = ty.set_static("ForegroundColor", red, &mut c);
    }
    assert_value!(
        c,
        "ForegroundColor",
        c.static_get(console, "ForegroundColor"),
        "Red"
    );
    must(c.static_call(console, "ResetColor", &[]));
    assert_value!(
        c,
        "ResetColor",
        c.static_get(console, "ForegroundColor"),
        "Gray"
    );
}

#[cfg(windows)]
#[test]
fn the_line_terminator_of_windows_is_crlf() {
    let mut c = ctx();
    assert_value!(
        c,
        "NewLine",
        c.static_get("System.Environment", "NewLine"),
        "\r\n"
    );
    must(c.static_call("System.Console", "WriteLine", &[s("x")]));
    assert_eq!(c.host.output, "x\r\n");
}

#[test]
fn string_builders() {
    let mut c = ctx();
    let sb = must(c.new_object("System.Text.StringBuilder", &[]));
    let first = must(c.call(&sb, "Append", &[s("a")]));
    must(c.call(&first, "Append", &[s("b")]));
    assert_value!(c, "chained Append", c.call(&sb, "ToString", &[]), "ab");
    assert_value!(c, "Length", c.prop(&sb, "Length"), "2");
    must(c.call(&sb, "AppendLine", &[s("x")]));
    assert_value!(
        c,
        "AppendLine",
        c.call(&sb, "ToString", &[]),
        &format!("abx{NL}")
    );
    must(c.call(&sb, "Insert", &[i(0), s("Z")]));
    assert_value!(
        c,
        "Insert",
        c.call(&sb, "ToString", &[]),
        &format!("Zabx{NL}")
    );
    must(c.call(&sb, "Remove", &[i(0), i(1)]));
    assert_value!(
        c,
        "Remove",
        c.call(&sb, "ToString", &[]),
        &format!("abx{NL}")
    );
    must(c.call(&sb, "Replace", &[s("a"), s("A")]));
    assert_value!(
        c,
        "Replace",
        c.call(&sb, "ToString", &[]),
        &format!("Abx{NL}")
    );
    must(c.call(&sb, "Clear", &[]));
    assert_value!(c, "Clear", c.prop(&sb, "Length"), "0");
    must(c.call(&sb, "Append", &[ch('c')]));
    must(c.call(&sb, "Append", &[i(5)]));
    must(c.call(&sb, "AppendFormat", &[s("{0}-{1}"), i(1), i(2)]));
    assert_value!(c, "Append kinds", c.call(&sb, "ToString", &[]), "c51-2");
    assert_value!(c, "indexer", idx(&mut c, &sb, i(0)), "c");
    must(set_idx(&mut c, &sb, i(0), ch('C')));
    assert_value!(
        c,
        "indexer set",
        c.call(&sb, "ToString", &[s_zero(), i(1)]),
        "C"
    );
    let seeded = must(c.new_object("System.Text.StringBuilder", &[s("seed")]));
    assert_value!(c, "seeded", c.call(&seeded, "ToString", &[]), "seed");
    must(c.call(&seeded, "Append", &[s("xyz"), i(1), i(2)]));
    assert_value!(
        c,
        "Append substring",
        c.call(&seeded, "ToString", &[]),
        "seedyz"
    );
    must(c.call(&seeded, "Append", &[ch('-'), i(3)]));
    assert_value!(
        c,
        "Append repeated",
        c.call(&seeded, "ToString", &[]),
        "seedyz---"
    );
    must(c.call(&seeded, "AppendJoin", &[s(","), ints(&[1, 2])]));
    assert_value!(
        c,
        "AppendJoin",
        c.call(&seeded, "ToString", &[]),
        "seedyz---1,2"
    );
}

fn s_zero() -> Value {
    i(0)
}

#[test]
fn secure_strings_credentials_and_wildcards() {
    let mut c = ctx();
    let secret = nurt_ps_bcl::new_secure_string("pw").unwrap();
    assert_value!(c, "SecureString Length", c.prop(&secret, "Length"), "2");
    assert_eq!(
        nurt_ps_bcl::secure_string_text(&secret),
        Some("pw".to_owned())
    );
    must(c.call(&secret, "AppendChar", &[ch('!')]));
    assert_eq!(
        nurt_ps_bcl::secure_string_text(&secret),
        Some("pw!".to_owned())
    );
    let copy = must(c.call(&secret, "Copy", &[]));
    must(c.call(&copy, "MakeReadOnly", &[]));
    assert_error!(
        "read-only",
        c.call(&copy, "AppendChar", &[ch('x')]),
        "InvalidOperationException"
    );
    assert_value!(c, "IsReadOnly", c.call(&copy, "IsReadOnly", &[]), "True");
    let cred = must(c.new_object(
        "System.Management.Automation.PSCredential",
        &[s("DOM\\u"), secret.clone()],
    ));
    assert_value!(c, "UserName", c.prop(&cred, "UserName"), "DOM\\u");
    let net = must(c.call(&cred, "GetNetworkCredential", &[]));
    assert_value!(c, "Password", c.prop(&net, "Password"), "pw!");
    assert_value!(c, "Domain", c.prop(&net, "Domain"), "DOM");
    assert_value!(
        c,
        "NetworkCredential UserName",
        c.prop(&net, "UserName"),
        "u"
    );
    assert_error!(
        "plain password",
        c.new_object(
            "System.Management.Automation.PSCredential",
            &[s("u"), s("p")]
        ),
        "MethodException"
    );

    let ignore = en(
        &mut c,
        "System.Management.Automation.WildcardOptions",
        "IgnoreCase",
    );
    let pattern = must(c.new_object(
        "System.Management.Automation.WildcardPattern",
        &[s("a*"), ignore],
    ));
    assert_value!(
        c,
        "wildcard ignore case",
        c.call(&pattern, "IsMatch", &[s("ABC")]),
        "True"
    );
    let strict = must(c.new_object("System.Management.Automation.WildcardPattern", &[s("a*")]));
    assert_value!(
        c,
        "wildcard case sensitive",
        c.call(&strict, "IsMatch", &[s("ABC")]),
        "False"
    );
    let single = must(c.new_object("System.Management.Automation.WildcardPattern", &[s("a?c")]));
    assert_value!(
        c,
        "wildcard question",
        c.call(&single, "IsMatch", &[s("abc")]),
        "True"
    );
    let class = must(c.new_object(
        "System.Management.Automation.WildcardPattern",
        &[s("[a-c]x")],
    ));
    assert_value!(
        c,
        "wildcard class",
        c.call(&class, "IsMatch", &[s("bx")]),
        "True"
    );
    let w = "System.Management.Automation.WildcardPattern";
    assert_value!(c, "Escape", c.static_call(w, "Escape", &[s("a*b")]), "a`*b");
    assert_value!(
        c,
        "ContainsWildcardCharacters",
        c.static_call(w, "ContainsWildcardCharacters", &[s("a*")]),
        "True"
    );
    assert_value!(
        c,
        "no wildcard",
        c.static_call(w, "ContainsWildcardCharacters", &[s("abc")]),
        "False"
    );
    assert_value!(
        c,
        "Unescape",
        c.static_call(w, "Unescape", &[s("a`*b")]),
        "a*b"
    );
}

#[test]
fn enumerations() {
    let mut c = ctx();
    let friday = en(&mut c, "System.DayOfWeek", "Friday");
    assert_value!(
        c,
        "text",
        Ok::<Value, RuntimeError>(friday.clone()),
        "Friday"
    );
    if let Value::Enum(e) = &friday {
        assert_eq!(e.value, 5);
    } else {
        panic!("expected an enum");
    }
    let day_type = Value::Type(must(c.ty("System.DayOfWeek").map(Value::Type)).clone_type());
    assert_value!(
        c,
        "GetNames",
        c.static_call("System.Enum", "GetNames", std::slice::from_ref(&day_type)),
        "[Sunday,Monday,Tuesday,Wednesday,Thursday,Friday,Saturday]"
    );
    assert_value!(
        c,
        "Parse",
        c.static_call("System.Enum", "Parse", &[day_type.clone(), s("Monday")]),
        "Monday"
    );
    assert_error!(
        "Parse case",
        c.static_call("System.Enum", "Parse", &[day_type.clone(), s("monday")]),
        "ArgumentException"
    );
    assert_value!(
        c,
        "Parse ignore case",
        c.static_call(
            "System.Enum",
            "Parse",
            &[day_type.clone(), s("monday"), b(true)]
        ),
        "Monday"
    );
    assert_value!(
        c,
        "IsDefined name",
        c.static_call("System.Enum", "IsDefined", &[day_type.clone(), s("Friday")]),
        "True"
    );
    assert_value!(
        c,
        "IsDefined number",
        c.static_call("System.Enum", "IsDefined", &[day_type.clone(), i(9)]),
        "False"
    );
    assert_value!(
        c,
        "GetName",
        c.static_call("System.Enum", "GetName", &[day_type.clone(), i(3)]),
        "Wednesday"
    );
    let options_type = c
        .ty("System.Text.RegularExpressions.RegexOptions")
        .expect("RegexOptions");
    let both = Value::Enum(EnumValue {
        enum_type: options_type.clone(),
        value: 3,
    });
    let ignore = en(
        &mut c,
        "System.Text.RegularExpressions.RegexOptions",
        "IgnoreCase",
    );
    assert_value!(c, "HasFlag", c.call(&both, "HasFlag", &[ignore]), "True");
    assert_value!(
        c,
        "flags text",
        c.call(&both, "ToString", &[]),
        "IgnoreCase, Multiline"
    );
    let ordinal = en(&mut c, "System.StringComparison", "Ordinal");
    if let Value::Enum(e) = &ordinal {
        assert_eq!(e.value, 4);
    }
    assert_value!(
        c,
        "enum parse text",
        c.static_call(
            "System.StringComparison",
            "Parse",
            &[s("OrdinalIgnoreCase")]
        ),
        "OrdinalIgnoreCase"
    );
}

#[test]
fn arrays() {
    let mut c = ctx();
    let a = "System.Array";
    let items = ints(&[1, 2, 3]);
    must(c.static_call(a, "Reverse", std::slice::from_ref(&items)));
    assert_eq!(show(&mut c, &items), "[3,2,1]");
    assert_value!(
        c,
        "IndexOf",
        c.static_call(a, "IndexOf", &[items.clone(), i(2)]),
        "1"
    );
    let unsorted = ints(&[3, 1, 2]);
    must(c.static_call(a, "Sort", std::slice::from_ref(&unsorted)));
    assert_eq!(show(&mut c, &unsorted), "[1,2,3]");
    let target = ints(&[0, 0, 0]);
    must(c.static_call(a, "Copy", &[items.clone(), target.clone(), i(2)]));
    assert_eq!(show(&mut c, &target), "[3,2,0]");
    let (reference, cell) = out();
    *cell.write() = ints(&[1, 2]);
    must(c.static_call(a, "Resize", &[reference, i(4)]));
    let resized = cell.read().clone();
    assert_eq!(show(&mut c, &resized), "[1,2,$null,$null]");
    let cleared = ints(&[1, 2, 3]);
    must(c.static_call(a, "Clear", &[cleared.clone(), i(0), i(2)]));
    assert_eq!(show(&mut c, &cleared), "[$null,$null,3]");
    assert_value!(c, "Empty", c.static_call(a, "Empty", &[]), "[]");
    let int_type = Value::Type(must(c.ty("System.Int32").map(Value::Type)).clone_type());
    assert_value!(
        c,
        "CreateInstance",
        c.static_call(a, "CreateInstance", &[int_type, i(3)]),
        "[0,0,0]"
    );
    assert_value!(c, "Length", c.prop(&items, "Length"), "3");
    assert_value!(c, "GetValue", c.call(&items, "GetValue", &[i(1)]), "2");
    must(c.call(&items, "SetValue", &[i(9), i(0)]));
    assert_eq!(show(&mut c, &items), "[9,2,1]");
    let copy = must(c.call(&items, "Clone", &[]));
    must(c.call(&items, "SetValue", &[i(0), i(0)]));
    assert_eq!(show(&mut c, &copy), "[9,2,1]");
    assert_value!(c, "Contains", c.call(&items, "Contains", &[i(2)]), "True");
    assert_value!(
        c,
        "BinarySearch",
        c.static_call(a, "BinarySearch", &[ints(&[1, 3, 5]), i(3)]),
        "1"
    );
    assert_value!(c, "GetLength", c.call(&items, "GetLength", &[i(0)]), "3");
    must(c.static_call(a, "Fill", &[items.clone(), i(7)]));
    assert_eq!(show(&mut c, &items), "[7,7,7]");
}

#[test]
fn enumerable_helpers() {
    let mut c = ctx();
    let q = "System.Linq.Enumerable";
    assert_value!(
        c,
        "Range",
        c.static_call(q, "Range", &[i(1), i(5)]),
        "[1,2,3,4,5]"
    );
    assert_value!(
        c,
        "Repeat",
        c.static_call(q, "Repeat", &[s("x"), i(3)]),
        "[x,x,x]"
    );
    assert_value!(c, "Sum", c.static_call(q, "Sum", &[ints(&[1, 2, 3])]), "6");
    assert_value!(
        c,
        "Sum doubles",
        c.static_call(q, "Sum", &[arr(vec![d(1.5), d(2.5)])]),
        "4"
    );
    assert_value!(c, "Max", c.static_call(q, "Max", &[ints(&[3, 9, 2])]), "9");
    assert_value!(c, "Min", c.static_call(q, "Min", &[ints(&[3, 9, 2])]), "2");
    assert_value!(
        c,
        "Count",
        c.static_call(q, "Count", &[ints(&[3, 9, 2])]),
        "3"
    );
    assert_value!(
        c,
        "Any empty",
        c.static_call(q, "Any", &[arr(vec![])]),
        "False"
    );
    assert_value!(c, "Any", c.static_call(q, "Any", &[ints(&[1])]), "True");
    assert_value!(
        c,
        "Reverse",
        c.static_call(q, "Reverse", &[ints(&[1, 2, 3])]),
        "[3,2,1]"
    );
    assert_value!(
        c,
        "Skip",
        c.static_call(q, "Skip", &[ints(&[1, 2, 3]), i(2)]),
        "[3]"
    );
    assert_value!(
        c,
        "Take",
        c.static_call(q, "Take", &[ints(&[1, 2, 3]), i(2)]),
        "[1,2]"
    );
    assert_value!(
        c,
        "Distinct",
        c.static_call(q, "Distinct", &[ints(&[1, 1, 2])]),
        "[1,2]"
    );
    assert_value!(
        c,
        "Order",
        c.static_call(q, "Order", &[ints(&[3, 1, 2])]),
        "[1,2,3]"
    );
    assert_value!(
        c,
        "OrderDescending",
        c.static_call(q, "OrderDescending", &[ints(&[3, 1, 2])]),
        "[3,2,1]"
    );
    assert_value!(c, "First", c.static_call(q, "First", &[ints(&[4, 5])]), "4");
    assert_value!(c, "Last", c.static_call(q, "Last", &[ints(&[4, 5])]), "5");
    assert_error!(
        "First empty",
        c.static_call(q, "First", &[arr(vec![])]),
        "InvalidOperationException"
    );
    assert_value!(
        c,
        "FirstOrDefault empty",
        c.static_call(q, "FirstOrDefault", &[arr(vec![])]),
        "$null"
    );
    let list = must(c.static_call(q, "ToList", &[ints(&[1, 2])]));
    assert_value!(c, "ToList Count", c.prop(&list, "Count"), "2");
    assert_value!(
        c,
        "Concat",
        c.static_call(q, "Concat", &[ints(&[1]), ints(&[2])]),
        "[1,2]"
    );
    assert_value!(
        c,
        "Contains",
        c.static_call(q, "Contains", &[ints(&[1, 2]), i(2)]),
        "True"
    );
    assert_value!(
        c,
        "Union",
        c.static_call(q, "Union", &[ints(&[1, 2]), ints(&[2, 3])]),
        "[1,2,3]"
    );
    assert_value!(
        c,
        "Intersect",
        c.static_call(q, "Intersect", &[ints(&[1, 2]), ints(&[2, 3])]),
        "[2]"
    );
    assert_value!(
        c,
        "Except",
        c.static_call(q, "Except", &[ints(&[1, 2]), ints(&[2, 3])]),
        "[1]"
    );
    assert_value!(
        c,
        "ElementAt",
        c.static_call(q, "ElementAt", &[ints(&[5, 6]), i(1)]),
        "6"
    );
    assert_value!(
        c,
        "Average",
        c.static_call(q, "Average", &[ints(&[1, 2, 3, 4])]),
        "2.5"
    );
    assert_value!(
        c,
        "SequenceEqual",
        c.static_call(q, "SequenceEqual", &[ints(&[1, 2]), ints(&[1, 2])]),
        "True"
    );
    assert_value!(
        c,
        "Chunk",
        c.static_call(q, "Chunk", &[ints(&[1, 2, 3]), i(2)]),
        "[[1,2],[3]]"
    );
    assert_value!(
        c,
        "Append",
        c.static_call(q, "Append", &[ints(&[1]), i(2)]),
        "[1,2]"
    );
    assert_value!(
        c,
        "Zip",
        c.static_call(q, "Zip", &[ints(&[1, 2]), ints(&[3, 4])]),
        "[[1,3],[2,4]]"
    );
}

#[test]
fn bit_converter_and_random() {
    let mut c = ctx();
    let bc = "System.BitConverter";
    assert_value!(
        c,
        "GetBytes int",
        c.static_call(bc, "GetBytes", &[i(1)]),
        "[1,0,0,0]"
    );
    assert_value!(
        c,
        "GetBytes long",
        c.static_call(bc, "GetBytes", &[l(258)]),
        "[2,1,0,0,0,0,0,0]"
    );
    assert_value!(
        c,
        "GetBytes bool",
        c.static_call(bc, "GetBytes", &[b(true)]),
        "[1]"
    );
    assert_value!(
        c,
        "ToInt32",
        c.static_call(bc, "ToInt32", &[bytes(&[1, 0, 0, 0]), i(0)]),
        "1"
    );
    assert_value!(
        c,
        "ToString",
        c.static_call(bc, "ToString", &[bytes(&[1, 171])]),
        "01-AB"
    );
    assert_value!(
        c,
        "IsLittleEndian",
        c.static_get(bc, "IsLittleEndian"),
        "True"
    );
    let packed = must(c.static_call(bc, "GetBytes", &[d(1.5)]));
    assert_value!(
        c,
        "ToDouble",
        c.static_call(bc, "ToDouble", &[packed, i(0)]),
        "1.5"
    );
    assert_value!(
        c,
        "DoubleToInt64Bits",
        c.static_call(bc, "DoubleToInt64Bits", &[d(1.0)]),
        "4607182418800017408"
    );
    assert_error!(
        "ToInt32 short",
        c.static_call(bc, "ToInt32", &[bytes(&[1, 0]), i(0)]),
        "ArgumentException"
    );

    let first = must(c.new_object("System.Random", &[i(42)]));
    let second = must(c.new_object("System.Random", &[i(42)]));
    for round in 0..5 {
        let a = must(c.call(&first, "Next", &[i(1000)]));
        let b2 = must(c.call(&second, "Next", &[i(1000)]));
        assert_eq!(c.text(&a), c.text(&b2), "round {round}");
    }
    let bounded = must(c.call(&first, "Next", &[i(10)]));
    let n = c.text(&bounded).parse::<i32>().unwrap();
    assert!((0..10).contains(&n));
    let unit = must(c.call(&first, "NextDouble", &[]));
    let x = c.text(&unit).parse::<f64>().unwrap();
    assert!((0.0..1.0).contains(&x));
    assert_value!(c, "empty range", c.call(&first, "Next", &[i(5), i(5)]), "5");
    assert_error!(
        "negative bound",
        c.call(&first, "Next", &[i(-1)]),
        "ArgumentOutOfRangeException"
    );
    let buffer = bytes(&[0, 0, 0, 0]);
    must(c.call(&first, "NextBytes", std::slice::from_ref(&buffer)));
    if let Value::Array(a) = &buffer {
        assert!(a.to_vec().iter().all(|v| matches!(v, Value::Byte(_))));
    }
}

#[test]
fn cultures() {
    let mut c = ctx();
    let inv = invariant(&mut c);
    assert_value!(c, "Invariant name", c.prop(&inv, "Name"), "");
    let pl = polish(&mut c);
    assert_value!(c, "pl name", c.prop(&pl, "Name"), "pl-PL");
    let current = en(&mut c, "System.Globalization.CultureInfo", "CurrentCulture");
    assert_value!(c, "current name", c.prop(&current, "Name"), "en-US");
    let info = must(c.prop(&pl, "TextInfo"));
    assert_value!(
        c,
        "ToTitleCase",
        c.call(&info, "ToTitleCase", &[s("hello world")]),
        "Hello World"
    );
    let format = must(c.prop(&pl, "NumberFormat"));
    assert_value!(
        c,
        "decimal separator",
        c.prop(&format, "NumberDecimalSeparator"),
        ","
    );
    let german = must(c.static_call(
        "System.Globalization.CultureInfo",
        "GetCultureInfo",
        &[s("de-DE")],
    ));
    let dates = must(c.prop(&german, "DateTimeFormat"));
    let days = must(c.prop(&dates, "DayNames"));
    assert!(show(&mut c, &days).starts_with("[Sonntag,Montag"));
    assert_error!(
        "unknown culture",
        c.new_object("System.Globalization.CultureInfo", &[s("xx-YY")]),
        "CultureNotFoundException"
    );
    let cast = must(c.convert_to(&s("pl-PL"), "System.Globalization.CultureInfo"));
    assert_value!(c, "cast", c.prop(&cast, "Name"), "pl-PL");
    assert_value!(c, "Equals", c.call(&pl, "Equals", &[cast]), "True");
}

#[test]
fn provider_resolution() {
    let p = nurt_ps_bcl::provider();
    assert_eq!(p.name(), "nurt-ps-bcl");
    let c = ctx();
    assert!(p.resolve("system.string", &[]).is_some());
    assert!(p.resolve("System.NoSuchType", &[]).is_none());
    assert!(p.resolve("System.Windows.Forms.Form", &[]).is_none());
    let int_type = must(c.ty("System.Int32").map(Value::Type)).clone_type();
    let list = p
        .resolve(
            "System.Collections.Generic.List`1",
            std::slice::from_ref(&int_type),
        )
        .map(|t| t.full_name().to_owned());
    assert_eq!(
        list.as_deref(),
        Some("System.Collections.Generic.List[System.Int32]")
    );
    assert!(
        p.resolve("System.Collections.Generic.List`1", &[])
            .is_none()
    );
    assert!(
        p.resolve("System.String", std::slice::from_ref(&int_type))
            .is_none()
    );
    assert!(
        p.resolve("System.Func`2", &[int_type.clone(), int_type.clone()])
            .is_some()
    );
    assert!(p.type_names().iter().any(|n| n == "System.Math"));
    assert!(int_type.is_instance(&i(1)));
    assert!(!int_type.is_instance(&s("1")));
    let object = must(c.ty("System.Object").map(Value::Type)).clone_type();
    assert!(object.is_instance(&s("x")));
    assert!(!object.is_instance(&Value::Null));
    let enumerable = must(c.ty("System.Collections.IEnumerable").map(Value::Type)).clone_type();
    assert!(enumerable.is_instance(&ints(&[1])));
    assert_eq!(
        int_type
            .base_type()
            .map(|t| t.full_name().to_owned())
            .as_deref(),
        Some("System.ValueType")
    );
    let day = must(c.ty("System.DayOfWeek").map(Value::Type)).clone_type();
    assert_eq!(day.enum_values().map(|v| v.len()), Some(7));
    assert!(matches!(day.kind(), nurt_ps_runtime::types::TypeKind::Enum));
    let options = must(
        c.ty("System.Text.RegularExpressions.RegexOptions")
            .map(Value::Type),
    )
    .clone_type();
    assert!(options.is_flags());
    let math = must(c.ty("System.Math").map(Value::Type)).clone_type();
    assert!(math.static_members().iter().any(|m| m.name == "Round"));
    let string = must(c.ty("System.String").map(Value::Type)).clone_type();
    let sub = string
        .instance_members()
        .into_iter()
        .find(|m| m.name == "Substring");
    assert!(sub.is_some_and(|m| m.definition.contains("string Substring(int startIndex)")));
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
