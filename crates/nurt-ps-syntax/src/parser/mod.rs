// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-syntax::parser
// Responsibility:   Recursive-descent parser of PowerShell source text.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Recursive-descent parser of PowerShell source text.
//!
//! The parser asks the [`Tokenizer`] for one token at a time and names the
//! mode in which the next token is read, because only the parser knows
//! whether a command argument or an operand follows. It never stops at the
//! first error: it records the error, skips to the end of the statement and
//! goes on, so one pass reports every error of a script.
//!
//! [`parse_input`] and [`parse_file`] are the entry points. The result is a
//! [`ParsedScript`]: the tree, the tokens and the errors, as the three
//! results of `Parser.ParseInput` in PowerShell.

mod command;
mod configuration;
mod expr;
mod stmt;
mod types;
mod workflow;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::ast::{ErrorExpressionAst, ExpressionAst, NamedBlockAst, ScriptRequirements};
use crate::error::ParseError;
use crate::lexer::{Mode, Tokenizer};
use crate::position::{Position, Span};
use crate::script::ParsedScript;
use crate::token::{Token, TokenKind};

/// Deepest nesting of constructs the parser follows.
pub(crate) const MAX_DEPTH: u32 = 48;

/// A saved state of the parser, restored with [`Parser::restore`].
#[derive(Clone, Copy)]
pub(crate) struct Saved {
    offset: usize,
    tokens: usize,
    errors: usize,
    last_end: Position,
}

/// The result of scanning one token, kept until the token is consumed or
/// the parser moves elsewhere.
struct Cached {
    mode: Mode,
    offset: usize,
    end: usize,
    token: Token,
    trivia: Vec<Token>,
    errors: Vec<ParseError>,
}

/// The parser state.
pub(crate) struct Parser<'a> {
    pub(crate) src: &'a str,
    pub(crate) tz: Tokenizer<'a>,
    pub(crate) tokens: Vec<Token>,
    pub(crate) errors: Vec<ParseError>,
    pub(crate) last_end: Position,
    pub(crate) no_comma: bool,
    pub(crate) depth: u32,
    cache: Option<Cached>,
}

impl<'a> Parser<'a> {
    /// Creates a parser over `start..end` of `src`.
    pub(crate) fn new(src: &'a str, start: usize, end: usize) -> Self {
        let tz = Tokenizer::with_range(src, start, end);
        let last_end = tz.position_at(start);
        Parser {
            src,
            tz,
            tokens: Vec::new(),
            errors: Vec::new(),
            last_end,
            no_comma: false,
            depth: 0,
            cache: None,
        }
    }

    /// Saves the state of the parser.
    pub(crate) fn save(&self) -> Saved {
        Saved {
            offset: self.tz.offset(),
            tokens: self.tokens.len(),
            errors: self.errors.len(),
            last_end: self.last_end,
        }
    }

    /// Restores the saved state of the parser.
    pub(crate) fn restore(&mut self, saved: Saved) {
        self.tz.set_offset(saved.offset);
        self.tokens.truncate(saved.tokens);
        self.errors.truncate(saved.errors);
        self.last_end = saved.last_end;
    }

    /// Fills the cache with the next token of the mode.
    fn fill(&mut self, mode: Mode) {
        let offset = self.tz.offset();
        if let Some(cached) = &self.cache
            && cached.mode == mode
            && cached.offset == offset
        {
            return;
        }
        let known = self.tz.errors().len();
        let token = self.tz.next_significant(mode);
        let trivia = self.tz.take_trivia();
        let errors = self.tz.errors().get(known..).unwrap_or(&[]).to_vec();
        let end = self.tz.offset();
        self.tz.set_offset(offset);
        self.tz.discard_errors_after(known);
        self.cache = Some(Cached {
            mode,
            offset,
            end,
            token,
            trivia,
            errors,
        });
    }

    /// Reads the next token in `mode` without consuming it.
    pub(crate) fn peek(&mut self, mode: Mode) -> Token {
        self.fill(mode);
        match &self.cache {
            Some(cached) => cached.token.clone(),
            None => self.tz.scan(mode),
        }
    }

    /// Returns the kind of the next token in the mode.
    pub(crate) fn peek_kind(&mut self, mode: Mode) -> TokenKind {
        self.fill(mode);
        match &self.cache {
            Some(cached) => cached.token.kind,
            None => TokenKind::EndOfInput,
        }
    }

    /// Consumes the next token in `mode`; skipped comments are recorded.
    pub(crate) fn bump(&mut self, mode: Mode) -> Token {
        self.fill(mode);
        let Some(cached) = self.cache.take() else {
            return self.tz.scan(mode);
        };
        self.tz.set_offset(cached.end);
        self.tokens.extend(cached.trivia);
        self.errors.extend(cached.errors);
        let token = cached.token;
        if token.kind != TokenKind::EndOfInput {
            self.last_end = token.span.end;
            self.tokens.push(token.clone());
        }
        token
    }

    /// Records a token produced outside [`Parser::bump`], such as a type
    /// name scanned directly.
    pub(crate) fn scan_type_token(&mut self) -> Option<Token> {
        let token = self.tz.scan_type_name()?;
        self.last_end = token.span.end;
        self.tokens.push(token.clone());
        Some(token)
    }

    /// Returns the span from the start to the end of the last token.
    pub(crate) fn span_from(&self, start: Position) -> Span {
        Span::new(start, self.last_end)
    }

    /// Reports an error at the token.
    pub(crate) fn report_token(&mut self, id: &str, message: &str, token: &Token) {
        let incomplete = token.kind == TokenKind::EndOfInput;
        let span = if incomplete {
            Span::empty(token.span.start)
        } else {
            token.span
        };
        self.report_span(id, message, span, incomplete);
    }

    /// Reports an error at the span.
    pub(crate) fn report_span(&mut self, id: &str, message: &str, span: Span, incomplete: bool) {
        let mut error = ParseError::new(id, message, span);
        error.incomplete_input = incomplete;
        self.errors.push(error);
    }

    /// Consumes a token of `kind` or records the error `id`.
    pub(crate) fn expect_token(
        &mut self,
        mode: Mode,
        kind: TokenKind,
        id: &str,
        message: &str,
    ) -> Option<Token> {
        let token = self.peek(mode);
        if token.kind == kind {
            return Some(self.bump(mode));
        }
        self.report_token(id, message, &token);
        None
    }

    /// Consumes line breaks.
    pub(crate) fn skip_newlines(&mut self) {
        while self.peek_kind(Mode::Expression) == TokenKind::NewLine {
            self.bump(Mode::Expression);
        }
    }

    /// Consumes line breaks and semicolons.
    pub(crate) fn skip_separators(&mut self) {
        while matches!(
            self.peek_kind(Mode::Expression),
            TokenKind::NewLine | TokenKind::Semi
        ) {
            self.bump(Mode::Expression);
        }
    }

    /// Enters a nested construct; returns `false` after recording an error
    /// when the nesting is too deep. The caller must not call
    /// [`Parser::leave`] after a `false` result.
    pub(crate) fn enter(&mut self) -> bool {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            let token = self.peek(Mode::Expression);
            self.report_token(
                "ScriptTooComplicated",
                "The script is nested too deeply to be parsed.",
                &token,
            );
            self.depth -= 1;
            return false;
        }
        true
    }

    /// Leaves a nesting level.
    pub(crate) fn leave(&mut self) {
        self.depth = self.depth.saturating_sub(1);
    }

    /// Creates the error expression at the position.
    pub(crate) fn error_expression(&self, at: Position) -> ExpressionAst {
        ExpressionAst::Error(ErrorExpressionAst {
            span: Span::empty(at),
            nested: Vec::new(),
        })
    }

    /// Skips the rest of a statement after an error: tokens up to a line
    /// break or `;` outside groups, or up to a closing `}` or `)` of the
    /// enclosing group.
    pub(crate) fn recover_statement(&mut self) {
        let mut depth = 0usize;
        loop {
            let token = self.peek(Mode::Expression);
            match token.kind {
                TokenKind::EndOfInput => break,
                TokenKind::NewLine | TokenKind::Semi if depth == 0 => break,
                TokenKind::RCurly | TokenKind::RParen if depth == 0 => break,
                TokenKind::RCurly | TokenKind::RParen => depth -= 1,
                TokenKind::LCurly
                | TokenKind::LParen
                | TokenKind::AtCurly
                | TokenKind::AtParen
                | TokenKind::DollarParen => depth += 1,
                _ => {}
            }
            self.bump(Mode::Expression);
        }
    }

    /// Consumes the remaining tokens so that the token list covers the
    /// whole source.
    fn finish_tokens(&mut self) {
        loop {
            let token = self.tz.next_significant(Mode::Statement);
            let trivia = self.tz.take_trivia();
            self.tokens.extend(trivia);
            let done = token.kind == TokenKind::EndOfInput;
            self.tokens.push(token);
            if done {
                break;
            }
        }
    }

    /// Tokenizer and parser errors in source order, without repeats.
    fn collect_errors(&mut self) -> Vec<ParseError> {
        let mut all = self.tz.take_errors();
        all.append(&mut self.errors);
        all.sort_by_key(|error| error.span.start.offset);
        all.dedup_by(|a, b| a.id == b.id && a.span == b.span);
        all
    }
}

/// Parses PowerShell source text that does not come from a file.
#[must_use]
pub fn parse_input(source: &str) -> ParsedScript {
    parse_source(source, None)
}

/// Parses the text of the file at `path`; `source` is the content of the
/// file, read by the caller.
#[must_use]
pub fn parse_file(path: impl AsRef<Path>, source: &str) -> ParsedScript {
    parse_source(source, Some(path.as_ref().to_path_buf()))
}

/// Parses the source of a script.
fn parse_source(source: &str, file: Option<PathBuf>) -> ParsedScript {
    let mut parser = Parser::new(source, 0, source.len());
    if source.starts_with('\u{feff}') {
        parser.tz.set_offset('\u{feff}'.len_utf8());
    }
    let start = parser.tz.position_at(0);
    let mut block = parser.parse_script_block(true, TokenKind::EndOfInput);
    block.span = Span::new(start, parser.tz.position_at(source.len()));
    if let Some(end_block) = block.end_block.as_mut() {
        normalize_unnamed_span(end_block, block.span);
    }
    parser.finish_tokens();
    block.script_requirements = scan_requirements(&parser.tokens);
    let errors = parser.collect_errors();
    ParsedScript {
        source: Arc::from(source),
        file,
        ast: Arc::new(block),
        tokens: parser.tokens,
        errors,
    }
}

/// Normalises the span of an unnamed block to the whole script.
fn normalize_unnamed_span(block: &mut NamedBlockAst, whole: Span) {
    if block.unnamed && block.statements.is_empty() && block.traps.is_empty() {
        block.span = Span::empty(whole.end);
    }
}

/// Reads the `#requires` comments of a script.
fn scan_requirements(tokens: &[Token]) -> Option<ScriptRequirements> {
    let mut found = false;
    let mut requirements = ScriptRequirements::default();
    for token in tokens {
        if token.kind != TokenKind::Comment {
            continue;
        }
        let text = token.text.trim_start_matches('#').trim();
        let Some(rest) = strip_prefix_ignore_case(text, "requires") else {
            continue;
        };
        if token.span.start.column != 1 {
            continue;
        }
        found = true;
        read_requirement(rest, &mut requirements);
    }
    found.then_some(requirements)
}

/// Removes the prefix from the text, ignoring case.
fn strip_prefix_ignore_case<'t>(text: &'t str, prefix: &str) -> Option<&'t str> {
    let head = text.get(..prefix.len())?;
    if head.eq_ignore_ascii_case(prefix) {
        text.get(prefix.len()..)
    } else {
        None
    }
}

/// Reads a requirement comment into the requirements of the script.
fn read_requirement(text: &str, out: &mut ScriptRequirements) {
    let words: Vec<&str> = text.split_whitespace().collect();
    let mut i = 0usize;
    while let Some(word) = words.get(i).map(|word| word.to_ascii_lowercase()) {
        let value = words.get(i + 1).copied().unwrap_or("");
        match word.as_str() {
            "-version" => {
                out.required_version = Some(value.to_owned());
                i += 2;
            }
            "-psedition" => {
                out.required_ps_editions.push(value.to_owned());
                i += 2;
            }
            "-runasadministrator" => {
                out.is_elevation_required = true;
                i += 1;
            }
            "-modules" => {
                let mut list = String::new();
                i += 1;
                while let Some(item) = words.get(i).filter(|item| !item.starts_with('-')) {
                    list.push_str(item);
                    i += 1;
                }
                for item in list.split(',').filter(|item| !item.is_empty()) {
                    out.required_modules
                        .push(item.trim_matches(['\'', '"']).to_owned());
                }
            }
            "-assembly" => {
                out.required_assemblies.push(value.to_owned());
                i += 2;
            }
            _ => i += 1,
        }
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
