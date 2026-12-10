// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-correct/tests/powershell_replace_stage.rs
// Responsibility:   Tests of `ForEach-Object { $_ -replace 'pattern', 'text' }` as the stage `replace` over lines.
// Dependencies:     nurt_contracts, nurt_correct
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Tests of `ForEach-Object { $_ -replace 'pattern', 'text' }` as the stage
//! `replace` over lines.

#![allow(
    clippy::panic,
    reason = "a helper of the test fails the test with the input that broke it"
)]

use nurt_contracts::error::ErrorCode;
use nurt_correct::powershell::{Mode, TranslateContext, translate_with};

/// Script mode without `base`.
fn script() -> TranslateContext<'static> {
    TranslateContext {
        mode: Mode::Script,
        ..TranslateContext::default()
    }
}

/// The text of the translation of one statement, or the code of its error.
fn outcome(input: &str) -> Result<String, ErrorCode> {
    match translate_with(input, &script()) {
        Some(Ok(translation)) => Ok(translation.text()),
        Some(Err(error)) => Err(error.code),
        None => panic!("{input:?} is not a PowerShell habit"),
    }
}

#[test]
fn the_operator_replace_over_lines_is_a_regex_that_ignores_case() {
    let text = outcome("Get-Content /srv/app/a.txt | ForEach-Object { $_ -replace 'foo', 'bar' }")
        .expect("a translation");
    assert!(text.starts_with("lines \"/srv/app/a.txt\""), "{text}");
    assert!(text.ends_with("replace /foo/i \"bar\""), "{text}");
}

#[test]
fn the_operator_creplace_keeps_the_case() {
    let text = outcome("Get-Content /srv/app/a.txt | ForEach-Object { $_ -creplace 'foo', 'bar' }")
        .expect("a translation");
    assert!(text.ends_with("replace /foo/ \"bar\""), "{text}");
}

#[test]
fn one_operand_removes_the_match() {
    let text = outcome("Get-Content /srv/app/a.txt | ForEach-Object { $_ -replace '\\s+$' }")
        .expect("a translation");
    assert!(text.ends_with("replace /\\s+$/i \"\""), "{text}");
}

#[test]
fn tee_object_at_the_end_of_a_pipeline_is_write() {
    let text = outcome("Get-Content /srv/app/a.txt | Tee-Object -FilePath /srv/app/b.txt")
        .expect("a translation");
    assert!(text.starts_with("lines \"/srv/app/a.txt\""), "{text}");
    assert!(
        text.ends_with("write \"/srv/app/b.txt\" mode: overwrite"),
        "{text}"
    );
    let appended = outcome("Get-Content /srv/app/a.txt | Tee-Object /srv/app/b.txt -Append")
        .expect("a translation");
    assert!(
        appended.ends_with("write \"/srv/app/b.txt\" mode: append"),
        "{appended}"
    );
}

#[test]
fn tee_object_in_the_middle_of_a_pipeline_stays_untranslated() {
    for input in [
        "Get-Content /srv/app/a.txt | Tee-Object /srv/app/b.txt | Measure-Object",
        "Get-Content /srv/app/a.txt | Tee-Object -Variable lines",
    ] {
        assert_eq!(outcome(input), Err(ErrorCode::Uncorrectable), "{input}");
    }
}

#[test]
fn other_records_and_other_blocks_stay_untranslated() {
    for input in [
        "Get-ChildItem /srv/app | ForEach-Object { $_ -replace 'a', 'b' }",
        "Get-Content /srv/app/a.txt | ForEach-Object { $_ -replace 'a/b', 'c' }",
        "Get-Content /srv/app/a.txt | ForEach-Object { $_ -match 'a' }",
    ] {
        assert_eq!(outcome(input), Err(ErrorCode::Uncorrectable), "{input}");
    }
}
