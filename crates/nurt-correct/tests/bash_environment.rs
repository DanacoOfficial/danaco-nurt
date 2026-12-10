// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-correct/tests/bash_environment.rs
// Responsibility:   Translation of `export` and `unset` into the environment of the session or of a program.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Translation of `export` and `unset`: without a program after them the
//! variables belong to the session, with a program they belong to the run.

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

const LIVE: TranslateContext<'static> = TranslateContext {
    base: Some("/srv/app"),
    lets: &[],
    functions: &[],
    mode: Mode::Live,
};

fn translated(input: &str, context: &TranslateContext<'_>) -> Result<Translation, Error> {
    translate_with(input, context).expect("a bash habit")
}

fn text(input: &str, context: &TranslateContext<'_>) -> String {
    translated(input, context)
        .unwrap_or_else(|error| panic!("{input}: {error:?}"))
        .text()
}

#[test]
fn an_export_without_a_program_sets_the_session_environment() {
    assert_eq!(text("export CI=1", &LIVE), "session env: {\"CI\": \"1\"}");
    assert_eq!(
        text("export A=1 B=\"two words\"", &LIVE),
        "session env: {\"A\": \"1\", \"B\": \"two words\"}"
    );
}

#[test]
fn consecutive_exports_and_unsets_make_one_call() {
    assert_eq!(
        text("export A=1; unset B; export C=3", &LIVE),
        "session env: {\"A\": \"1\", \"B\": null, \"C\": \"3\"}"
    );
}

#[test]
fn an_unset_without_a_program_removes_variables_from_the_session() {
    assert_eq!(text("unset TOKEN", &LIVE), "session env: {\"TOKEN\": null}");
    assert_eq!(
        text("unset -v A B", &LIVE),
        "session env: {\"A\": null, \"B\": null}"
    );
}

#[test]
fn an_export_before_a_program_stays_in_the_run() {
    assert_eq!(
        text("cd /srv/app && export RUST_LOG=debug && cargo run", &LIVE),
        "run [\"cargo\", \"run\"] cwd: \"/srv/app\" env: {\"RUST_LOG\": \"debug\"}"
    );
    assert_eq!(
        text("cd /srv/app && unset HTTP_PROXY && make", &LIVE),
        "run [\"make\"] cwd: \"/srv/app\" env: {\"HTTP_PROXY\": null}"
    );
}

#[test]
fn an_export_in_a_script_applies_to_the_runs_after_it() {
    assert_eq!(
        text("cd /srv/app\nexport CI=1\nmake", &SCRIPT),
        "run [\"make\"] cwd: \"/srv/app\" env: {\"CI\": \"1\"}"
    );
}

#[test]
fn a_value_that_is_a_variable_is_a_place() {
    assert_eq!(
        text("BASE=/srv\nexport APP=\"$BASE/app\"", &SCRIPT),
        "let base = evaluate \"/srv\"\nsession env: {\"APP\": \"{@base}/app\"}"
    );
}

#[test]
fn a_bare_name_or_an_invalid_name_is_uncorrectable() {
    for input in [
        "export FOO",
        "unset",
        "unset 1X",
        "unset -f name",
        "unset A=1",
    ] {
        let error = translated(input, &LIVE).expect_err(input);
        assert_eq!(error.code, ErrorCode::Uncorrectable, "{input}");
    }
}
