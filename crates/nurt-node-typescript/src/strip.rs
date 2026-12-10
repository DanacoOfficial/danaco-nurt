// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-node-typescript/src/strip.rs
// Responsibility:   Strips TypeScript types from source text with the output of Node.js 26.
// Dependencies:     swc_ts_fast_strip, serde_json
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Type stripping of one source text.

use std::panic::{AssertUnwindSafe, catch_unwind};

use swc_ts_fast_strip::Options;

use crate::engine::{self, Failure, RawDiagnostic};
use crate::error::{Position, TypeScriptError, TypeScriptErrorCode};
use crate::options::ModuleKind;

/// Input of [`strip_types`] besides the source text.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StripOptions {
    /// The module kind of the file, copied to [`StrippedSource::kind`].
    ///
    /// The kind does not change the parse: Node.js strips the three kinds with
    /// the same parser mode (`parse_program`), which accepts both `import` and
    /// `require` syntax. A `.cts` file with `import` and an `.mts` file with
    /// `module.exports` therefore strip without an error, and the error comes
    /// from the module system at run time, as in Node.js.
    pub kind: ModuleKind,
    /// The name of the file, used in diagnostics. When it is not empty, the
    /// output ends with the line `//# sourceURL=<filename>` after an empty
    /// line, as the loader of Node.js 26 does for files and for `--eval`.
    pub filename: Option<String>,
}

/// The result of [`strip_types`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StrippedSource {
    /// The code with the types replaced by spaces. It has the same length in
    /// UTF-16 code units as the input, the same line terminators at the same
    /// offsets, and no source map is needed: every token that remains is at
    /// its original line and column. When the options named a file, the text
    /// `\n\n//# sourceURL=<filename>` follows.
    pub code: String,
    /// The module kind from the options.
    pub kind: ModuleKind,
}

/// Replaces the TypeScript syntax of `source` with whitespace, with the result
/// and the diagnostics of the loader of Node.js 26.14.0.
///
/// This is the "strip-only" mode of SWC with the options of the `amaro` module
/// of Node.js: the parser accepts decorators, the keyword `module` for a
/// namespace is an error, and `.tsx` syntax is off. Syntax that cannot be
/// removed without generating code is an error. The first diagnostic becomes
/// the error, as in Node.js.
///
/// # Errors
///
/// * [`TypeScriptErrorCode::InvalidSyntax`] when the source does not parse.
/// * [`TypeScriptErrorCode::UnsupportedSyntax`] for `enum`, `namespace` with
///   runtime code, parameter properties, `import a = b.c`, `export =`, the
///   angle-bracket assertion `<T>expr`, the keyword `module` and a unary or
///   `await` operand on the left of `**`. The messages are those of SWC, for
///   example `TypeScript enum is not supported in strip-only mode`.
/// * [`TypeScriptErrorCode::Assertion`] when the parser fails without a
///   diagnostic or panics; Node.js reports this case as an assertion failure.
///
/// # Examples
///
/// ```
/// use nurt_node_typescript::{StripOptions, strip_types};
///
/// let source = "const answer: number = 42;\ninterface Shape { sides: number }\n";
/// let stripped = strip_types(source, &StripOptions::default()).unwrap();
/// assert_eq!(stripped.code.len(), source.len());
/// assert!(stripped.code.starts_with("const answer"));
/// assert!(stripped.code.contains("= 42;"));
/// assert!(!stripped.code.contains("number"));
/// assert!(!stripped.code.contains("interface"));
/// ```
///
/// The result keeps the length of the source, because the types are replaced by blanks.
pub fn strip_types(
    source: &str,
    options: &StripOptions,
) -> Result<StrippedSource, TypeScriptError> {
    let filename = options
        .filename
        .as_deref()
        .filter(|filename| !filename.is_empty());
    let swc_options = build_options(filename)?;
    let outcome = catch_unwind(AssertUnwindSafe(|| engine::run(source, swc_options)));
    let code = match outcome {
        Ok(Ok(code)) => code,
        Ok(Err(Failure::Diagnostics(diagnostics))) => {
            return Err(error_from_diagnostics(source, diagnostics));
        }
        Ok(Err(Failure::Engine(message))) => {
            return Err(TypeScriptError::new(
                TypeScriptErrorCode::Assertion,
                message,
            ));
        }
        Err(payload) => {
            return Err(TypeScriptError::new(
                TypeScriptErrorCode::Assertion,
                panic_message(payload.as_ref()),
            ));
        }
    };
    let code = match filename {
        Some(filename) => format!("{code}\n\n//# sourceURL={filename}"),
        None => code,
    };
    Ok(StrippedSource {
        code,
        kind: options.kind,
    })
}

/// Builds the options of `swc_ts_fast_strip` the way `amaro` does: from the
/// object `{ mode: "strip-only", deprecatedTsModuleAsError: true, filename }`
/// by deserialization, so that every other field has the default that the
/// WebAssembly module of Node.js has (decorators on, `.tsx` off, parse mode
/// chosen by the parser).
fn build_options(filename: Option<&str>) -> Result<Options, TypeScriptError> {
    let mut object = serde_json::json!({
        "mode": "strip-only",
        "deprecatedTsModuleAsError": true,
    });
    if let (Some(filename), Some(map)) = (filename, object.as_object_mut()) {
        map.insert("filename".to_owned(), serde_json::Value::from(filename));
    }
    serde_json::from_value(object).map_err(|error| {
        TypeScriptError::new(
            TypeScriptErrorCode::Assertion,
            format!("invalid options of the TypeScript parser: {error}"),
        )
    })
}

/// Maps the first diagnostic to the error that Node.js throws for it.
fn error_from_diagnostics(source: &str, diagnostics: Vec<RawDiagnostic>) -> TypeScriptError {
    let Some(first) = diagnostics.into_iter().next() else {
        return TypeScriptError::new(
            TypeScriptErrorCode::Assertion,
            "the TypeScript parser reported an error without a diagnostic",
        );
    };
    let code = match first.code.as_deref() {
        Some("UnsupportedSyntax") => TypeScriptErrorCode::UnsupportedSyntax,
        Some("InvalidSyntax") => TypeScriptErrorCode::InvalidSyntax,
        _ => return TypeScriptError::new(TypeScriptErrorCode::Assertion, first.message),
    };
    let start = first.start.map(|raw| Position {
        line: raw.line,
        column: raw.column,
    });
    let end = first.end.map(|raw| Position {
        line: raw.line,
        column: raw.column,
    });
    let snippet = start.map(|start| snippet_of(source, start, end));
    TypeScriptError::new(code, first.message).with_location(first.filename, start, end, snippet)
}

/// Renders the line of `start` and a marker line below it. The marker covers
/// the span when it ends on the same line and is one column wide otherwise.
fn snippet_of(source: &str, start: Position, end: Option<Position>) -> String {
    let line = source
        .split('\n')
        .nth(start.line.saturating_sub(1))
        .map(|text| text.strip_suffix('\r').unwrap_or(text))
        .unwrap_or_default();
    let width = match end {
        Some(end) if end.line == start.line && end.column > start.column => {
            end.column - start.column
        }
        _ => 1,
    };
    format!("{line}\n{}{}", " ".repeat(start.column), "^".repeat(width))
}

/// Extracts the text of a panic payload.
fn panic_message(payload: &(dyn std::any::Any + Send)) -> String {
    let detail = payload
        .downcast_ref::<&str>()
        .map(|text| (*text).to_owned())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "unknown failure".to_owned());
    format!("the TypeScript parser failed: {detail}")
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
