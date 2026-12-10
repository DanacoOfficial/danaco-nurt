// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-code/src/enclosing/tests/mod.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

#[test]
fn declaration_kinds_cover_common_grammars() {
    assert_eq!(
        declaration_kind("function_item"),
        Some(SymbolKind::Function)
    );
    assert_eq!(
        declaration_kind("method_declaration"),
        Some(SymbolKind::Method)
    );
    assert_eq!(declaration_kind("class_specifier"), Some(SymbolKind::Class));
    assert_eq!(declaration_kind("trait_item"), Some(SymbolKind::Interface));
    assert_eq!(declaration_kind("call_expression"), None);
}

/// Depth of the nesting that would overflow the stack of a test thread
/// in a walk by recursion.
const DEEP: usize = 300_000;

fn parse(language: tree_sitter::Language, source: &[u8]) -> Tree {
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&language).unwrap();
    parser.parse(source, None).unwrap()
}

#[test]
fn c_function_is_named_by_its_declarator_not_by_its_return_type() {
    let source = b"static int *find(int n) {\n    return 0;\n}\n";
    let tree = parse(tree_sitter_c::LANGUAGE.into(), source);
    let offset = source.windows(6).position(|w| w == b"return").unwrap();
    let symbol = enclosing(&tree, source, offset).unwrap();
    assert_eq!(symbol.name, "find");
    assert_eq!(symbol.kind, SymbolKind::Function);
    assert_eq!(symbol.name_span.start.line, 1);
    assert_eq!(symbol.name_span.start.column, 13);
}

#[test]
fn declarations_are_listed_in_source_order_with_their_containers() {
    let source = b"mod a {\n    fn f() {\n        fn g() {}\n    }\n    fn h() {}\n}\n";
    let tree = parse(tree_sitter_rust::LANGUAGE.into(), source);
    let found: Vec<(String, u32, Option<String>)> = declarations(&tree, source)
        .into_iter()
        .map(|(info, _)| (info.name, info.depth, info.container))
        .collect();
    let expected = [
        ("a", 0, None),
        ("f", 1, Some("a")),
        ("g", 2, Some("a.f")),
        ("h", 1, Some("a")),
    ];
    assert_eq!(found.len(), expected.len());
    for (found, expected) in found.iter().zip(expected) {
        assert_eq!(found.0, expected.0);
        assert_eq!(found.1, expected.1);
        assert_eq!(found.2.as_deref(), expected.2);
    }
}

#[test]
fn deeply_nested_source_is_walked_without_recursion() {
    let source = format!("{}1{}", "[".repeat(DEEP), "]".repeat(DEEP));
    let tree = parse(tree_sitter_json::LANGUAGE.into(), source.as_bytes());
    assert!(declarations(&tree, source.as_bytes()).is_empty());
    assert!(enclosing(&tree, source.as_bytes(), DEEP).is_none());
}

#[test]
fn name_kinds_include_identifiers_and_constants() {
    assert!(is_name_kind("type_identifier"));
    assert!(is_name_kind("constant"));
    assert!(!is_name_kind("block"));
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
