// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-correct/tests/tr_stage.rs
// Responsibility:   Tests of `tr` as a stage over lines.
// Dependencies:     nurt_contracts, nurt_correct
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

// A failed unwrap, expectation or panic is how a test reports a failure.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Tests of `tr` as a stage over lines.

use nurt_contracts::error::ErrorCode;
use nurt_correct::bash::{Mode, TranslateContext, translate_with};

/// Script mode without `base` and without known `let` names.
const SCRIPT: TranslateContext<'static> = TranslateContext {
    base: None,
    lets: &[],
    functions: &[],
    mode: Mode::Script,
};

/// The text of the translation of one statement, or the code of its error.
fn outcome(input: &str) -> Result<String, ErrorCode> {
    match translate_with(input, &SCRIPT) {
        Some(Ok(translation)) => Ok(translation.text()),
        Some(Err(error)) => Err(error.code()),
        None => panic!("{input:?} is not a bash habit"),
    }
}

/// The stages that `tr` adds after `cat /srv/app/a.txt`.
fn stages_of(arguments: &str) -> String {
    let text = outcome(&format!("cat /srv/app/a.txt | tr {arguments}")).expect("a translation");
    text.strip_prefix("lines \"/srv/app/a.txt\"\n|> ")
        .unwrap_or_else(|| panic!("unexpected head: {text}"))
        .to_owned()
}

#[test]
fn deleting_a_set_is_a_replace_with_an_empty_text() {
    assert_eq!(stages_of("-d '\\r'"), "replace /[\\r]/ \"\"");
    assert_eq!(stages_of("-d '[:digit:]'"), "replace /[0-9]/ \"\"");
    assert_eq!(stages_of("-d 'a-c_'"), "replace /[a-c_]/ \"\"");
}

#[test]
fn squeezing_one_character_is_a_replace() {
    assert_eq!(stages_of("-s ' '"), "replace / +/ \" \"");
}

#[test]
fn single_characters_are_replaced_one_pair_at_a_time() {
    assert_eq!(stages_of("':' ','"), "replace /:/ \",\"");
    assert_eq!(
        stages_of("'ab' 'xy'"),
        "replace /a/ \"x\"\n|> replace /b/ \"y\""
    );
}

#[test]
fn a_change_of_case_is_a_select_with_a_function() {
    assert_eq!(stages_of("a-z A-Z"), "select text: upper(text)");
    assert_eq!(stages_of("A-Z a-z"), "select text: lower(text)");
    assert_eq!(
        stages_of("'[:lower:]' '[:upper:]'"),
        "select text: upper(text)"
    );
    assert_eq!(
        stages_of("'[:upper:]' '[:lower:]'"),
        "select text: lower(text)"
    );
}

#[test]
fn forms_without_a_translation_are_uncorrectable() {
    for input in [
        "cat /srv/app/a.txt | tr a-z B-Z",
        "cat /srv/app/a.txt | tr '[:alpha:]' '[:upper:]'",
        "cat /srv/app/a.txt | tr -d a-z A-Z",
        "tr a-z A-Z",
        "cat /srv/app/a.txt | tr ab ba",
        "cat /srv/app/a.txt | tr -c a-z ' '",
        "cat /srv/app/a.txt | tr -d '\\n'",
        "cat /srv/app/a.txt | tr -s 'ab'",
        "cat /srv/app/a.txt | tr -ds a b",
        "cat /srv/app/a.txt | tr -d",
        "tr a b",
    ] {
        assert_eq!(outcome(input), Err(ErrorCode::Uncorrectable), "{input}");
    }
}
