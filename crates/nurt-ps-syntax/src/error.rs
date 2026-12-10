// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-syntax::error
// Responsibility:   Syntax errors reported by the tokenizer and the parser.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Syntax errors reported by the tokenizer and the parser.
//!
//! The tokenizer and the parser never stop at the first error: they record
//! it, recover and continue, as PowerShell does, so that one pass reports
//! every error of a script.

use std::fmt;

use crate::position::Span;

/// One syntax error.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParseError {
    /// Error identifier of PowerShell, such as `MissingEndCurlyBrace`,
    /// `UnexpectedToken` or `TerminatorExpectedAtEndOfString`; the value of
    /// `ParseError.ErrorId`.
    pub id: String,
    /// Message in English, worded as PowerShell words it.
    pub message: String,
    /// Extent of the error in the source.
    pub span: Span,
    /// Whether the error means that the input ended too early (an open
    /// block, string or here-string); an interactive session reads another
    /// line instead of reporting it.
    pub incomplete_input: bool,
}

impl ParseError {
    /// Creates an error that is not caused by incomplete input.
    #[must_use]
    pub fn new(id: impl Into<String>, message: impl Into<String>, span: Span) -> Self {
        ParseError {
            id: id.into(),
            message: message.into(),
            span,
            incomplete_input: false,
        }
    }

    /// Creates an error caused by input that ended too early.
    #[must_use]
    pub fn incomplete(id: impl Into<String>, message: impl Into<String>, span: Span) -> Self {
        ParseError {
            id: id.into(),
            message: message.into(),
            span,
            incomplete_input: true,
        }
    }
}

impl fmt::Display for ParseError {
    /// Writes the position, the message and the identifier of the error.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {} ({})", self.span.start, self.message, self.id)
    }
}

impl std::error::Error for ParseError {}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
