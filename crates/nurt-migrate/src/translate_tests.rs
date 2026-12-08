// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-migrate/src/translate_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (translate_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

fn request<'a>(
    language: ScriptLanguage,
    statement: &'a str,
    lets: &'a [LetBinding],
) -> TranslateRequest<'a> {
    TranslateRequest {
        language,
        statement,
        lets,
        functions: &[],
    }
}

#[test]
fn translates_bash_statement_with_table_rule() -> Result<(), Error> {
    let translator = TableTranslator::new();
    let translation =
        translator.translate(&request(ScriptLanguage::Bash, "rm -rf /srv/app/build", &[]))?;
    assert_eq!(
        translator.print(&translation.tree),
        "remove \"/srv/app/build\""
    );
    assert_eq!(translation.rules[0].rule, "B01");
    Ok(())
}

#[test]
fn translates_powershell_statement_with_table_rule() -> Result<(), Error> {
    let translator = TableTranslator::new();
    let translation = translator.translate(&request(
        ScriptLanguage::PowerShell,
        "Remove-Item -Path C:\\build\\out -Recurse",
        &[],
    ))?;
    assert_eq!(
        translator.print(&translation.tree),
        "remove \"C:/build/out\""
    );
    assert_eq!(translation.rules[0].rule, "P08");
    Ok(())
}

#[test]
fn translates_privilege_elevation_with_the_call_parameter_on_the_stage() -> Result<(), Error> {
    let translator = TableTranslator::new();
    let translation =
        translator.translate(&request(ScriptLanguage::Bash, "sudo rm -f /etc/x", &[]))?;
    assert_eq!(
        translator.print(&translation.tree),
        "remove \"/etc/x\" privilege: elevated"
    );
    Ok(())
}

#[test]
fn rejects_an_elevated_session_with_next_steps() {
    let translator = TableTranslator::new();
    let error = translator
        .translate(&request(ScriptLanguage::Bash, "sudo -i", &[]))
        .err();
    let data = error.as_ref().map(Error::data);
    assert_eq!(data.map(|data| data.code), Some(ErrorCode::Ambiguous));
    assert!(data.is_some_and(|data| !data.next_steps.is_empty()));
}

#[test]
fn rejects_preview_of_single_statement() {
    let translator = TableTranslator::new();
    let error = translator
        .translate(&request(
            ScriptLanguage::PowerShell,
            "Remove-Item -Path C:\\build\\out -Recurse -WhatIf",
            &[],
        ))
        .err();
    let data = error.as_ref().map(Error::data);
    assert_eq!(data.map(|data| data.code), Some(ErrorCode::Uncorrectable));
    assert_eq!(
        data.and_then(|data| data.problem.clone()).as_deref(),
        Some(PREVIEW_PROBLEM)
    );
}

#[test]
fn check_reports_syntax_error() {
    let translator = TableTranslator::new();
    assert!(translator.check("remove \"/srv/a\"").is_ok());
    let error = translator.check("filter a < b < c").err();
    assert_eq!(error.map(|error| error.code()), Some(ErrorCode::Syntax));
}

#[test]
fn debug_names_custom_tables() {
    let text = format!("{:?}", TableTranslator::new());
    assert!(text.contains("custom_bash_table: false"));
}

#[test]
fn not_a_habit_names_the_command() {
    let error = not_a_habit(&request(ScriptLanguage::PowerShell, "Get-Foo -Bar", &[]));
    assert_eq!(
        error.data().problem.as_deref(),
        Some("`Get-Foo` is not a command of the PowerShell habit table")
    );
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
