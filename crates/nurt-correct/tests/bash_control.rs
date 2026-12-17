// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-correct/tests/bash_control.rs
// Responsibility:   Translation of the bash forms of control flow: `&&` and `||` lists, `exit`, `return`, `source`, `trap` and groups.
// Dependencies:     nurt-correct, nurt-syntax, nurt-contracts
// Author:           Danaco Official
// Version:          0.1.12, 2026-12-04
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
        "import \"/srv/lib/deploy.nurt\""
    );
    assert_eq!(
        translated(". /srv/lib/deploy.sh"),
        "import \"/srv/lib/deploy.nurt\""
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
fn a_subshell_is_a_block() {
    let text = translated("( mkdir /srv/a; mkdir /srv/b )");
    assert!(text.starts_with("steps {"), "{text}");
    assert_eq!(
        translated("( mkdir -p /srv/a )"),
        "create \"/srv/a\" type: directory"
    );
}

#[test]
fn an_arithmetic_for_visits_whole_numbers() {
    assert_eq!(
        translated("for ((i=1; i<=10; i+=2)); do mkdir -p /srv/a; done"),
        "each 1..10 as i step: 2 {\n    create \"/srv/a\" type: directory\n}"
    );
    assert_eq!(
        translated("for ((i = 0; i < 3; i++)); do mkdir -p /srv/a; done"),
        "each 0..2 as i {\n    create \"/srv/a\" type: directory\n}"
    );
    let error = error_of("for ((i=0; i<$n; i++)); do mkdir -p /srv/a; done");
    assert_eq!(error.code(), ErrorCode::Uncorrectable);
}

#[test]
fn select_is_a_menu_that_repeats_until_break() {
    assert_eq!(
        translated("select c in red green; do mkdir -p /srv/a; break; done"),
        "repeat until: false {\n    let c = ask \"#? \" choices: [\"red\", \"green\"]\n    create \"/srv/a\" type: directory\n    break\n}"
    );
}

#[test]
fn read_asks_the_user_and_the_answer_is_the_field_value() {
    assert_eq!(
        translated("read -p \"Name: \" name"),
        "let name = ask \"Name: \""
    );
    assert_eq!(translated("read -r name"), "let name = ask \"\"");
    let text = translated("read -p \"Go? \" ans\nif [ \"$ans\" = y ]; then mkdir -p /srv/a; fi");
    assert!(text.starts_with("let ans = ask \"Go? \"\n"), "{text}");
    assert!(text.contains("@ans.value"), "{text}");
    for input in ["read -s secret", "read a b", "read -t 5 x"] {
        let error = error_of(input);
        assert_eq!(error.code(), ErrorCode::Uncorrectable, "{input}");
    }
}

#[test]
fn read_into_a_variable_that_is_not_a_name_is_refused() {
    // A name built at run time or one the language does not accept would
    // give `let  = ask ""` or `let 1x = ask ""`, which the language refuses.
    for input in [
        "read -r \"$v\"",
        "read -p \"Name: \" \"$v\"",
        "read -r ${v}",
        "read -r x$v",
        "read -r _x",
        "read -r 1x",
        "while read -r \"$v\"; do mkdir -p /srv/a; done < /srv/list.txt",
    ] {
        let error = error_of(input);
        assert_eq!(error.code(), ErrorCode::Uncorrectable, "{input}");
    }
    assert_eq!(translated("read -r NAME_1"), "let name_1 = ask \"\"");
}

#[test]
fn while_read_visits_the_lines_of_a_file() {
    assert_eq!(
        translated("while read line; do mkdir -p /srv/a; done < /srv/list.txt"),
        "each (lines \"/srv/list.txt\") as line {\n    create \"/srv/a\" type: directory\n}"
    );
    let error = error_of("while read line; do mkdir -p /srv/a; done");
    assert_eq!(error.code(), ErrorCode::Uncorrectable);
}

#[test]
fn eval_of_a_written_out_text_is_the_translation_of_the_text() {
    assert_eq!(
        translated("eval \"mkdir -p /srv/a\""),
        "create \"/srv/a\" type: directory"
    );
    let error = error_of("eval \"$command\"");
    assert_eq!(error.code(), ErrorCode::Uncorrectable);
}

#[test]
fn a_group_of_changes_is_a_block_of_steps() {
    let text = translated("{ mkdir /srv/a; mkdir /srv/b; }");
    assert!(text.starts_with("steps {"), "{text}");
}
