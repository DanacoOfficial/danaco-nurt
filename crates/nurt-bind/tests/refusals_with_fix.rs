// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-bind/tests/refusals_with_fix.rs
// Responsibility:   Refusals of binding that name the way forward.
// Dependencies:     bind_support, nurt_bind, nurt_contracts, nurt_correct
// Author:           Danaco Official
// Version:          0.1.11, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

// A failed unwrap, expectation or panic is how a test reports a failure.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Refusals of binding that name the way forward: a missing enumeration with
//! the safest value as `fix` and the other values as `expected`.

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

fn expected_values(error: &Error) -> Vec<String> {
    error
        .expected
        .as_ref()
        .and_then(serde_json::Value::as_array)
        .map(|values| {
            values
                .iter()
                .filter_map(|value| value.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

#[test]
fn a_missing_action_offers_the_value_that_only_reads() {
    let error = corrected("git.stash \"/home/user/repo\"").unwrap_err();
    assert_eq!(error.code(), ErrorCode::MissingParam);
    assert_eq!(error.fix.len(), 1, "{error:?}");
    assert!(error.fix[0].ends_with("action: list"), "{}", error.fix[0]);
    let others = expected_values(&error);
    assert!(others.contains(&"push".to_owned()), "{others:?}");
    assert!(others.contains(&"drop".to_owned()), "{others:?}");
    assert_eq!(
        others.first().map(String::as_str),
        Some("list"),
        "the value of the fix comes first: {others:?}"
    );
}

#[test]
fn a_missing_type_offers_the_first_value_that_destroys_nothing() {
    let error = corrected("create \"/home/user/new\"").unwrap_err();
    assert_eq!(error.code(), ErrorCode::MissingParam);
    assert_eq!(error.fix.len(), 1, "{error:?}");
    assert!(error.fix[0].ends_with("type: file"), "{}", error.fix[0]);
    assert!(expected_values(&error).contains(&"directory".to_owned()));
}

#[test]
fn a_job_name_given_to_stop_offers_the_pipeline_that_reads_the_job() {
    let error = corrected("stop \"j1\"").unwrap_err();
    assert_eq!(error.code(), ErrorCode::Type);
    assert_eq!(error.fix, ["jobs \"j1\" |> stop"], "{error:?}");
    assert!(!error.fix[0].contains('\n'), "a fix is one line");
}

#[test]
fn a_number_given_to_stop_offers_the_pipeline_that_reads_the_process() {
    let error = corrected("stop 4242").unwrap_err();
    assert_eq!(error.code(), ErrorCode::Type);
    assert_eq!(error.fix, ["processes pid: 4242 |> stop"], "{error:?}");
    assert!(corrected("processes pid: 4242 |> stop").is_ok());
}

#[test]
fn another_text_given_to_stop_offers_the_pipeline_that_reads_the_service() {
    let error = corrected("stop \"nginx\"").unwrap_err();
    assert_eq!(error.code(), ErrorCode::Type);
    assert_eq!(error.fix, ["services \"nginx\" |> stop"], "{error:?}");
    assert!(corrected("services \"nginx\" |> stop").is_ok());
}

#[test]
fn a_mixed_list_given_to_stop_offers_one_pipeline_per_kind() {
    let error = corrected("stop \"j1\" 4242 \"nginx\" \"j2\"").unwrap_err();
    assert_eq!(error.code(), ErrorCode::Type);
    assert_eq!(
        error.fix,
        [
            "jobs \"j1\" |> stop",
            "processes pid: 4242 |> stop",
            "services \"nginx\" |> stop",
            "jobs \"j2\" |> stop",
        ],
        "{error:?}"
    );
}

#[test]
fn a_source_form_of_a_stage_that_takes_no_such_records_offers_nothing() {
    let error = corrected("retry 4242").unwrap_err();
    assert_eq!(error.code(), ErrorCode::Type);
    assert!(error.fix.is_empty(), "{error:?}");
}

#[test]
fn a_text_for_an_enumeration_offers_the_bare_word() {
    let error = corrected("write \"/home/user/a.txt\" \"x\" mode: \"overwrite\"").unwrap_err();
    assert_eq!(error.code(), ErrorCode::Type);
    assert_eq!(error.fix.len(), 1, "{error:?}");
    assert!(
        error.fix[0].ends_with("mode: overwrite"),
        "{}",
        error.fix[0]
    );
}

#[test]
fn an_integer_for_a_duration_offers_the_seconds() {
    let error = corrected("run [\"make\"] timeout: 90").unwrap_err();
    assert_eq!(error.code(), ErrorCode::Type);
    // The fix is a canonical program, so 90 seconds are printed as `1m30s`.
    assert_eq!(error.fix, ["run [\"make\"] timeout: 1m30s"], "{error:?}");
    assert!(corrected("sleep 5s").is_ok());
}

#[test]
fn sleep_with_a_number_of_seconds_is_the_shell_habit() {
    let outcome = corrected("sleep 5").unwrap();
    assert_eq!(outcome.canonical, "sleep 5s");
}

#[test]
fn an_integer_for_a_size_offers_the_bytes() {
    let error = corrected("write \"/home/user/f.bin\" size: 3000").unwrap_err();
    assert_eq!(error.code(), ErrorCode::Type);
    assert_eq!(error.fix.len(), 1, "{error:?}");
    assert!(error.fix[0].ends_with("size: 3kb"), "{}", error.fix[0]);
}

#[test]
fn a_text_for_an_enumeration_in_a_map_offers_the_bare_word() {
    let call =
        "git.resolve \"/home/user/repo\" action: resolve path: \"/home/user/repo/a.rs\" hunks: ";
    let error = corrected(&format!("{call}{{\"1\": \"ours\"}}")).unwrap_err();
    assert_eq!(error.code(), ErrorCode::Type);
    assert_eq!(error.fix, [format!("{call}{{\"1\": ours}}")], "{error:?}");
    assert!(corrected(&format!("{call}{{\"1\": ours, \"2\": theirs}}")).is_ok());
}

#[test]
fn a_field_written_with_hyphens_is_one_field() {
    for (program, canonical) in [
        (
            "lines \"/tmp/a.csv\" |> split \",\" names: [\"content-type\", \"id\"] |> select content-type id",
            "select content-type id",
        ),
        (
            "lines \"/tmp/a.csv\" |> split \",\" names: [\"content-type\"] |> select cells.content-type",
            "select cells.content-type",
        ),
        (
            "lines \"/tmp/a.csv\" |> split \",\" names: [\"x-a-b\"] |> sort cells.x-a-b",
            "sort cells.x-a-b",
        ),
    ] {
        let outcome = corrected(program).unwrap_or_else(|error| panic!("{program}: {error:?}"));
        assert!(outcome.corrections.is_empty(), "{program}");
        assert!(
            outcome.canonical.contains(canonical),
            "{}",
            outcome.canonical
        );
    }
}

#[test]
fn a_hyphen_joined_to_a_word_gets_no_fix_that_cuts_the_word() {
    let error = corrected("write \"/tmp/a.txt\" content-type").unwrap_err();
    assert_eq!(error.code(), ErrorCode::Uncorrectable, "{error:?}");
    assert!(error.fix.is_empty(), "{error:?}");
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
