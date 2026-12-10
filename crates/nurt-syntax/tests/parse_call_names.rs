// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-syntax/tests/parse_call_names.rs
// Responsibility:   Named arguments in the call of a function inside an expression: parsing, printing, validation and unchanged text of calls without names.
// Dependencies:     nurt_contracts, parse_a_support
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Named arguments in the call of a function inside an expression:
//! parsing, printing, validation and unchanged text of calls without names.
#![allow(
    clippy::indexing_slicing,
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "tests report failures by panicking"
)]

mod parse_a_support;

use nurt_contracts::ast::{AstDocument, Expr, Head, Statement};
use nurt_contracts::error::ErrorCode;
use nurt_syntax::error::SyntaxError;
use nurt_syntax::parse::{ParseOptions, Variant, parse};
use nurt_syntax::print;
use nurt_syntax::validate;
use parse_a_support::{json_a, parse_a};

/// The first argument of the first stage of the program, which must be a call.
fn call_of(text: &str) -> (String, Vec<Expr>, Vec<String>) {
    let document = parse_a(text).unwrap_or_else(|error| panic!("{text:?}: {error}"));
    let Statement::Pipeline(pipeline) = &document.program.statements[0] else {
        panic!("{text:?} is not a pipeline");
    };
    let Head::Stage(stage) = &pipeline.head else {
        panic!("{text:?} has no stage head");
    };
    match &stage.args[0].value {
        Expr::Call {
            function,
            args,
            names,
            ..
        } => (function.clone(), args.clone(), names.clone()),
        other => panic!("{text:?}: the argument is {other:?}"),
    }
}

fn error_of(text: &str) -> SyntaxError {
    match parse_a(text) {
        Ok(document) => panic!("{text:?} parsed into {document:?}"),
        Err(error) => error,
    }
}

fn hash_form(document: &AstDocument) -> serde_json::Value {
    nurt_contracts::ast::strip_for_hash(&serde_json::to_value(document).expect("tree serializes"))
}

#[test]
fn a_named_argument_follows_the_positional_ones() {
    let (function, args, names) = call_of("filter f(x, n: 2)");
    assert_eq!(function, "f");
    assert_eq!(args.len(), 2);
    assert_eq!(names, ["n"]);
}

#[test]
fn every_argument_may_be_named() {
    let (_, args, names) = call_of("filter f(x: 3, n: 2)");
    assert_eq!(args.len(), 2);
    assert_eq!(names, ["x", "n"]);
}

#[test]
fn a_call_without_names_has_no_names_member() {
    let (_, _, names) = call_of("filter f(x, 2)");
    assert!(names.is_empty());
    let json = json_a("filter f(x, 2)");
    let text = json.to_string();
    assert!(!text.contains("\"names\""), "{text}");
}

#[test]
fn the_names_member_is_written_for_named_arguments() {
    let json = json_a("filter f(x, n: 2)");
    assert!(json.to_string().contains("\"names\":[\"n\"]"), "{json}");
}

#[test]
fn named_arguments_work_in_every_place_of_an_expression() {
    for text in [
        "assert f(3, n: 2) == 6",
        "select v: f(3, n: 2)",
        "filter size > g(n: 1) + 2",
        "filter not f(x, n: 2)",
        "when f(3, n: 2) == 6 {\n  find \"/a\"\n}",
        "filter f(g(a: 1), b: [h(c: 2)])",
    ] {
        let document = parse_a(text).unwrap_or_else(|error| panic!("{text:?}: {error}"));
        validate::validate_surface(&document).unwrap_or_else(|error| panic!("{text:?}: {error}"));
    }
}

#[test]
fn printing_writes_the_names_and_reads_back_unchanged() {
    for text in [
        "filter f(x, n: 2)\n",
        "filter f(x: 3, n: 2)\n",
        "filter f(g(a: 1), b: [h(c: 2)])\n",
        "filter size > g(n: 1) + 2\n",
    ] {
        let document = parse_a(text).unwrap_or_else(|error| panic!("{text:?}: {error}"));
        let printed = print::try_print(&document, Variant::A).expect("printable tree");
        assert_eq!(printed, text);
        let again = parse(&printed, Variant::A, &ParseOptions::default()).unwrap();
        assert_eq!(hash_form(&again), hash_form(&document), "{printed}");
    }
}

#[test]
fn a_positional_argument_after_a_named_one_is_an_error() {
    let error = error_of("filter f(n: 2, x)");
    assert_eq!(error.code, ErrorCode::Syntax);
    assert_eq!(error.problem.as_deref(), Some("positional_after_named"));
    let at = error.at.expect("position");
    assert_eq!((at.line, at.column), (Some(1), Some(16)));
}

#[test]
fn a_named_argument_without_a_value_is_an_error() {
    for text in ["filter f(n:)", "filter f(x, n:, y: 1)"] {
        let error = error_of(text);
        assert_eq!(error.code, ErrorCode::Syntax, "{text:?}");
        assert_eq!(error.problem.as_deref(), Some("missing_value"), "{text:?}");
    }
}

#[test]
fn the_text_of_calls_without_names_does_not_change() {
    let programs = [
        "filter lower(name) == \"a\"\n",
        "filter modified < ago(7d)\n",
        "filter contains(name, \"x\") and len(path) > 3\n",
        "filter at(xs, 1) == 2\n",
        "select v: join_path(parent(path), \"x\")\n",
    ];
    for text in programs {
        let document = parse_a(text).unwrap_or_else(|error| panic!("{text:?}: {error}"));
        assert_eq!(
            print::try_print(&document, Variant::A).expect("printable tree"),
            text
        );
        assert!(!json_a(text).to_string().contains("\"names\""), "{text}");
    }
}

/// A document whose only stage argument is the call `f` with two arguments
/// and the given `names` member.
fn document_with_names(names: &str) -> AstDocument {
    let names: serde_json::Value = serde_json::from_str(names).expect("names are JSON");
    let document = serde_json::json!({
        "nurt": "1.2",
        "program": {"statements": [{
            "t": "pipeline",
            "head": {"t": "stage", "name": "filter", "args": [{"value": {
                "t": "call",
                "fn": "f",
                "args": [{"t": "int", "v": 1}, {"t": "int", "v": 2}],
                "names": names,
            }}]},
            "stages": [],
        }]},
    });
    serde_json::from_value(document).expect("a document with names")
}

#[test]
fn validation_accepts_names_for_the_last_arguments() {
    for names in [r#"[]"#, r#"["n"]"#, r#"["x","n"]"#] {
        validate::validate_surface(&document_with_names(names))
            .unwrap_or_else(|error| panic!("{names}: {error}"));
    }
}

#[test]
fn validation_rejects_more_names_than_arguments() {
    let error = validate::validate_surface(&document_with_names(r#"["a","b","c"]"#)).unwrap_err();
    assert!(
        error.message.contains("more argument names than arguments"),
        "{error}"
    );
}

#[test]
fn validation_rejects_a_repeated_name() {
    let error = validate::validate_surface(&document_with_names(r#"["n","n"]"#)).unwrap_err();
    assert!(error.message.contains("given twice"), "{error}");
}

#[test]
fn validation_rejects_a_name_that_is_not_an_identifier() {
    for names in [r#"["N"]"#, r#"["a-b"]"#, r#"[""]"#] {
        assert!(
            validate::validate_surface(&document_with_names(names)).is_err(),
            "{names}"
        );
    }
}

#[test]
fn a_tree_without_the_names_member_is_still_valid() {
    let text = r#"{"nurt":"1.2","program":{"statements":[{"t":"pipeline","head":{"t":"stage","name":"filter","args":[{"value":{"t":"call","fn":"f","args":[{"t":"ident","v":"x"}]}}]},"stages":[]}]}}"#;
    let document: AstDocument = serde_json::from_str(text).expect("a document without names");
    let Statement::Pipeline(pipeline) = &document.program.statements[0] else {
        panic!("not a pipeline");
    };
    let Head::Stage(stage) = &pipeline.head else {
        panic!("no stage head");
    };
    let Expr::Call { names, .. } = &stage.args[0].value else {
        panic!("not a call");
    };
    assert!(names.is_empty());
    let back = serde_json::to_string(&document).unwrap();
    assert!(!back.contains("names"), "{back}");
}
