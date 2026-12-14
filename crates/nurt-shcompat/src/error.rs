// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-shcompat::error
// Responsibility:   The syntax error of the shell parser.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The syntax error of the shell parser.

use std::error::Error;
use std::fmt;

/// A syntax error found while reading shell text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    /// Line of the error, counted from 1.
    pub line: u32,
    /// Column of the error in characters, counted from 1.
    pub column: u32,
    /// Message in the wording of bash, without the program name and the line,
    /// for example ``syntax error near unexpected token `fi'``.
    pub message: String,
    /// Whether the text ended before the construct was complete. An interactive
    /// shell asks for another line in that case.
    pub incomplete: bool,
    /// The text of the input line that holds the offending token. The shell
    /// prints it in quotes on a second line after a syntax error.
    pub context: Option<String>,
}

impl ParseError {
    /// Creates an error at `line` and `column`.
    #[must_use]
    pub fn new(line: u32, column: u32, message: impl Into<String>) -> Self {
        Self {
            line,
            column,
            message: message.into(),
            incomplete: false,
            context: None,
        }
    }

    /// Attaches the text of the input line that holds the offending token.
    #[must_use]
    pub fn with_context(mut self, line: impl Into<String>) -> Self {
        self.context = Some(line.into());
        self
    }

    /// Marks the error as caused by the end of the text.
    #[must_use]
    pub const fn at_end_of_text(mut self) -> Self {
        self.incomplete = true;
        self
    }

    /// Formats the error as the shell `name` prints it:
    /// `name: line N: message`.
    #[must_use]
    pub fn render(&self, name: &str) -> String {
        format!("{name}: line {}: {}", self.line, self.message)
    }
}

impl fmt::Display for ParseError {
    /// Formats the error with its line number.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}: {}", self.line, self.message)
    }
}

impl Error for ParseError {}

#[cfg(test)]
mod tests {
    use super::ParseError;

    /// Covers the case: renders the message with the shell name.
    #[test]
    fn renders_the_message_with_the_shell_name() {
        let error = ParseError::new(3, 5, "syntax error near unexpected token `fi'");
        assert_eq!(
            error.render("bash"),
            "bash: line 3: syntax error near unexpected token `fi'"
        );
        assert!(!error.incomplete);
    }

    /// Covers the case: marks the end of text.
    #[test]
    fn marks_the_end_of_text() {
        let error = ParseError::new(1, 1, "unexpected end of file").at_end_of_text();
        assert!(error.incomplete);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
