// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-bind/tests/run_substitution.rs
// Responsibility:   Binding of a pipeline in parentheses as the value of a text or a path argument: `$(…)` of a shell.
// Dependencies:     bind_support, nurt_contracts, nurt_syntax
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Binding of a pipeline in parentheses where an argument takes a text or a
//! path: the argument is the call `output_of(<pipeline>)`, and a pipeline that
//! changes the world is refused.

// A failed unwrap, expectation or panic is how a test reports a failure.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod bind_support;

use bind_support::{arg, bind_with, linux, stages_of};
use nurt_contracts::bound::{BoundExpr, OUTPUT_OF};
use nurt_contracts::kinds::SyntaxVariant;
use nurt_syntax::parse::{ParseOptions, parse};

fn bind_text(text: &str) -> Result<nurt_contracts::bound::BoundDocument, nurt_bind::BindError> {
    let document = parse(text, SyntaxVariant::A, &ParseOptions::default())
        .unwrap_or_else(|error| panic!("`{text}` does not parse: {error:?}"));
    bind_with(&document, &linux())
}

fn holds_output(expr: &BoundExpr) -> bool {
    match expr {
        BoundExpr::Call { function, args } => {
            function == OUTPUT_OF || args.iter().any(holds_output)
        }
        BoundExpr::List { items } => items.iter().any(holds_output),
        _ => false,
    }
}

#[test]
fn a_path_argument_takes_the_output_of_a_run() {
    let document = bind_text(r#"lines (run ["git", "rev-parse", "--show-toplevel"])"#).unwrap();
    let stages = stages_of(&document, 0);
    assert!(holds_output(&arg(stages[0], "path").value));
}

#[test]
fn an_element_of_the_command_takes_the_output_of_a_run() {
    let document =
        bind_text(r#"run ["git", "checkout", (run ["git", "rev-parse", "HEAD"])]"#).unwrap();
    let stages = stages_of(&document, 0);
    assert!(holds_output(&arg(stages[0], "command").value));
}

#[test]
fn a_text_built_with_format_takes_the_output_of_a_run() {
    let document = bind_text(
        r#"run ["echo", format("{}/bin", (run ["git", "rev-parse", "--show-toplevel"]))]"#,
    )
    .unwrap();
    let stages = stages_of(&document, 0);
    assert!(holds_output(&arg(stages[0], "command").value));
}

#[test]
fn a_reading_pipeline_is_still_a_value() {
    let document =
        bind_text(r#"lines (find "/srv/app" glob: "*.md" |> first 1 |> select path)"#).unwrap();
    let stages = stages_of(&document, 0);
    assert!(holds_output(&arg(stages[0], "path").value));
}

#[test]
fn a_pipeline_that_changes_files_is_refused() {
    let error = bind_text(r#"lines (write "/tmp/x" "y")"#).unwrap_err();
    assert!(
        error.to_string().contains("only reads or runs a program"),
        "{error}"
    );
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
