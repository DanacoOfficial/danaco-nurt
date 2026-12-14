// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-node-typescript/tests/marked.rs
// Responsibility:   Type stripping against expected outputs derived from the strip-only rule.
// Dependencies:     nurt_node_typescript
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Type stripping against expected outputs derived from the strip-only rule.
//!
//! The rule of Node.js 26: the characters of every removed type are replaced
//! by spaces, whitespace and line terminators inside the removed text stay,
//! and a removed character that is not whitespace but is two UTF-16 code units
//! wide becomes two spaces. Where removing a statement would join two lines in
//! a way that changes the meaning, the first character of the removed
//! statement becomes `;`.
//!
//! Trailing spaces cannot be kept in files of the repository, so an expected
//! output is not stored as text. The files in `tests/golden` hold the source
//! with the removed text marked: `@@(` before it and `)@@` after it. The test
//! derives both texts from the file: the input by dropping the markers, and the
//! expected output by blanking the marked text. A region that starts with
//! `@@;(` is blanked in the same way, except that its first character becomes
//! `;`. The cases follow the files of `test/fixtures/typescript` of Node.js
//! (`test-typescript.ts`, `test-whitespacing.ts`, `test-import-types.ts`,
//! `test-commonjs-parsing.ts`, `test-module-typescript.ts`,
//! `test-union-types.ts`); the content of the files is written for this crate.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "tests report a failure by panicking"
)]

use nurt_node_typescript::{ModuleKind, StripOptions, strip_types};

const OPEN: &str = "@@(";
const OPEN_SEMICOLON: &str = "@@;(";
const CLOSE: &str = ")@@";

/// A source text and the output that the rule gives for it.
struct Case {
    input: String,
    expected: String,
}

/// Whether the character stays when it lies inside a removed region.
fn is_kept(character: char) -> bool {
    matches!(
        character,
        '\u{0009}'
            | '\u{000A}'
            | '\u{000B}'
            | '\u{000C}'
            | '\u{000D}'
            | '\u{0020}'
            | '\u{00A0}'
            | '\u{1680}'
            | '\u{2000}'
            ..='\u{200A}'
                | '\u{2028}'
                | '\u{2029}'
                | '\u{202F}'
                | '\u{205F}'
                | '\u{3000}'
                | '\u{FEFF}'
    )
}

/// Replaces every character that does not stay by spaces of the same width in
/// UTF-16 code units.
fn blank(text: &str) -> String {
    let mut blanked = String::with_capacity(text.len());
    for character in text.chars() {
        if is_kept(character) {
            blanked.push(character);
        } else {
            blanked.push_str(&" ".repeat(character.len_utf16()));
        }
    }
    blanked
}

/// The expected form of one marked region.
fn erase(region: &str, semicolon: bool) -> String {
    if !semicolon {
        return blank(region);
    }
    let mut characters = region.chars();
    let first = characters.next().expect("a region with `;` is not empty");
    let mut erased = String::from(';');
    erased.push_str(&" ".repeat(first.len_utf16() - 1));
    erased.push_str(&blank(characters.as_str()));
    erased
}

/// The first marker of `text`: its offset, the length of its opening and
/// whether it is the form with `;`.
fn next_marker(text: &str) -> Option<(usize, usize, bool)> {
    match (text.find(OPEN), text.find(OPEN_SEMICOLON)) {
        (Some(plain), Some(semicolon)) if semicolon < plain => {
            Some((semicolon, OPEN_SEMICOLON.len(), true))
        }
        (Some(plain), _) => Some((plain, OPEN.len(), false)),
        (None, Some(semicolon)) => Some((semicolon, OPEN_SEMICOLON.len(), true)),
        (None, None) => None,
    }
}

/// Splits a marked text into the input and the expected output.
fn parse(marked: &str) -> Case {
    let mut input = String::new();
    let mut expected = String::new();
    let mut rest = marked;
    while let Some((index, open_length, semicolon)) = next_marker(rest) {
        let (plain, tail) = rest.split_at(index);
        input.push_str(plain);
        expected.push_str(plain);
        let tail = &tail[open_length..];
        let close = tail.find(CLOSE).expect("a marker is not closed");
        let region = &tail[..close];
        input.push_str(region);
        expected.push_str(&erase(region, semicolon));
        rest = &tail[close + CLOSE.len()..];
    }
    input.push_str(rest);
    expected.push_str(rest);
    Case { input, expected }
}

/// Checks the properties that hold for every output: the same length in UTF-16
/// code units, the same line terminators at the same offsets, and changed
/// units that are spaces or the characters of the repairs (`;`, `(`, `)`).
fn assert_layout(name: &str, input: &str, output: &str) {
    let before: Vec<u16> = input.encode_utf16().collect();
    let after: Vec<u16> = output.encode_utf16().collect();
    assert_eq!(before.len(), after.len(), "{name}: length in UTF-16 units");
    for (index, (old, new)) in before.iter().zip(&after).enumerate() {
        if old == new {
            continue;
        }
        assert!(
            matches!(*new, 0x20 | 0x28 | 0x29 | 0x3B),
            "{name}: unit {index} changed to {new:#x}"
        );
        assert!(
            !matches!(*old, 0x0A | 0x0D | 0x2028 | 0x2029),
            "{name}: the line terminator at unit {index} changed"
        );
    }
}

/// Strips the input of a marked text and compares with the expected output.
fn assert_case(name: &str, marked: &str) -> bool {
    let case = parse(marked);
    let stripped = strip_types(&case.input, &StripOptions::default())
        .unwrap_or_else(|error| panic!("{name}: {error}"));
    assert_eq!(stripped.code, case.expected, "{name}");
    assert_layout(name, &case.input, &stripped.code);
    true
}

#[test]
fn annotation_and_interface_are_replaced_by_spaces() {
    assert!(assert_case(
        "annotations",
        include_str!("golden/annotations.marked.ts")
    ));
}

#[test]
fn an_interface_at_the_start_keeps_the_line_of_the_next_statement() {
    let marked = include_str!("golden/layout.marked.ts");
    assert_case("layout", marked);
    let case = parse(marked);
    let stripped = strip_types(&case.input, &StripOptions::default()).unwrap();
    let lines: Vec<&str> = stripped.code.lines().collect();
    assert_eq!(lines.len(), 5);
    assert!(lines[..4].iter().all(|line| line.trim().is_empty()));
    assert_eq!(lines[4], "throw new Error(\"Layout\");");
}

#[test]
fn import_type_and_a_typed_binding_are_removed() {
    assert!(assert_case(
        "import type",
        include_str!("golden/import-type.marked.ts")
    ));
}

#[test]
fn commonjs_source_keeps_require_and_module_exports() {
    assert!(assert_case(
        "commonjs",
        include_str!("golden/commonjs.marked.ts")
    ));
}

#[test]
fn module_source_keeps_import_and_export() {
    assert!(assert_case(
        "module",
        include_str!("golden/module.marked.ts")
    ));
}

#[test]
fn generics_are_removed_from_declarations_calls_and_classes() {
    assert!(assert_case(
        "generics",
        include_str!("golden/generics.marked.ts")
    ));
}

#[test]
fn as_satisfies_const_and_non_null_are_removed() {
    assert!(assert_case(
        "assertions",
        include_str!("golden/assertions.marked.ts")
    ));
}

#[test]
fn type_imports_and_exports_are_removed() {
    assert!(assert_case(
        "import and export types",
        include_str!("golden/import-export-types.marked.ts"),
    ));
}

#[test]
fn class_members_modifiers_and_implements_are_removed() {
    assert!(assert_case(
        "classes",
        include_str!("golden/classes.marked.ts")
    ));
}

#[test]
fn a_removed_statement_before_a_parenthesis_gets_a_semicolon() {
    assert!(assert_case("asi", include_str!("golden/asi.marked.ts")));
}

#[test]
fn an_abstract_class_loses_the_modifier() {
    assert!(assert_case(
        "abstract",
        "@@(abstract)@@ class Base {\n  describe() {\n    return 'base';\n  }\n}\n",
    ));
}

#[test]
fn a_declare_statement_is_removed() {
    assert!(assert_case(
        "declare",
        "@@(declare const VERSION: string;)@@\nconsole.log(typeof VERSION);\n",
    ));
}

#[test]
fn an_optional_parameter_loses_the_marker_and_the_type() {
    assert!(assert_case(
        "optional parameter",
        "function greet(name@@(?: string)@@, punctuation = '!') {\n  return name + punctuation;\n}\n",
    ));
}

#[test]
fn an_arrow_function_loses_its_type_parameters_and_return_type() {
    assert!(assert_case(
        "arrow",
        "const identity = @@(<T>)@@(value@@(: T)@@)@@(: T)@@ => value;\n",
    ));
}

#[test]
fn a_namespace_that_holds_only_types_is_removed() {
    assert!(assert_case(
        "type-only namespace",
        "@@(namespace Shapes {\n  export type Id = string;\n})@@\nconsole.log(1);\n",
    ));
}

#[test]
fn an_inline_type_in_an_export_list_is_removed() {
    assert!(assert_case(
        "export list",
        "const value = 1;\nexport { value, @@(type Shape)@@ };\n",
    ));
}

#[test]
fn decorators_stay_in_the_output() {
    assert!(assert_case(
        "decorators",
        "function sealed(constructor@@(: Function)@@) {}\n@sealed\nclass Report {\n  title@@(: string)@@;\n}\n",
    ));
}

#[test]
fn line_terminators_of_windows_files_are_kept() {
    assert!(assert_case(
        "crlf",
        "@@(interface Pair {\r\n  left: string;\r\n})@@\r\nconsole.log(1);\r\n",
    ));
}

#[test]
fn a_type_with_a_character_outside_the_basic_plane_becomes_two_spaces_for_it() {
    let letter = '\u{10348}';
    let marked = format!("const letter@@(: \"{letter}\")@@ = \"{letter}\";\n");
    assert!(assert_case("astral", &marked));
}

#[test]
fn a_non_ascii_identifier_keeps_the_columns_of_the_following_types() {
    assert!(assert_case(
        "non-ascii identifier",
        "const caf\u{e9}@@(: number)@@ = 1;\nconst \u{3b1}@@(: string)@@ = 'a';\n",
    ));
}

#[test]
fn text_without_types_is_returned_unchanged() {
    for source in [
        "",
        "\n",
        "const a = 1;\nconsole.log(a);\n",
        "'use strict';\nfoo();\n",
    ] {
        let stripped = strip_types(source, &StripOptions::default()).unwrap();
        assert_eq!(stripped.code, source);
    }
}

#[test]
fn a_named_file_gets_the_source_url_line() {
    let case = parse("const x@@(: number)@@ = 1;");
    let options = StripOptions {
        kind: ModuleKind::Module,
        filename: Some("/project/a.ts".to_owned()),
    };
    let stripped = strip_types(&case.input, &options).unwrap();
    assert_eq!(
        stripped.code,
        format!("{}\n\n//# sourceURL=/project/a.ts", case.expected)
    );
    assert_eq!(stripped.kind, ModuleKind::Module);
}

#[test]
fn an_empty_file_name_adds_no_source_url_line() {
    let options = StripOptions {
        kind: ModuleKind::Detect,
        filename: Some(String::new()),
    };
    let stripped = strip_types("let a = 1;", &options).unwrap();
    assert_eq!(stripped.code, "let a = 1;");
}

#[test]
fn the_module_kind_does_not_change_the_parse() {
    let sources = [
        (
            "import util from 'node:util';\nutil.inspect(1);\n",
            ModuleKind::CommonJs,
        ),
        (
            "const util = require('node:util');\nmodule.exports = util;\n",
            ModuleKind::Module,
        ),
    ];
    for (source, kind) in sources {
        let options = StripOptions {
            kind,
            filename: None,
        };
        let stripped = strip_types(source, &options).unwrap();
        assert_eq!(stripped.code, source);
        assert_eq!(stripped.kind, kind);
    }
}

#[test]
fn a_larger_program_keeps_its_layout() {
    let source = include_str!("fixtures/union-types.ts");
    let stripped = strip_types(source, &StripOptions::default()).unwrap();
    assert_layout("union types", source, &stripped.code);
    assert_eq!(
        source.matches('\n').count(),
        stripped.code.matches('\n').count()
    );
    assert!(!stripped.code.contains("Awaited"));
    assert!(!stripped.code.contains("RoleAttributes"));
    assert!(stripped.code.contains("console.log(adminRole);"));
    assert!(
        stripped
            .code
            .contains("return String(settings.foo ?? 'none');")
    );
}

#[test]
fn a_statement_after_removed_types_stays_on_its_line() {
    let source = include_str!("fixtures/union-types.ts");
    let stripped = strip_types(source, &StripOptions::default()).unwrap();
    let before: Vec<&str> = source.lines().collect();
    let after: Vec<&str> = stripped.code.lines().collect();
    assert_eq!(before.len(), after.len());
    let wanted = "console.log(partialSettings);";
    let line = before.iter().position(|text| *text == wanted).unwrap();
    assert_eq!(after[line], wanted);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
