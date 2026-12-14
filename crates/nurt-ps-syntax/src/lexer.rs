// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-syntax::lexer
// Responsibility:   Tokenizer of PowerShell source text driven by the parser.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Tokenizer of PowerShell source text.
//!
//! PowerShell has no context-free token grammar: the same characters form
//! different tokens depending on where they stand. `-Path` is a parameter in
//! the arguments of a command and `-eq` is an operator between two operands;
//! `foo.txt` is a bare word in a command and a member access in an
//! expression. The [`Tokenizer`] therefore scans one token at a time in a
//! [`Mode`] that the caller chooses:
//!
//! * [`Mode::Statement`]: the first token of a statement. A bare word is a
//!   keyword or the name of a command, `:name` is a loop label, and anything
//!   else is scanned as in expression mode.
//! * [`Mode::Command`]: the arguments of a command. Words are generic tokens
//!   that end at white space and at `; | & , ( ) { } < >`; `-Name` and
//!   `-Name:` are parameters; a word that is a number is a number.
//! * [`Mode::Expression`]: operands and operators. Words are identifiers or
//!   keywords, `-eq` is an operator, `1kb` is a number.
//! * [`Mode::Member`]: the name after `.`, `::` or `?.` and the key of a
//!   hashtable. A word is always an identifier, even when it is a keyword.
//!
//! [`tokenize`] drives the tokenizer with a heuristic that follows the common
//! shape of a script, for tools that need only a token list. The parser
//! chooses the mode itself and obtains its token list from the tokens it
//! consumes.
//!
//! Positions are byte offsets together with 1-based lines and columns in
//! UTF-16 code units. The characters `\u{2013}`, `\u{2014}` and `\u{2015}`
//! count as a dash, and `\u{2018}` to `\u{201B}` and `\u{201C}` to
//! `\u{201E}` count as quotes, as in PowerShell.

use crate::error::ParseError;
use crate::literal::{Constant, VariablePath};
use crate::position::{Position, Span};
use crate::token::{Redirection, RedirectionStream, Token, TokenFlags, TokenKind, TokenValue};

/// Largest value of a `[decimal]`.
const DECIMAL_MAX: u128 = 79_228_162_514_264_337_593_543_950_335;

/// Scanning mode chosen by the caller before every token.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Mode {
    /// First token of a statement.
    Statement,
    /// Arguments of a command.
    Command,
    /// Operands and operators of an expression.
    Expression,
    /// Name of a member or key of a hashtable.
    Member,
}

/// A saved position of a [`Tokenizer`], restored with [`Tokenizer::rewind`].
#[derive(Clone, Copy, Debug)]
pub struct Checkpoint {
    pos: usize,
    mode: Mode,
    errors: usize,
    trivia: usize,
}

/// Tokenizer over a range of a source text.
///
/// The tokenizer never fails: every call to [`Tokenizer::scan`] returns a
/// token and advances, and problems are recorded in an error list.
#[derive(Clone, Debug)]
pub struct Tokenizer<'a> {
    src: &'a str,
    pos: usize,
    end: usize,
    line_starts: Vec<usize>,
    mode: Mode,
    errors: Vec<ParseError>,
    trivia: Vec<Token>,
}

/// Text scanned as a generic word.
struct Generic {
    value: String,
    nested: Vec<Token>,
    expandable: bool,
    quoted: bool,
    error: bool,
}

/// Creates the token flags for the mode and the preceding space.
fn flags(space: bool, mode: Mode) -> TokenFlags {
    TokenFlags {
        command_mode: mode == Mode::Command,
        preceded_by_space: space,
        has_error: false,
    }
}

/// Reports whether the character is a dash.
fn is_dash(c: char) -> bool {
    matches!(c, '-' | '\u{2013}' | '\u{2014}' | '\u{2015}')
}

/// Reports whether the character is a single quote.
fn is_single_quote(c: char) -> bool {
    matches!(c, '\'' | '\u{2018}' | '\u{2019}' | '\u{201A}' | '\u{201B}')
}

/// Reports whether the character is a double quote.
fn is_double_quote(c: char) -> bool {
    matches!(c, '"' | '\u{201C}' | '\u{201D}' | '\u{201E}')
}

/// Reports whether the character is blank space other than a line break.
fn is_blank(c: char) -> bool {
    c != '\n' && c != '\r' && c.is_whitespace()
}

/// Reports whether the character may appear in a name.
fn is_name_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '?'
}

/// Reports whether the character may appear in a word.
fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Reports whether the character ends a generic token.
fn is_generic_end(c: char) -> bool {
    is_blank(c)
        || matches!(
            c,
            '\n' | '\r' | ';' | '|' | '&' | ',' | '(' | ')' | '{' | '}' | '<' | '>'
        )
}

/// Reports whether the token kind is a contextual keyword.
fn is_contextual(kind: TokenKind) -> bool {
    matches!(
        kind,
        TokenKind::Hidden
            | TokenKind::Static
            | TokenKind::Base
            | TokenKind::Public
            | TokenKind::Private
            | TokenKind::Default
            | TokenKind::Type
            | TokenKind::Command
            | TokenKind::Module
            | TokenKind::Namespace
            | TokenKind::Assembly
    )
}

/// The keyword kind of `text`, without the words that are keywords only in
/// a certain place (`hidden`, `static`, `base`, `default`, `type`, `using`
/// sub-keywords); the parser recognizes those by their text.
#[must_use]
pub fn keyword_kind(text: &str) -> Option<TokenKind> {
    TokenKind::keyword(text).filter(|kind| !is_contextual(*kind))
}

/// Returns the character of a simple escape sequence.
fn simple_escape(c: char) -> char {
    match c {
        '0' => '\0',
        'a' => '\u{7}',
        'b' => '\u{8}',
        'e' => '\u{1B}',
        'f' => '\u{C}',
        'n' => '\n',
        'r' => '\r',
        't' => '\t',
        'v' => '\u{B}',
        other => other,
    }
}

/// Returns the redirection stream of the digit.
fn stream_of(digit: char) -> RedirectionStream {
    match digit {
        '*' => RedirectionStream::All,
        '2' => RedirectionStream::Error,
        '3' => RedirectionStream::Warning,
        '4' => RedirectionStream::Verbose,
        '5' => RedirectionStream::Debug,
        '6' => RedirectionStream::Information,
        _ => RedirectionStream::Output,
    }
}

impl<'a> Tokenizer<'a> {
    /// Creates a tokenizer over the whole of `source`, starting in
    /// [`Mode::Statement`].
    #[must_use]
    pub fn new(source: &'a str) -> Self {
        Self::with_range(source, 0, source.len())
    }

    /// Creates a tokenizer over `start..end` of `source`. Positions of its
    /// tokens refer to the whole of `source`. Offsets that are not on a
    /// character boundary are moved to the end of the source.
    #[must_use]
    pub fn with_range(source: &'a str, start: usize, end: usize) -> Self {
        let end = if source.is_char_boundary(end.min(source.len())) {
            end.min(source.len())
        } else {
            source.len()
        };
        let start = if source.is_char_boundary(start.min(end)) {
            start.min(end)
        } else {
            end
        };
        let mut line_starts = vec![0usize];
        let bytes = source.as_bytes();
        let mut i = 0usize;
        while i < bytes.len() {
            match bytes.get(i) {
                Some(b'\n') => line_starts.push(i + 1),
                Some(b'\r') => {
                    if bytes.get(i + 1) == Some(&b'\n') {
                        i += 1;
                    }
                    line_starts.push(i + 1);
                }
                _ => {}
            }
            i += 1;
        }
        Tokenizer {
            src: source,
            pos: start,
            end,
            line_starts,
            mode: Mode::Statement,
            errors: Vec::new(),
            trivia: Vec::new(),
        }
    }

    /// The whole source text.
    #[must_use]
    pub fn source(&self) -> &'a str {
        self.src
    }

    /// Byte offset of the next character to scan.
    #[must_use]
    pub fn offset(&self) -> usize {
        self.pos
    }

    /// Byte offset where the scanned range ends.
    #[must_use]
    pub fn end_offset(&self) -> usize {
        self.end
    }

    /// Moves the scan position to `offset` (clamped to the range).
    pub fn set_offset(&mut self, offset: usize) {
        let offset = offset.min(self.end);
        self.pos = if self.src.is_char_boundary(offset) {
            offset
        } else {
            self.end
        };
    }

    /// Whether only blanks (not line breaks) are left to scan.
    #[must_use]
    pub fn at_end(&self) -> bool {
        self.rest().chars().all(is_blank)
    }

    /// The mode used by [`Tokenizer::next_token`].
    #[must_use]
    pub fn mode(&self) -> Mode {
        self.mode
    }

    /// Switches the mode used by [`Tokenizer::next_token`].
    pub fn set_mode(&mut self, mode: Mode) {
        self.mode = mode;
    }

    /// The next character without consuming it.
    #[must_use]
    pub fn peek_char(&self) -> Option<char> {
        self.peek()
    }

    /// Position of byte `offset`: line, and column in UTF-16 code units.
    #[must_use]
    pub fn position_at(&self, offset: usize) -> Position {
        let offset = offset.min(self.src.len());
        let index = self.line_starts.partition_point(|&start| start <= offset);
        let line = index.max(1);
        let line_start = self.line_starts.get(line - 1).copied().unwrap_or(0);
        let units: usize = self
            .src
            .get(line_start..offset)
            .map_or(0, |text| text.chars().map(char::len_utf16).sum());
        Position {
            offset: num_traits::AsPrimitive::<u32>::as_(offset),
            line: num_traits::AsPrimitive::<u32>::as_(line),
            column: num_traits::AsPrimitive::<u32>::as_(units + 1),
        }
    }

    /// The span between two byte offsets.
    #[must_use]
    pub fn span_between(&self, start: usize, end: usize) -> Span {
        Span::new(self.position_at(start), self.position_at(end))
    }

    /// Saves the scan position, the mode and the length of the error and
    /// trivia lists.
    #[must_use]
    pub fn checkpoint(&self) -> Checkpoint {
        Checkpoint {
            pos: self.pos,
            mode: self.mode,
            errors: self.errors.len(),
            trivia: self.trivia.len(),
        }
    }

    /// Restores a saved state; errors and trivia recorded since are
    /// dropped.
    pub fn rewind(&mut self, checkpoint: Checkpoint) {
        self.pos = checkpoint.pos;
        self.mode = checkpoint.mode;
        self.errors.truncate(checkpoint.errors);
        self.trivia.truncate(checkpoint.trivia);
    }

    /// Errors recorded so far.
    #[must_use]
    pub fn errors(&self) -> &[ParseError] {
        &self.errors
    }

    /// Takes the recorded errors.
    pub fn take_errors(&mut self) -> Vec<ParseError> {
        std::mem::take(&mut self.errors)
    }

    /// Comments and line continuations skipped by
    /// [`Tokenizer::next_significant`].
    #[must_use]
    pub fn trivia(&self) -> &[Token] {
        &self.trivia
    }

    /// Drops the errors recorded after the first `keep` ones.
    pub fn discard_errors_after(&mut self, keep: usize) {
        self.errors.truncate(keep);
    }

    /// Takes the skipped comments and line continuations, leaving the list
    /// empty.
    pub fn take_trivia(&mut self) -> Vec<Token> {
        std::mem::take(&mut self.trivia)
    }

    /// Records an error at the given byte range; used by the parser for
    /// problems it finds in a token.
    pub fn report(
        &mut self,
        id: &str,
        message: String,
        start: usize,
        end: usize,
        incomplete: bool,
    ) {
        let span = self.span_between(start, end);
        let error = if incomplete {
            ParseError::incomplete(id, message, span)
        } else {
            ParseError::new(id, message, span)
        };
        self.errors.push(error);
    }

    /// Scans the next token in the current mode.
    pub fn next_token(&mut self) -> Token {
        self.scan(self.mode)
    }

    /// Scans the next token in `mode`, skipping comments and line
    /// continuations; the skipped tokens go to [`Tokenizer::trivia`] and
    /// the returned token is marked as preceded by white space.
    pub fn next_significant(&mut self, mode: Mode) -> Token {
        let mut skipped = false;
        loop {
            let mut token = self.scan(mode);
            if matches!(token.kind, TokenKind::Comment | TokenKind::LineContinuation) {
                self.trivia.push(token);
                skipped = true;
                continue;
            }
            if skipped {
                token.flags.preceded_by_space = true;
            }
            return token;
        }
    }

    /// Returns the source text that remains to be scanned.
    fn rest(&self) -> &'a str {
        let src: &'a str = self.src;
        src.get(self.pos..self.end).unwrap_or("")
    }

    /// Returns the next character without consuming it.
    fn peek(&self) -> Option<char> {
        self.rest().chars().next()
    }

    /// Returns the character at the offset from the position without consuming it.
    fn peek_nth(&self, n: usize) -> Option<char> {
        self.rest().chars().nth(n)
    }

    /// Returns the character at the byte offset of the source.
    fn char_at(&self, offset: usize) -> Option<char> {
        let src: &'a str = self.src;
        src.get(offset..self.end)
            .and_then(|text| text.chars().next())
    }

    /// Returns the character at the byte offset when it is below the limit.
    fn char_bounded(&self, offset: usize, limit: usize) -> Option<char> {
        if offset >= limit {
            None
        } else {
            self.char_at(offset)
        }
    }

    /// Creates the token of the kind that spans from the start to the position.
    fn make(
        &self,
        kind: TokenKind,
        start: usize,
        end: usize,
        value: TokenValue,
        token_flags: TokenFlags,
    ) -> Token {
        let src: &'a str = self.src;
        Token {
            kind,
            span: self.span_between(start, end),
            text: src.get(start..end).unwrap_or("").to_owned(),
            value,
            flags: token_flags,
        }
    }

    /// Consumes the text of the token and creates it.
    fn simple(
        &mut self,
        kind: TokenKind,
        start: usize,
        len: usize,
        token_flags: TokenFlags,
    ) -> Token {
        self.pos = start + len;
        self.make(kind, start, self.pos, TokenValue::None, token_flags)
    }

    /// Scans the next token in `mode`. Comments, line breaks and line
    /// continuations are tokens; the end of the range is a token of kind
    /// [`TokenKind::EndOfInput`].
    pub fn scan(&mut self, mode: Mode) -> Token {
        let mut space = false;
        while let Some(c) = self.peek() {
            if !is_blank(c) {
                break;
            }
            self.pos += c.len_utf8();
            space = true;
        }
        let start = self.pos;
        let Some(c) = self.peek() else {
            return self.make(
                TokenKind::EndOfInput,
                start,
                start,
                TokenValue::None,
                flags(space, mode),
            );
        };
        let token = self.scan_from(mode, start, space, c);
        if self.pos <= start {
            return self.scan_unknown(start, space, mode);
        }
        token
    }

    /// Scans the token that starts with the character in the mode.
    fn scan_from(&mut self, mode: Mode, start: usize, space: bool, c: char) -> Token {
        let next = self.peek_nth(1);
        let fl = flags(space, mode);
        match c {
            '\n' | '\r' => return self.scan_newline(start, fl),
            '#' => return self.scan_line_comment(start, fl),
            '<' if next == Some('#') => return self.scan_block_comment(start, fl),
            '<' => {
                self.pos = start + 1;
                self.report(
                    "RedirectionNotSupported",
                    "The '<' operator is reserved for future use.".to_owned(),
                    start,
                    start + 1,
                    false,
                );
                let mut token_flags = fl;
                token_flags.has_error = true;
                return self.make(
                    TokenKind::RedirectInStd,
                    start,
                    self.pos,
                    TokenValue::None,
                    token_flags,
                );
            }
            '`' if matches!(next, Some('\n' | '\r')) => {
                self.pos = start + 1;
                if self.peek() == Some('\r') {
                    self.pos += 1;
                }
                if self.peek() == Some('\n') {
                    self.pos += 1;
                }
                return self.make(
                    TokenKind::LineContinuation,
                    start,
                    self.pos,
                    TokenValue::None,
                    fl,
                );
            }
            '(' => return self.simple(TokenKind::LParen, start, 1, fl),
            ')' => return self.simple(TokenKind::RParen, start, 1, fl),
            '{' => return self.simple(TokenKind::LCurly, start, 1, fl),
            '}' => return self.simple(TokenKind::RCurly, start, 1, fl),
            ';' => return self.simple(TokenKind::Semi, start, 1, fl),
            ',' => return self.simple(TokenKind::Comma, start, 1, fl),
            '[' => return self.simple(TokenKind::LBracket, start, 1, fl),
            ']' => return self.simple(TokenKind::RBracket, start, 1, fl),
            '|' => {
                return if next == Some('|') {
                    self.simple(TokenKind::OrOr, start, 2, fl)
                } else {
                    self.simple(TokenKind::Pipe, start, 1, fl)
                };
            }
            '&' => {
                return if next == Some('&') {
                    self.simple(TokenKind::AndAnd, start, 2, fl)
                } else {
                    self.simple(TokenKind::Ampersand, start, 1, fl)
                };
            }
            _ => {}
        }
        if matches!(c, '>' | '*' | '1'..='6')
            && let Some(token) = self.scan_redirection(start, fl)
        {
            return token;
        }
        if is_single_quote(c) {
            return self.scan_single_quoted(start, fl);
        }
        if is_double_quote(c) {
            return self.scan_double_quoted(start, fl);
        }
        if c == '$' {
            return self.scan_dollar(start, space, mode);
        }
        if c == '@' {
            return self.scan_at_sign(start, space, mode);
        }
        match mode {
            Mode::Command => self.scan_command_token(start, space, c),
            Mode::Statement => self.scan_statement_token(start, space, c),
            Mode::Expression => self.scan_expression_token(start, space, c),
            Mode::Member => {
                if is_word_char(c) {
                    let mut end = start;
                    while let Some(n) = self.char_at(end) {
                        if is_word_char(n) {
                            end += n.len_utf8();
                        } else {
                            break;
                        }
                    }
                    self.pos = end;
                    let name = self.src.get(start..end).unwrap_or("").to_owned();
                    self.make(
                        TokenKind::Identifier,
                        start,
                        end,
                        TokenValue::Text(name),
                        flags(space, mode),
                    )
                } else {
                    self.scan_expression_token(start, space, c)
                }
            }
        }
    }

    /// Scans a character that starts no known token.
    fn scan_unknown(&mut self, start: usize, space: bool, mode: Mode) -> Token {
        self.pos = start;
        if let Some(c) = self.peek() {
            self.pos += c.len_utf8();
        }
        self.make(
            TokenKind::Unknown,
            start,
            self.pos,
            TokenValue::None,
            flags(space, mode),
        )
    }

    /// Scans a line break.
    fn scan_newline(&mut self, start: usize, fl: TokenFlags) -> Token {
        self.pos = start + 1;
        if self.char_at(start) == Some('\r') && self.peek() == Some('\n') {
            self.pos += 1;
        }
        self.make(TokenKind::NewLine, start, self.pos, TokenValue::None, fl)
    }

    /// Scans a line comment.
    fn scan_line_comment(&mut self, start: usize, fl: TokenFlags) -> Token {
        let rest = self.rest();
        let len = rest.find(['\n', '\r']).unwrap_or(rest.len());
        self.pos = start + len;
        self.make(TokenKind::Comment, start, self.pos, TokenValue::None, fl)
    }

    /// Scans a block comment.
    fn scan_block_comment(&mut self, start: usize, fl: TokenFlags) -> Token {
        let src: &'a str = self.src;
        let body = src.get(start + 2..self.end).unwrap_or("");
        match body.find("#>") {
            Some(index) => {
                self.pos = start + 2 + index + 2;
                self.make(TokenKind::Comment, start, self.pos, TokenValue::None, fl)
            }
            None => {
                self.pos = self.end;
                self.report(
                    "IncompleteComment",
                    "Missing closing '#>' in the block comment.".to_owned(),
                    start,
                    self.end,
                    true,
                );
                let mut token_flags = fl;
                token_flags.has_error = true;
                self.make(
                    TokenKind::Comment,
                    start,
                    self.pos,
                    TokenValue::None,
                    token_flags,
                )
            }
        }
    }

    /// Scans a redirection operator, if one starts here.
    fn scan_redirection(&mut self, start: usize, fl: TokenFlags) -> Option<Token> {
        let c = self.char_at(start)?;
        let mut i = start;
        let mut from = RedirectionStream::Output;
        if c == '*' || ('1'..='6').contains(&c) {
            if self.char_at(start + 1) != Some('>') {
                return None;
            }
            from = stream_of(c);
            i += 1;
        } else if c != '>' {
            return None;
        }
        i += 1;
        let merge_target = if self.char_at(i) == Some('&') {
            self.char_at(i + 1).filter(|d| ('1'..='6').contains(d))
        } else {
            None
        };
        let redirection = if self.char_at(i) == Some('>') {
            i += 1;
            Redirection::File { from, append: true }
        } else if let Some(target) = merge_target {
            i += 2;
            Redirection::Merge {
                from,
                to: stream_of(target),
            }
        } else {
            Redirection::File {
                from,
                append: false,
            }
        };
        self.pos = i;
        Some(self.make(
            TokenKind::Redirection,
            start,
            i,
            TokenValue::Redirection(redirection),
            fl,
        ))
    }

    /// Scans the text of a single quoted string into the output.
    fn scan_single_into(&mut self, out: &mut String) -> bool {
        loop {
            let Some(c) = self.char_at(self.pos) else {
                return false;
            };
            self.pos += c.len_utf8();
            if is_single_quote(c) {
                match self.char_at(self.pos) {
                    Some(n) if is_single_quote(n) => {
                        self.pos += n.len_utf8();
                        out.push(n);
                    }
                    _ => return true,
                }
            } else {
                out.push(c);
            }
        }
    }

    /// Scans a single quoted string.
    fn scan_single_quoted(&mut self, start: usize, fl: TokenFlags) -> Token {
        self.pos = start + self.peek().map_or(1, char::len_utf8);
        let mut value = String::new();
        let terminated = self.scan_single_into(&mut value);
        let mut token_flags = fl;
        if !terminated {
            token_flags.has_error = true;
            self.report(
                "TerminatorExpectedAtEndOfString",
                "The string is missing the terminator: '.".to_owned(),
                start,
                self.pos,
                true,
            );
        }
        self.make(
            TokenKind::StringLiteral,
            start,
            self.pos,
            TokenValue::Text(value),
            token_flags,
        )
    }

    /// Scans a double quoted string.
    fn scan_double_quoted(&mut self, start: usize, fl: TokenFlags) -> Token {
        self.pos = start + self.peek().map_or(1, char::len_utf8);
        let (value, nested, terminated) = self.scan_expandable(None);
        let mut token_flags = fl;
        if !terminated {
            token_flags.has_error = true;
            self.report(
                "TerminatorExpectedAtEndOfString",
                "The string is missing the terminator: \".".to_owned(),
                start,
                self.pos,
                true,
            );
        }
        self.make(
            TokenKind::StringExpandable,
            start,
            self.pos,
            TokenValue::Expandable { value, nested },
            token_flags,
        )
    }

    /// Scans the body of a double-quoted string or here-string from the
    /// scan position. With `limit` the body ends at that offset and quotes
    /// are plain characters (here-string); without it the body ends at the
    /// closing quote, which is consumed. Returns the value with escapes
    /// resolved, the tokens of embedded variables and subexpressions, and
    /// whether the end was found.
    fn scan_expandable(&mut self, limit: Option<usize>) -> (String, Vec<Token>, bool) {
        let here = limit.is_some();
        let stop = limit.unwrap_or(self.end);
        let mut value = String::new();
        let mut nested = Vec::new();
        loop {
            if self.pos >= stop {
                return (value, nested, here);
            }
            let Some(c) = self.char_at(self.pos) else {
                return (value, nested, here);
            };
            let len = c.len_utf8();
            if !here && is_double_quote(c) {
                match self.char_at(self.pos + len) {
                    Some(n) if is_double_quote(n) => {
                        value.push(n);
                        self.pos += len + n.len_utf8();
                        continue;
                    }
                    _ => {
                        self.pos += len;
                        return (value, nested, true);
                    }
                }
            }
            if c == '`' {
                self.pos += len;
                self.scan_escape(&mut value, stop);
                continue;
            }
            if c == '$' {
                match self.lex_variable(self.pos, stop, flags(false, Mode::Expression), true) {
                    Some((token, end)) => {
                        let src: &'a str = self.src;
                        value.push_str(src.get(self.pos..end).unwrap_or(""));
                        nested.push(token);
                        self.pos = end;
                    }
                    None => {
                        value.push('$');
                        self.pos += 1;
                    }
                }
                continue;
            }
            value.push(c);
            self.pos += len;
        }
    }

    /// Scans an escape sequence into the output.
    fn scan_escape(&mut self, out: &mut String, stop: usize) {
        let c = match self.char_at(self.pos) {
            Some(c) if self.pos < stop => c,
            _ => return,
        };
        self.pos += c.len_utf8();
        if c != 'u' || self.char_at(self.pos) != Some('{') {
            out.push(simple_escape(c));
            return;
        }
        let mut j = self.pos + 1;
        let mut digits = 0u32;
        let mut code = 0u32;
        while let Some(h) = self.char_at(j) {
            match h.to_digit(16) {
                Some(d) if digits < 6 => {
                    code = code * 16 + d;
                    digits += 1;
                    j += 1;
                }
                _ => break,
            }
        }
        if digits > 0 && self.char_at(j) == Some('}') {
            match char::from_u32(code) {
                Some(ch) => out.push(ch),
                None => self.report(
                    "InvalidUnicodeEscapeSequence",
                    "The Unicode escape sequence is not valid.".to_owned(),
                    self.pos - 2,
                    j + 1,
                    false,
                ),
            }
            self.pos = j + 1;
        } else {
            out.push('u');
        }
    }

    /// Returns the end of a variable name that starts at the position.
    fn scan_name_end(&self, from: usize, limit: usize) -> usize {
        let mut end = from;
        loop {
            while let Some(n) = self.char_bounded(end, limit) {
                if is_name_char(n) {
                    end += n.len_utf8();
                } else {
                    break;
                }
            }
            let colon = self.char_bounded(end, limit) == Some(':');
            if colon && self.char_bounded(end + 1, limit).is_some_and(is_name_char) {
                end += 1;
            } else {
                return end;
            }
        }
    }

    /// Reads the variable or subexpression that starts with the `$` at
    /// offset `at`. With `in_string` a `$(` is returned as one token that
    /// covers the whole subexpression; otherwise only `$(` is taken. The
    /// scan position does not change; the second value is the offset after
    /// the construct. Returns `None` when the `$` starts no variable.
    fn lex_variable(
        &mut self,
        at: usize,
        limit: usize,
        token_flags: TokenFlags,
        in_string: bool,
    ) -> Option<(Token, usize)> {
        let after = at + 1;
        let c1 = self.char_bounded(after, limit)?;
        let src: &'a str = self.src;
        match c1 {
            '(' => {
                let mut fl = token_flags;
                let end = if in_string {
                    match self.find_group_end(after + 1, limit) {
                        Some(end) => end,
                        None => {
                            fl.has_error = true;
                            self.report(
                                "MissingEndParenthesisInSubexpression",
                                "The contents of the subexpression block are missing a closing ')'."
                                    .to_owned(),
                                at,
                                limit,
                                true,
                            );
                            limit
                        }
                    }
                } else {
                    after + 1
                };
                Some((
                    self.make(TokenKind::DollarParen, at, end, TokenValue::None, fl),
                    end,
                ))
            }
            '{' => {
                let mut j = after + 1;
                let mut name = String::new();
                let mut closed = false;
                while let Some(n) = self.char_bounded(j, limit) {
                    j += n.len_utf8();
                    if n == '`' {
                        if let Some(e) = self.char_bounded(j, limit) {
                            name.push(e);
                            j += e.len_utf8();
                        }
                        continue;
                    }
                    if n == '}' {
                        closed = true;
                        break;
                    }
                    name.push(n);
                }
                let mut fl = token_flags;
                if !closed {
                    fl.has_error = true;
                    self.report(
                        "IncompleteDollarVariableReference",
                        "Missing closing '}' in variable reference.".to_owned(),
                        at,
                        j,
                        true,
                    );
                }
                let path = VariablePath::parse(&name, true);
                Some((
                    self.make(TokenKind::Variable, at, j, TokenValue::Variable(path), fl),
                    j,
                ))
            }
            '$' | '^' => {
                let end = after + 1;
                let path = VariablePath::parse(&c1.to_string(), false);
                Some((
                    self.make(
                        TokenKind::Variable,
                        at,
                        end,
                        TokenValue::Variable(path),
                        token_flags,
                    ),
                    end,
                ))
            }
            c if is_name_char(c) => {
                let end = self.scan_name_end(after, limit);
                let name = src.get(after..end).unwrap_or("");
                let path = VariablePath::parse(name, false);
                Some((
                    self.make(
                        TokenKind::Variable,
                        at,
                        end,
                        TokenValue::Variable(path),
                        token_flags,
                    ),
                    end,
                ))
            }
            _ => None,
        }
    }

    /// Scans a token that starts with a dollar sign.
    fn scan_dollar(&mut self, start: usize, space: bool, mode: Mode) -> Token {
        let fl = flags(space, mode);
        match self.lex_variable(start, self.end, fl, false) {
            Some((token, end)) => {
                if mode == Mode::Command && token.kind == TokenKind::Variable {
                    let glued = self
                        .char_at(end)
                        .is_some_and(|n| !is_generic_end(n) && !matches!(n, '.' | '['));
                    if glued {
                        self.pos = start;
                        let generic = self.scan_generic_body();
                        return self.finish_generic(start, space, generic, false);
                    }
                }
                self.pos = end;
                token
            }
            None => {
                if mode == Mode::Command {
                    let generic = self.scan_generic_body();
                    return self.finish_generic(start, space, generic, false);
                }
                self.pos = start + 1;
                self.report(
                    "InvalidVariableReference",
                    "Variable reference is not valid. '$' was not followed by a valid variable name character. Consider using ${} to delimit the name."
                        .to_owned(),
                    start,
                    start + 1,
                    false,
                );
                let mut token_flags = fl;
                token_flags.has_error = true;
                self.make(
                    TokenKind::Unknown,
                    start,
                    self.pos,
                    TokenValue::None,
                    token_flags,
                )
            }
        }
    }

    /// Scans a token that starts with an at sign.
    fn scan_at_sign(&mut self, start: usize, space: bool, mode: Mode) -> Token {
        let fl = flags(space, mode);
        let next = self.peek_nth(1);
        match next {
            Some('(') => self.simple(TokenKind::AtParen, start, 2, fl),
            Some('{') => self.simple(TokenKind::AtCurly, start, 2, fl),
            Some(q) if is_single_quote(q) || is_double_quote(q) => {
                self.scan_here_string(start, fl, q)
            }
            Some(n) if n.is_alphabetic() || n == '_' || n == '?' => {
                let end = self.scan_name_end(start + 1, self.end);
                self.pos = end;
                let name = self.src.get(start + 1..end).unwrap_or("");
                let path = VariablePath::parse(name, false);
                self.make(
                    TokenKind::SplattedVariable,
                    start,
                    end,
                    TokenValue::Variable(path),
                    fl,
                )
            }
            _ => {
                if mode == Mode::Command {
                    let generic = self.scan_generic_body();
                    self.finish_generic(start, space, generic, false)
                } else {
                    self.scan_unknown(start, space, mode)
                }
            }
        }
    }

    /// Returns the end of the footer of a here-string, if one starts at the position.
    fn footer_end(&self, at: usize, single: bool) -> Option<usize> {
        let q = self.char_at(at)?;
        let matches_kind = if single {
            is_single_quote(q)
        } else {
            is_double_quote(q)
        };
        if !matches_kind {
            return None;
        }
        let after = at + q.len_utf8();
        if self.char_at(after) == Some('@') {
            Some(after + 1)
        } else {
            None
        }
    }

    /// Returns the start of the line that follows the position.
    fn next_line_start(&self, from: usize) -> Option<usize> {
        let mut i = from;
        loop {
            let c = self.char_at(i)?;
            i += c.len_utf8();
            if c == '\n' {
                return Some(i);
            }
            if c == '\r' {
                if self.char_at(i) == Some('\n') {
                    i += 1;
                }
                return Some(i);
            }
        }
    }

    /// Scans a here-string.
    fn scan_here_string(&mut self, start: usize, fl: TokenFlags, quote: char) -> Token {
        let single = is_single_quote(quote);
        let (kind, closer) = if single {
            (TokenKind::HereStringLiteral, '\'')
        } else {
            (TokenKind::HereStringExpandable, '"')
        };
        let mut j = start + 1 + quote.len_utf8();
        while let Some(n) = self.char_at(j) {
            if is_blank(n) {
                j += n.len_utf8();
            } else {
                break;
            }
        }
        let body_start = match self.char_at(j) {
            Some('\n') => j + 1,
            Some('\r') => {
                if self.char_at(j + 1) == Some('\n') {
                    j + 2
                } else {
                    j + 1
                }
            }
            Some(_) => {
                self.pos = j;
                self.report(
                    "UnexpectedCharactersAfterHereStringHeader",
                    "No characters are allowed after a here-string header but before the end of the line."
                        .to_owned(),
                    start,
                    j,
                    false,
                );
                let mut token_flags = fl;
                token_flags.has_error = true;
                return self.make(TokenKind::Unknown, start, j, TokenValue::None, token_flags);
            }
            None => self.end,
        };
        let mut line = body_start;
        let footer = loop {
            if line >= self.end {
                break None;
            }
            if self.footer_end(line, single).is_some() {
                break Some(line);
            }
            match self.next_line_start(line) {
                Some(n) => line = n,
                None => break None,
            }
        };
        let src: &'a str = self.src;
        let Some(footer_start) = footer else {
            let rest = src.get(body_start..self.end).unwrap_or("").to_owned();
            self.pos = self.end;
            self.report(
                "IncompleteHereString",
                format!("The here-string is missing the terminator: {closer}@."),
                start,
                self.end,
                true,
            );
            let mut token_flags = fl;
            token_flags.has_error = true;
            let value = if single {
                TokenValue::Text(rest)
            } else {
                TokenValue::Expandable {
                    value: rest,
                    nested: Vec::new(),
                }
            };
            return self.make(kind, start, self.end, value, token_flags);
        };
        let raw = src.get(body_start..footer_start).unwrap_or("");
        let trimmed = raw
            .strip_suffix("\r\n")
            .or_else(|| raw.strip_suffix('\n'))
            .or_else(|| raw.strip_suffix('\r'))
            .unwrap_or(raw);
        let content_end = body_start + trimmed.len();
        let end = self.footer_end(footer_start, single).unwrap_or(self.end);
        let value = if single {
            TokenValue::Text(trimmed.to_owned())
        } else {
            self.pos = body_start;
            let (text, nested, _) = self.scan_expandable(Some(content_end));
            TokenValue::Expandable {
                value: text,
                nested,
            }
        };
        self.pos = end;
        self.make(kind, start, end, value, fl)
    }

    /// Skips a single quoted string and returns the position after it.
    fn skip_single(&self, from: usize) -> Option<usize> {
        let first = self.char_at(from)?;
        let mut j = from + first.len_utf8();
        loop {
            let c = self.char_at(j)?;
            j += c.len_utf8();
            if is_single_quote(c) {
                match self.char_at(j) {
                    Some(n) if is_single_quote(n) => j += n.len_utf8(),
                    _ => return Some(j),
                }
            }
        }
    }

    /// Skips a double quoted string and returns the position after it.
    fn skip_double(&self, from: usize, limit: usize) -> Option<usize> {
        let first = self.char_at(from)?;
        let mut j = from + first.len_utf8();
        loop {
            if j >= limit {
                return None;
            }
            let c = self.char_at(j)?;
            let len = c.len_utf8();
            if c == '`' {
                j += len + self.char_at(j + len).map_or(0, char::len_utf8);
                continue;
            }
            if is_double_quote(c) {
                match self.char_at(j + len) {
                    Some(n) if is_double_quote(n) => {
                        j += len + n.len_utf8();
                        continue;
                    }
                    _ => return Some(j + len),
                }
            }
            if c == '$' && self.char_at(j + 1) == Some('(') {
                j = self.find_group_end(j + 2, limit)?;
                continue;
            }
            j += len;
        }
    }

    /// Skips a here-string and returns the position after it.
    fn skip_here(&self, from: usize, limit: usize) -> Option<usize> {
        let q = self.char_at(from + 1)?;
        let single = is_single_quote(q);
        if !single && !is_double_quote(q) {
            return None;
        }
        let mut j = from + 1 + q.len_utf8();
        while let Some(n) = self.char_at(j) {
            if is_blank(n) {
                j += n.len_utf8();
            } else {
                break;
            }
        }
        let mut line = match self.char_at(j)? {
            '\n' => j + 1,
            '\r' => {
                if self.char_at(j + 1) == Some('\n') {
                    j + 2
                } else {
                    j + 1
                }
            }
            _ => return None,
        };
        loop {
            if line >= limit {
                return None;
            }
            if let Some(end) = self.footer_end(line, single) {
                return Some(end);
            }
            line = self.next_line_start(line)?;
        }
    }

    /// Finds the `)` that closes a group opened directly before `from`, taking
    /// nested groups, strings, here-strings and comments into account.
    /// Returns the offset after the `)`.
    #[allow(
        clippy::cognitive_complexity,
        reason = "the function handles the cases of the syntax or of the command one after another"
    )]
    /// Returns the position of the end of the group that starts at the position.
    fn find_group_end(&self, from: usize, limit: usize) -> Option<usize> {
        let mut i = from;
        let mut depth = 1usize;
        let mut prev_blank = true;
        while i < limit {
            let c = self.char_at(i)?;
            let len = c.len_utf8();
            let mut advance = len;
            match c {
                '`' => advance = len + self.char_at(i + len).map_or(0, char::len_utf8),
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    if depth == 0 {
                        return Some(i + len);
                    }
                }
                '$' if self.char_at(i + 1) == Some('{') => {
                    let mut j = i + 2;
                    loop {
                        let n = self.char_at(j)?;
                        j += n.len_utf8();
                        if n == '`' {
                            j += self.char_at(j).map_or(0, char::len_utf8);
                        } else if n == '}' {
                            break;
                        }
                    }
                    advance = j - i;
                }
                '#' if prev_blank => {
                    let rest = self.src.get(i..limit)?;
                    advance = rest.find(['\n', '\r']).unwrap_or(rest.len());
                }
                '<' if self.char_at(i + 1) == Some('#') => {
                    let rest = self.src.get(i + 2..limit)?;
                    advance = 2 + rest.find("#>")? + 2;
                }
                '@' => {
                    if let Some(end) = self.skip_here(i, limit) {
                        advance = end - i;
                    }
                }
                q if is_single_quote(q) => advance = self.skip_single(i)? - i,
                q if is_double_quote(q) => advance = self.skip_double(i, limit)? - i,
                _ => {}
            }
            prev_blank = c.is_whitespace() || matches!(c, '(' | ';' | '{');
            i += advance.max(1);
        }
        None
    }

    /// Scans the body of a generic token.
    fn scan_generic_body(&mut self) -> Generic {
        let mut generic = Generic {
            value: String::new(),
            nested: Vec::new(),
            expandable: false,
            quoted: false,
            error: false,
        };
        while let Some(c) = self.peek() {
            if is_generic_end(c) {
                break;
            }
            let len = c.len_utf8();
            if c == '`' {
                match self.peek_nth(1) {
                    Some('\n' | '\r') => break,
                    Some(n) => {
                        self.pos += len + n.len_utf8();
                        generic.value.push(n);
                    }
                    None => {
                        self.pos += len;
                        generic.value.push('`');
                    }
                }
                continue;
            }
            if is_single_quote(c) {
                self.pos += len;
                generic.quoted = true;
                if !self.scan_single_into(&mut generic.value) {
                    generic.error = true;
                    self.report(
                        "TerminatorExpectedAtEndOfString",
                        "The string is missing the terminator: '.".to_owned(),
                        self.pos,
                        self.pos,
                        true,
                    );
                }
                continue;
            }
            if is_double_quote(c) {
                self.pos += len;
                generic.quoted = true;
                let (text, nested, ok) = self.scan_expandable(None);
                generic.value.push_str(&text);
                if !nested.is_empty() {
                    generic.expandable = true;
                }
                generic.nested.extend(nested);
                if !ok {
                    generic.error = true;
                    self.report(
                        "TerminatorExpectedAtEndOfString",
                        "The string is missing the terminator: \".".to_owned(),
                        self.pos,
                        self.pos,
                        true,
                    );
                }
                continue;
            }
            if c == '$' {
                let start = self.pos;
                match self.lex_variable(start, self.end, flags(false, Mode::Expression), true) {
                    Some((token, end)) => {
                        let src: &'a str = self.src;
                        generic.value.push_str(src.get(start..end).unwrap_or(""));
                        generic.nested.push(token);
                        generic.expandable = true;
                        self.pos = end;
                    }
                    None => {
                        generic.value.push('$');
                        self.pos += 1;
                    }
                }
                continue;
            }
            generic.value.push(c);
            self.pos += len;
        }
        generic
    }

    /// Finishes a generic token.
    fn finish_generic(
        &self,
        start: usize,
        space: bool,
        generic: Generic,
        number_ok: bool,
    ) -> Token {
        let end = self.pos;
        let mut fl = flags(space, Mode::Command);
        fl.has_error = generic.error;
        if generic.expandable {
            return self.make(
                TokenKind::StringExpandable,
                start,
                end,
                TokenValue::Expandable {
                    value: generic.value,
                    nested: generic.nested,
                },
                fl,
            );
        }
        if number_ok && !generic.quoted {
            let raw = self.src.get(start..end).unwrap_or("");
            if let Some(constant) = number_from_word(raw) {
                return self.make(
                    TokenKind::Number,
                    start,
                    end,
                    TokenValue::Number(constant),
                    fl,
                );
            }
        }
        self.make(
            TokenKind::Generic,
            start,
            end,
            TokenValue::Text(generic.value),
            fl,
        )
    }

    /// Scans a token in command mode.
    fn scan_command_token(&mut self, start: usize, space: bool, c: char) -> Token {
        if is_dash(c)
            && let Some(token) = self.scan_command_dash(start, space, c)
        {
            return token;
        }
        let generic = self.scan_generic_body();
        self.finish_generic(start, space, generic, true)
    }

    /// Scans a token that starts with a dash in command mode.
    fn scan_command_dash(&mut self, start: usize, space: bool, c: char) -> Option<Token> {
        let fl = flags(space, Mode::Command);
        let after = start + c.len_utf8();
        let next = self.char_at(after);
        if let Some(n) = next
            && is_dash(n)
            && self.char_at(after + n.len_utf8()) == Some('%')
        {
            let end = after + n.len_utf8() + 1;
            let follows = self.char_at(end);
            if follows.is_none_or(|f| is_blank(f) || f == '\n' || f == '\r') {
                self.pos = end;
                return Some(self.make(
                    TokenKind::Parameter,
                    start,
                    end,
                    TokenValue::Parameter {
                        name: "-%".to_owned(),
                        uses_colon: false,
                    },
                    fl,
                ));
            }
        }
        if !next.is_some_and(|n| n.is_alphabetic() || n == '_') {
            return None;
        }
        let mut j = after;
        while let Some(n) = self.char_at(j) {
            if is_name_char(n) {
                j += n.len_utf8();
            } else {
                break;
            }
        }
        let name = self.src.get(after..j).unwrap_or("").to_owned();
        match self.char_at(j) {
            Some(':') => {
                self.pos = j + 1;
                Some(self.make(
                    TokenKind::Parameter,
                    start,
                    j + 1,
                    TokenValue::Parameter {
                        name,
                        uses_colon: true,
                    },
                    fl,
                ))
            }
            Some(n) if !is_generic_end(n) => None,
            _ => {
                self.pos = j;
                Some(self.make(
                    TokenKind::Parameter,
                    start,
                    j,
                    TokenValue::Parameter {
                        name,
                        uses_colon: false,
                    },
                    fl,
                ))
            }
        }
    }

    /// Scans a token in statement mode.
    fn scan_statement_token(&mut self, start: usize, space: bool, c: char) -> Token {
        let next = self.peek_nth(1);
        if c == ':' && next.is_some_and(|n| n.is_alphabetic() || n == '_') {
            let mut end = start + 1;
            while let Some(n) = self.char_at(end) {
                if is_word_char(n) {
                    end += n.len_utf8();
                } else {
                    break;
                }
            }
            self.pos = end;
            let name = self.src.get(start + 1..end).unwrap_or("").to_owned();
            return self.make(
                TokenKind::Label,
                start,
                end,
                TokenValue::Label(name),
                flags(space, Mode::Statement),
            );
        }
        let word = match c {
            '.' => match next {
                Some(n) if n.is_ascii_digit() => false,
                Some('.') => true,
                Some(n) => {
                    !(is_blank(n)
                        || matches!(n, '\n' | '\r' | '$' | '(' | '{' | '[' | '@')
                        || is_single_quote(n)
                        || is_double_quote(n))
                }
                None => false,
            },
            _ => {
                c.is_alphabetic()
                    || matches!(c, '_' | '\\' | '/' | '~' | '%' | '?' | '*')
                    || (!c.is_ascii()
                        && !is_dash(c)
                        && !is_single_quote(c)
                        && !is_double_quote(c)
                        && !c.is_whitespace())
            }
        };
        if word {
            let generic = self.scan_generic_body();
            if !generic.expandable && !generic.quoted && !generic.error {
                let raw = self.src.get(start..self.pos).unwrap_or("");
                if raw == generic.value
                    && let Some(kind) = keyword_kind(raw)
                {
                    return self.make(
                        kind,
                        start,
                        self.pos,
                        TokenValue::None,
                        flags(space, Mode::Statement),
                    );
                }
            }
            let mut token = self.finish_generic(start, space, generic, false);
            token.flags.command_mode = true;
            return token;
        }
        if c.is_ascii_digit() || (c == '.' && next.is_some_and(|n| n.is_ascii_digit())) {
            return self.scan_number_token(start, space, Mode::Statement);
        }
        self.scan_expression_token(start, space, c)
    }

    /// Scans a number token.
    fn scan_number_token(&mut self, start: usize, space: bool, mode: Mode) -> Token {
        let src: &'a str = self.src;
        let rest = src.get(start..self.end).unwrap_or("");
        let Some(lexed) = lex_number(rest) else {
            return self.scan_unknown(start, space, mode);
        };
        if lexed.glued && mode == Mode::Statement {
            let generic = self.scan_generic_body();
            let mut token = self.finish_generic(start, space, generic, false);
            token.flags.command_mode = true;
            return token;
        }
        let mut end = start + lexed.len;
        if lexed.glued {
            // `1abc` in an expression is one bad constant, as in PowerShell:
            // the identifier characters glued to it belong to the token.
            end += rest
                .get(lexed.len..)
                .unwrap_or("")
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .map(char::len_utf8)
                .sum::<usize>();
        }
        self.pos = end;
        let mut fl = flags(space, mode);
        match (lexed.value, lexed.glued) {
            (Some(constant), false) => self.make(
                TokenKind::Number,
                start,
                end,
                TokenValue::Number(constant),
                fl,
            ),
            _ => {
                fl.has_error = true;
                let text = src.get(start..end).unwrap_or("");
                self.report(
                    "BadNumericConstant",
                    format!("The numeric constant {text} is not valid."),
                    start,
                    end,
                    false,
                );
                self.make(TokenKind::Number, start, end, TokenValue::None, fl)
            }
        }
    }

    #[allow(
        clippy::cognitive_complexity,
        reason = "the function handles the cases of the syntax or of the command one after another"
    )]
    /// Scans a token in expression mode.
    fn scan_expression_token(&mut self, start: usize, space: bool, c: char) -> Token {
        let mode = Mode::Expression;
        let fl = flags(space, mode);
        let next = self.peek_nth(1);
        let next2 = self.peek_nth(2);
        match c {
            '+' => match next {
                Some('+') => self.simple(TokenKind::PlusPlus, start, 2, fl),
                Some('=') => self.simple(TokenKind::PlusEquals, start, 2, fl),
                _ => self.simple(TokenKind::Plus, start, 1, fl),
            },
            c if is_dash(c) => self.scan_expression_dash(start, space, c),
            '*' => {
                if next == Some('=') {
                    self.simple(TokenKind::MultiplyEquals, start, 2, fl)
                } else {
                    self.simple(TokenKind::Multiply, start, 1, fl)
                }
            }
            '/' => {
                if next == Some('=') {
                    self.simple(TokenKind::DivideEquals, start, 2, fl)
                } else {
                    self.simple(TokenKind::Divide, start, 1, fl)
                }
            }
            '%' => {
                if next == Some('=') {
                    self.simple(TokenKind::RemainderEquals, start, 2, fl)
                } else {
                    self.simple(TokenKind::Rem, start, 1, fl)
                }
            }
            '=' => self.simple(TokenKind::Equals, start, 1, fl),
            '!' => self.simple(TokenKind::Exclaim, start, 1, fl),
            '.' => {
                if next == Some('.') {
                    return self.simple(TokenKind::DotDot, start, 2, fl);
                }
                if next.is_some_and(|n| n.is_ascii_digit()) {
                    let after_value = self
                        .src
                        .get(..start)
                        .and_then(|text| text.chars().next_back())
                        .is_some_and(|p| {
                            p.is_alphanumeric() || matches!(p, ')' | ']' | '}' | '_' | '$')
                        });
                    if space || !after_value {
                        return self.scan_number_token(start, space, mode);
                    }
                }
                self.simple(TokenKind::Dot, start, 1, fl)
            }
            ':' => {
                if next == Some(':') {
                    self.simple(TokenKind::ColonColon, start, 2, fl)
                } else {
                    self.simple(TokenKind::Colon, start, 1, fl)
                }
            }
            '?' => match next {
                Some('?') => {
                    if next2 == Some('=') {
                        self.simple(TokenKind::QuestionQuestionEquals, start, 3, fl)
                    } else {
                        self.simple(TokenKind::QuestionQuestion, start, 2, fl)
                    }
                }
                Some('.')
                    if next2.is_some_and(|n| {
                        n.is_alphabetic()
                            || matches!(n, '_' | '$' | '(' | '{')
                            || is_single_quote(n)
                            || is_double_quote(n)
                    }) =>
                {
                    self.simple(TokenKind::QuestionDot, start, 2, fl)
                }
                Some('[') => self.simple(TokenKind::QuestionLBracket, start, 2, fl),
                _ => self.simple(TokenKind::QuestionMark, start, 1, fl),
            },
            d if d.is_ascii_digit() => self.scan_number_token(start, space, mode),
            w if w.is_alphabetic() || w == '_' => {
                let mut end = start;
                while let Some(n) = self.char_at(end) {
                    if is_word_char(n) {
                        end += n.len_utf8();
                    } else {
                        break;
                    }
                }
                self.pos = end;
                let text = self.src.get(start..end).unwrap_or("");
                match keyword_kind(text) {
                    Some(kind) => self.make(kind, start, end, TokenValue::None, fl),
                    None => self.make(
                        TokenKind::Identifier,
                        start,
                        end,
                        TokenValue::Text(text.to_owned()),
                        fl,
                    ),
                }
            }
            _ => self.scan_unknown(start, space, mode),
        }
    }

    /// Scans a token that starts with a dash in expression mode.
    fn scan_expression_dash(&mut self, start: usize, space: bool, c: char) -> Token {
        let fl = flags(space, Mode::Expression);
        let after = start + c.len_utf8();
        let next = self.char_at(after);
        match next {
            Some(n) if is_dash(n) => self.simple(
                TokenKind::MinusMinus,
                start,
                c.len_utf8() + n.len_utf8(),
                fl,
            ),
            Some('=') => self.simple(TokenKind::MinusEquals, start, c.len_utf8() + 1, fl),
            Some(n) if n.is_alphabetic() => {
                let mut j = after;
                while let Some(m) = self.char_at(j) {
                    if is_name_char(m) {
                        j += m.len_utf8();
                    } else {
                        break;
                    }
                }
                let name = self.src.get(after..j).unwrap_or("").to_owned();
                if let Some(kind) = TokenKind::dash_operator(&name) {
                    self.pos = j;
                    return self.make(kind, start, j, TokenValue::None, fl);
                }
                let uses_colon = self.char_at(j) == Some(':');
                let end = if uses_colon { j + 1 } else { j };
                self.pos = end;
                self.make(
                    TokenKind::Parameter,
                    start,
                    end,
                    TokenValue::Parameter { name, uses_colon },
                    fl,
                )
            }
            _ => self.simple(TokenKind::Minus, start, c.len_utf8(), fl),
        }
    }

    /// Scans the text after a stop-parsing symbol (`--%`): everything up to
    /// the end of the line or the next `|`, white space at both ends
    /// removed. The returned token is a [`TokenKind::Generic`] with empty
    /// text when nothing follows.
    pub fn scan_verbatim(&mut self) -> Token {
        while let Some(c) = self.peek() {
            if is_blank(c) {
                self.pos += c.len_utf8();
            } else {
                break;
            }
        }
        let start = self.pos;
        let rest = self.rest();
        let len = rest.find(['\n', '\r', '|']).unwrap_or(rest.len());
        let raw = rest.get(..len).unwrap_or("");
        let text = raw.trim_end();
        let end = start + text.len();
        self.pos = start + len;
        self.make(
            TokenKind::Generic,
            start,
            end,
            TokenValue::Text(text.to_owned()),
            flags(false, Mode::Command),
        )
    }

    /// Scans the type name after `[`: names, dots, `+`, nested `[ ]` for
    /// generic arguments and array ranks, and `,` for an assembly name. The
    /// scan stops before the closing `]` or an opening `(` of an attribute.
    /// Returns `None`, leaving the position unchanged, when no name is
    /// found.
    pub fn scan_type_name(&mut self) -> Option<Token> {
        let origin = self.pos;
        while let Some(c) = self.peek() {
            if is_blank(c) {
                self.pos += c.len_utf8();
            } else {
                break;
            }
        }
        let start = self.pos;
        let mut depth = 0usize;
        let mut end = start;
        while let Some(c) = self.peek() {
            if c == '\n' || c == '\r' {
                break;
            }
            if depth == 0 {
                if c == ']' || c == '(' {
                    break;
                }
                if c == '[' {
                    depth += 1;
                } else if !(is_word_char(c)
                    || matches!(c, '.' | '+' | '`' | ',' | ' ' | '\t' | '='))
                {
                    break;
                }
            } else if c == '[' {
                depth += 1;
            } else if c == ']' {
                depth -= 1;
            }
            self.pos += c.len_utf8();
            if !is_blank(c) {
                end = self.pos;
            }
        }
        if end == start || depth != 0 {
            self.pos = origin;
            return None;
        }
        let text = self.src.get(start..end).unwrap_or("").to_owned();
        Some(self.make(
            TokenKind::Generic,
            start,
            end,
            TokenValue::Text(text),
            flags(false, Mode::Expression),
        ))
    }
}

mod numbers_and_tokenization;
pub use self::numbers_and_tokenization::*;
#[cfg(test)]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
