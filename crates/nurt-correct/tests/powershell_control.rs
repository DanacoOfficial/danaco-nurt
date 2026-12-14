// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-correct/tests/powershell_control.rs
// Responsibility:   Translation of the control statements of PowerShell.
// Dependencies:     nurt-correct, nurt-syntax, nurt-contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Translation of the control statements of PowerShell: `if`, `foreach`,
//! `for`, `while`, `do`, `switch`, `try`, `trap`, `function`, `return`,
//! `exit`, dot sourcing, `Import-Module` and `Invoke-Expression`. Every
//! translation is also read by the parser of the language.

// Test helpers report failures by panicking.
#![allow(clippy::panic, clippy::expect_used)]

use nurt_contracts::error::{Error, ErrorCode};
use nurt_correct::powershell::{Mode, TranslateContext, translate_with};
use nurt_syntax::parse::{ParseOptions, Variant, parse};

const SCRIPT: TranslateContext<'static> = TranslateContext {
    base: None,
    lets: &[],
    functions: &[],
    mode: Mode::Script,
};

const LIVE: TranslateContext<'static> = TranslateContext {
    base: None,
    lets: &[],
    functions: &[],
    mode: Mode::Live,
};

/// Translates `input` as a script and returns the text of the program, after
/// checking that the language reads it.
fn translated(input: &str) -> String {
    let translation = translate_with(input, &SCRIPT)
        .unwrap_or_else(|| panic!("not a PowerShell habit: {input}"))
        .unwrap_or_else(|error| panic!("{input}: {error:?}"));
    let text = translation.text();
    parse(&text, Variant::A, &ParseOptions::default())
        .unwrap_or_else(|error| panic!("{input}\n=> {text}\n{error:?}"));
    text
}

fn error_of(input: &str) -> Error {
    translate_with(input, &SCRIPT)
        .unwrap_or_else(|| panic!("not a PowerShell habit: {input}"))
        .expect_err("an error")
}

fn check(cases: &[(&str, &str)]) -> bool {
    for (input, expected) in cases {
        assert_eq!(translated(input), *expected, "{input}");
    }
    true
}

#[test]
fn conditions_translate() {
    assert!(check(&[
        (
            "if (Test-Path C:\\build) {\n    Remove-Item -Path C:\\build\\out -Recurse\n}",
            "when exists(\"C:/build\") {\n    remove \"C:/build/out\"\n}",
        ),
        (
            "if ($LASTEXITCODE -eq 0) { Remove-Item -Path C:\\build\\out -Recurse } else { exit 1 }",
            "when exit_code == 0 {\n    remove \"C:/build/out\"\n} otherwise {\n    exit 1\n}",
        ),
        (
            "if ($n -gt 1 -and $n -lt 5) { exit 1 } elseif ($n -eq 7) { exit 2 }",
            "when @n > 1 and @n < 5 {\n    exit 1\n} otherwise when @n == 7 {\n    exit 2\n}",
        ),
    ]));
}

#[test]
fn a_negated_condition_keeps_its_meaning() {
    let text = translated("if (-not (Test-Path C:\\build)) { exit 3 }");
    assert!(text.starts_with("when not "), "{text}");
    assert!(text.contains("exists(\"C:/build\")"), "{text}");
    assert!(text.ends_with("{\n    exit 3\n}"), "{text}");
}

#[test]
fn do_while_repeats_until_the_condition_fails() {
    let text = translated("do { exit 1 } while ($n -lt 3)");
    assert!(text.starts_with("repeat until: not "), "{text}");
    assert!(text.contains("@n < 3"), "{text}");
}

#[test]
fn loops_translate() {
    assert!(check(&[
        (
            "foreach ($i in 1..3) { Remove-Item -Path C:\\build\\out -Recurse }",
            "each 1..3 as i {\n    remove \"C:/build/out\"\n}",
        ),
        (
            "for ($i = 1; $i -le 10; $i += 2) { Remove-Item -Path C:\\build\\out -Recurse }",
            "each 1..10 as i step: 2 {\n    remove \"C:/build/out\"\n}",
        ),
        (
            "for ($i = 0; $i -lt 3; $i++) { exit 1 }",
            "each 0..2 as i {\n    exit 1\n}",
        ),
        (
            "while ($n -lt 3) { Remove-Item -Path C:\\build\\out -Recurse }",
            "while @n < 3 {\n    remove \"C:/build/out\"\n}",
        ),
        (
            "do { Remove-Item -Path C:\\build\\out -Recurse } until ($LASTEXITCODE -eq 0)",
            "repeat until: exit_code == 0 {\n    remove \"C:/build/out\"\n}",
        ),
    ]));
}

#[test]
fn switch_translates_to_a_chain_of_conditions() {
    assert!(check(&[(
        "switch ($mode) {\n    'a' { exit 1 }\n    'b' { exit 2 }\n    default { exit 3 }\n}",
        "when @mode == \"a\" {\n    exit 1\n} otherwise when @mode == \"b\" {\n    exit 2\n} otherwise {\n    exit 3\n}",
    )]));
}

#[test]
fn errors_and_cleanup_translate() {
    assert!(check(&[
        (
            "try { Remove-Item -Path C:\\build\\out -Recurse } catch { exit 2 } finally { Remove-Item -Path C:\\build\\lock -Recurse }",
            "try {\n    remove \"C:/build/out\"\n} on_error as e {\n    exit 2\n} finally {\n    remove \"C:/build/lock\"\n}",
        ),
        (
            "try {\n    exit 1\n}\ncatch {\n    exit 2\n}",
            "try {\n    exit 1\n} on_error as e {\n    exit 2\n}",
        ),
        ("trap { exit 1 }", "on_exit {\n    exit 1\n}"),
    ]));
}

#[test]
fn an_empty_catch_holds_a_statement_that_does_nothing() {
    assert!(check(&[(
        "try { exit 1 } catch { }",
        "try {\n    exit 1\n} on_error as e {\n    evaluate null\n}",
    )]));
}

#[test]
fn functions_return_and_exit_translate() {
    assert!(check(&[
        (
            "function Clean-Up($dir, [int]$keep = 7) { return $keep }",
            "define clean_up(dir: text, keep: int = 7) {\n    return @keep\n}",
        ),
        (
            "function Clean-Up { param([int]$keep = 7) return $keep }",
            "define clean_up(keep: int = 7) {\n    return @keep\n}",
        ),
        ("exit 3", "exit 3"),
        ("exit $LASTEXITCODE", "exit exit_code"),
    ]));
}

#[test]
fn files_and_text_translate() {
    assert!(check(&[
        (
            "Import-Module C:\\lib\\tools.psm1",
            "import \"C:/lib/tools.nurt\"",
        ),
        (
            "Invoke-Expression 'Remove-Item -Path C:\\build\\out -Recurse'",
            "remove \"C:/build/out\"",
        ),
        (
            "iex \"Remove-Item -Path C:\\build\\out -Recurse\"",
            "remove \"C:/build/out\"",
        ),
    ]));
}

#[test]
fn invoke_expression_of_a_text_built_at_run_time_is_refused() {
    for input in ["Invoke-Expression $text", "iex (Get-Content C:\\a.ps1)"] {
        let error = error_of(input);
        assert_eq!(error.code(), ErrorCode::Uncorrectable, "{input}");
        assert!(error.message.contains("eval"), "{}", error.message);
    }
}

#[test]
fn dot_sourcing_translates() {
    assert!(check(&[(
        ". C:\\lib\\tools.ps1",
        "import \"C:/lib/tools.nurt\""
    )]));
}

#[test]
fn a_condition_that_cannot_be_translated_names_the_part() {
    for input in [
        "if ($x.Length -gt 1) { exit 1 }",
        "if (Get-Item C:\\a) { exit 1 }",
        "if ($name -like 'a*') { exit 1 }",
        "if ($env:CI) { exit 1 }",
    ] {
        let error = error_of(input);
        assert_eq!(error.code(), ErrorCode::Uncorrectable, "{input}");
    }
}

#[test]
fn a_loop_that_is_not_a_count_has_no_translation() {
    let error = error_of("for ($i = $a; $i -le 10; $i++) { exit 1 }");
    assert_eq!(error.code(), ErrorCode::Uncorrectable);
}

#[test]
fn a_try_without_a_handler_is_refused() {
    let error = error_of("try { exit 1 }\nexit 2");
    assert_eq!(error.code(), ErrorCode::Uncorrectable);
}

#[test]
fn a_line_of_nurt_is_not_taken_for_powershell_in_a_live_call() {
    for input in [
        "try {\n    exit 1\n} on_error {\n    exit 2\n}",
        "exit 3",
        "while @n < 3 {\n    exit 1\n}",
        "filter size > 1mib",
    ] {
        assert!(
            translate_with(input, &LIVE).is_none(),
            "taken for PowerShell: {input}"
        );
    }
}

#[test]
fn a_script_that_holds_a_control_statement_translates_all_its_statements() {
    let text = translated(
        "Remove-Item -Path C:\\build\\out -Recurse\nif (Test-Path C:\\build) { exit 4 }\nexit 0",
    );
    assert_eq!(
        text,
        "remove \"C:/build/out\"\nwhen exists(\"C:/build\") {\n    exit 4\n}\nexit 0"
    );
}
