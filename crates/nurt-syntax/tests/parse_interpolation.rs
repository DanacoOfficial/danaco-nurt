// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-syntax/tests/parse_interpolation.rs
// Responsibility:   Parsing of values inserted into text literals: `"{@dir}/file"`.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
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
    let document = parse_a("evaluate \"{@dir}/file\"").unwrap();
    let json = serde_json::to_value(&document).unwrap();
    let argument = &json["program"]["statements"][0]["head"]["args"][0]["value"];
    assert_eq!(argument["t"], "call");
    assert_eq!(argument["fn"], "format");
    assert_eq!(argument["args"][0]["v"], "{}/file");
    assert_eq!(argument["args"][1]["name"], "dir");
}

#[test]
fn the_printer_writes_the_places_back() {
    for text in [
        "evaluate \"{@dir}/file\"",
        "evaluate \"{@a}-{@b}\"",
        "evaluate \"size {@f.size}\"",
    ] {
        assert_eq!(printed(text), text);
    }
}

#[test]
fn a_call_of_format_that_a_text_cannot_hold_stays_a_call() {
    for text in [
        "evaluate format(\"{:05}\", @n)",
        "evaluate format(\"{}\", 1)",
        "evaluate format(\"{0}{0}\", @n)",
        "evaluate format(\"{{{}\", @n)",
        "evaluate format(\"{} {}\", @n)",
    ] {
        assert_eq!(printed(text), text);
    }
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
    assert_eq!(
        printed("evaluate \"{{@a} {@b}\""),
        "evaluate \"{{@a} {@b}\""
    );
    assert_eq!(
        printed("evaluate format(\"{{{@a}} {}\", @b)"),
        "evaluate \"{{@a} {@b}\""
    );
}

#[test]
fn other_braces_stay_literal_around_a_place() {
    assert_eq!(
        printed("evaluate \"{x} {@a} {y}\""),
        "evaluate \"{x} {@a} {y}\""
    );
}

#[test]
fn a_raw_text_holds_no_place() {
    assert_eq!(printed("evaluate r\"{@a}\""), "evaluate \"{{@a}\"");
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
        "let d = evaluate \"/home/user\"\nfind \"{@d}/app\""
    );
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
