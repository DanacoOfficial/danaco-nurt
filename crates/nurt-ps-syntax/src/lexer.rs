// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-syntax::lexer
// Responsibility:   Tokenizer of PowerShell source text driven by the parser.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.9, 2026-12-04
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

fn flags(space: bool, mode: Mode) -> TokenFlags {
    TokenFlags {
        command_mode: mode == Mode::Command,
        preceded_by_space: space,
        has_error: false,
    }
}

fn is_dash(c: char) -> bool {
    matches!(c, '-' | '\u{2013}' | '\u{2014}' | '\u{2015}')
}

fn is_single_quote(c: char) -> bool {
    matches!(c, '\'' | '\u{2018}' | '\u{2019}' | '\u{201A}' | '\u{201B}')
}

fn is_double_quote(c: char) -> bool {
    matches!(c, '"' | '\u{201C}' | '\u{201D}' | '\u{201E}')
}

fn is_blank(c: char) -> bool {
    c != '\n' && c != '\r' && c.is_whitespace()
}

fn is_name_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '?'
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn is_generic_end(c: char) -> bool {
    is_blank(c)
        || matches!(
            c,
            '\n' | '\r' | ';' | '|' | '&' | ',' | '(' | ')' | '{' | '}' | '<' | '>'
        )
}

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

    fn rest(&self) -> &'a str {
        let src: &'a str = self.src;
        src.get(self.pos..self.end).unwrap_or("")
    }

    fn peek(&self) -> Option<char> {
        self.rest().chars().next()
    }

    fn peek_nth(&self, n: usize) -> Option<char> {
        self.rest().chars().nth(n)
    }

    fn char_at(&self, offset: usize) -> Option<char> {
        let src: &'a str = self.src;
        src.get(offset..self.end)
            .and_then(|text| text.chars().next())
    }

    fn char_bounded(&self, offset: usize, limit: usize) -> Option<char> {
        if offset >= limit {
            None
        } else {
            self.char_at(offset)
        }
    }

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

    fn scan_newline(&mut self, start: usize, fl: TokenFlags) -> Token {
        self.pos = start + 1;
        if self.char_at(start) == Some('\r') && self.peek() == Some('\n') {
            self.pos += 1;
        }
        self.make(TokenKind::NewLine, start, self.pos, TokenValue::None, fl)
    }

    fn scan_line_comment(&mut self, start: usize, fl: TokenFlags) -> Token {
        let rest = self.rest();
        let len = rest.find(['\n', '\r']).unwrap_or(rest.len());
        self.pos = start + len;
        self.make(TokenKind::Comment, start, self.pos, TokenValue::None, fl)
    }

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

    fn scan_command_token(&mut self, start: usize, space: bool, c: char) -> Token {
        if is_dash(c)
            && let Some(token) = self.scan_command_dash(start, space, c)
        {
            return token;
        }
        let generic = self.scan_generic_body();
        self.finish_generic(start, space, generic, true)
    }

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

/// Resolves the escape sequences of the text of a double-quoted string:
/// `` `n ``, `` `t ``, `` `0 ``, `` `u{1F600} `` and the other sequences of
/// PowerShell, and, unless `here` is set, a doubled quote character. Text
/// between embedded variables of an expandable string is converted with
/// this function.
#[must_use]
pub fn unescape_expandable(text: &str, here: bool) -> String {
    let mut out = String::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '`' {
            let Some(e) = chars.next() else {
                continue;
            };
            if e == 'u' && chars.peek() == Some(&'{') {
                let mut look = chars.clone();
                look.next();
                let mut digits = 0u32;
                let mut code = 0u32;
                while let Some(h) = look.peek().copied() {
                    match h.to_digit(16) {
                        Some(d) if digits < 6 => {
                            code = code * 16 + d;
                            digits += 1;
                            look.next();
                        }
                        _ => break,
                    }
                }
                if digits > 0 && look.peek() == Some(&'}') {
                    look.next();
                    if let Some(ch) = char::from_u32(code) {
                        out.push(ch);
                    }
                    chars = look;
                    continue;
                }
            }
            out.push(simple_escape(e));
        } else if !here && is_double_quote(c) && chars.peek().copied().is_some_and(is_double_quote)
        {
            if let Some(n) = chars.next() {
                out.push(n);
            }
        } else {
            out.push(c);
        }
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Suffix {
    None,
    Y,
    Uy,
    S,
    Us,
    U,
    L,
    Ul,
    D,
    N,
}

/// Result of reading a number literal from the start of a text.
#[derive(Clone, Debug, PartialEq)]
pub struct LexedNumber {
    /// Length of the literal in bytes, type suffix and multiplier included.
    pub len: usize,
    /// Typed value; `None` when the literal is out of range for its type or
    /// combines a fraction or an exponent with an integer suffix.
    pub value: Option<Constant>,
    /// Whether an identifier character follows the literal directly
    /// (`12abc`), which makes the text a word instead of a number.
    pub glued: bool,
}

fn take_suffix(b: &[u8]) -> (Suffix, usize) {
    let first = b.first().map(u8::to_ascii_lowercase);
    let second = b.get(1).map(u8::to_ascii_lowercase);
    match (first, second) {
        (Some(b'u'), Some(b'y')) => (Suffix::Uy, 2),
        (Some(b'u'), Some(b's')) => (Suffix::Us, 2),
        (Some(b'u'), Some(b'l')) => (Suffix::Ul, 2),
        (Some(b'u'), _) => (Suffix::U, 1),
        (Some(b'y'), _) => (Suffix::Y, 1),
        (Some(b's'), _) => (Suffix::S, 1),
        (Some(b'l'), _) => (Suffix::L, 1),
        (Some(b'd'), _) => (Suffix::D, 1),
        (Some(b'n'), _) => (Suffix::N, 1),
        _ => (Suffix::None, 0),
    }
}

fn take_multiplier(b: &[u8]) -> (u128, usize) {
    let (Some(&unit), Some(&tail)) = (b.first(), b.get(1)) else {
        return (1, 0);
    };
    if tail | 0x20 != b'b' {
        return (1, 0);
    }
    let factor: u128 = match unit | 0x20 {
        b'k' => 1 << 10,
        b'm' => 1 << 20,
        b'g' => 1 << 30,
        b't' => 1 << 40,
        b'p' => 1 << 50,
        _ => return (1, 0),
    };
    (factor, 2)
}

fn parse_digits(digits: &str) -> Option<u128> {
    if digits.is_empty() {
        Some(0)
    } else {
        digits.parse::<u128>().ok()
    }
}

fn integer_constant(value: u128, suffix: Suffix) -> Option<Constant> {
    match suffix {
        Suffix::Y => i8::try_from(value).ok().map(Constant::SByte),
        Suffix::Uy => u8::try_from(value).ok().map(Constant::Byte),
        Suffix::S => i16::try_from(value).ok().map(Constant::Int16),
        Suffix::Us => u16::try_from(value).ok().map(Constant::UInt16),
        Suffix::U => u32::try_from(value)
            .ok()
            .map(Constant::UInt32)
            .or_else(|| u64::try_from(value).ok().map(Constant::UInt64)),
        Suffix::L => i64::try_from(value).ok().map(Constant::Int64),
        Suffix::Ul => u64::try_from(value).ok().map(Constant::UInt64),
        _ => None,
    }
}

fn radix_constant(value: u128, suffix: Suffix, mult: u128) -> Option<Constant> {
    let value = value.checked_mul(mult)?;
    match suffix {
        Suffix::None => {
            if value <= u128::from(u32::MAX) {
                Some(Constant::Int32(num_traits::AsPrimitive::<i32>::as_(
                    num_traits::AsPrimitive::<u32>::as_(value),
                )))
            } else if value <= u128::from(u64::MAX) {
                Some(Constant::Int64(num_traits::AsPrimitive::<i64>::as_(
                    num_traits::AsPrimitive::<u64>::as_(value),
                )))
            } else {
                None
            }
        }
        Suffix::D | Suffix::N => None,
        other => integer_constant(value, other),
    }
}

fn lex_radix(text: &str, radix: u32) -> LexedNumber {
    let b = text.as_bytes();
    let mut i = 2usize;
    let mut value = 0u128;
    let mut overflow = false;
    while let Some(&digit) = b.get(i) {
        let Some(d) = char::from(digit).to_digit(radix) else {
            break;
        };
        match value
            .checked_mul(u128::from(radix))
            .and_then(|v| v.checked_add(u128::from(d)))
        {
            Some(v) => value = v,
            None => overflow = true,
        }
        i += 1;
    }
    let (suffix, used) = take_suffix(b.get(i..).unwrap_or(&[]));
    i += used;
    let (mult, used) = take_multiplier(b.get(i..).unwrap_or(&[]));
    i += used;
    let glued = b
        .get(i)
        .is_some_and(|c| c.is_ascii_alphanumeric() || *c == b'_');
    let result = if overflow {
        None
    } else {
        radix_constant(value, suffix, mult)
    };
    LexedNumber {
        len: i,
        value: result,
        glued,
    }
}

fn format_decimal(mantissa: u128, scale: i64) -> Option<Constant> {
    if scale > 28 {
        return None;
    }
    let mut digits = mantissa.to_string();
    let text = if scale <= 0 {
        let zeros = usize::try_from(-scale).ok()?;
        if digits.len() + zeros > 29 {
            return None;
        }
        digits.push_str(&"0".repeat(zeros));
        digits
    } else {
        let scale = usize::try_from(scale).ok()?;
        while digits.len() <= scale {
            digits.insert(0, '0');
        }
        let point = digits.len() - scale;
        digits.insert(point, '.');
        digits
    };
    let count = text.chars().filter(char::is_ascii_digit).count();
    if count > 29 {
        return None;
    }
    Some(Constant::Decimal(text))
}

fn real_constant(
    int_digits: &str,
    frac: &str,
    exponent: Option<i64>,
    mult: u128,
) -> Option<Constant> {
    let mut text = String::new();
    text.push_str(if int_digits.is_empty() {
        "0"
    } else {
        int_digits
    });
    if !frac.is_empty() {
        text.push('.');
        text.push_str(frac);
    }
    if let Some(e) = exponent {
        text.push('e');
        text.push_str(&e.to_string());
    }
    let value: f64 = text.parse().ok()?;
    Some(Constant::Double(value * (mult as f64)))
}

fn default_integer(int_digits: &str, mult: u128) -> Option<Constant> {
    let digits = int_digits.trim_start_matches('0');
    match parse_digits(digits).and_then(|v| v.checked_mul(mult)) {
        Some(v) => {
            if let Ok(x) = i32::try_from(v) {
                Some(Constant::Int32(x))
            } else if let Ok(x) = i64::try_from(v) {
                Some(Constant::Int64(x))
            } else if v <= DECIMAL_MAX {
                Some(Constant::Decimal(v.to_string()))
            } else {
                Some(Constant::Double(v as f64))
            }
        }
        None => {
            let approx: f64 = digits.parse().ok()?;
            Some(Constant::Double(approx * (mult as f64)))
        }
    }
}

fn decimal_constant(
    int_digits: &str,
    frac: &str,
    exponent: Option<i64>,
    suffix: Suffix,
    mult: u128,
) -> Option<Constant> {
    let is_real = !frac.is_empty() || exponent.is_some();
    match suffix {
        Suffix::D => {
            let digits = format!("{int_digits}{frac}");
            let mantissa = parse_digits(digits.trim_start_matches('0'))?;
            let mantissa = mantissa.checked_mul(mult)?;
            let scale = i64::try_from(frac.len()).ok()? - exponent.unwrap_or(0);
            format_decimal(mantissa, scale)
        }
        Suffix::N => {
            if is_real {
                return None;
            }
            let digits = int_digits.trim_start_matches('0');
            if mult == 1 {
                let text = if digits.is_empty() { "0" } else { digits };
                Some(Constant::BigInt(text.to_owned()))
            } else {
                parse_digits(digits)?
                    .checked_mul(mult)
                    .map(|v| Constant::BigInt(v.to_string()))
            }
        }
        Suffix::None => {
            if is_real {
                real_constant(int_digits, frac, exponent, mult)
            } else {
                default_integer(int_digits, mult)
            }
        }
        other => {
            if is_real {
                return None;
            }
            let value = parse_digits(int_digits.trim_start_matches('0'))?.checked_mul(mult)?;
            integer_constant(value, other)
        }
    }
}

/// Reads a number literal from the start of `text`: decimal (`42`, `1.5`,
/// `.5`, `1e3`), hexadecimal (`0x1F`) or binary (`0b101`), with an optional
/// type suffix (`y uy s us u l ul d n`) and multiplier (`kb mb gb tb pb`).
/// Returns `None` when `text` does not start with a number. The type is
/// chosen as PowerShell chooses it: an integer is `[int]`, then `[long]`,
/// then `[decimal]`, then `[double]`; a literal with a fraction or an
/// exponent is `[double]`; a hexadecimal or binary literal that fills 32 or
/// 64 bits is read as a negative number.
#[must_use]
#[allow(
    clippy::cognitive_complexity,
    reason = "the function handles the cases of the syntax or of the command one after another"
)]
pub fn lex_number(text: &str) -> Option<LexedNumber> {
    let b = text.as_bytes();
    let first = *b.first()?;
    let dot_start = first == b'.' && b.get(1).is_some_and(u8::is_ascii_digit);
    if !first.is_ascii_digit() && !dot_start {
        return None;
    }
    if first == b'0' {
        let radix = match b.get(1) {
            Some(b'x' | b'X') => 16,
            Some(b'b' | b'B') => 2,
            _ => 0,
        };
        if radix != 0 && b.get(2).is_some_and(|d| char::from(*d).is_digit(radix)) {
            return Some(lex_radix(text, radix));
        }
    }
    let mut i = 0usize;
    while b.get(i).is_some_and(u8::is_ascii_digit) {
        i += 1;
    }
    let int_end = i;
    let mut frac = "";
    if b.get(i) == Some(&b'.') && b.get(i + 1).is_some_and(u8::is_ascii_digit) {
        let frac_start = i + 1;
        i = frac_start;
        while b.get(i).is_some_and(u8::is_ascii_digit) {
            i += 1;
        }
        frac = text.get(frac_start..i).unwrap_or("");
    }
    let int_digits = text.get(..int_end).unwrap_or("");
    let mut exponent: Option<i64> = None;
    let mut bad_exponent = false;
    if matches!(b.get(i), Some(b'e' | b'E')) {
        let mut j = i + 1;
        let negative = b.get(j) == Some(&b'-');
        if matches!(b.get(j), Some(b'+' | b'-')) {
            j += 1;
        }
        if b.get(j).is_some_and(u8::is_ascii_digit) {
            let digits_start = j;
            while b.get(j).is_some_and(u8::is_ascii_digit) {
                j += 1;
            }
            match text.get(digits_start..j).unwrap_or("").parse::<i64>() {
                Ok(v) if v <= 10_000 => exponent = Some(if negative { -v } else { v }),
                _ => bad_exponent = true,
            }
            i = j;
        }
    }
    let (suffix, used) = take_suffix(b.get(i..).unwrap_or(&[]));
    i += used;
    let (mult, used) = take_multiplier(b.get(i..).unwrap_or(&[]));
    i += used;
    let glued = b
        .get(i)
        .is_some_and(|c| c.is_ascii_alphanumeric() || *c == b'_');
    let value = if bad_exponent {
        None
    } else {
        decimal_constant(int_digits, frac, exponent, suffix, mult)
    };
    Some(LexedNumber {
        len: i,
        value,
        glued,
    })
}

/// The number that `word` spells in full, with an optional leading sign,
/// or `None` when the word is not a number. Used for the arguments of a
/// command, where `-5` and `1kb` are numbers and `5x` is not.
#[must_use]
pub fn number_from_word(word: &str) -> Option<Constant> {
    let mut chars = word.chars();
    let first = chars.next()?;
    let (negative, body) = if is_dash(first) {
        (true, chars.as_str())
    } else if first == '+' {
        (false, chars.as_str())
    } else {
        (false, word)
    };
    let lexed = lex_number(body)?;
    if lexed.len != body.len() || lexed.glued {
        return None;
    }
    let value = lexed.value?;
    if negative {
        negate_constant(&value)
    } else {
        Some(value)
    }
}

/// The negation of a number literal, typed as PowerShell types `-literal`:
/// `-2147483648` is an `[int]` although `2147483648` is a `[long]`. Returns
/// `None` when the value cannot be negated in its type.
#[must_use]
pub fn negate_constant(value: &Constant) -> Option<Constant> {
    match value {
        Constant::SByte(v) => v.checked_neg().map(Constant::SByte),
        Constant::Byte(v) => Some(Constant::Int32(-i32::from(*v))),
        Constant::Int16(v) => v.checked_neg().map(Constant::Int16),
        Constant::UInt16(v) => Some(Constant::Int32(-i32::from(*v))),
        Constant::Int32(v) => v.checked_neg().map(Constant::Int32),
        Constant::UInt32(v) => Some(Constant::Int64(-i64::from(*v))),
        Constant::Int64(v) => {
            if *v == 2_147_483_648 {
                Some(Constant::Int32(i32::MIN))
            } else {
                v.checked_neg().map(Constant::Int64)
            }
        }
        Constant::UInt64(v) => i64::try_from(*v)
            .ok()
            .and_then(i64::checked_neg)
            .map(Constant::Int64),
        Constant::Double(v) => Some(Constant::Double(-v)),
        Constant::Decimal(text) => Some(Constant::Decimal(format!("-{text}"))),
        Constant::BigInt(text) => Some(Constant::BigInt(format!("-{text}"))),
    }
}

struct Driver {
    mode: Mode,
    in_hash: bool,
    invoked: bool,
    member_next: bool,
    stack: Vec<(Mode, bool)>,
}

impl Driver {
    fn advance(&mut self, token: &Token, scanned: Mode) {
        use TokenKind as K;
        let kind = token.kind;
        if matches!(kind, K::Comment | K::LineContinuation) {
            return;
        }
        self.member_next = false;
        match kind {
            K::NewLine | K::Semi => {
                self.mode = if self.in_hash {
                    Mode::Expression
                } else {
                    Mode::Statement
                };
                self.invoked = false;
            }
            K::Pipe | K::AndAnd | K::OrOr => {
                self.mode = Mode::Statement;
                self.invoked = false;
            }
            K::LCurly | K::LParen | K::AtParen | K::DollarParen | K::AtCurly => {
                let saved = if self.invoked {
                    Mode::Command
                } else if self.mode == Mode::Statement {
                    Mode::Expression
                } else {
                    self.mode
                };
                self.stack.push((saved, self.in_hash));
                self.invoked = false;
                if kind == K::AtCurly {
                    self.mode = Mode::Expression;
                    self.in_hash = true;
                } else {
                    self.mode = Mode::Statement;
                    self.in_hash = false;
                }
            }
            K::RParen | K::RCurly => {
                if let Some((mode, hash)) = self.stack.pop() {
                    self.mode = mode;
                    self.in_hash = hash;
                } else {
                    self.mode = Mode::Statement;
                    self.in_hash = false;
                }
            }
            K::Equals
            | K::PlusEquals
            | K::MinusEquals
            | K::MultiplyEquals
            | K::DivideEquals
            | K::RemainderEquals
            | K::QuestionQuestionEquals => {
                if scanned != Mode::Command {
                    self.mode = Mode::Statement;
                }
            }
            K::Dot | K::ColonColon | K::QuestionDot if scanned != Mode::Statement => {
                self.member_next = true;
            }
            _ => {
                if scanned == Mode::Statement {
                    self.after_first(token);
                }
            }
        }
    }

    fn after_first(&mut self, token: &Token) {
        use TokenKind as K;
        let kind = token.kind;
        if self.invoked && !matches!(kind, K::Ampersand | K::Dot) {
            self.invoked = false;
            self.mode = Mode::Command;
            return;
        }
        self.mode = match kind {
            K::Generic => Mode::Command,
            K::StringExpandable if !token.text.chars().next().is_some_and(is_double_quote) => {
                Mode::Command
            }
            K::Ampersand | K::Dot => {
                self.invoked = true;
                Mode::Statement
            }
            K::Label => Mode::Statement,
            K::Function
            | K::Filter
            | K::Class
            | K::Enum
            | K::Using
            | K::Switch
            | K::Data
            | K::Workflow
            | K::Configuration => Mode::Command,
            K::Do
            | K::Try
            | K::Else
            | K::Finally
            | K::Begin
            | K::Process
            | K::End
            | K::Clean
            | K::Dynamicparam
            | K::Return
            | K::Throw
            | K::Exit
            | K::Break
            | K::Continue
            | K::Parallel
            | K::Sequence
            | K::InlineScript => Mode::Statement,
            _ => Mode::Expression,
        };
    }
}

/// Splits `source` into tokens without a parser. The mode of every token is
/// chosen by a heuristic that follows the usual shape of a script: the first
/// token of a statement is a keyword, a command name or an expression; the
/// rest of a command is scanned in command mode, the rest of an expression
/// in expression mode; groups restore the mode that was active before
/// them. The result ends with a token of kind [`TokenKind::EndOfInput`] and
/// lists the errors found while scanning.
#[must_use]
pub fn tokenize(source: &str) -> (Vec<Token>, Vec<ParseError>) {
    let mut tokenizer = Tokenizer::new(source);
    let mut tokens: Vec<Token> = Vec::new();
    let mut driver = Driver {
        mode: Mode::Statement,
        in_hash: false,
        invoked: false,
        member_next: false,
        stack: Vec::new(),
    };
    loop {
        let mut mode = if driver.member_next {
            Mode::Member
        } else {
            driver.mode
        };
        if mode == Mode::Command {
            let adjacent = tokens.last().is_some_and(|last| {
                matches!(
                    last.kind,
                    TokenKind::Variable
                        | TokenKind::RParen
                        | TokenKind::RBracket
                        | TokenKind::StringLiteral
                        | TokenKind::StringExpandable
                ) && last.span.end.offset as usize == tokenizer.offset()
            });
            if adjacent && matches!(tokenizer.peek_char(), Some('.' | '[')) {
                mode = Mode::Expression;
            }
        }
        let token = tokenizer.scan(mode);
        driver.advance(&token, mode);
        let done = token.kind == TokenKind::EndOfInput;
        tokens.push(token);
        if done {
            break;
        }
    }
    (tokens, tokenizer.take_errors())
}

#[cfg(test)]
mod tests {
    use super::{
        Mode, Tokenizer, lex_number, negate_constant, number_from_word, tokenize,
        unescape_expandable,
    };
    use crate::literal::Constant;
    use crate::token::{Redirection, RedirectionStream, Token, TokenKind, TokenValue};

    fn tokens_of(source: &str) -> Vec<Token> {
        tokenize(source).0
    }

    fn kinds(source: &str) -> Vec<TokenKind> {
        tokens_of(source).iter().map(|token| token.kind).collect()
    }

    fn number(text: &str) -> Option<Constant> {
        lex_number(text).and_then(|lexed| lexed.value)
    }

    fn expandable(token: Option<&Token>) -> (String, Vec<Token>) {
        match token.map(|t| &t.value) {
            Some(TokenValue::Expandable { value, nested }) => (value.clone(), nested.clone()),
            _ => (String::new(), Vec::new()),
        }
    }

    #[test]
    fn command_with_parameter_and_argument() {
        let tokens = tokens_of("Get-ChildItem -Path foo.txt");
        let kinds: Vec<TokenKind> = tokens.iter().map(|t| t.kind).collect();
        assert_eq!(
            kinds,
            vec![
                TokenKind::Generic,
                TokenKind::Parameter,
                TokenKind::Generic,
                TokenKind::EndOfInput
            ]
        );
        assert_eq!(
            tokens[0].value,
            TokenValue::Text("Get-ChildItem".to_owned())
        );
        assert_eq!(
            tokens[1].value,
            TokenValue::Parameter {
                name: "Path".to_owned(),
                uses_colon: false
            }
        );
        assert!(tokens[1].flags.command_mode);
        assert!(tokens[1].flags.preceded_by_space);
    }

    #[test]
    fn parameter_with_colon_takes_the_colon() {
        let tokens = tokens_of("Get-Item -Name:x");
        assert_eq!(tokens[1].text, "-Name:");
        assert_eq!(
            tokens[1].value,
            TokenValue::Parameter {
                name: "Name".to_owned(),
                uses_colon: true
            }
        );
        assert_eq!(tokens[2].text, "x");
    }

    #[test]
    fn assignment_and_arithmetic() {
        assert_eq!(
            kinds("$x = 1 + 2"),
            vec![
                TokenKind::Variable,
                TokenKind::Equals,
                TokenKind::Number,
                TokenKind::Plus,
                TokenKind::Number,
                TokenKind::EndOfInput
            ]
        );
    }

    #[test]
    fn dash_words_are_operators_in_expressions() {
        assert_eq!(
            kinds("1 -eq 2 -and 3 -ne 4"),
            vec![
                TokenKind::Number,
                TokenKind::Ieq,
                TokenKind::Number,
                TokenKind::And,
                TokenKind::Number,
                TokenKind::Ine,
                TokenKind::Number,
                TokenKind::EndOfInput
            ]
        );
        assert_eq!(
            kinds("'a b' -split ' '"),
            vec![
                TokenKind::StringLiteral,
                TokenKind::Isplit,
                TokenKind::StringLiteral,
                TokenKind::EndOfInput
            ]
        );
    }

    #[test]
    fn the_same_text_depends_on_the_mode() {
        let mut command = Tokenizer::new("-eq");
        assert_eq!(command.scan(Mode::Command).kind, TokenKind::Parameter);
        let mut expression = Tokenizer::new("-eq");
        assert_eq!(expression.scan(Mode::Expression).kind, TokenKind::Ieq);
        let mut statement = Tokenizer::new("if");
        assert_eq!(statement.scan(Mode::Statement).kind, TokenKind::If);
        let mut member = Tokenizer::new("if");
        assert_eq!(member.scan(Mode::Member).kind, TokenKind::Identifier);
        let mut argument = Tokenizer::new("if");
        assert_eq!(argument.scan(Mode::Command).kind, TokenKind::Generic);
    }

    #[test]
    #[allow(
        clippy::cognitive_complexity,
        reason = "the function handles the cases of the syntax or of the command one after another"
    )]
    fn number_types_follow_powershell() {
        assert_eq!(number("42"), Some(Constant::Int32(42)));
        assert_eq!(number("0x1F"), Some(Constant::Int32(31)));
        assert_eq!(number("0xFFFFFFFF"), Some(Constant::Int32(-1)));
        assert_eq!(number("0b101"), Some(Constant::Int32(5)));
        assert_eq!(number("1kb"), Some(Constant::Int32(1024)));
        assert_eq!(number("2mb"), Some(Constant::Int32(2_097_152)));
        assert_eq!(number("3gb"), Some(Constant::Int64(3_221_225_472)));
        assert_eq!(number("2147483648"), Some(Constant::Int64(2_147_483_648)));
        assert_eq!(number("1.5"), Some(Constant::Double(1.5)));
        assert_eq!(number(".5"), Some(Constant::Double(0.5)));
        assert_eq!(number("1e3"), Some(Constant::Double(1000.0)));
        assert_eq!(number("1.5d"), Some(Constant::Decimal("1.5".to_owned())));
        assert_eq!(number("1.50d"), Some(Constant::Decimal("1.50".to_owned())));
        assert_eq!(number("1d"), Some(Constant::Decimal("1".to_owned())));
        assert_eq!(number("10n"), Some(Constant::BigInt("10".to_owned())));
        assert_eq!(number("5u"), Some(Constant::UInt32(5)));
        assert_eq!(number("7ul"), Some(Constant::UInt64(7)));
        assert_eq!(number("1y"), Some(Constant::SByte(1)));
        assert_eq!(number("255uy"), Some(Constant::Byte(255)));
        assert_eq!(number("5s"), Some(Constant::Int16(5)));
        assert_eq!(number("5us"), Some(Constant::UInt16(5)));
        assert_eq!(number("10l"), Some(Constant::Int64(10)));
    }

    #[test]
    fn invalid_numbers_have_no_value() {
        assert_eq!(number("256uy"), None);
        assert_eq!(number("1.5l"), None);
        assert_eq!(lex_number("abc").map(|n| n.len), None);
        assert_eq!(lex_number("1..5").map(|n| n.len), Some(1));
        assert_eq!(lex_number("1abc").map(|n| n.glued), Some(true));
        assert_eq!(lex_number("12 ").map(|n| n.glued), Some(false));
    }

    #[test]
    fn negation_retypes_the_smallest_int() {
        assert_eq!(
            negate_constant(&Constant::Int64(2_147_483_648)),
            Some(Constant::Int32(i32::MIN))
        );
        assert_eq!(
            negate_constant(&Constant::Int32(5)),
            Some(Constant::Int32(-5))
        );
        assert_eq!(
            negate_constant(&Constant::Double(1.5)),
            Some(Constant::Double(-1.5))
        );
        assert_eq!(number_from_word("-3"), Some(Constant::Int32(-3)));
        assert_eq!(number_from_word("5x"), None);
    }

    #[test]
    fn command_arguments_that_spell_numbers_are_numbers() {
        let tokens = tokens_of("foo 5 -3 abc");
        let kinds: Vec<TokenKind> = tokens.iter().map(|t| t.kind).collect();
        assert_eq!(
            kinds,
            vec![
                TokenKind::Generic,
                TokenKind::Number,
                TokenKind::Number,
                TokenKind::Generic,
                TokenKind::EndOfInput
            ]
        );
        assert_eq!(tokens[2].value, TokenValue::Number(Constant::Int32(-3)));
    }

    #[test]
    fn single_quoted_strings_double_the_quote() {
        let tokens = tokens_of("'it''s'");
        assert_eq!(tokens[0].kind, TokenKind::StringLiteral);
        assert_eq!(tokens[0].value, TokenValue::Text("it's".to_owned()));
    }

    #[test]
    fn typographic_quotes_and_dashes_act_as_ascii() {
        let tokens = tokens_of("\u{2018}a\u{2019}");
        assert_eq!(tokens[0].value, TokenValue::Text("a".to_owned()));
        assert_eq!(
            kinds("1 \u{2013}eq 2"),
            vec![
                TokenKind::Number,
                TokenKind::Ieq,
                TokenKind::Number,
                TokenKind::EndOfInput
            ]
        );
    }

    #[test]
    fn double_quoted_strings_resolve_escapes() {
        let tokens = tokens_of("\"a`tb`n`0`u{41}\"");
        let (value, nested) = expandable(tokens.first());
        assert_eq!(value, "a\tb\n\0A");
        assert!(nested.is_empty());
        let tokens = tokens_of("\"say \"\"hi\"\"\"");
        let (value, _) = expandable(tokens.first());
        assert_eq!(value, "say \"hi\"");
    }

    #[test]
    fn double_quoted_strings_embed_variables() {
        let tokens = tokens_of("\"x $y z\"");
        let (value, nested) = expandable(tokens.first());
        assert_eq!(value, "x $y z");
        assert_eq!(nested.len(), 1);
        assert_eq!(nested[0].kind, TokenKind::Variable);
        assert_eq!(nested[0].text, "$y");
        assert_eq!(nested[0].span.start.offset, 3);
    }

    #[test]
    fn double_quoted_strings_embed_subexpressions() {
        let tokens = tokens_of("\"v=$(1 + (2))!\"");
        let (_, nested) = expandable(tokens.first());
        assert_eq!(nested.len(), 1);
        assert_eq!(nested[0].kind, TokenKind::DollarParen);
        assert_eq!(nested[0].text, "$(1 + (2))");
    }

    #[test]
    fn escaped_dollar_is_not_a_variable() {
        let tokens = tokens_of("\"cost `$5\"");
        let (value, nested) = expandable(tokens.first());
        assert_eq!(value, "cost $5");
        assert!(nested.is_empty());
    }

    #[test]
    fn here_strings_end_only_at_the_start_of_a_line() {
        let tokens = tokens_of("@'\nabc\ndef\n'@");
        assert_eq!(tokens[0].kind, TokenKind::HereStringLiteral);
        assert_eq!(tokens[0].value, TokenValue::Text("abc\ndef".to_owned()));
        let tokens = tokens_of("@'\na '@ b\n'@");
        assert_eq!(tokens[0].value, TokenValue::Text("a '@ b".to_owned()));
        let tokens = tokens_of("@\"\nhi $x\n\"@");
        assert_eq!(tokens[0].kind, TokenKind::HereStringExpandable);
        let (value, nested) = expandable(tokens.first());
        assert_eq!(value, "hi $x");
        assert_eq!(nested.len(), 1);
    }

    #[test]
    fn comments_are_tokens() {
        assert_eq!(
            kinds("# hi\n1"),
            vec![
                TokenKind::Comment,
                TokenKind::NewLine,
                TokenKind::Number,
                TokenKind::EndOfInput
            ]
        );
        let tokens = tokens_of("<# a\nb #> 1");
        assert_eq!(tokens[0].kind, TokenKind::Comment);
        assert_eq!(tokens[0].text, "<# a\nb #>");
        assert_eq!(tokens[1].kind, TokenKind::Number);
        assert_eq!(tokens[1].span.start.line, 2);
    }

    #[test]
    fn special_variables() {
        let tokens = tokens_of("$$ $? $^ $_");
        let names: Vec<String> = tokens
            .iter()
            .filter_map(|t| match &t.value {
                TokenValue::Variable(path) => Some(path.name.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(names, vec!["$", "?", "^", "_"]);
    }

    #[test]
    fn qualified_and_braced_variables() {
        let tokens = tokens_of("$env:PATH ${a b}");
        match &tokens[0].value {
            TokenValue::Variable(path) => {
                assert_eq!(path.drive.as_deref(), Some("env"));
                assert_eq!(path.name, "PATH");
            }
            other => assert_eq!(other, &TokenValue::None),
        }
        match &tokens[1].value {
            TokenValue::Variable(path) => {
                assert!(path.braced);
                assert_eq!(path.name, "a b");
            }
            other => assert_eq!(other, &TokenValue::None),
        }
    }

    #[test]
    fn splatted_variable() {
        assert_eq!(
            kinds("foo @args"),
            vec![
                TokenKind::Generic,
                TokenKind::SplattedVariable,
                TokenKind::EndOfInput
            ]
        );
    }

    #[test]
    fn redirections() {
        let redirection = |source: &str| -> Option<Redirection> {
            tokens_of(source).iter().find_map(|t| match t.value {
                TokenValue::Redirection(r) => Some(r),
                _ => None,
            })
        };
        assert_eq!(
            redirection("foo 2>&1"),
            Some(Redirection::Merge {
                from: RedirectionStream::Error,
                to: RedirectionStream::Output
            })
        );
        assert_eq!(
            redirection("foo > out"),
            Some(Redirection::File {
                from: RedirectionStream::Output,
                append: false
            })
        );
        assert_eq!(
            redirection("foo *>> out"),
            Some(Redirection::File {
                from: RedirectionStream::All,
                append: true
            })
        );
        assert_eq!(
            redirection("foo 3> out"),
            Some(Redirection::File {
                from: RedirectionStream::Warning,
                append: false
            })
        );
    }

    #[test]
    fn labels_and_keywords() {
        assert_eq!(
            kinds(":outer foreach ($i in 1..3) {}"),
            vec![
                TokenKind::Label,
                TokenKind::Foreach,
                TokenKind::LParen,
                TokenKind::Variable,
                TokenKind::In,
                TokenKind::Number,
                TokenKind::DotDot,
                TokenKind::Number,
                TokenKind::RParen,
                TokenKind::LCurly,
                TokenKind::RCurly,
                TokenKind::EndOfInput
            ]
        );
    }

    #[test]
    fn if_elseif_else_chain() {
        assert_eq!(
            kinds("if ($a) { 1 } elseif ($b) { 2 } else { 3 }"),
            vec![
                TokenKind::If,
                TokenKind::LParen,
                TokenKind::Variable,
                TokenKind::RParen,
                TokenKind::LCurly,
                TokenKind::Number,
                TokenKind::RCurly,
                TokenKind::ElseIf,
                TokenKind::LParen,
                TokenKind::Variable,
                TokenKind::RParen,
                TokenKind::LCurly,
                TokenKind::Number,
                TokenKind::RCurly,
                TokenKind::Else,
                TokenKind::LCurly,
                TokenKind::Number,
                TokenKind::RCurly,
                TokenKind::EndOfInput
            ]
        );
    }

    #[test]
    fn line_continuation_joins_lines() {
        assert_eq!(
            kinds("foo `\nbar"),
            vec![
                TokenKind::Generic,
                TokenKind::LineContinuation,
                TokenKind::Generic,
                TokenKind::EndOfInput
            ]
        );
    }

    #[test]
    fn pipeline_chains_and_call_operator() {
        assert_eq!(
            kinds("a && b || c"),
            vec![
                TokenKind::Generic,
                TokenKind::AndAnd,
                TokenKind::Generic,
                TokenKind::OrOr,
                TokenKind::Generic,
                TokenKind::EndOfInput
            ]
        );
        assert_eq!(
            kinds("& \"a b\" x"),
            vec![
                TokenKind::Ampersand,
                TokenKind::StringExpandable,
                TokenKind::Generic,
                TokenKind::EndOfInput
            ]
        );
    }

    #[test]
    fn ternary_and_null_operators() {
        assert_eq!(
            kinds("$a ? 1 : 2"),
            vec![
                TokenKind::Variable,
                TokenKind::QuestionMark,
                TokenKind::Number,
                TokenKind::Colon,
                TokenKind::Number,
                TokenKind::EndOfInput
            ]
        );
        assert_eq!(
            kinds("$a ?? $b"),
            vec![
                TokenKind::Variable,
                TokenKind::QuestionQuestion,
                TokenKind::Variable,
                TokenKind::EndOfInput
            ]
        );
        assert_eq!(
            kinds("$a ??= 1"),
            vec![
                TokenKind::Variable,
                TokenKind::QuestionQuestionEquals,
                TokenKind::Number,
                TokenKind::EndOfInput
            ]
        );
    }

    #[test]
    fn member_access_names_are_identifiers() {
        assert_eq!(
            kinds("$a.class"),
            vec![
                TokenKind::Variable,
                TokenKind::Dot,
                TokenKind::Identifier,
                TokenKind::EndOfInput
            ]
        );
        assert_eq!(
            kinds("[int]::MaxValue"),
            vec![
                TokenKind::LBracket,
                TokenKind::Identifier,
                TokenKind::RBracket,
                TokenKind::ColonColon,
                TokenKind::Identifier,
                TokenKind::EndOfInput
            ]
        );
    }

    #[test]
    fn increment_and_compound_assignment() {
        assert_eq!(
            kinds("$a++"),
            vec![
                TokenKind::Variable,
                TokenKind::PlusPlus,
                TokenKind::EndOfInput
            ]
        );
        assert_eq!(
            kinds("$a -= 1"),
            vec![
                TokenKind::Variable,
                TokenKind::MinusEquals,
                TokenKind::Number,
                TokenKind::EndOfInput
            ]
        );
    }

    #[test]
    fn stop_parsing_symbol_is_a_parameter() {
        let tokens = tokens_of("echo --% a b");
        assert_eq!(tokens[1].kind, TokenKind::Parameter);
        assert_eq!(tokens[1].text, "--%");
        let mut tokenizer = Tokenizer::new("a b | c");
        let token = tokenizer.scan_verbatim();
        assert_eq!(token.text, "a b");
        assert_eq!(tokenizer.peek_char(), Some('|'));
    }

    #[test]
    fn columns_count_utf16_units() {
        let tokens = tokens_of("'\u{1F600}' x");
        assert_eq!(tokens[1].span.start.offset, 7);
        assert_eq!(tokens[1].span.start.column, 6);
        assert_eq!(tokens[1].span.start.line, 1);
    }

    #[test]
    fn lines_are_counted_for_every_line_break_style() {
        let tokens = tokens_of("a\r\nb\rc\nd");
        let lines: Vec<u32> = tokens
            .iter()
            .filter(|t| t.kind == TokenKind::Generic)
            .map(|t| t.span.start.line)
            .collect();
        assert_eq!(lines, vec![1, 2, 3, 4]);
    }

    #[test]
    fn unterminated_constructs_are_incomplete_input() {
        let errors = tokenize("'abc").1;
        assert_eq!(errors.len(), 1);
        assert_eq!(errors[0].id, "TerminatorExpectedAtEndOfString");
        assert!(errors[0].incomplete_input);
        let errors = tokenize("\"abc").1;
        assert_eq!(errors[0].id, "TerminatorExpectedAtEndOfString");
        let errors = tokenize("@'\nabc").1;
        assert_eq!(errors[0].id, "IncompleteHereString");
        assert!(errors[0].incomplete_input);
        let errors = tokenize("<# x").1;
        assert_eq!(errors[0].id, "IncompleteComment");
        let errors = tokenize("\"$(1").1;
        assert!(
            errors
                .iter()
                .any(|e| e.id == "MissingEndParenthesisInSubexpression")
        );
    }

    #[test]
    fn here_string_header_must_end_the_line() {
        let errors = tokenize("@'abc'@").1;
        assert_eq!(errors[0].id, "UnexpectedCharactersAfterHereStringHeader");
        assert!(!errors[0].incomplete_input);
    }

    #[test]
    fn bad_number_is_reported() {
        let errors = tokenize("$y -eq 1abc").1;
        assert!(errors.iter().any(|e| e.id == "BadNumericConstant"));
        let errors = tokenize("$y -eq 300uy").1;
        assert!(errors.iter().any(|e| e.id == "BadNumericConstant"));
    }

    #[test]
    fn scanning_always_makes_progress() {
        let source = "\\ ~ ^ \u{0} \u{2603} ` $ @ 0x 1e ... ?. ?[ -- :";
        let tokens = tokens_of(source);
        assert_eq!(tokens.last().map(|t| t.kind), Some(TokenKind::EndOfInput));
        let mut covered = 0u32;
        for token in &tokens {
            assert!(token.span.start.offset >= covered);
            covered = token.span.end.offset;
        }
    }

    #[test]
    fn checkpoints_restore_position_and_errors() {
        let mut tokenizer = Tokenizer::new("a 'b");
        let first = tokenizer.scan(Mode::Statement);
        let saved = tokenizer.checkpoint();
        let second = tokenizer.scan(Mode::Command);
        assert_eq!(second.kind, TokenKind::StringLiteral);
        assert_eq!(tokenizer.errors().len(), 1);
        tokenizer.rewind(saved);
        assert!(tokenizer.errors().is_empty());
        let again = tokenizer.scan(Mode::Command);
        assert_eq!(again, second);
        assert_eq!(first.kind, TokenKind::Generic);
    }

    #[test]
    fn next_significant_skips_comments() {
        let mut tokenizer = Tokenizer::new("<# c #>x");
        let token = tokenizer.next_significant(Mode::Statement);
        assert_eq!(token.text, "x");
        assert!(token.flags.preceded_by_space);
        assert_eq!(tokenizer.trivia().len(), 1);
    }

    #[test]
    fn ranges_keep_positions_of_the_whole_source() {
        let source = "x = $(a b)";
        let mut tokenizer = Tokenizer::with_range(source, 6, 9);
        let token = tokenizer.scan(Mode::Statement);
        assert_eq!(token.text, "a");
        assert_eq!(token.span.start.offset, 6);
        assert_eq!(token.span.start.column, 7);
        let token = tokenizer.scan(Mode::Command);
        assert_eq!(token.text, "b");
        assert_eq!(tokenizer.scan(Mode::Command).kind, TokenKind::EndOfInput);
    }

    #[test]
    fn type_names_are_scanned_as_one_token() {
        let mut tokenizer = Tokenizer::new("System.Collections.Generic.List[string]]x");
        let token = tokenizer.scan_type_name();
        assert_eq!(
            token.map(|t| t.text),
            Some("System.Collections.Generic.List[string]".to_owned())
        );
        assert_eq!(tokenizer.peek_char(), Some(']'));
        let mut empty = Tokenizer::new("]");
        assert!(empty.scan_type_name().is_none());
    }

    #[test]
    fn unescape_resolves_escape_sequences() {
        assert_eq!(unescape_expandable("a`tb", false), "a\tb");
        assert_eq!(unescape_expandable("`u{1F600}", false), "\u{1F600}");
        assert_eq!(unescape_expandable("\"\"", false), "\"");
        assert_eq!(unescape_expandable("\"\"", true), "\"\"");
    }

    #[test]
    fn dot_source_and_paths() {
        assert_eq!(
            kinds(". ./a.ps1"),
            vec![TokenKind::Dot, TokenKind::Generic, TokenKind::EndOfInput]
        );
        assert_eq!(
            kinds(".\\run.ps1 -x 1"),
            vec![
                TokenKind::Generic,
                TokenKind::Parameter,
                TokenKind::Number,
                TokenKind::EndOfInput
            ]
        );
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
