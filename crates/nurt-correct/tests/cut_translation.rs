// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-correct/tests/cut_translation.rs
// Responsibility:   Tests of the translation of `cut -d DELIMITER -f FIELDS` to `split` and `select`.
// Dependencies:     nurt_contracts, nurt_correct
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

// A failed unwrap, expectation or panic is how a test reports a failure.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Tests of the translation of `cut -d DELIMITER -f FIELDS` to `split` and
//! `select`.

use nurt_contracts::error::ErrorCode;
use nurt_correct::bash::{Mode, TranslateContext, translate_with};

/// Script mode without `base` and without known `let` names.
const SCRIPT: TranslateContext<'static> = TranslateContext {
    base: None,
    lets: &[],
    functions: &[],
    mode: Mode::Script,
};

/// The text of the translation of one statement.
fn text(input: &str) -> String {
    translate_with(input, &SCRIPT)
        .expect("a bash habit")
        .expect("a translation")
        .text()
}

/// The code of the error of one statement.
fn failure(input: &str) -> ErrorCode {
    translate_with(input, &SCRIPT)
        .expect("a bash habit")
        .expect_err("no translation")
        .code()
}

#[test]
fn a_column_of_a_file_is_split_and_select() {
    assert_eq!(
        text("cut -d, -f2 /srv/app/data.csv"),
        "lines \"/srv/app/data.csv\"\n|> split \",\" names: [\"f1\", \"f2\"]\n|> select cells.f2"
    );
}

#[test]
fn lists_and_ranges_select_every_named_column() {
    assert_eq!(
        text("cut -d: -f1,3 /etc/passwd"),
        "lines \"/etc/passwd\"\n|> split \":\" names: [\"f1\", \"f2\", \"f3\"]\n|> select cells.f1 cells.f3"
    );
    assert_eq!(
        text("cut -d: -f2-3 /etc/passwd"),
        "lines \"/etc/passwd\"\n|> split \":\" names: [\"f1\", \"f2\", \"f3\"]\n|> select cells.f2 cells.f3"
    );
}

#[test]
fn the_default_delimiter_is_a_tab() {
    assert_eq!(
        text("cut -f1 /srv/app/data.tsv"),
        "lines \"/srv/app/data.tsv\"\n|> split \"\\t\" names: [\"f1\"]\n|> select cells.f1"
    );
}

#[test]
fn a_stage_after_a_line_source_continues_the_pipeline() {
    assert_eq!(
        text("cat /srv/app/data.csv | cut -d, -f1"),
        "lines \"/srv/app/data.csv\"\n|> split \",\" names: [\"f1\"]\n|> select cells.f1"
    );
}

#[test]
fn forms_without_a_translation_are_uncorrectable() {
    for input in [
        "cut -c1-5 /srv/app/data.csv",
        "cut -b1 /srv/app/data.csv",
        "cut -d, -f2- /srv/app/data.csv",
        "cut -d, -f0 /srv/app/data.csv",
        "cut -d, -f1 -s /srv/app/data.csv",
        "cut -d ab -f1 /srv/app/data.csv",
        "cut -d, /srv/app/data.csv",
    ] {
        assert_eq!(failure(input), ErrorCode::Uncorrectable, "{input}");
    }
}
