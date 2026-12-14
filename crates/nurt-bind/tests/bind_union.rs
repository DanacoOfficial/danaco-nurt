// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-bind/tests/bind_union.rs
// Responsibility:   Binding of a parameter that accepts a list or a map.
// Dependencies:     nurt_bind, nurt_syntax
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Binding of a parameter of the type `list<any> | map<any>`, the `params` of
//! `sql`: a map is bound as the map and is not wrapped in a list of one
//! element, so that the named parameters of a statement reach the database.

// A failed unwrap, expectation or panic is how a test reports a failure.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod bind_support;

use bind_support::{bind_with, linux};
use nurt_contracts::kinds::SyntaxVariant;
use nurt_syntax::parse::{ParseOptions, parse};

/// The bound program of `text` in the debug form.
fn bound(text: &str) -> String {
    let document = parse(text, SyntaxVariant::A, &ParseOptions::default())
        .unwrap_or_else(|error| panic!("`{text}` does not parse: {error:?}"));
    let bound = bind_with(&document, &linux())
        .unwrap_or_else(|error| panic!("`{text}` does not bind: {error}"));
    format!("{bound:?}")
}

#[test]
fn the_named_parameters_of_sql_are_bound_as_a_map() {
    let text = bound(r#"sql "/tmp/a.db" "select :low as low" params: {"low": 1, "high": 9}"#);
    assert!(text.contains("Map {"), "{text}");
    assert!(!text.contains("List { items: [Map"), "{text}");
}

#[test]
fn the_positional_parameters_of_sql_stay_a_list() {
    let text = bound(r#"sql "/tmp/a.db" "select ?1" params: [1, 2]"#);
    assert!(text.contains("List {"), "{text}");
    assert!(!text.contains("Map {"), "{text}");
}
