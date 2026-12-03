// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-correct/tests/bash_control.rs
// Responsibility:   Translation of the bash forms of control flow: `&&` and `||` lists, `exit`, `return`, `source`, `trap` and groups.
// Dependencies:     nurt-correct, nurt-syntax, nurt-contracts
// Author:           Danaco Official
// Version:          0.1.6, 2026-12-03
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Translation of the bash forms of control flow: lists of commands joined
//! with `&&` and `||`, `exit`, `return`, `source` and `.`, `trap` and groups.
//! Every translation is also read by the parser of the language, printed
//! again and read again.

// Test helpers report failures by panicking.
#![allow(clippy::panic, clippy::expect_used)]

use nurt_contracts::error::ErrorCode;
use nurt_correct::bash::{Mode, TranslateContext, translate_with};
use nurt_syntax::parse::{ParseOptions, Variant, parse};
use nurt_syntax::print::print;

const SCRIPT: TranslateContext<'static> = TranslateContext {
    base: None,
    lets: &[],
    functions: &[],
    mode: Mode::Script,
};

/// Translates `input` as a script and returns the text of the program, after
/// checking that the language reads it and prints it unchanged.
fn translated(input: &str) -> String {
    let translation = translate_with(input, &SCRIPT)
        .unwrap_or_else(|| panic!("not a bash habit: {input}"))
        .unwrap_or_else(|error| panic!("{input}: {error:?}"));
    let text = translation.text();
    let tree = parse(&text, Variant::A, &ParseOptions::default())
        .unwrap_or_else(|error| panic!("{input}\n=> {text}\n{error:?}"));
    assert_eq!(
        print(&tree, Variant::A).trim_end(),
        text,
        "{input}: the printed program differs"
    );
    text
}

fn error_of(input: &str) -> nurt_contracts::error::Error {
    translate_with(input, &SCRIPT)
        .unwrap_or_else(|| panic!("not a bash habit: {input}"))
        .expect_err("an error")
}

#[test]
fn exit_keeps_its_number() {
    assert_eq!(translated("exit 3"), "exit 3");
    assert_eq!(translated("exit"), "exit");
}

#[test]
fn exit_inside_a_function_is_refused() {
    let error = error_of("f() {\n  exit 1\n}\nf");
    assert_eq!(error.code(), ErrorCode::Uncorrectable);
}

#[test]
fn return_belongs_to_a_function() {
    let text = translated("f() {\n  return 2\n}\nf");
    assert!(text.starts_with("define f("), "{text}");
    assert!(text.contains("return 2"), "{text}");
    let error = error_of("return 2");
    assert_eq!(error.code(), ErrorCode::Uncorrectable);
}

#[test]
fn source_and_dot_become_import() {
    assert_eq!(
        translated("source /srv/lib/deploy.sh"),
        "import \"/srv/lib/deploy.sh\""
    );
    assert_eq!(
        translated(". /srv/lib/deploy.sh"),
        "import \"/srv/lib/deploy.sh\""
    );
}

#[test]
fn trap_becomes_a_cleanup() {
    let text = translated("trap 'rm -f /srv/app/.lock' EXIT\nmkdir -p /srv/app/out");
    assert!(
        text.starts_with("on_exit {\n    remove \"/srv/app/.lock\""),
        "{text}"
    );
    let signal = translated("trap 'rm -f /srv/app/.lock' INT TERM");
    assert!(signal.contains("on_signal interrupt {"), "{signal}");
    assert!(signal.contains("on_signal terminate {"), "{signal}");
}

#[test]
fn trap_on_err_is_refused_with_the_form_of_the_language() {
    let error = error_of("trap 'rm -f /srv/app/.lock' ERR");
    assert_eq!(error.code(), ErrorCode::Uncorrectable);
}

#[test]
fn a_list_of_commands_that_no_condition_expresses_becomes_a_chain() {
    let text = translated("rm -f /srv/a || mkdir /srv/b");
    assert!(text.starts_with("remove \"/srv/a\""), "{text}");
    assert!(text.contains(" || "), "{text}");
    let mixed = translated("rm -f /srv/a && mkdir /srv/b || touch /srv/c");
    assert!(mixed.contains(" && "), "{mixed}");
    assert!(mixed.contains(" || "), "{mixed}");
}

#[test]
fn a_command_that_makes_an_exit_code_ends_the_program_after_a_failure() {
    let text = translated("mkdir /srv/b || exit 2");
    assert!(text.ends_with(" || exit 2"), "{text}");
}

#[test]
fn a_group_of_changes_is_a_block_of_steps() {
    let text = translated("{ mkdir /srv/a; mkdir /srv/b; }");
    assert!(text.starts_with("steps {"), "{text}");
}
