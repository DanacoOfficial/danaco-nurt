// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-bind/tests/call_option_in_program.rs
// Responsibility:   An option of the call written as a parameter of a command.
// Dependencies:     bind_support, nurt_bind, nurt_contracts, nurt_correct
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-03
// License:          see the LICENSE file or https://www.danaco-group.pl

// A failed unwrap, expectation or panic is how a test reports a failure.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! An option of the call written as a parameter of a command: the error
//! names the option and carries the program without it.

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
fn an_option_of_the_call_in_a_program_is_named_and_removed() {
    for (written, option) in [
        ("list \"/home/user\" limit: 5", "limit"),
        ("list \"/home/user\" max_chars: 2000", "max_chars"),
        (
            "list \"/home/user\" save_to: \"/home/user/out.txt\"",
            "save_to",
        ),
    ] {
        let error = corrected(written).unwrap_err();
        assert_eq!(error.code(), ErrorCode::UnknownParam, "{written}");
        assert!(
            error.message.contains("option of the call"),
            "{}",
            error.message
        );
        assert_eq!(
            error.details.get("call_option"),
            Some(&serde_json::Value::from(option)),
            "{written}"
        );
        assert_eq!(error.fix.len(), 1, "{written}: {error:?}");
        assert!(!error.fix[0].contains(option), "{}", error.fix[0]);
        assert!(error.fix[0].starts_with("list \"/home/user\""));
    }
}

#[test]
fn approve_in_a_program_names_the_call_forms_and_gives_no_program() {
    for written in [
        "list \"/home/user\" approve: true",
        "write \"/home/user/a.txt\" \"x\" approve: true",
    ] {
        let error = corrected(written).unwrap_err();
        assert_eq!(error.code(), ErrorCode::UnknownParam, "{written}");
        for form in [
            "option of the call",
            "MCP tool",
            "--approve",
            "NURT_APPROVE=1",
        ] {
            assert!(error.message.contains(form), "{form}: {}", error.message);
        }
        assert_eq!(
            error.details.get("call_option"),
            Some(&serde_json::Value::from("approve"))
        );
        assert!(error.fix.is_empty(), "{error:?}");
    }
}

#[test]
fn the_other_options_of_the_call_are_named_too() {
    for option in ["fields", "budget_chars", "session"] {
        let written = format!("list \"/home/user\" {option}: 1");
        let error = corrected(&written).unwrap_err();
        assert_eq!(error.code(), ErrorCode::UnknownParam, "{written}");
        assert_eq!(
            error.details.get("call_option"),
            Some(&serde_json::Value::from(option)),
            "{written}"
        );
    }
}

#[test]
fn a_parameter_that_the_command_has_is_not_an_option_of_the_call() {
    let outcome = corrected("find \"/home/user\" |> sort size order: desc |> first 5");
    assert!(outcome.is_ok(), "{:?}", outcome.err());
    let error = corrected("list \"/home/user\" frobnicate: 1").unwrap_err();
    assert_eq!(error.code(), ErrorCode::UnknownParam);
    assert!(!error.message.contains("option of the call"));
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
