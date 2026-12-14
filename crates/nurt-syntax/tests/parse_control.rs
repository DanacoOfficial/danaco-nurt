// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-syntax/tests/parse_control.rs
// Responsibility:   Parsing, printing and validation of chains, `try`, `on_exit`, `on_signal`, `return`, `exit`, `import`, `with` and typed functions.
// Dependencies:     nurt_contracts, serde_json
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Parsing, printing and validation of chains, `try`, `on_exit`,
//! `on_signal`, `return`, `exit`, `import`, `with` and typed functions.

// Test code asserts with unwrap, expect and panic.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use nurt_contracts::ast::{AstDocument, ChainOp, Statement};
use nurt_contracts::error::ErrorCode;
use nurt_syntax::parse::{ParseOptions, Variant, parse};
use nurt_syntax::print::try_print;
use nurt_syntax::validate::validate_surface;

fn parse_a(text: &str) -> AstDocument {
    parse(text, Variant::A, &ParseOptions::default())
        .unwrap_or_else(|error| panic!("{text}\n{error:?}"))
}

fn first(text: &str) -> Statement {
    parse_a(text).program.statements.remove(0)
}

fn reprinted(text: &str) -> String {
    try_print(&parse_a(text), Variant::A).unwrap()
}

#[test]
fn parses_a_chain_with_both_connectors() {
    let Statement::Chain(chain) = first("remove \"/a\" && remove \"/b\" || write \"/c\" \"x\"\n")
    else {
        panic!("not a chain")
    };
    assert_eq!(chain.items.len(), 3);
    assert_eq!(chain.ops, [ChainOp::And, ChainOp::Or]);
}

#[test]
fn parses_a_chain_with_exit_and_return() {
    let Statement::Chain(chain) = first("run [\"make\"] || exit 2\n") else {
        panic!("not a chain")
    };
    assert!(matches!(chain.items[1], Statement::Exit(_)));
    let Statement::Define(define) =
        first("define f(n: int): int {\n  when @n > 1 { return 1 }\n  return 2\n}\n")
    else {
        panic!("not a define")
    };
    assert_eq!(define.returns.as_deref(), Some("int"));
}

#[test]
fn continues_a_chain_after_a_line_break_behind_the_connector() {
    let Statement::Chain(chain) = first("remove \"/a\" &&\n  remove \"/b\"\n") else {
        panic!("not a chain")
    };
    assert_eq!(chain.items.len(), 2);
}

#[test]
fn refuses_a_construct_in_a_chain() {
    let error = parse(
        "when true { remove \"/a\" } && remove \"/b\"\n",
        Variant::A,
        &ParseOptions::default(),
    )
    .unwrap_err();
    assert_eq!(error.code, ErrorCode::Syntax);
}

#[test]
fn parses_try_with_a_handler_and_a_cleanup() {
    let Statement::Try(construct) = first(
        "try {\n  run [\"make\"]\n} on_error as e {\n  write \"/f\" e.message\n} finally {\n  remove \"/lock\"\n}\n",
    ) else {
        panic!("not a try")
    };
    let handler = construct.on_error.expect("handler");
    assert_eq!(handler.name.as_deref(), Some("e"));
    assert!(construct.finally.is_some());
}

#[test]
fn parses_try_with_the_handler_on_the_next_line_and_without_a_name() {
    let Statement::Try(construct) = first("try { remove \"/a\" }\non_error { remove \"/b\" }\n")
    else {
        panic!("not a try")
    };
    assert_eq!(construct.on_error.expect("handler").name, None);
    assert!(construct.finally.is_none());
}

#[test]
fn refuses_a_try_without_a_handler_and_a_cleanup() {
    assert!(
        parse(
            "try { remove \"/a\" }\n",
            Variant::A,
            &ParseOptions::default()
        )
        .is_err()
    );
}

#[test]
fn parses_the_cleanup_declarations() {
    assert!(matches!(
        first("on_exit {\n  remove \"/lock\" on_missing: skip\n}\n"),
        Statement::OnExit(_)
    ));
    let Statement::OnSignal(construct) = first("on_signal interrupt {\n  remove \"/lock\"\n}\n")
    else {
        panic!("not an on_signal")
    };
    assert_eq!(construct.signal, "interrupt");
}

#[test]
fn parses_return_and_exit_with_and_without_a_value() {
    assert!(matches!(first("exit 3\n"), Statement::Exit(exit) if exit.code.is_some()));
    assert!(matches!(first("exit\n"), Statement::Exit(exit) if exit.code.is_none()));
    let Statement::Define(define) =
        first("define f() {\n  when true { return }\n  return 1 + 2\n}\n")
    else {
        panic!("not a define")
    };
    assert!(matches!(&define.body[0], Statement::When(_)));
    assert!(matches!(&define.body[1], Statement::Return(node) if node.value.is_some()));
}

#[test]
fn parses_import_with_and_without_names() {
    let Statement::Import(all) = first("import \"/srv/lib/deploy.nurt\"\n") else {
        panic!("not an import")
    };
    assert_eq!(all.path, "/srv/lib/deploy.nurt");
    assert!(all.names.is_empty());
    let Statement::Import(some) = first("import \"lib.nurt\" names: [\"rotate\", \"clean\"]\n")
    else {
        panic!("not an import")
    };
    assert_eq!(some.names, ["rotate", "clean"]);
    assert!(parse("import 5\n", Variant::A, &ParseOptions::default()).is_err());
}

#[test]
fn parses_with_options_and_a_block() {
    let Statement::With(construct) = first(
        "with cwd: \"/srv/app\" env: {\"CI\": \"1\"} {\n  run [\"npm\", \"ci\"]\n  run [\"npm\", \"test\"]\n}\n",
    ) else {
        panic!("not a with")
    };
    assert_eq!(construct.options.len(), 2);
    assert_eq!(construct.body.len(), 2);
}

#[test]
fn prints_every_new_statement_in_a_form_that_parses_again() {
    let programs = [
        "remove \"/a\" && remove \"/b\" || remove \"/c\"\n",
        "run [\"make\"] || exit 2\n",
        "try {\n    remove \"/a\"\n} on_error as e {\n    write \"/f\" e.message\n} finally {\n    remove \"/lock\"\n}\n",
        "on_exit {\n    remove \"/lock\"\n}\n",
        "on_signal interrupt {\n    remove \"/lock\"\n}\n",
        "define f(n: int): int {\n    return @n\n}\n",
        "import \"/srv/lib.nurt\" names: [\"a\", \"b\"]\n",
        "with cwd: \"/srv\" {\n    run [\"ls\"]\n}\n",
        "exit 3\n",
    ];
    for program in programs {
        let printed = reprinted(program);
        assert_eq!(
            parse_a(&printed).program,
            parse_a(program).program,
            "{program}"
        );
    }
}

#[test]
fn encodes_and_decodes_the_new_statements_as_json() {
    let document = parse_a(
        "try {\n  remove \"/a\" && exit 1\n} on_error as e {\n  exit 2\n} finally {\n  remove \"/l\"\n}\nwith cwd: \"/s\" {\n  run [\"x\"]\n}\n",
    );
    validate_surface(&document).unwrap();
    let text = serde_json::to_string(&document).unwrap();
    let decoded = nurt_syntax::json::decode_surface(&text).unwrap();
    assert_eq!(decoded.program, document.program);
}

#[test]
fn rejects_a_chain_of_one_statement_in_a_document() {
    let mut document = parse_a("remove \"/a\" && remove \"/b\"\n");
    let Statement::Chain(chain) = &mut document.program.statements[0] else {
        panic!("not a chain")
    };
    chain.items.truncate(1);
    chain.ops.clear();
    assert!(validate_surface(&document).is_err());
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
