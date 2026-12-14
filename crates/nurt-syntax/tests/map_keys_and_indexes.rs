// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-syntax/tests/map_keys_and_indexes.rs
// Responsibility:   Map keys with capitals and the index of a list in a reference.
// Dependencies:     nurt_syntax, nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The key of a map may be written with capitals, as the name of a variable
//! of the environment is (`env: {RUSTUP_TOOLCHAIN: "stable"}`), while a name
//! with capitals elsewhere stays a lexical error; a reference reads an item of
//! a list by its index (`@c.0.etag`).

// A failed unwrap, expectation or panic is how a test reports a failure.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use nurt_contracts::kinds::SyntaxVariant;
use nurt_syntax::parse::{ParseOptions, parse};

fn parses(text: &str) -> bool {
    parse(text, SyntaxVariant::A, &ParseOptions::default()).is_ok()
}

#[test]
fn a_map_key_may_have_capitals() {
    assert!(parses(r#"run ["env"] env: {RUSTUP_TOOLCHAIN: "stable"}"#));
    assert!(parses(
        r#"run ["env"] env: {A_B: "x", Path: "y", lower: "z"}"#
    ));
    assert!(parses(r#"evaluate {Foo: 1, Bar: {Baz: 2}}"#));
}

#[test]
fn a_name_with_capitals_outside_a_map_key_is_still_an_error() {
    assert!(!parses(r#"Find "/x""#));
    assert!(!parses("evaluate RUSTUP"));
    assert!(!parses(r#"evaluate {Foo}"#));
}

#[test]
fn a_reference_reads_a_list_item_by_its_index() {
    assert!(parses("let c = read \"/a\"\nevaluate @c.0.etag"));
    assert!(parses("let c = read \"/a\"\nevaluate @c.0"));
    assert!(parses(
        "let c = read \"/a\"\nedit \"/a\" changes: [] if_match: @c.0.etag"
    ));
}
