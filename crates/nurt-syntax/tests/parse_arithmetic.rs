// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-syntax/tests/parse_arithmetic.rs
// Responsibility:   Parsing of the operators `%` and `**` and of the assignments `%=` and `**=`.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Parsing of the operators `%` and `**` and of the assignments `%=` and
//! `**=`.
//!
//! The operators have no node in the tree: `a % b` is the call `mod(a, b)`
//! and `a ** b` is the call `pow(a, b)`.

// Test code asserts with unwrap, expect and panic.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use nurt_contracts::ast::AstDocument;
use nurt_syntax::parse::{ParseOptions, Variant, parse};
use nurt_syntax::print;

fn parse_a(text: &str) -> AstDocument {
    parse(text, Variant::A, &ParseOptions::default())
        .unwrap_or_else(|error| panic!("{text}\n{error:?}"))
}

fn printed(text: &str) -> String {
    print::print(&parse_a(text), Variant::A)
        .trim_end()
        .to_owned()
}

#[test]
fn the_remainder_is_a_call_of_mod() {
    assert_eq!(printed("let r = 7 % 2"), "let r = evaluate mod(7, 2)");
    assert_eq!(
        printed("let a = evaluate 1\nlet r = @a % 2 == 0"),
        "let a = evaluate 1\nlet r = evaluate mod(@a, 2) == 0"
    );
}

#[test]
fn a_name_written_with_hyphens_is_printed_as_written() {
    let joined = printed("find \"/srv\" |> select headers.content-type x-a-b");
    assert!(
        joined.ends_with("select headers.content-type x-a-b"),
        "{joined}"
    );
    let spaced = printed("let r = evaluate 7 - 2");
    assert_eq!(spaced, "let r = evaluate 7 - 2");
}

#[test]
fn the_power_is_a_call_of_pow() {
    assert_eq!(printed("let p = 2 ** 8"), "let p = evaluate pow(2, 8)");
}

#[test]
fn the_power_associates_to_the_right() {
    assert_eq!(
        printed("let p = 2 ** 3 ** 2"),
        "let p = evaluate pow(2, pow(3, 2))"
    );
}

#[test]
fn the_power_binds_tighter_than_the_product_and_the_remainder_like_the_product() {
    assert_eq!(
        printed("let p = 2 * 3 ** 2"),
        "let p = evaluate 2 * pow(3, 2)"
    );
    assert_eq!(
        printed("let p = 10 - 7 % 4"),
        "let p = evaluate 10 - mod(7, 4)"
    );
    assert_eq!(
        printed("let p = 8 / 2 % 3"),
        "let p = evaluate mod(8 / 2, 3)"
    );
    assert_eq!(
        printed("let p = 7 % 4 * 2"),
        "let p = evaluate mod(7, 4) * 2"
    );
}

#[test]
fn a_negation_binds_tighter_than_the_power() {
    assert_eq!(printed("let p = (-2) ** 2"), "let p = evaluate pow(-2, 2)");
}

#[test]
fn a_compound_assignment_of_the_remainder_and_the_power() {
    assert_eq!(printed("i %= 3"), "let i = evaluate mod(@i, 3)");
    assert_eq!(printed("i **= 2"), "let i = evaluate pow(@i, 2)");
    assert_eq!(printed("i  %=  3"), "let i = evaluate mod(@i, 3)");
}

#[test]
fn a_remainder_in_a_filter_stays_an_expression_of_the_stage() {
    assert_eq!(
        printed("find \"/home/user\" |> filter size % 2 == 0"),
        "find \"/home/user\"\n|> filter mod(size, 2) == 0"
    );
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
