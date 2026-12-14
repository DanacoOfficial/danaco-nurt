// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-correct/tests/run_output_filters.rs
// Responsibility:   Tests of `head`, `tail` and `grep` after a program as the parameters of `run`.
// Dependencies:     nurt_contracts, nurt_correct
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

// A failed unwrap, expectation or panic is how a test reports a failure.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Tests of `head`, `tail` and `grep` after a program as the parameters
//! `head`, `tail` and `filter` of `run`.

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

#[test]
fn tail_after_a_program_is_the_parameter_tail() {
    assert_eq!(
        outcome("make test | tail -20").as_deref(),
        Ok("run [\"make\", \"test\"] tail: 20")
    );
    assert_eq!(
        outcome("make test | tail").as_deref(),
        Ok("run [\"make\", \"test\"] tail: 10")
    );
    assert_eq!(
        outcome("make test | tail -n 5").as_deref(),
        Ok("run [\"make\", \"test\"] tail: 5")
    );
}

#[test]
fn head_after_a_program_is_the_parameter_head() {
    assert_eq!(
        outcome("docker ps | head -n 3").as_deref(),
        Ok("run [\"docker\", \"ps\"] head: 3")
    );
}

#[test]
fn grep_after_a_program_is_the_parameter_filter() {
    assert_eq!(
        outcome("docker ps | grep -i web").as_deref(),
        Ok("run [\"docker\", \"ps\"] filter: /web/i")
    );
    assert_eq!(
        outcome("docker ps | grep -E 'web|db'").as_deref(),
        Ok("run [\"docker\", \"ps\"] filter: /web|db/")
    );
}

#[test]
fn the_filters_of_one_program_add_up() {
    assert_eq!(
        outcome("docker logs app | grep error | tail -5").as_deref(),
        Ok("run [\"docker\", \"logs\", \"app\"] filter: /error/ tail: 5")
    );
}

/// Asserts that the filters of `input` are not folded into the parameters of
/// `run`: the translation is either refused, or it reads the output of the
/// program as lines (`lines`) in a stage of its own, which is the form of a
/// program followed by commands of Nurt.
fn assert_not_folded(input: &str) -> bool {
    match outcome(input) {
        Err(code) => assert_eq!(code, ErrorCode::Uncorrectable, "{input}"),
        Ok(text) => {
            assert!(text.contains("|> lines"), "{input}: {text}");
            for parameter in [" head: ", " tail: ", " filter: "] {
                assert!(!text.contains(parameter), "{input}: {text}");
            }
        }
    }
    true
}

#[test]
fn a_filter_before_another_stage_is_not_folded() {
    for input in [
        "docker ps | grep web | wc -l",
        "docker ps | tail -3 | sort",
        "docker ps | head -3 | tail -1 | sort",
    ] {
        assert!(assert_not_folded(input));
    }
}

#[test]
fn other_forms_are_not_folded() {
    for input in [
        "make test | tail -n +5",
        "make test | tail -f",
        "docker ps | grep -v web",
        "docker ps | grep 'a|b'",
        "docker ps | grep web db",
        "docker ps | head -c 10",
        "docker ps | tail -3 > /srv/out.txt",
    ] {
        assert!(assert_not_folded(input));
    }
}
