// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-node-typescript/tests/errors.rs
// Responsibility:   Errors of type stripping: codes, messages and locations of Node.js 26.
// Dependencies:     nurt_node_typescript
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Errors of type stripping: codes, messages and locations of Node.js 26.
//!
//! The messages are those that Node.js 26.14.0 prints for the same sources;
//! `test/es-module/test-typescript.mjs` of Node.js checks the enum, namespace
//! and decorator cases by the text of the message.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "tests report a failure by panicking"
)]

use nurt_node_typescript::{
    Position, StripOptions, TypeScriptError, TypeScriptErrorCode, strip_types,
};

fn fail(source: &str) -> TypeScriptError {
    strip_types(source, &StripOptions::default()).unwrap_err()
}

fn assert_unsupported(source: &str, message: &str) -> TypeScriptError {
    let error = fail(source);
    assert_eq!(
        error.code(),
        TypeScriptErrorCode::UnsupportedSyntax,
        "{source}"
    );
    assert_eq!(error.message(), message, "{source}");
    error
}

#[test]
fn an_enum_is_unsupported() {
    let error = assert_unsupported(
        "enum Color {\n  Red,\n  Green,\n  Blue,\n}\n\nconsole.log(Color.Red);\n",
        "TypeScript enum is not supported in strip-only mode",
    );
    assert_eq!(error.start(), Some(Position { line: 1, column: 0 }));
}

#[test]
fn a_namespace_with_code_is_unsupported() {
    let error = assert_unsupported(
        "namespace Validation {\n  const pattern = /^[A-Za-z]+$/;\n  export class Validator {}\n}\n",
        "TypeScript namespace declaration is not supported in strip-only mode",
    );
    assert_eq!(error.start(), Some(Position { line: 1, column: 0 }));
}

#[test]
fn an_exported_namespace_with_a_value_is_unsupported() {
    assert!(
        !format!(
            "{:?}",
            assert_unsupported(
                "export namespace A {\n  export let x = 1;\n}\n",
                "TypeScript namespace declaration is not supported in strip-only mode",
            )
        )
        .is_empty()
    );
}

#[test]
fn a_parameter_property_is_unsupported() {
    let error = assert_unsupported(
        "class Test<T> {\n  constructor(private value: T) {}\n}\n",
        "TypeScript parameter property is not supported in strip-only mode",
    );
    assert_eq!(error.start().map(|position| position.line), Some(2));
}

#[test]
fn an_import_alias_is_unsupported() {
    assert!(
        !format!(
            "{:?}",
            assert_unsupported(
                "import alias = Outer.Inner;\n",
                "TypeScript import equals declaration is not supported in strip-only mode",
            )
        )
        .is_empty()
    );
}

#[test]
fn an_export_assignment_is_unsupported() {
    assert!(
        !format!(
            "{:?}",
            assert_unsupported(
                "const value = 1;\nexport = value;\n",
                "TypeScript export assignment is not supported in strip-only mode",
            )
        )
        .is_empty()
    );
}

#[test]
fn an_angle_bracket_assertion_is_unsupported() {
    assert!(!format!("{:?}", assert_unsupported(
        "const value = <number>other;\n",
        "The angle-bracket syntax for type assertions, `<T>expr`, is not supported in type strip mode. Instead, use the 'as' syntax: `expr as T`.",
    )).is_empty());
}

#[test]
fn the_module_keyword_is_unsupported() {
    assert!(
        !format!(
            "{:?}",
            assert_unsupported(
                "module Legacy {\n  export const x = 1;\n}\n",
                "`module` keyword is not supported. Use `namespace` instead.",
            )
        )
        .is_empty()
    );
}

#[test]
fn the_first_diagnostic_becomes_the_error() {
    let error = assert_unsupported(
        "enum A { X }\nnamespace N { export const y = 1; }\n",
        "TypeScript enum is not supported in strip-only mode",
    );
    assert_eq!(error.start().map(|position| position.line), Some(1));
}

#[test]
fn a_syntax_error_has_the_invalid_syntax_code() {
    let error = fail("function foo(): string {\n  await Promise.resolve(1);\n}\n");
    assert_eq!(error.code(), TypeScriptErrorCode::InvalidSyntax);
    assert!(!error.message().is_empty());
    assert_eq!(error.start().map(|position| position.line), Some(2));
}

#[test]
fn a_missing_initializer_name_is_a_syntax_error() {
    let error = fail("const = 1;\n");
    assert_eq!(error.code(), TypeScriptErrorCode::InvalidSyntax);
    assert_eq!(error.start().map(|position| position.line), Some(1));
}

#[test]
fn an_unterminated_interface_is_a_syntax_error() {
    let error = fail("interface Open {\n  name: string;\n");
    assert_eq!(error.code(), TypeScriptErrorCode::InvalidSyntax);
}

#[test]
fn display_has_the_form_of_a_node_error() {
    let error = fail("enum Color { Red }\n");
    assert_eq!(
        error.to_string(),
        "SyntaxError [ERR_UNSUPPORTED_TYPESCRIPT_SYNTAX]: TypeScript enum is not supported in strip-only mode"
    );
}

#[test]
fn a_named_file_gives_the_stack_header_of_node() {
    let options = StripOptions {
        filename: Some("/project/enum.ts".to_owned()),
        ..StripOptions::default()
    };
    let error = strip_types("enum Color { Red }\n", &options).unwrap_err();
    assert_eq!(error.filename(), Some("/project/enum.ts"));
    let header = error.stack_header().unwrap();
    assert!(header.starts_with("/project/enum.ts:1\nenum Color { Red }\n^"));
}

#[test]
fn an_anonymous_source_is_reported_as_anon() {
    let error = fail("enum Color { Red }\n");
    assert_eq!(error.filename(), Some("<anon>"));
}

#[test]
fn the_code_of_an_error_has_the_string_and_class_of_node() {
    let table = [
        (
            TypeScriptErrorCode::InvalidSyntax,
            "ERR_INVALID_TYPESCRIPT_SYNTAX",
            "SyntaxError",
        ),
        (
            TypeScriptErrorCode::UnsupportedSyntax,
            "ERR_UNSUPPORTED_TYPESCRIPT_SYNTAX",
            "SyntaxError",
        ),
        (
            TypeScriptErrorCode::UnsupportedNodeModulesStripping,
            "ERR_UNSUPPORTED_NODE_MODULES_TYPE_STRIPPING",
            "Error",
        ),
        (
            TypeScriptErrorCode::UnknownFileExtension,
            "ERR_UNKNOWN_FILE_EXTENSION",
            "TypeError",
        ),
        (
            TypeScriptErrorCode::Assertion,
            "ERR_ASSERTION",
            "AssertionError",
        ),
    ];
    for (code, text, class) in table {
        assert_eq!(code.as_str(), text);
        assert_eq!(code.to_string(), text);
        assert_eq!(code.js_class(), class);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
