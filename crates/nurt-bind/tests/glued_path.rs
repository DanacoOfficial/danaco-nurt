// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-bind/tests/glued_path.rs
// Responsibility:   An unquoted path that the lexer reads as an expression.
// Dependencies:     bind_support, nurt_bind, nurt_contracts, nurt_correct
// Author:           Danaco Official
// Version:          0.1.12, 2026-12-15
// License:          see the LICENSE file or https://www.danaco-group.pl

// A failed unwrap, expectation or panic is how a test reports a failure.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! An unquoted path with a segment of lower-case letters after a dot
//! (`/tmp/.cache/a.txt`) parses as the regular expression `/tmp/`, a field and
//! divisions. A place of type `path` reads the text of that expression as the
//! path (rule `L22`) instead of failing with `E_TYPE`.

mod bind_support;

use bind_support::{catalog, linux};
use nurt_bind::{Outcome, bind_with_correction};
use nurt_contracts::config::Config;
use nurt_contracts::error::Error;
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
fn a_path_with_a_hidden_lower_case_segment_is_read_as_the_path() {
    let outcome =
        corrected("move /tmp/.tmpabcdef/work/a.txt /tmp/.tmpabcdef/work/archive").unwrap();
    assert_eq!(
        outcome.canonical,
        "move \"/tmp/.tmpabcdef/work/a.txt\" \"/tmp/.tmpabcdef/work/archive\""
    );
}

#[test]
fn a_bash_move_with_such_paths_is_read_as_move() {
    let outcome = corrected("mv /a/x.y/a /a/x.y/b").unwrap();
    assert_eq!(outcome.canonical, "move \"/a/x.y/a\" \"/a/x.y/b\"");
}

#[test]
fn an_expression_outside_a_path_place_is_left_alone() {
    let outcome = corrected("find \"/srv\" |> filter name ~ /a/i").unwrap();
    assert!(outcome.canonical.ends_with("/a/i"), "{}", outcome.canonical);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
