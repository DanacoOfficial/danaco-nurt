// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-bind/tests/hyphen_names.rs
// Responsibility:   Binding of names written with a hyphen in expressions: a key of a map, a field, or a subtraction.
// Dependencies:     bind_support, nurt_contracts, nurt_syntax
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-15
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Binding of names written with a hyphen in expressions. A hyphen joined to
//! the words around it after a path (`headers.content-type`) names the key, as
//! in a field list; a name of the input records written so names that field;
//! a subtraction written with spaces, or of words that name no field, stays a
//! subtraction.

// A failed unwrap, expectation or panic is how a test reports a failure.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod bind_support;

use bind_support::{bind_with, linux};
use nurt_contracts::bound::BoundDocument;
use nurt_contracts::kinds::SyntaxVariant;
use nurt_syntax::parse::{ParseOptions, parse};

/// The operator of a subtraction in the bound program.
const SUBTRACTION: &str = "\"-\"";

/// Reads and binds a program on a Linux host and returns the bound program
/// as JSON text.
fn bound(text: &str) -> String {
    let document = parse(text, SyntaxVariant::A, &ParseOptions::default())
        .unwrap_or_else(|error| panic!("`{text}` does not parse: {error:?}"));
    let bound: BoundDocument = bind_with(&document, &linux())
        .unwrap_or_else(|error| panic!("`{text}` does not bind: {error}"));
    serde_json::to_string(&bound).unwrap()
}

/// Covers the case: a key with a hyphen after a path is the key of the map,
/// also when the word after the hyphen is a field of the record (`size` of a
/// request), which the subtraction would have read silently.
#[test]
fn a_key_with_a_hyphen_after_a_path_is_the_key() {
    for (text, key) in [
        (
            r#"http.serve 0 handler: (filter headers.content-type == "application/json")"#,
            "content-type",
        ),
        (
            r#"http.serve 0 handler: (filter headers.x-size == "1")"#,
            "x-size",
        ),
        (r#"http.serve 0 handler: (filter json.a-b-c == 1)"#, "a-b-c"),
    ] {
        let json = bound(text);
        assert!(json.contains(&format!("\"{key}\"")), "{text}: {json}");
        assert!(!json.contains(SUBTRACTION), "{text}: {json}");
    }
}

/// Covers the case: a subtraction written with spaces stays a subtraction,
/// and words joined by a hyphen that name no field of the records stay one.
#[test]
fn a_subtraction_stays_a_subtraction() {
    for text in [
        r#"http.serve 0 on_listen: (filter port - port == 0)"#,
        r#"http.serve 0 on_listen: (filter port-port == 0)"#,
    ] {
        let json = bound(text);
        assert!(!json.contains("port-port"), "{text}: {json}");
        assert!(json.contains(SUBTRACTION), "{text}: {json}");
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
