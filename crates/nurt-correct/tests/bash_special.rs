// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-correct/tests/bash_special.rs
// Responsibility:   Translation of the variables that the shell sets itself: `$$`, `$PPID`, `$HOSTNAME`, `$RANDOM` and `$#`.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Translation of the variables that the shell sets itself: `$$`, `$PPID`,
//! `$HOSTNAME`, `$RANDOM` and `$#`.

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
fn the_process_variables_are_functions() {
    assert_eq!(text("PID=$$"), "let pid = evaluate pid()");
    assert_eq!(text("PARENT=$PPID"), "let parent = evaluate parent_pid()");
    assert_eq!(text("HOST=$HOSTNAME"), "let host = evaluate hostname()");
}

#[test]
fn random_is_a_range_of_the_shell() {
    assert_eq!(text("N=$RANDOM"), "let n = evaluate random(0..32767)");
}

#[test]
fn a_special_variable_in_text_is_a_place() {
    assert_eq!(
        text("TAG=\"build-$$\""),
        "let tag = evaluate format(\"build-{}\", pid())"
    );
}

#[test]
fn a_variable_of_the_script_wins_over_the_special_one() {
    assert_eq!(
        text("HOSTNAME=web\nHOST=$HOSTNAME"),
        "let hostname = evaluate \"web\"\nlet host = evaluate @hostname"
    );
}

#[test]
fn the_count_of_the_script_parameters_is_the_length_of_the_list() {
    assert_eq!(
        text("COUNT=$#"),
        "params {\n    args: list<text> = []\n}\nlet count = evaluate len(@args)"
    );
}

#[test]
fn a_variable_of_the_host_keeps_its_hint() {
    let error = script("DIR=$HOME").expect_err("no translation");
    assert_eq!(error.code, ErrorCode::Uncorrectable);
}
