// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-correct/tests/bash_values.rs
// Responsibility:   Translation of assignments `NAME=value`, of `$VAR` in text, of parameter expansions and of arithmetic.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Translation of assignments `NAME=value`, of `$VAR` in text, of parameter
//! expansions and of arithmetic.

// Test failures report through panics.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use nurt_contracts::error::{Error, ErrorCode};
use nurt_correct::bash::{Mode, TranslateContext, Translation, translate_with};

const SCRIPT: TranslateContext<'static> = TranslateContext {
    base: None,
    lets: &[],
    functions: &[],
    mode: Mode::Script,
};

fn script(input: &str) -> Result<Translation, Error> {
    translate_with(input, &SCRIPT).expect("a bash habit")
}

fn text(input: &str) -> String {
    script(input)
        .unwrap_or_else(|error| panic!("{input}: {error:?}"))
        .text()
}

#[test]
fn an_assignment_of_text_or_a_number_is_a_let() {
    assert_eq!(text("DIR=/srv/app"), "let dir = evaluate \"/srv/app\"");
    assert_eq!(text("i=0"), "let i = evaluate 0");
    assert_eq!(
        text("NAME=\"two words\""),
        "let name = evaluate \"two words\""
    );
    assert_eq!(text("CODE=007"), "let code = evaluate \"007\"");
    assert_eq!(text("EMPTY="), "let empty = evaluate \"\"");
}

#[test]
fn a_variable_in_the_value_of_an_assignment_is_a_place() {
    assert_eq!(
        text("BASE=/srv\nDIR=\"$BASE/app\""),
        "let base = evaluate \"/srv\"\nlet dir = evaluate \"{@base}/app\""
    );
    assert_eq!(
        text("BASE=/srv\nCOPY=$BASE"),
        "let base = evaluate \"/srv\"\nlet copy = evaluate @base"
    );
}

#[test]
fn arithmetic_is_an_expression() {
    assert_eq!(
        text("i=0\ni=$((i + 1))"),
        "let i = evaluate 0\nlet i = evaluate @i + 1"
    );
    assert_eq!(
        text("n=7\nr=$((n % 3))"),
        "let n = evaluate 7\nlet r = evaluate mod(@n, 3)"
    );
    assert_eq!(
        text("n=7\nh=$((n / 2))"),
        "let n = evaluate 7\nlet h = evaluate quotient(@n, 2)"
    );
    assert_eq!(
        text("a=1\np=$((a << 4 | 1))"),
        "let a = evaluate 1\nlet p = evaluate bit_or(shift_left(@a, 4), 1)"
    );
    assert_eq!(
        text("a=2\nb=$((2 ** a ** 2))"),
        "let a = evaluate 2\nlet b = evaluate pow(2, pow(@a, 2))"
    );
    assert_eq!(
        text("a=2\nm=$((a > 1 ? 10 : 20))"),
        "let a = evaluate 2\nlet m = evaluate choose(@a > 1, 10, 20)"
    );
}

#[test]
fn pipestatus_points_to_the_field_pipe_status_of_run() {
    for input in ["echo \"${PIPESTATUS[0]}\"", "echo \"$PIPESTATUS\""] {
        let error = script(input).unwrap_err();
        assert_eq!(error.code(), ErrorCode::Uncorrectable, "{input}");
        assert_eq!(error.problem.as_deref(), Some("host_variable"), "{input}");
        assert!(error.data().message.contains("pipe_status"), "{input}");
    }
}

#[test]
fn arithmetic_with_an_unknown_variable_is_refused() {
    let error = script("r=$((n + 1))").unwrap_err();
    assert_eq!(error.code(), ErrorCode::Uncorrectable);
    assert_eq!(error.problem.as_deref(), Some("unknown_variable"));
}

#[test]
fn a_parameter_expansion_is_a_function_of_the_value() {
    let cases = [
        ("${V#pre}", "strip_prefix(@v, \"pre\")"),
        ("${V##*/}", "strip_prefix(@v, glob(\"*/\"), true)"),
        ("${V%.txt}", "strip_suffix(@v, \".txt\")"),
        ("${V%%.*}", "strip_suffix(@v, glob(\".*\"), true)"),
        ("${V/a/b}", "replace_first(@v, \"a\", \"b\")"),
        ("${V//a/b}", "replace_text(@v, \"a\", \"b\")"),
        ("${V:0:5}", "substring(@v, 0, 5)"),
        ("${V: -3}", "substring(@v, -3)"),
        ("${#V}", "len(@v)"),
        ("${V^^}", "upper(@v)"),
        ("${V,,}", "lower(@v)"),
        ("${V^}", "upper_first(@v)"),
        ("${V:-x}", "default(@v, \"x\")"),
        ("${V:?missing}", "require(@v, \"missing\")"),
    ];
    for (expansion, expected) in cases {
        assert_eq!(
            text(&format!("V=abc\nR={expansion}")),
            format!("let v = evaluate \"abc\"\nlet r = evaluate {expected}"),
            "{expansion}"
        );
    }
}

#[test]
fn an_expansion_inside_text_is_one_place_of_the_text() {
    assert_eq!(
        text("V=abc\nR=\"x-${V^^}-y\""),
        "let v = evaluate \"abc\"\nlet r = evaluate format(\"x-{}-y\", upper(@v))"
    );
}

#[test]
fn an_assignment_by_default_binds_the_value_and_reads_it() {
    assert_eq!(
        text("V=abc\nR=${V:=x}"),
        "let v = evaluate \"abc\"\nlet v = evaluate default(@v, \"x\")\nlet r = evaluate @v"
    );
    assert_eq!(text(": ${V:=x}"), "let v = evaluate \"x\"");
    assert_eq!(
        text("NAME=a\n: \"${NAME:=b}\""),
        "let name = evaluate \"a\"\nlet name = evaluate default(@name, \"b\")"
    );
}

#[test]
fn an_assignment_inside_arithmetic_binds_the_value_first() {
    let cases = [
        (
            "i=1\n: $((i += 2))",
            "let i = evaluate 1\nlet i = evaluate @i + 2",
        ),
        (
            "i=5\n: $((i *= 3))",
            "let i = evaluate 5\nlet i = evaluate @i * 3",
        ),
        (
            "i=5\n: $((i %= 3))",
            "let i = evaluate 5\nlet i = evaluate mod(@i, 3)",
        ),
        (
            "i=2\n: $((i <<= 3))",
            "let i = evaluate 2\nlet i = evaluate shift_left(@i, 3)",
        ),
        (
            "i=2\n: $((i **= 3))",
            "let i = evaluate 2\nlet i = evaluate pow(@i, 3)",
        ),
        (
            "i=2\nj=$((i -= 1))",
            "let i = evaluate 2\nlet i = evaluate @i - 1\nlet j = evaluate @i",
        ),
        ("j=$((k = 4))", "let k = evaluate 4\nlet j = evaluate @k"),
    ];
    for (input, expected) in cases {
        assert_eq!(text(input), expected, "{input}");
    }
}

#[test]
fn a_step_inside_arithmetic_reads_the_value_before_or_after() {
    assert_eq!(
        text("i=1\nn=$((++i))"),
        "let i = evaluate 1\nlet i = evaluate @i + 1\nlet n = evaluate @i"
    );
    assert_eq!(
        text("i=1\nn=$((i++))"),
        "let i = evaluate 1\nlet i = evaluate @i + 1\nlet n = evaluate @i - 1"
    );
    assert_eq!(
        text("i=1\nn=$((i--))"),
        "let i = evaluate 1\nlet i = evaluate @i - 1\nlet n = evaluate @i + 1"
    );
}

#[test]
fn an_assignment_inside_arithmetic_to_an_unknown_variable_is_refused() {
    let error = script(": $((k += 1))").unwrap_err();
    assert_eq!(error.code(), ErrorCode::Uncorrectable);
    assert_eq!(error.problem.as_deref(), Some("unknown_variable"));
}

#[test]
fn a_comparison_is_not_an_assignment() {
    assert_eq!(
        text("i=1\nb=$((i == 1))"),
        "let i = evaluate 1\nlet b = evaluate @i == 1"
    );
}

#[test]
fn seconds_is_the_whole_seconds_of_the_run() {
    assert_eq!(
        text("T=$SECONDS"),
        "let t = evaluate to_int(elapsed() / 1s)"
    );
    assert_eq!(
        text("S=5\nD=$((SECONDS - S))"),
        "let s = evaluate 5\nlet d = evaluate to_int(elapsed() / 1s) - @s"
    );
}

#[test]
fn a_variable_named_seconds_wins_over_the_shell_variable() {
    assert_eq!(
        text("SECONDS=3\nT=$SECONDS"),
        "let seconds = evaluate 3\nlet t = evaluate @seconds"
    );
}

#[test]
fn an_unknown_variable_keeps_its_error() {
    let error = script("rm -rf \"$BUILD/old\"").unwrap_err();
    assert_eq!(error.code(), ErrorCode::Uncorrectable);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
