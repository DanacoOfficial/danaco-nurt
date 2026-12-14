// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-correct/tests/powershell_environment.rs
// Responsibility:   Translation of `$env:NAME = value` and `Remove-Item Env:NAME` into the environment of the session.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Translation of `$env:NAME = value` and `Remove-Item Env:NAME`.

// Test failures report through panics.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use nurt_contracts::error::{Error, ErrorCode};
use nurt_correct::powershell::{Mode, TranslateContext, translate_with};

fn script() -> TranslateContext<'static> {
    TranslateContext {
        mode: Mode::Script,
        ..TranslateContext::default()
    }
}

fn text(input: &str) -> String {
    translate_with(input, &script())
        .unwrap_or_else(|| panic!("{input}: not a PowerShell habit"))
        .unwrap_or_else(|error| panic!("{input}: {error:?}"))
        .text()
}

fn error(input: &str) -> Error {
    translate_with(input, &script())
        .unwrap_or_else(|| panic!("{input}: not a PowerShell habit"))
        .unwrap_err()
}

#[test]
fn an_assignment_sets_the_variable_of_the_session() {
    assert_eq!(text("$env:CI = '1'"), "session env: {\"CI\": \"1\"}");
    assert_eq!(
        text("$env:NODE_ENV = \"production\""),
        "session env: {\"NODE_ENV\": \"production\"}"
    );
}

#[test]
fn a_number_is_written_as_a_text() {
    assert_eq!(
        text("$env:RETRIES = 3"),
        "session env: {\"RETRIES\": \"3\"}"
    );
}

#[test]
fn a_null_removes_the_variable() {
    assert_eq!(text("$env:TOKEN = $null"), "session env: {\"TOKEN\": null}");
}

#[test]
fn remove_item_of_the_environment_drive_removes_the_variable() {
    assert_eq!(
        text("Remove-Item Env:TOKEN"),
        "session env: {\"TOKEN\": null}"
    );
    assert_eq!(
        text("Remove-Item -Path env:TOKEN"),
        "session env: {\"TOKEN\": null}"
    );
    assert_eq!(text("ri Env:A"), "session env: {\"A\": null}");
}

#[test]
fn a_named_result_is_a_place() {
    assert_eq!(
        text("$dir = '/srv/app'\n$env:APP_DIR = $dir"),
        "let dir = evaluate \"/srv/app\"\nsession env: {\"APP_DIR\": @dir}"
    );
}

#[test]
fn set_environment_variable_sets_the_variable_of_the_session() {
    assert_eq!(
        text("[Environment]::SetEnvironmentVariable('CI', '1')"),
        "session env: {\"CI\": \"1\"}"
    );
    assert_eq!(
        text("[Environment]::SetEnvironmentVariable('CI', '1', 'Process')"),
        "session env: {\"CI\": \"1\"}"
    );
}

#[test]
fn a_persistent_scope_is_uncorrectable() {
    for scope in ["User", "Machine"] {
        let failure = error(&format!(
            "[Environment]::SetEnvironmentVariable('CI', '1', '{scope}')"
        ));
        assert_eq!(failure.code, ErrorCode::Uncorrectable, "{scope}");
    }
}

#[test]
fn an_environment_variable_in_an_expression_is_read_by_env() {
    assert_eq!(
        text("$bin = $env:HOME + '/bin'"),
        "let bin = evaluate env(\"HOME\") + \"/bin\""
    );
    assert_eq!(
        text("$v = [Environment]::GetEnvironmentVariable('CI')"),
        "let v = evaluate env(\"CI\")"
    );
}

#[test]
fn the_process_and_the_host_are_functions() {
    assert_eq!(text("$n = $PID + 1"), "let n = evaluate pid() + 1");
    assert_eq!(
        text("$tag = \"run-$PID\""),
        "let tag = evaluate format(\"run-{}\", pid())"
    );
    assert_eq!(
        text("$h = [Environment]::MachineName"),
        "let h = evaluate hostname()"
    );
    assert_eq!(
        text("$h = $env:COMPUTERNAME + '.lan'"),
        "let h = evaluate hostname() + \".lan\""
    );
}

#[test]
fn a_value_with_several_parts_is_uncorrectable() {
    let failure = error("$env:A = Get-Date");
    assert_eq!(failure.code, ErrorCode::Uncorrectable);
}

#[test]
fn another_scope_is_still_uncorrectable() {
    let failure = error("$global:x = 1");
    assert_eq!(failure.code, ErrorCode::Uncorrectable);
}
