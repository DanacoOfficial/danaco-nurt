// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-correct/tests/bash_brace.rs
// Responsibility:   Translation of the brace expansion of bash: `{a,b}`, `{1..10}` and the lists of `for`.
// Dependencies:     nurt_contracts, nurt_syntax
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Translation of the brace expansion of bash: `{a,b}`, `{1..10}` and the
//! lists of `for`.

// Test failures report through panics.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use nurt_contracts::error::{Error, ErrorCode};
use nurt_correct::bash::{Mode, TranslateContext, Translation, translate_with};
use nurt_syntax::parse::{ParseOptions, Variant, parse};
use nurt_syntax::print::print;

const SCRIPT: TranslateContext<'static> = TranslateContext {
    base: None,
    lets: &[],
    functions: &[],
    mode: Mode::Script,
};

fn translation(input: &str) -> Result<Translation, Error> {
    translate_with(input, &SCRIPT).expect("a bash habit")
}

/// The program of `input`, after a check that the language reads it and
/// prints it unchanged.
fn text(input: &str) -> String {
    let text = translation(input)
        .unwrap_or_else(|error| panic!("{input}: {error:?}"))
        .text();
    let tree = parse(&text, Variant::A, &ParseOptions::default())
        .unwrap_or_else(|error| panic!("{input}\n=> {text}\n{error:?}"));
    assert_eq!(print(&tree, Variant::A).trim_end(), text, "{input}");
    text
}

#[test]
fn a_list_in_a_word_is_several_operands() {
    assert_eq!(
        text("rm -f /srv/{a,b}.tmp"),
        "remove \"/srv/a.tmp\" \"/srv/b.tmp\""
    );
    assert_eq!(
        text("rm -f /srv/app/{a,b}/x.log"),
        "remove \"/srv/app/a/x.log\" \"/srv/app/b/x.log\""
    );
}

#[test]
fn a_sequence_in_a_word_is_several_operands() {
    assert_eq!(
        text("rm -f /srv/a{1..3}.tmp"),
        "remove \"/srv/a1.tmp\" \"/srv/a2.tmp\" \"/srv/a3.tmp\""
    );
    assert_eq!(
        text("rm -f /srv/f{08..10}"),
        "remove \"/srv/f08\" \"/srv/f09\" \"/srv/f10\""
    );
    assert_eq!(
        text("rm -f /srv/{x..z}.log"),
        "remove \"/srv/x.log\" \"/srv/y.log\" \"/srv/z.log\""
    );
}

#[test]
fn a_quoted_group_is_one_operand() {
    assert_eq!(text("rm -f '/srv/{a,b}.tmp'"), "remove \"/srv/{a,b}.tmp\"");
}

#[test]
fn too_many_words_are_uncorrectable() {
    let error = translation("rm -f /srv/f{1..2000}").expect_err("too many words");
    assert_eq!(error.code, ErrorCode::Uncorrectable);
}

#[test]
fn a_sequence_of_integers_in_for_is_a_range() {
    assert_eq!(
        text("for i in {1..3}; do rm -rf /srv/x; done"),
        "each 1..3 as i {\n    remove \"/srv/x\"\n}"
    );
}

#[test]
fn another_list_in_for_is_the_list_of_its_words() {
    assert_eq!(
        text("for d in /srv/{a,b}; do rm -rf \"$d\"; done"),
        "each [\"/srv/a\", \"/srv/b\"] as d {\n    remove @d\n}"
    );
    assert_eq!(
        text("for c in {a..c}; do rm -rf /srv/x; done"),
        "each [\"a\", \"b\", \"c\"] as c {\n    remove \"/srv/x\"\n}"
    );
}
