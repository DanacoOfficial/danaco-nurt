// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-bind/tests/serve_fields.rs
// Responsibility:   Binding of the fields that the pipelines of `http.serve` read from their input record.
// Dependencies:     bind_support, nurt_contracts, nurt_syntax
// Author:           Danaco Official
// Version:          0.1.11, 2026-12-15
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Binding of the fields that the pipelines `handler`, `websocket` and
//! `on_listen` of `http.serve` read: the catalog names the kind of the record
//! each receives, so a field that the record does not have is refused before
//! the server starts, and a pipeline that starts with a source still binds.

// A failed unwrap, expectation or panic is how a test reports a failure.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod bind_support;

use bind_support::{bind_with, linux};
use nurt_bind::BindError;
use nurt_contracts::error::ErrorCode;
use nurt_contracts::kinds::SyntaxVariant;
use nurt_syntax::parse::{ParseOptions, parse};

/// Reads and binds a program on a Linux host.
fn bind_text(text: &str) -> Result<(), BindError> {
    let document = parse(text, SyntaxVariant::A, &ParseOptions::default())
        .unwrap_or_else(|error| panic!("`{text}` does not parse: {error:?}"));
    bind_with(&document, &linux()).map(drop)
}

/// Covers the case: the fields of the records of the pipelines bind.
#[test]
fn the_fields_of_the_records_of_the_pipelines_bind() {
    for text in [
        r#"http.serve 0 handler: (filter path == "/api" and method == "POST" |> select status: 201 json: json)"#,
        r#"http.serve 0 handler: (filter size > 0 and secure == false)"#,
        r#"http.serve 0 websocket: (filter type == "text" |> select text: data)"#,
        r#"http.serve 0 on_listen: (select url port)"#,
        r#"http.serve 0 handler: (evaluate {status: 204})"#,
    ] {
        if let Err(error) = bind_text(text) {
            panic!("`{text}` does not bind: {error}");
        }
    }
}

/// Covers the case: a path into a map field of the record binds with any key,
/// because the keys of `headers`, `query` and `json` come from the request:
/// only the first segment of the path is checked against the record.
#[test]
fn a_path_into_a_map_field_binds_with_any_key() {
    for text in [
        r#"http.serve 0 handler: (filter headers.authorization == "x")"#,
        r#"http.serve 0 handler: (filter query.page == "2")"#,
        r#"http.serve 0 handler: (select name: json.name)"#,
        // A field list reads a hyphen joined to a word as part of the name.
        r#"http.serve 0 handler: (select headers.content-type)"#,
        // In an expression a key with a hyphen is written as a quoted text.
        r#"http.serve 0 handler: (filter headers."content-type" ~ /json/)"#,
        r#"http.serve 0 handler: (filter headers["content-type"] == "x")"#,
    ] {
        if let Err(error) = bind_text(text) {
            panic!("`{text}` does not bind: {error}");
        }
    }
    let error = bind_text(r#"http.serve 0 handler: (filter colour.name == "x")"#)
        .expect_err("`colour` is not a field of the request");
    assert_eq!(error.code(), ErrorCode::UnknownField, "{error}");
    // A hyphen joined to the words after a path is part of the key in an
    // expression too, as in a field list.
    if let Err(error) = bind_text(r#"http.serve 0 handler: (filter headers.content-type == "x")"#) {
        panic!("a key with a hyphen after a path does not bind: {error}");
    }
}

/// Covers the case: a field that the record of a pipeline does not have is
/// refused before the server starts.
#[test]
fn a_field_that_the_record_does_not_have_is_refused() {
    for text in [
        r#"http.serve 0 handler: (filter colour == "red")"#,
        r#"http.serve 0 websocket: (filter colour == "text")"#,
        r#"http.serve 0 on_listen: (select colour)"#,
    ] {
        let error = bind_text(text).expect_err(text);
        assert_eq!(error.code(), ErrorCode::UnknownField, "{text}");
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
