// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cmd::parse::lexer
// Responsibility:   Character-level reading of phase 2 of cmd.exe: carets, quotes and words.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Character-level reading of phase 2 of `cmd.exe`: carets, quotes and
//! words.
//!
//! The rules of phase 2 that this module implements:
//!
//! * Outside double quotes `^` escapes the next character: the caret is
//!   removed and the character is literal, whatever it is (`^&`, `^|`, `^<`,
//!   `^>`, `^(`, `^)`, `^"`, `^^`, `^ `). A caret at the end of a line is
//!   removed.
//! * A double quote opens a quoted section that ends at the next double quote
//!   or at the end of the line. Inside it every character, including `^`, is
//!   literal and no operator is recognized. The quotes themselves stay in the
//!   text.
//! * A line feed ends the section of a line; quoting never spans lines.
//!
//! The text that comes out of these rules is exactly the text that phase 3
//! (delayed expansion) reads, so a `^` that survives (from `^^`, or from a
//! quoted section) is still there for phase 3 to treat as an escape of `!`.

/// Characters that end a keyword or the name of a command when it is read as
/// a word.
const WORD_DELIMITERS: &[char] = &[
    ' ', '\t', '\n', ',', ';', '=', '(', ')', '&', '|', '<', '>', '^', '"',
];

/// Cursor over the characters of one logical line.
pub(crate) struct Lexer {
    chars: Vec<char>,
    pos: usize,
}

impl Lexer {
    /// Creates a cursor at the start of `text`.
    pub(crate) fn new(text: &str) -> Self {
        Self {
            chars: text.chars().collect(),
            pos: 0,
        }
    }

    /// The character at the cursor.
    pub(crate) fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    /// The character `offset` places after the cursor.
    pub(crate) fn peek_at(&self, offset: usize) -> Option<char> {
        self.chars.get(self.pos + offset).copied()
    }

    /// Moves the cursor one character on.
    pub(crate) fn advance(&mut self) {
        self.skip(1);
    }

    /// Moves the cursor `count` characters on, not past the end.
    pub(crate) fn skip(&mut self, count: usize) {
        self.pos = (self.pos + count).min(self.chars.len());
    }

    /// Index of the cursor.
    pub(crate) fn position(&self) -> usize {
        self.pos
    }

    /// Moves the cursor to `position`.
    pub(crate) fn set_position(&mut self, position: usize) {
        self.pos = position.min(self.chars.len());
    }

    /// Skips spaces and tabs.
    pub(crate) fn skip_blanks(&mut self) {
        while matches!(self.peek(), Some(' ' | '\t')) {
            self.pos += 1;
        }
    }

    /// Skips spaces, tabs and the delimiters `,`, `;` and `=` that `cmd.exe`
    /// ignores in front of a command.
    pub(crate) fn skip_leading(&mut self) {
        while matches!(self.peek(), Some(' ' | '\t' | ',' | ';' | '=')) {
            self.pos += 1;
        }
    }

    /// The word at the cursor in lower case, without moving the cursor.
    pub(crate) fn peek_word(&self) -> String {
        self.chars
            .get(self.pos..)
            .unwrap_or_default()
            .iter()
            .take_while(|c| !WORD_DELIMITERS.contains(c))
            .collect::<String>()
            .to_lowercase()
    }

    /// The text up to the next blank or line feed, without moving the cursor.
    pub(crate) fn peek_token(&self) -> String {
        self.chars
            .get(self.pos..)
            .unwrap_or_default()
            .iter()
            .take_while(|c| !matches!(c, ' ' | '\t' | '\n'))
            .collect()
    }

    /// Consumes `keyword` (lower case ASCII) when the word at the cursor is
    /// that keyword without regard to case.
    pub(crate) fn consume_keyword(&mut self, keyword: &str) -> bool {
        if self.peek_word() == keyword {
            self.skip(keyword.len());
            true
        } else {
            false
        }
    }

    /// Consumes the switch `/letter` when it is followed by a blank or the end.
    pub(crate) fn consume_switch(&mut self, letter: char) -> bool {
        let matches_switch = self.peek() == Some('/')
            && self
                .peek_at(1)
                .is_some_and(|c| c.eq_ignore_ascii_case(&letter))
            && matches!(self.peek_at(2), None | Some(' ' | '\t' | '\n'));
        if matches_switch {
            self.skip(2);
        }
        matches_switch
    }

    /// Whether only blanks stand between the cursor and the start of its line.
    pub(crate) fn at_line_start(&self) -> bool {
        self.chars
            .get(..self.pos)
            .unwrap_or_default()
            .iter()
            .rev()
            .take_while(|c| **c != '\n')
            .all(|c| matches!(c, ' ' | '\t'))
    }

    /// Consumes the text up to the end of the line, without the line feed.
    pub(crate) fn rest_of_line(&mut self) -> String {
        let start = self.pos;
        while !matches!(self.peek(), None | Some('\n')) {
            self.pos += 1;
        }
        self.chars
            .get(start..self.pos)
            .unwrap_or_default()
            .iter()
            .collect()
    }

    /// Consumes one unit of text under the rules of phase 2 and appends the
    /// resulting text to `out`.
    ///
    /// `in_quote` is the quote state and is updated. A caret outside quotes
    /// drops itself and appends the character after it; at the end of the
    /// line it only drops itself.
    pub(crate) fn take_plain(&mut self, out: &mut String, in_quote: &mut bool) {
        let Some(c) = self.peek() else {
            return;
        };
        self.pos += 1;
        if *in_quote {
            out.push(c);
            *in_quote = c != '"';
            return;
        }
        match c {
            '"' => {
                out.push(c);
                *in_quote = true;
            }
            '^' => match self.peek() {
                Some(next) if next != '\n' => {
                    out.push(next);
                    self.pos += 1;
                }
                _ => {}
            },
            _ => out.push(c),
        }
    }
}

/// Applies the escape rules of phase 2 to `text`: removes the `^` that
/// escapes a character outside double quotes and keeps everything else.
///
/// Quoting restarts after each line feed. The result is what `cmd.exe`
/// passes on to the next phase when `text` is part of a command.
///
/// # Examples
///
/// ```
/// use nurt_cmd::parse::lexer::strip_carets;
///
/// assert_eq!(strip_carets("a^&b"), "a&b");
/// assert_eq!(strip_carets("a^^b"), "a^b");
/// assert_eq!(strip_carets("\"a^&b\""), "\"a^&b\"");
/// assert_eq!(strip_carets("end^"), "end");
/// ```
/// The example shows the use of `strip_carets`.
#[must_use]
pub fn strip_carets(text: &str) -> String {
    let mut lexer = Lexer::new(text);
    let mut out = String::with_capacity(text.len());
    let mut in_quote = false;
    while let Some(c) = lexer.peek() {
        if c == '\n' {
            out.push(c);
            lexer.advance();
            in_quote = false;
        } else {
            lexer.take_plain(&mut out, &mut in_quote);
        }
    }
    out
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
