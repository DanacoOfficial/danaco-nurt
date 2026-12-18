// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-bind/tests/bare_word_as_text.rs
// Responsibility:   A bare word in a place of type text.
// Dependencies:     bind_support, nurt_bind, nurt_contracts, nurt_correct
// Author:           Danaco Official
// Version:          0.1.13, 2026-11-30
// License:          see the LICENSE file or https://www.danaco-group.pl

// A failed unwrap, expectation or panic is how a test reports a failure.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! A bare word in a place of type text (rule `L25`): read as the text in a
//! program that reads, offered as a candidate in a program that changes.

mod bind_support;

use bind_support::{catalog, linux};
use nurt_bind::{Outcome, bind_with_correction};
use nurt_contracts::config::Config;
use nurt_contracts::error::{Error, ErrorCode};
use nurt_contracts::kinds::SyntaxVariant;
use nurt_correct::tables::load_embedded;

fn corrected(text: &str) -> Result<Outcome, Error> {
    let tables = load_embedded().unwrap();
    bind_with_correction(
        text,
        SyntaxVariant::A,
        catalog(),
        &tables,
        &Config::default(),
        &linux(),
    )
}

#[test]
fn a_bare_word_in_a_place_of_text_is_read_as_the_text_in_a_reading_program() {
    let outcome = corrected("help run").unwrap();
    let rules: Vec<String> = outcome
        .corrections
        .iter()
        .map(|correction| correction.rule.to_string())
        .collect();
    assert_eq!(rules, ["L25"]);
    assert_eq!(outcome.canonical, "help \"run\"");
}

#[test]
fn a_bare_word_in_a_changing_program_is_offered_not_run() {
    let error = corrected("write \"/home/user/a.txt\" hello").unwrap_err();
    assert_eq!(error.code(), ErrorCode::Ambiguous);
    assert_eq!(error.candidates.len(), 1, "{error:?}");
    assert!(
        error.candidates[0].program.ends_with("\"hello\""),
        "{}",
        error.candidates[0].program
    );
}

#[test]
fn an_integer_in_a_place_of_text_is_offered_as_a_text() {
    let error = corrected("write \"/home/user/a.txt\" 42").unwrap_err();
    let offered: Vec<&str> = error
        .fix
        .iter()
        .map(String::as_str)
        .chain(error.candidates.iter().map(|c| c.program.as_str()))
        .collect();
    assert!(
        offered.iter().any(|program| program.ends_with("\"42\"")),
        "{error:?}"
    );
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl

/// Covers the case: a bare word that is the name of a parameter of the
/// program is not read as text; the error names `@name` and the text.
#[test]
fn a_bare_word_that_names_a_parameter_is_not_read_as_text() {
    let error =
        corrected("params { pattern: text }\nsearch pattern \"/home/user/app\"").unwrap_err();
    assert_eq!(error.code(), ErrorCode::Uncorrectable, "{error:?}");
    assert!(error.message.contains("write `@pattern`"), "{error:?}");
}
