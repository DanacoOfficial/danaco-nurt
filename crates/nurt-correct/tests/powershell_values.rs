// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-correct/tests/powershell_values.rs
// Responsibility:   Translation of PowerShell expressions: arithmetic, comparisons, `-f`, `-replace`, `-split`, `-join`, string methods and `[math]::` functions.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Translation of PowerShell expressions: arithmetic, comparisons, `-f`,
//! `-replace`, `-split`, `-join`, string methods and `[math]::` functions.

// Test failures report through panics.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use nurt_contracts::error::{Error, ErrorCode};
use nurt_correct::powershell::{Mode, TranslateContext, translate_with};

fn script() -> TranslateContext<'static> {
    TranslateContext {
        mode: Mode::Script,
        ..TranslateContext::default()
    }
}

fn text(input: &str) -> String {
    translate_with(input, &script())
        .unwrap_or_else(|| panic!("{input}: not a PowerShell habit"))
        .unwrap_or_else(|error| panic!("{input}: {error:?}"))
        .text()
}

fn error(input: &str) -> Error {
    translate_with(input, &script())
        .unwrap_or_else(|| panic!("{input}: not a PowerShell habit"))
        .unwrap_err()
}

#[test]
fn an_assignment_of_a_number_or_a_text_is_a_let() {
    assert_eq!(text("$i = 0"), "let i = evaluate 0");
    assert_eq!(text("$s = 'abc'"), "let s = evaluate \"abc\"");
}

#[test]
fn arithmetic_follows_the_precedence_of_powershell() {
    assert_eq!(
        text("$i = 0\n$i = $i + 1"),
        "let i = evaluate 0\nlet i = evaluate @i + 1"
    );
    assert_eq!(text("$x = 1 + 2 * 3"), "let x = evaluate 1 + 2 * 3");
    assert_eq!(text("$x = 7 % 3"), "let x = evaluate mod(7, 3)");
    assert_eq!(
        text("$a = 4\n$b = ($a + 1) * 2"),
        "let a = evaluate 4\nlet b = evaluate (@a + 1) * 2"
    );
}

#[test]
fn comparisons_and_logic() {
    assert_eq!(
        text("$a = 4\n$b = $a -gt 3 -and $a -lt 9"),
        "let a = evaluate 4\nlet b = evaluate @a > 3 and @a < 9"
    );
    assert_eq!(
        text("$a = 6\n$b = $a -band 3"),
        "let a = evaluate 6\nlet b = evaluate bit_and(@a, 3)"
    );
}

#[test]
fn a_text_with_a_variable_has_a_place() {
    assert_eq!(
        text("$d = '/home/user'\n$p = \"$d/app\""),
        "let d = evaluate \"/home/user\"\nlet p = evaluate \"{@d}/app\""
    );
}

#[test]
fn the_format_operator_fills_the_placeholders() {
    assert_eq!(
        text("$a = 'x'\n$b = 'y'\n$t = '{0}/{1}' -f $a, $b"),
        "let a = evaluate \"x\"\nlet b = evaluate \"y\"\nlet t = evaluate \"{@a}/{@b}\""
    );
    assert_eq!(
        text("$a = 'x'\n$t = '{0}{0}' -f $a"),
        "let a = evaluate \"x\"\nlet t = evaluate format(\"{0}{0}\", @a)"
    );
}

#[test]
fn replace_split_and_join() {
    assert_eq!(
        text("$s = 'a1b'\n$r = $s -replace '[0-9]+', '#'"),
        "let s = evaluate \"a1b\"\nlet r = evaluate regex_replace(@s, /[0-9]+/i, \"#\")"
    );
    assert_eq!(
        text("$s = 'a,b'\n$l = $s -split ','"),
        "let s = evaluate \"a,b\"\nlet l = evaluate split(@s, \",\")"
    );
    assert_eq!(
        text("$s = 'a,b'\n$l = $s -split ','\n$j = $l -join '-'"),
        "let s = evaluate \"a,b\"\nlet l = evaluate split(@s, \",\")\nlet j = evaluate join(@l, \"-\")"
    );
}

#[test]
fn the_methods_of_a_string() {
    let cases = [
        ("$s.Length", "len(@s)"),
        ("$s.ToUpper()", "upper(@s)"),
        ("$s.ToLower()", "lower(@s)"),
        ("$s.Trim()", "trim(@s)"),
        ("$s.Substring(1)", "substring(@s, 1)"),
        ("$s.Substring(1, 2)", "substring(@s, 1, 2)"),
        ("$s.Replace('a', 'b')", "replace_text(@s, \"a\", \"b\")"),
        ("$s.StartsWith('a')", "starts_with(@s, \"a\")"),
        ("$s.IndexOf('a')", "index_of(@s, \"a\")"),
        ("$s.PadLeft(5, '0')", "pad_left(@s, 5, \"0\")"),
    ];
    for (expression, expected) in cases {
        assert_eq!(
            text(&format!("$s = 'abc'\n$r = {expression}")),
            format!("let s = evaluate \"abc\"\nlet r = evaluate {expected}"),
            "{expression}"
        );
    }
}

#[test]
fn the_math_functions_and_a_range() {
    assert_eq!(
        text("$p = [math]::Pow(2, 10)"),
        "let p = evaluate pow(2, 10)"
    );
    assert_eq!(text("$p = [math]::Max(1, 2)"), "let p = evaluate max(1, 2)");
    assert_eq!(text("$r = 1..5"), "let r = evaluate 1..5");
}

#[test]
fn an_expression_without_a_form_is_refused() {
    assert_eq!(
        error("$x = [math]::Sqrt(4)").code(),
        ErrorCode::Uncorrectable
    );
    assert_eq!(error("$x = $y + 1").code(), ErrorCode::Uncorrectable);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
