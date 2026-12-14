// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-bcl::tests::types
// Responsibility:   Behaviour of the emulated types against the documented results of .NET.
// Dependencies:     nurt-ps-bcl, nurt-ps-runtime
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-05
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

#[path = "types/guids_collections_and_paths.rs"]
mod guids_collections_and_paths;
#[path = "types/streams_strings_and_arrays.rs"]
mod streams_strings_and_arrays;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
