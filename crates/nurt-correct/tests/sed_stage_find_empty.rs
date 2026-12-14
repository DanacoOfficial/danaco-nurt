// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-correct/tests/sed_stage_find_empty.rs
// Responsibility:   Tests of `sed` as a stage of a pipeline over lines and of `find -type f -empty`.
// Dependencies:     nurt_contracts, nurt_correct
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

// A failed unwrap, expectation or panic is how a test reports a failure.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Tests of `sed` as a stage of a pipeline over lines and of
//! `find -type f -empty`.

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

/// The stage that `sed` adds after `cat /srv/app/a.log`.
fn stage_of(script: &str) -> String {
    let text = outcome(&format!("cat /srv/app/a.log | sed {script}")).expect("a translation");
    let head = "lines \"/srv/app/a.log\"\n|> ";
    text.strip_prefix(head)
        .unwrap_or_else(|| panic!("unexpected head: {text}"))
        .to_owned()
}

#[test]
fn a_global_substitution_is_a_replace_stage() {
    assert_eq!(stage_of("'s/foo/bar/g'"), "replace /foo/ \"bar\"");
}

#[test]
fn a_substitution_of_the_first_match_is_anchored_to_the_line() {
    assert_eq!(
        stage_of("'s/foo/bar/'"),
        "replace /^(.*?)(foo)/ \"${1}bar\""
    );
}

#[test]
fn line_addresses_are_filters_of_the_line_number() {
    assert_eq!(stage_of("-n '5p'"), "filter no == 5");
    assert_eq!(stage_of("-n '2,4p'"), "filter no >= 2 and no <= 4");
    assert_eq!(stage_of("-n '3,$p'"), "filter no >= 3");
    assert_eq!(stage_of("-n '$p'"), "last 1");
    assert_eq!(stage_of("'5d'"), "filter no != 5");
    assert_eq!(stage_of("'2,4d'"), "filter no < 2 or no > 4");
    assert_eq!(stage_of("'3,$d'"), "filter no < 3");
}

#[test]
fn pattern_addresses_are_filters_of_the_text() {
    assert_eq!(stage_of("-n '/^ERROR/p'"), "filter text ~ /^ERROR/");
    assert_eq!(stage_of("'/^#/d'"), "filter text !~ /^#/");
}

#[test]
fn a_stage_that_changes_files_or_reads_a_file_is_not_a_stage() {
    for input in [
        "cat /srv/app/a.log | sed -i 's/a/b/' /srv/app/b.log",
        "cat /srv/app/a.log | sed 's/a/b/' /srv/app/b.log",
        "cat /srv/app/a.log | sed -n 's/a/b/'",
        "cat /srv/app/a.log | sed '$d'",
        "cat /srv/app/a.log | sed -e 's/a/b/' -e 's/c/d/'",
    ] {
        assert_eq!(outcome(input), Err(ErrorCode::Uncorrectable), "{input}");
    }
}

#[test]
fn empty_files_are_the_files_of_size_zero() {
    let text = outcome("find /srv/app -type f -empty").expect("a translation");
    assert!(text.starts_with("find \"/srv/app\""), "{text}");
    assert!(text.ends_with("|> filter size == 0b"), "{text}");
}

#[test]
fn empty_directories_have_no_translation() {
    for input in ["find /srv/app -type d -empty", "find /srv/app -empty"] {
        assert_eq!(outcome(input), Err(ErrorCode::Uncorrectable), "{input}");
    }
}
