// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-syntax/tests/parse_value_bindings.rs
// Responsibility:   Parsing of `let` with an expression on its right side and of compound assignments.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Parsing of `let` with an expression on its right side and of compound
//! assignments.
//!
//! Both forms are notation for the `let` of the pipeline `evaluate
//! EXPRESSION`: the tree has no node of its own for them.

// Test code asserts with unwrap, expect and panic.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use nurt_contracts::ast::{AstDocument, Expr, Head, Statement};
use nurt_syntax::parse::{ParseOptions, Variant, parse};
use nurt_syntax::print;

fn parse_a(text: &str) -> AstDocument {
    parse(text, Variant::A, &ParseOptions::default())
        .unwrap_or_else(|error| panic!("{text}\n{error:?}"))
}

fn printed(text: &str) -> String {
    print::print(&parse_a(text), Variant::A)
        .trim_end()
        .to_owned()
}

#[test]
fn a_literal_is_the_value_of_a_let() {
    assert_eq!(printed("let i = 0"), "let i = evaluate 0");
    assert_eq!(printed("let s = \"abc\""), "let s = evaluate \"abc\"");
    assert_eq!(printed("let ok = true"), "let ok = evaluate true");
    assert_eq!(printed("let xs = [1, 2]"), "let xs = evaluate [1, 2]");
    assert_eq!(printed("let m = {a: 1}"), "let m = evaluate {a: 1}");
    assert_eq!(
        printed("let t = (1 + 2) * 3"),
        "let t = evaluate (1 + 2) * 3"
    );
    assert_eq!(printed("let limit = 10mb"), "let limit = evaluate 10mb");
}

#[test]
fn the_tree_of_an_expression_binding_is_the_evaluate_stage() {
    let document = parse_a("let i = 0");
    let Statement::Let(binding) = &document.program.statements[0] else {
        panic!("not a let")
    };
    let Head::Stage(stage) = &binding.value.head else {
        panic!("not a stage")
    };
    assert_eq!(stage.name, "evaluate");
    assert_eq!(stage.args.len(), 1);
    assert!(stage.args[0].name.is_none());
    assert!(matches!(stage.args[0].value, Expr::Int { v: 0, .. }));
    assert!(binding.value.stages.is_empty());
}

#[test]
fn a_reference_with_an_operator_is_the_value_of_a_let() {
    assert_eq!(
        printed("let i = evaluate 0\nlet j = @i + 1"),
        "let i = evaluate 0\nlet j = evaluate @i + 1"
    );
    assert_eq!(
        printed("let i = evaluate 0\nlet ok = @i < 3 and @i != 1"),
        "let i = evaluate 0\nlet ok = evaluate @i < 3 and @i != 1"
    );
}

#[test]
fn a_reference_without_an_operator_stays_a_pipeline() {
    assert_eq!(
        printed("let a = evaluate 1\nlet b = @a"),
        "let a = evaluate 1\nlet b = @a"
    );
    assert_eq!(
        printed("let a = evaluate 1\nlet b = @a |> count"),
        "let a = evaluate 1\nlet b = @a |> count"
    );
    assert_eq!(
        printed("let a = find \"/home/user\"\nlet b = @a.path"),
        "let a = find \"/home/user\"\nlet b = @a.path"
    );
}

#[test]
fn a_command_stays_a_pipeline() {
    assert_eq!(
        printed("let recent = find \"/home/user/app\" |> first 3"),
        "let recent = find \"/home/user/app\"\n|> first 3"
    );
}

#[test]
fn a_compound_assignment_is_a_let_of_the_operation() {
    assert_eq!(printed("i += 1"), "let i = evaluate @i + 1");
    assert_eq!(printed("i -= 2"), "let i = evaluate @i - 2");
    assert_eq!(printed("i *= 3"), "let i = evaluate @i * 3");
    assert_eq!(printed("i /= 4"), "let i = evaluate @i / 4");
    assert_eq!(
        printed("total += @n * 2"),
        "let total = evaluate @total + @n * 2"
    );
    assert_eq!(printed("i  +=  1"), "let i = evaluate @i + 1");
}

#[test]
fn a_compound_assignment_works_in_a_block() {
    let document = parse_a("while @i < 3 {\n    i += 1\n}");
    let Statement::While(construct) = &document.program.statements[0] else {
        panic!("not a while")
    };
    assert_eq!(construct.body.len(), 1);
    assert!(matches!(construct.body[0], Statement::Let(_)));
}

#[test]
fn an_operator_apart_from_its_equals_sign_is_not_an_assignment() {
    assert!(parse("i + = 1", Variant::A, &ParseOptions::default()).is_err());
    assert!(parse("i += = 1", Variant::A, &ParseOptions::default()).is_err());
}

#[test]
fn a_command_followed_by_an_argument_is_not_an_assignment() {
    let document = parse_a("count");
    assert!(matches!(
        document.program.statements[0],
        Statement::Pipeline(_)
    ));
    let document = parse_a("sort size desc");
    assert!(matches!(
        document.program.statements[0],
        Statement::Pipeline(_)
    ));
}
