// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-syntax/tests/parse_interpolation.rs
// Responsibility:   Parsing of values inserted into text literals: `"{@dir}/file"`.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.6, 2026-12-03
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Parsing of values inserted into text literals: `"{@dir}/file"`.
//!
//! A text with places for values is the call of `format`; the printer writes
//! that call, and a text without a place is unchanged.

// Test code asserts with unwrap, expect and panic.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use nurt_contracts::ast::AstDocument;
use nurt_syntax::parse::{ParseOptions, Variant, parse};
use nurt_syntax::print;

fn parse_a(text: &str) -> Result<AstDocument, String> {
    parse(text, Variant::A, &ParseOptions::default()).map_err(|error| format!("{error:?}"))
}

fn printed(text: &str) -> String {
    let document = parse_a(text).unwrap_or_else(|error| panic!("{text}\n{error}"));
    print::print(&document, Variant::A).trim_end().to_owned()
}

#[test]
fn a_reference_in_a_text_is_the_call_of_format() {
    assert_eq!(
        printed("evaluate \"{@dir}/file\""),
        "evaluate format(\"{}/file\", @dir)"
    );
    assert_eq!(
        printed("evaluate \"{@a}-{@b}\""),
        "evaluate format(\"{}-{}\", @a, @b)"
    );
    assert_eq!(
        printed("evaluate \"size {@f.size}\""),
        "evaluate format(\"size {}\", @f.size)"
    );
}

#[test]
fn a_text_without_a_place_is_unchanged() {
    assert_eq!(printed("evaluate \"plain\""), "evaluate \"plain\"");
    assert_eq!(printed("evaluate \"{a}\""), "evaluate \"{a}\"");
    assert_eq!(printed("evaluate \"${x}\""), "evaluate \"${x}\"");
    assert_eq!(printed("evaluate \"{ @a}\""), "evaluate \"{ @a}\"");
}

#[test]
fn a_doubled_brace_is_the_characters_of_the_place() {
    assert_eq!(printed("evaluate \"{{@a}\""), "evaluate \"{{@a}\"");
    // The template is `{{@a}} {}`; the printer doubles the `{` of its own
    // `{@` so that the printed text reads back as the same call.
    assert_eq!(
        printed("evaluate \"{{@a} {@b}\""),
        "evaluate format(\"{{{@a}} {}\", @b)"
    );
    assert_eq!(
        printed("evaluate format(\"{{{@a}} {}\", @b)"),
        "evaluate format(\"{{{@a}} {}\", @b)"
    );
}

#[test]
fn other_braces_stay_literal_around_a_place() {
    assert_eq!(
        printed("evaluate \"{x} {@a} {y}\""),
        "evaluate format(\"{{x}} {} {{y}}\", @a)"
    );
}

#[test]
fn a_raw_text_holds_no_place() {
    assert_eq!(printed("evaluate r\"{@a}\""), "evaluate r\"{@a}\"");
}

#[test]
fn a_place_that_is_not_a_reference_is_a_syntax_error() {
    for text in [
        "evaluate \"{@}\"",
        "evaluate \"{@A}\"",
        "evaluate \"{@a b}\"",
        "evaluate \"{@a\"",
        "evaluate \"{@a.}\"",
    ] {
        let error = parse_a(text).unwrap_err();
        assert!(error.contains("Syntax"), "{text}: {error}");
        assert!(error.contains("bad_interpolation"), "{text}: {error}");
    }
}

#[test]
fn a_text_with_places_works_as_an_argument_and_a_map_value() {
    assert_eq!(
        printed("let d = evaluate \"/home/user\"\nfind \"{@d}/app\""),
        "let d = evaluate \"/home/user\"\nfind format(\"{}/app\", @d)"
    );
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
