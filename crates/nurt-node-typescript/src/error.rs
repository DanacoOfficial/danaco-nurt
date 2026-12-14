// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-node-typescript/src/error.rs
// Responsibility:   Errors of TypeScript support with the codes and messages of Node.js 26.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Errors of TypeScript support.
//!
//! Every error carries the code that Node.js 26 gives to the same condition,
//! the class of the JavaScript error that Node.js throws, and the message
//! text. A loader throws a JavaScript error of that class with that code and
//! message.

use std::fmt;
use std::path::Path;

/// The code of an error, as in `lib/internal/errors.js` of Node.js 26.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TypeScriptErrorCode {
    /// `ERR_INVALID_TYPESCRIPT_SYNTAX`: the source does not parse.
    InvalidSyntax,
    /// `ERR_UNSUPPORTED_TYPESCRIPT_SYNTAX`: the source uses syntax that needs
    /// code generation (`enum`, `namespace` with code, parameter properties,
    /// import aliases, angle-bracket assertions, `export =`, `module`).
    UnsupportedSyntax,
    /// `ERR_UNSUPPORTED_NODE_MODULES_TYPE_STRIPPING`: a TypeScript file below
    /// `node_modules` that the rules of Node.js do not allow to strip.
    UnsupportedNodeModulesStripping,
    /// `ERR_UNKNOWN_FILE_EXTENSION`: a TypeScript extension while type
    /// stripping is turned off.
    UnknownFileExtension,
    /// `ERR_ASSERTION`: the parser failed in a way that has no diagnostic.
    Assertion,
}

impl TypeScriptErrorCode {
    /// The code as a string, the value of the property `code` of the error.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::InvalidSyntax => "ERR_INVALID_TYPESCRIPT_SYNTAX",
            Self::UnsupportedSyntax => "ERR_UNSUPPORTED_TYPESCRIPT_SYNTAX",
            Self::UnsupportedNodeModulesStripping => "ERR_UNSUPPORTED_NODE_MODULES_TYPE_STRIPPING",
            Self::UnknownFileExtension => "ERR_UNKNOWN_FILE_EXTENSION",
            Self::Assertion => "ERR_ASSERTION",
        }
    }

    /// The name of the JavaScript error class that Node.js throws for the
    /// code: `SyntaxError`, `Error`, `TypeError` or `AssertionError`.
    #[must_use]
    pub const fn js_class(self) -> &'static str {
        match self {
            Self::InvalidSyntax | Self::UnsupportedSyntax => "SyntaxError",
            Self::UnsupportedNodeModulesStripping => "Error",
            Self::UnknownFileExtension => "TypeError",
            Self::Assertion => "AssertionError",
        }
    }
}

impl fmt::Display for TypeScriptErrorCode {
    /// Writes the name of the error code.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// A position in the source: the line counts from one, the column from zero.
///
/// The column is the display column that SWC reports, which is the value that
/// the WebAssembly module of Node.js passes to the error decoration.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Position {
    /// Line number, counted from one.
    pub line: usize,
    /// Display column, counted from zero.
    pub column: usize,
}

/// An error of TypeScript support.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TypeScriptError {
    code: TypeScriptErrorCode,
    message: String,
    filename: Option<String>,
    start: Option<Position>,
    end: Option<Position>,
    snippet: Option<String>,
}

impl TypeScriptError {
    /// Creates an error without a location.
    #[must_use]
    pub fn new(code: TypeScriptErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            filename: None,
            start: None,
            end: None,
            snippet: None,
        }
    }

    /// Creates the error for a file below `node_modules` that may not be
    /// stripped. The message is the one of Node.js.
    #[must_use]
    pub fn node_modules(path: &Path) -> Self {
        Self::new(
            TypeScriptErrorCode::UnsupportedNodeModulesStripping,
            format!(
                "Stripping types is currently unsupported for files under node_modules, for \"{}\"",
                path.display()
            ),
        )
    }

    /// Creates the error for a TypeScript extension while stripping is off.
    /// The message is the one of Node.js.
    #[must_use]
    pub fn unknown_extension(extension: &str, path: &Path) -> Self {
        Self::new(
            TypeScriptErrorCode::UnknownFileExtension,
            format!(
                "Unknown file extension \"{extension}\" for {}",
                path.display()
            ),
        )
    }

    /// Attaches the location of the problem and a snippet of the source.
    #[must_use]
    pub(crate) fn with_location(
        mut self,
        filename: Option<String>,
        start: Option<Position>,
        end: Option<Position>,
        snippet: Option<String>,
    ) -> Self {
        self.filename = filename;
        self.start = start;
        self.end = end;
        self.snippet = snippet;
        self
    }

    /// The code of the error.
    #[must_use]
    pub const fn code(&self) -> TypeScriptErrorCode {
        self.code
    }

    /// The message, the argument of the constructor of the JavaScript error.
    #[must_use]
    pub fn message(&self) -> &str {
        &self.message
    }

    /// The name of the file that SWC reports; `<anon>` when the call gave no
    /// file name.
    #[must_use]
    pub fn filename(&self) -> Option<&str> {
        self.filename.as_deref()
    }

    /// Start of the primary span of the diagnostic.
    #[must_use]
    pub const fn start(&self) -> Option<Position> {
        self.start
    }

    /// End of the primary span of the diagnostic.
    #[must_use]
    pub const fn end(&self) -> Option<Position> {
        self.end
    }

    /// The line of the source with a marker below the span.
    #[must_use]
    pub fn snippet(&self) -> Option<&str> {
        self.snippet.as_deref()
    }

    /// The text that Node.js puts before the stack of a syntax error:
    /// `<file>:<line>` and the snippet, on two lines.
    ///
    /// Returns `None` when the error has no location.
    #[must_use]
    pub fn stack_header(&self) -> Option<String> {
        let filename = self.filename.as_deref()?;
        let start = self.start?;
        let snippet = self.snippet.as_deref()?;
        Some(format!("{filename}:{}\n{snippet}", start.line))
    }
}

impl fmt::Display for TypeScriptError {
    /// Writes the error as the JavaScript class, the code and the message.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "{} [{}]: {}",
            self.code.js_class(),
            self.code,
            self.message
        )
    }
}

impl std::error::Error for TypeScriptError {}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
