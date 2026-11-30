// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-code/tests/code_read.rs
// Responsibility:   Tests of the `code.read` stage on a project in the virtual file system.
// Dependencies:     nurt_contracts, nurt_testkit, u11_support
// Author:           Danaco Official
// Version:          0.1.1, 2026-11-27
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Tests of the `code.read` stage on a project in the virtual file system:
//! one definition by its simple and its qualified name, the lines around it,
//! its signature, several definitions of one name, a name that is not
//! defined, a directory search and a file without a grammar.

// Tests report failures by panicking.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod u11_support;

use nurt_code::commands::read::CodeRead;
use nurt_contracts::error::ErrorCode;
use nurt_contracts::record::{Content, Symbol};
use nurt_contracts::value::Value;

use u11_support::{Workspace, args, path_value, run, text, word};

const STACK_PY: &str = "class Stack:
    def __init__(self):
        self.items = []

    def push(self, item):
        self.items.append(item)
        return len(self.items)

    def pop(self):
        return self.items.pop()


class Queue:
    def push(self, item):
        self.items.insert(0, item)
";

const LIB_RS: &str = "pub const LIMIT: u32 = 3;

/// Adds two numbers.
pub fn add(a: u32, b: u32) -> u32 {
    let sum = a + b;
    sum
}

pub struct Point {
    pub x: i32,
    pub y: i32,
}
";

fn project() -> Workspace {
    let workspace = Workspace::new();
    workspace.write_all(&[
        ("src/stack.py", STACK_PY),
        ("src/lib.rs", LIB_RS),
        ("notes/readme.txt", "push is described here\n"),
    ]);
    workspace
}

fn read(workspace: &Workspace, relative: &str, pairs: &[(&str, Value)]) -> Vec<Content> {
    let mut all = vec![("path", path_value(&workspace.path(relative)))];
    all.extend(pairs.iter().map(|(name, value)| (*name, value.clone())));
    run(
        &CodeRead::new(None),
        &args("code.read", &all),
        &workspace.ctx(),
    )
    .unwrap()
    .into_iter()
    .map(|record| Content::try_from(record).unwrap())
    .collect()
}

fn read_error(
    workspace: &Workspace,
    relative: &str,
    pairs: &[(&str, Value)],
) -> nurt_contracts::error::Error {
    let mut all = vec![("path", path_value(&workspace.path(relative)))];
    all.extend(pairs.iter().map(|(name, value)| (*name, value.clone())));
    run(
        &CodeRead::new(None),
        &args("code.read", &all),
        &workspace.ctx(),
    )
    .unwrap_err()
}

fn range_of(content: &Content) -> (i64, i64) {
    let range = content.range.as_ref().unwrap();
    (range.start().unwrap(), range.end().unwrap())
}

#[test]
fn a_qualified_method_is_read_with_its_lines_and_range() {
    let workspace = project();
    let found = read(
        &workspace,
        "src/stack.py",
        &[("symbol", text("Stack.push"))],
    );
    assert_eq!(found.len(), 1);
    let content = &found[0];
    assert_eq!(range_of(content), (5, 7));
    assert_eq!(
        content.text,
        "    def push(self, item):\n        self.items.append(item)\n        return len(self.items)\n"
    );
    assert_eq!(content.lines, 3);
    assert_eq!(content.total_lines, Some(15));
    let symbol: &Symbol = &content.symbols.as_ref().unwrap()[0];
    assert_eq!(symbol.name, "push");
    assert_eq!(symbol.container.as_deref(), Some("Stack"));
    assert!(content.etag.contains("-sha256:"), "{}", content.etag);
    assert!(symbol.etag.starts_with("sha256:"), "{}", symbol.etag);
}

#[test]
fn the_context_adds_lines_before_and_after() {
    let workspace = project();
    let found = read(
        &workspace,
        "src/lib.rs",
        &[("symbol", text("add")), ("context", Value::Int(1))],
    );
    let content = &found[0];
    assert_eq!(range_of(content), (3, 8));
    assert!(
        content
            .text
            .starts_with("/// Adds two numbers.\npub fn add")
    );
    assert!(content.text.ends_with("}\n\n"));
}

#[test]
fn the_signature_alone_is_read_on_request() {
    let workspace = project();
    let found = read(
        &workspace,
        "src/lib.rs",
        &[
            ("symbol", text("add")),
            ("signature_only", Value::Bool(true)),
        ],
    );
    let content = &found[0];
    assert_eq!(content.text, "pub fn add(a: u32, b: u32) -> u32");
    assert_eq!(range_of(content), (4, 4));
}

#[test]
fn a_constant_and_a_structure_are_definitions_too() {
    let workspace = project();
    let constant = read(&workspace, "src/lib.rs", &[("symbol", text("LIMIT"))]);
    assert_eq!(constant[0].text, "pub const LIMIT: u32 = 3;\n");
    let structure = read(
        &workspace,
        "src/lib.rs",
        &[("symbol", text("Point")), ("kind", word("struct"))],
    );
    assert_eq!(range_of(&structure[0]), (9, 12));
}

#[test]
fn every_definition_of_an_ambiguous_name_is_read() {
    let workspace = project();
    let found = read(&workspace, "src/stack.py", &[("symbol", text("push"))]);
    let lines: Vec<(i64, i64)> = found.iter().map(range_of).collect();
    assert_eq!(lines, [(5, 7), (14, 15)]);
}

#[test]
fn a_single_request_lists_the_candidates_without_an_error() {
    let workspace = project();
    let mut all = vec![
        ("path", path_value(&workspace.path("src/stack.py"))),
        ("symbol", text("push")),
        ("single", Value::Bool(true)),
    ];
    let records = run(
        &CodeRead::new(None),
        &args("code.read", &all),
        &workspace.ctx(),
    )
    .unwrap();
    let symbols: Vec<Symbol> = records
        .into_iter()
        .map(|record| Symbol::try_from(record).unwrap())
        .collect();
    assert_eq!(symbols.len(), 2);
    assert_eq!(symbols[0].container.as_deref(), Some("Stack"));
    assert_eq!(symbols[1].container.as_deref(), Some("Queue"));
    assert_eq!((symbols[0].line, symbols[1].line), (5, 14));
}

#[test]
fn a_missing_symbol_names_the_closest_ones() {
    let workspace = project();
    let error = read_error(&workspace, "src/stack.py", &[("symbol", text("Pus"))]);
    assert_eq!(error.code(), ErrorCode::SymbolNotFound);
    assert!(
        error.message.contains("closest names: push, pop"),
        "{}",
        error.message
    );
    let error = read_error(&workspace, "src/stack.py", &[("symbol", text("Stack.pus"))]);
    assert!(error.message.contains("Stack.push"), "{}", error.message);
    let error = read_error(
        &workspace,
        "src/stack.py",
        &[("symbol", text("entirely_other"))],
    );
    assert!(error.message.contains("code.outline"), "{}", error.message);
}

#[test]
fn a_directory_is_searched_for_the_symbol() {
    let workspace = project();
    let found = read(&workspace, "src", &[("symbol", text("Point"))]);
    assert_eq!(found.len(), 1);
    assert!(found[0].path.as_str().ends_with("src/lib.rs"));
    let narrowed = read(
        &workspace,
        "",
        &[
            ("symbol", text("push")),
            ("glob", Value::Glob("src/*.py".to_owned())),
        ],
    );
    assert_eq!(narrowed.len(), 2);
    let error = read_error(
        &workspace,
        "src",
        &[
            ("symbol", text("Pointt")),
            ("glob", Value::Glob("*.py".to_owned())),
        ],
    );
    assert_eq!(error.code(), ErrorCode::SymbolNotFound);
}

#[test]
fn a_file_without_a_grammar_is_unsupported_without_a_server() {
    let workspace = project();
    let error = read_error(&workspace, "notes/readme.txt", &[("symbol", text("push"))]);
    assert_eq!(error.code(), ErrorCode::UnsupportedLanguage);
    assert!(
        error.message.contains("code.languages"),
        "{}",
        error.message
    );
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
