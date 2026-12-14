// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-shcompat::parser
// Responsibility:   Parser of POSIX sh and bash text into a syntax tree.
// Dependencies:     ast, command, cond, dialect, error, word
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Parser of POSIX sh and bash text into a syntax tree.
//!
//! The parser reads characters directly. It has no separate token stage,
//! because the shell grammar depends on the position of a word: reserved
//! words, assignments, aliases and here-document bodies change the reading of
//! the text that follows. [`Parser::next_line`] reads one line of commands at a
//! time, so that an interpreter can define an alias or a function before the
//! next line is read.

mod command;
mod cond;
mod heredoc;
mod word;

use std::collections::HashMap;

use crate::ast::{AndOr, AndOrOp, HereDoc, ListItem, Pipeline, Program, Word};
use crate::dialect::Dialect;
use crate::error::ParseError;

/// Deepest nesting of compound commands and substitutions that is accepted.
///
/// A command substitution counts twice, as a list and as a command, and
/// every level of it takes several frames of the recursive parser; the bound
/// keeps a hostile text inside the 2 MiB stack of a worker thread.
const MAX_DEPTH: usize = 128;

/// Reserved words that end a list and are not commands.
const LIST_ENDERS: [&str; 7] = ["then", "else", "elif", "fi", "do", "done", "esac"];

/// Characters that end a plain word.
const META: [char; 10] = [' ', '\t', '\n', ';', '&', '|', '(', ')', '<', '>'];

/// A reader of shell text.
#[derive(Debug)]
pub struct Parser {
    src: Vec<char>,
    pos: usize,
    line: u32,
    dialect: Dialect,
    pending: Vec<HereDoc>,
    aliases: HashMap<String, String>,
    alias_guard: Vec<(String, i64)>,
    heredoc_mode: bool,
    brace_quoted: usize,
    depth: usize,
    /// Warnings that the shell prints before it runs the commands read so far.
    warnings: Vec<String>,
    /// The line of each here-document in `pending`.
    pending_lines: Vec<u32>,
    /// Position after the alias whose value ended with a blank: the word that
    /// starts there is looked up as an alias as well.
    alias_blank_end: Option<usize>,
    /// The text that the last call of `next_line` read.
    last_text: String,
    /// Whether extended pattern groups such as `@(a|b)` are read in words
    /// outside `[[ ]]`; bash reads them only while `shopt extglob` is on.
    extglob: bool,
    /// Whether a word that starts with `#` begins a comment; an interactive
    /// shell with `shopt -u interactive_comments` reads it as an ordinary word.
    comments: bool,
    /// Whether more text may follow the text that the parser holds; then a
    /// here-document that the text ends, or a line that ends with a
    /// backslash, asks for more text instead of ending at the end of the text.
    streaming: bool,
    /// Set when `streaming` made the parser stop at the end of the text.
    need_more: bool,
}

/// Parses `source` completely.
///
/// # Errors
///
/// Returns the first syntax error with its line and column.
///
/// # Examples
///
/// ```
/// use nurt_shcompat::{parse, Dialect};
///
/// let program = parse("echo a; echo b\n", Dialect::Sh)?;
/// assert_eq!(program.items.len(), 2);
/// assert!(parse("if true; then", Dialect::Sh).is_err());
/// # Ok::<(), nurt_shcompat::ParseError>(())
/// ```
/// The example shows the use of `parse`.
pub fn parse(source: &str, dialect: Dialect) -> Result<Program, ParseError> {
    Parser::new(source, dialect).parse_program()
}

/// Parses `text` as the inside of double quotes, which is the form of the
/// prompt strings and of the text that an `eval`-free expansion needs.
///
/// # Errors
///
/// Returns the syntax error of an expansion in the text.
pub fn parse_quoted_text(text: &str, dialect: Dialect) -> Result<Word, ParseError> {
    Parser::new(text, dialect).sub_word(text)
}

impl Parser {
    /// Creates a parser for `source`.
    #[must_use]
    pub fn new(source: &str, dialect: Dialect) -> Self {
        Self {
            src: source.chars().collect(),
            pos: 0,
            line: 1,
            dialect,
            pending: Vec::new(),
            aliases: HashMap::new(),
            alias_guard: Vec::new(),
            heredoc_mode: false,
            brace_quoted: 0,
            depth: 0,
            warnings: Vec::new(),
            pending_lines: Vec::new(),
            alias_blank_end: None,
            last_text: String::new(),
            extglob: true,
            comments: true,
            streaming: false,
            need_more: false,
        }
    }

    /// Returns the text that the last call of [`Parser::next_line`] read, without
    /// the final line break; `set -v` prints it.
    #[must_use]
    pub fn last_text(&self) -> &str {
        &self.last_text
    }

    /// Sets the number of the line where the text starts; the default is 1.
    pub fn set_first_line(&mut self, line: u32) {
        self.line = line;
    }

    /// Takes the warnings that the parser collected, for example the one for a
    /// here-document that the end of the text ended.
    pub fn take_warnings(&mut self) -> Vec<String> {
        std::mem::take(&mut self.warnings)
    }

    /// Sets whether more text may follow the text that the parser holds.
    pub fn set_streaming(&mut self, on: bool) {
        self.streaming = on;
    }

    /// Appends text that follows the text that the parser holds.
    pub fn append(&mut self, text: &str) {
        self.src.extend(text.chars());
    }

    /// Returns the position that [`Parser::rewind`] goes back to.
    #[must_use]
    pub fn mark(&self) -> (usize, u32) {
        (self.pos, self.line)
    }

    /// Goes back to a position from [`Parser::mark`] and forgets the state of
    /// the command that was read after it.
    pub fn rewind(&mut self, mark: (usize, u32)) {
        self.pos = mark.0;
        self.line = mark.1;
        self.pending.clear();
        self.pending_lines.clear();
        self.alias_guard.clear();
        self.alias_blank_end = None;
        self.warnings.clear();
        self.need_more = false;
    }

    /// Sets whether extended pattern groups are read in the text that follows;
    /// the shell passes the state of `shopt extglob` before every line.
    pub fn set_extglob(&mut self, on: bool) {
        self.extglob = on;
    }

    /// Sets whether a word that starts with `#` begins a comment in the text
    /// that follows.
    pub fn set_comments(&mut self, on: bool) {
        self.comments = on;
    }

    /// Replaces the aliases that the parser expands at the position of a
    /// command name. An empty table turns alias expansion off.
    pub fn set_aliases(&mut self, aliases: HashMap<String, String>) {
        self.aliases = aliases;
    }

    /// Returns the line of the next character, counted from 1.
    #[must_use]
    pub const fn line(&self) -> u32 {
        self.line
    }

    /// Returns whether only blanks, comments and line breaks remain.
    pub fn at_end(&mut self) -> bool {
        self.skip_newlines();
        self.peek().is_none()
    }

    /// Reads the next line of commands.
    ///
    /// The result holds the items up to the line break that ends the line, or
    /// up to the end of the text. A compound command that spans several lines
    /// is read completely. `None` means that no command remains.
    ///
    /// # Errors
    ///
    /// Returns a syntax error. [`ParseError::incomplete`] is set when more text
    /// would complete the construct.
    pub fn next_line(&mut self) -> Result<Option<Vec<ListItem>>, ParseError> {
        self.depth = 0;
        self.brace_quoted = 0;
        if self.at_end() {
            return Ok(None);
        }
        let start = self.pos;
        let items = self.parse_items(&[], true)?;
        if self.streaming && (self.need_more || self.ends_with_continuation()) {
            self.need_more = false;
            return Err(self.eof_error());
        }
        // A closing token that stands on the line that was read last is an error of this
        // line; one at the start of the next line belongs to the next call.
        let at_line_start = self.pos == 0 || self.src.get(self.pos - 1) == Some(&'\n');
        if let Some(c) = self.peek()
            && (c == ')' || self.starts_with(";;") || self.starts_with(";&"))
            && (!at_line_start || items.is_empty())
        {
            return Err(self.token_err());
        }
        let end = self.pos.min(self.src.len());
        self.last_text = self
            .text_range(start.min(end), end)
            .trim_end_matches('\n')
            .to_owned();
        Ok(Some(items))
    }

    /// Returns whether the text ends with a backslash and a line break.
    fn ends_with_continuation(&self) -> bool {
        let mut chars = self.src.iter().rev();
        if chars.next() != Some(&'\n') {
            return false;
        }
        chars.take_while(|c| **c == '\\').count() % 2 == 1
    }

    /// Reads the remaining text as a program.
    ///
    /// # Errors
    ///
    /// Returns the first syntax error.
    pub fn parse_program(mut self) -> Result<Program, ParseError> {
        let items = self.parse_items(&[], false)?;
        if self.peek().is_some() {
            return Err(self.token_err());
        }
        Ok(Program { items })
    }

    /// Creates the parser for the text that inherits the dialect.
    pub(super) fn sub(&self, text: &str) -> Self {
        let mut sub = Self::new(text, self.dialect);
        sub.extglob = self.extglob;
        sub.depth = self.depth + 1;
        sub
    }

    /// Returns the current character without consuming it.
    pub(super) fn peek(&self) -> Option<char> {
        self.src.get(self.pos).copied()
    }

    /// Returns the character at the offset without consuming it.
    pub(super) fn peek_at(&self, offset: usize) -> Option<char> {
        self.src.get(self.pos + offset).copied()
    }

    /// Consumes and returns the current character.
    pub(super) fn bump(&mut self) -> Option<char> {
        let c = self.src.get(self.pos).copied()?;
        self.pos += 1;
        if c == '\n' {
            self.line += 1;
        }
        Some(c)
    }

    /// Moves the position to the target.
    pub(super) fn jump(&mut self, to: usize) {
        while self.pos < to && self.bump().is_some() {}
    }

    /// Returns whether the remaining input starts with the text.
    pub(super) fn starts_with(&self, text: &str) -> bool {
        text.chars()
            .enumerate()
            .all(|(offset, c)| self.peek_at(offset) == Some(c))
    }

    /// Returns the column of the current position.
    pub(super) fn column(&self) -> u32 {
        let mut start = self.pos;
        while start > 0 && self.src.get(start - 1) != Some(&'\n') {
            start -= 1;
        }
        u32::try_from(self.pos - start + 1).unwrap_or(u32::MAX)
    }

    /// Builds the error for the unexpected end of the input.
    pub(super) fn eof_error(&self) -> ParseError {
        // Bash counts the end of a text that lacks a final newline as the next line.
        let line = if self.src.last().is_some_and(|c| *c != '\n') {
            self.line + 1
        } else {
            self.line
        };
        ParseError::new(line, self.column(), "syntax error: unexpected end of file")
            .at_end_of_text()
    }

    /// The error for a quote or a bracket that the text ended before it was
    /// closed; `line` is the line where the construct started.
    pub(super) fn quote_error(&self, quote: char, line: u32) -> ParseError {
        ParseError::new(
            line,
            self.column(),
            format!("unexpected EOF while looking for matching `{quote}'"),
        )
        .at_end_of_text()
    }

    /// Returns the source characters from `start` up to `end` as text, or an empty text when the range is invalid.
    pub(super) fn text_range(&self, start: usize, end: usize) -> String {
        self.src
            .get(start..end)
            .unwrap_or_default()
            .iter()
            .collect()
    }

    /// Returns the text of the input line that holds the position.
    pub(super) fn line_text(&self) -> String {
        let mut start = self.pos.min(self.src.len());
        while start > 0 && self.src.get(start - 1) != Some(&'\n') {
            start -= 1;
        }
        self.src
            .get(start..)
            .unwrap_or_default()
            .iter()
            .take_while(|c| **c != '\n')
            .collect()
    }

    /// Builds the error with the message at the current position.
    pub(super) fn error(&self, message: &str) -> ParseError {
        let error = ParseError::new(self.line, self.column(), message);
        if message.starts_with("syntax error near") {
            error.with_context(self.line_text())
        } else {
            error
        }
    }

    /// Builds the error for the unexpected token.
    pub(super) fn token_err(&self) -> ParseError {
        match self.peek() {
            None => self.eof_error(),
            Some('\n') => self.error("syntax error near unexpected token `newline'"),
            Some(_) => self.error(&format!(
                "syntax error near unexpected token `{}'",
                self.token_text()
            )),
        }
    }

    /// Returns the text of the token at the current position.
    fn token_text(&self) -> String {
        const OPERATORS: [&str; 15] = [
            ";;&", ";;", ";&", "&&", "||", "|&", "<<<", "<<-", "<<", ">>", "&>>", "&>", ">&", "<&",
            "<>",
        ];
        for operator in OPERATORS {
            if self.starts_with(operator) {
                return operator.to_owned();
            }
        }
        if let Some(c) = self.peek()
            && matches!(c, ';' | '&' | '|' | '(' | ')' | '<' | '>')
        {
            return c.to_string();
        }
        let mut text = String::new();
        let mut i = self.pos;
        while let Some(&c) = self.src.get(i) {
            if META.contains(&c) {
                break;
            }
            text.push(c);
            i += 1;
        }
        text
    }

    /// Skips blanks, line continuations and a comment; stops at a line break.
    pub(super) fn skip_blanks(&mut self) {
        loop {
            match self.peek() {
                Some(' ' | '\t') => {
                    self.bump();
                }
                Some('\\') if self.peek_at(1) == Some('\n') => {
                    self.bump();
                    self.bump();
                }
                Some('#') if self.comments => {
                    while self.peek().is_some_and(|c| c != '\n') {
                        self.bump();
                    }
                }
                _ => break,
            }
        }
    }

    /// Skips blanks and line breaks; reads pending here-documents.
    pub(super) fn skip_newlines(&mut self) {
        loop {
            self.skip_blanks();
            if self.peek() == Some('\n') {
                self.consume_newline();
            } else {
                break;
            }
        }
    }

    /// Consumes the newline and reads the pending here documents.
    pub(super) fn consume_newline(&mut self) {
        self.bump();
        if !self.pending.is_empty() {
            self.read_heredoc_bodies();
        }
    }

    /// Returns the length in characters of the plain word at the position, or 0
    /// when the word has quotes or expansions.
    fn plain_word_len(&self) -> usize {
        let mut i = self.pos;
        while let Some(&c) = self.src.get(i) {
            if META.contains(&c) {
                break;
            }
            if matches!(c, '"' | '\'' | '\\' | '$' | '`') {
                return 0;
            }
            i += 1;
        }
        i - self.pos
    }

    /// Returns the plain word at the position without consuming it.
    pub(super) fn peek_word(&self) -> Option<String> {
        let len = self.plain_word_len();
        if len == 0 {
            return None;
        }
        let text = self.text_range(self.pos, self.pos + len);
        if (text == "!" || text == "{" || text == "[[")
            && self
                .peek_at(len)
                .is_some_and(|c| !matches!(c, ' ' | '\t' | '\n'))
        {
            return None;
        }
        Some(text)
    }

    /// Advances the position past the current plain word.
    pub(super) fn advance_word(&mut self) {
        let len = self.plain_word_len();
        self.jump(self.pos + len);
    }

    /// Returns whether the current word is one of the stop words.
    fn at_stop_word(&self, stops: &[&str]) -> bool {
        self.peek_word()
            .is_some_and(|word| stops.contains(&word.as_str()))
    }

    /// Returns whether the list ends at the current position.
    fn at_list_end(&self, stops: &[&str]) -> bool {
        self.peek() == Some(')')
            || self.starts_with(";;")
            || self.starts_with(";&")
            || self.at_stop_word(stops)
    }

    /// Reads items until the end of the list.
    ///
    /// The list ends at the end of the text, at `)`, at a `case` terminator or
    /// at one of the reserved words in `stops`. With `one_line` it also ends
    /// after the first line break that follows an item.
    pub(super) fn parse_items(
        &mut self,
        stops: &[&str],
        one_line: bool,
    ) -> Result<Vec<ListItem>, ParseError> {
        let mut items = Vec::new();
        loop {
            self.skip_blanks();
            if one_line {
                if self.peek() == Some('\n') {
                    self.consume_newline();
                    if items.is_empty() {
                        continue;
                    }
                    break;
                }
            } else {
                self.skip_newlines();
            }
            if self.peek().is_none() || self.at_list_end(stops) {
                break;
            }
            let line = self.line;
            let and_or = self.parse_and_or()?;
            self.skip_blanks();
            let mut background = false;
            let mut terminator = false;
            match self.peek() {
                Some(';') => {
                    if matches!(self.peek_at(1), Some(';' | '&')) {
                        terminator = true;
                    } else {
                        self.bump();
                    }
                }
                Some('&') => {
                    self.bump();
                    background = true;
                }
                Some('\n') => {
                    self.consume_newline();
                    if one_line {
                        items.push(ListItem {
                            and_or,
                            background,
                            line,
                        });
                        break;
                    }
                }
                None | Some(')') => {}
                Some(_) => {
                    if !self.at_stop_word(stops) {
                        return Err(self.token_err());
                    }
                }
            }
            items.push(ListItem {
                and_or,
                background,
                line,
            });
            if terminator {
                break;
            }
        }
        Ok(items)
    }

    /// Parses the and-or list.
    fn parse_and_or(&mut self) -> Result<AndOr, ParseError> {
        let first = self.parse_pipeline()?;
        let mut rest = Vec::new();
        loop {
            self.skip_blanks();
            let op = if self.starts_with("&&") {
                AndOrOp::And
            } else if self.starts_with("||") {
                AndOrOp::Or
            } else {
                break;
            };
            self.bump();
            self.bump();
            self.skip_newlines();
            let next = self.parse_pipeline()?;
            rest.push((op, next));
        }
        Ok(AndOr { first, rest })
    }

    /// Parses the pipeline.
    fn parse_pipeline(&mut self) -> Result<Pipeline, ParseError> {
        self.skip_blanks();
        let mut negated = false;
        let mut timed = false;
        let mut time_posix = false;
        loop {
            match self.peek_word().as_deref() {
                Some("!") => {
                    negated = !negated;
                    self.advance_word();
                    self.skip_blanks();
                }
                Some("time") if self.dialect == Dialect::Bash => {
                    timed = true;
                    self.advance_word();
                    self.skip_blanks();
                    if self.peek_word().as_deref() == Some("-p") {
                        time_posix = true;
                        self.advance_word();
                        self.skip_blanks();
                    }
                }
                _ => break,
            }
        }
        let mut commands = Vec::new();
        let mut stderr_pipes = Vec::new();
        if timed && matches!(self.peek(), None | Some('\n' | ';' | '&' | ')')) {
            return Ok(Pipeline {
                negated,
                timed,
                time_posix,
                commands: vec![crate::ast::Command::Simple(crate::ast::SimpleCommand {
                    line: self.line,
                    ..crate::ast::SimpleCommand::default()
                })],
                stderr_pipes,
            });
        }
        commands.push(self.parse_command()?);
        loop {
            self.skip_blanks();
            if self.peek() == Some('|') && self.peek_at(1) != Some('|') {
                self.bump();
                let mut with_stderr = false;
                if self.dialect == Dialect::Bash && self.peek() == Some('&') {
                    self.bump();
                    with_stderr = true;
                }
                self.skip_newlines();
                stderr_pipes.push(with_stderr);
                commands.push(self.parse_command()?);
            } else {
                break;
            }
        }
        Ok(Pipeline {
            negated,
            timed,
            time_posix,
            commands,
            stderr_pipes,
        })
    }

    /// Checks that the nesting depth does not exceed the limit.
    pub(super) fn check_depth(&self) -> Result<(), ParseError> {
        if self.depth > MAX_DEPTH {
            Err(self.error("maximum nesting depth exceeded"))
        } else {
            Ok(())
        }
    }

    /// Returns whether the word ends the list.
    pub(super) fn is_list_ender(word: &str) -> bool {
        LIST_ENDERS.contains(&word)
    }
}

#[cfg(test)]
mod tests {
    use super::parse;
    use crate::ast::{Command, Compound};
    use crate::dialect::Dialect;

    /// Returns the number of the items of the program for the tests.
    fn items(text: &str) -> usize {
        parse(text, Dialect::Bash)
            .map(|p| p.items.len())
            .unwrap_or(usize::MAX)
    }

    /// Covers the case: counts list items.
    #[test]
    fn counts_list_items() {
        assert_eq!(items("a; b; c"), 3);
        assert_eq!(items("a && b || c\nd &\n"), 2);
        assert_eq!(items("# comment only\n\n"), 0);
    }

    /// Covers the case: reads pipelines and negation.
    #[test]
    fn reads_pipelines_and_negation() {
        let program = parse("! a | b |& c", Dialect::Bash).unwrap();
        let pipeline = &program.items[0].and_or.first;
        assert!(pipeline.negated);
        assert_eq!(pipeline.commands.len(), 3);
        assert_eq!(pipeline.stderr_pipes, [false, true]);
    }

    /// Covers the case: reads compound commands.
    #[test]
    fn reads_compound_commands() {
        let program = parse("if a; then b; elif c; then d; else e; fi", Dialect::Sh).unwrap();
        match &program.items[0].and_or.first.commands[0] {
            Command::Compound(compound) => match &compound.kind {
                Compound::If(clause) => {
                    assert_eq!(clause.branches.len(), 2);
                    assert!(clause.else_body.is_some());
                }
                other => panic!("unexpected {other:?}"),
            },
            other => panic!("unexpected {other:?}"),
        }
    }

    /// Covers the case: reports syntax errors like bash.
    #[test]
    fn reports_syntax_errors_like_bash() {
        let error = parse("echo a\nfi\n", Dialect::Sh).unwrap_err();
        assert_eq!(error.line, 2);
        assert_eq!(error.message, "syntax error near unexpected token `fi'");
        let error = parse("if true; then\n", Dialect::Sh).unwrap_err();
        assert!(error.incomplete);
        let error = parse("echo )", Dialect::Sh).unwrap_err();
        assert_eq!(error.message, "syntax error near unexpected token `)'");
    }

    /// Covers the case: reads one line at a time.
    #[test]
    fn reads_one_line_at_a_time() {
        let mut parser = super::Parser::new("a; b\nc\n", Dialect::Sh);
        assert_eq!(parser.next_line().unwrap().map(|v| v.len()), Some(2));
        assert_eq!(parser.next_line().unwrap().map(|v| v.len()), Some(1));
        assert_eq!(parser.next_line().unwrap(), None);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
