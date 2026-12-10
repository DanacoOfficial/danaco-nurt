// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-shcompat::parser::word
// Responsibility:   Parsing of words, quoting and expansions.
// Dependencies:     ast, parser
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Parsing of words, quoting and expansions.

use super::Parser;
use crate::ast::{List, ParamExp, ParamOp, ReplaceAnchor, Subscript, Word, WordPart};
use crate::dialect::Dialect;
use crate::error::ParseError;

/// Where the reading of a word stops.
#[derive(Debug, Clone)]
pub(super) enum Stop {
    /// A word of a command: blanks and the operator characters end it.
    Meta,
    /// A word inside `[[ ]]`.
    Cond,
    /// The regular expression after `=~`: only a blank outside parentheses
    /// ends it.
    Regex,
    /// Any of the characters, when they are not quoted.
    Chars(Vec<char>),
    /// The end of the text.
    End,
}

/// Moves the pending literal text to the parts of the word.
fn flush(parts: &mut Vec<WordPart>, literal: &mut String) {
    if !literal.is_empty() {
        parts.push(WordPart::Literal(std::mem::take(literal)));
    }
}

impl Parser {
    /// Parses the word.
    pub(super) fn parse_word(&mut self) -> Result<Word, ParseError> {
        let start = self.pos;
        let parts = self.parse_parts(&Stop::Meta, false, false)?;
        Ok(Word::new(parts).with_raw(self.raw_text(start)))
    }

    /// Returns the text from `start` to the position, without the line
    /// continuations that it holds.
    pub(super) fn raw_text(&self, start: usize) -> String {
        let end = self.pos.min(self.src.len());
        let text = self.text_range(start.min(end), end);
        text.replace("\\\n", "")
    }

    /// Parses `text` as the inside of double quotes: the form of an
    /// arithmetic expression or of a subscript.
    pub(super) fn sub_word(&self, text: &str) -> Result<Word, ParseError> {
        let mut sub = self.sub(text);
        let parts = sub.parse_parts(&Stop::End, true, false)?;
        Ok(Word::new(parts).with_raw(text))
    }

    /// Parses the text of an array subscript: quotes in it are removed and the
    /// expansions run, but the text is not inside double quotes.
    pub(super) fn subscript_word(&self, text: &str) -> Result<Word, ParseError> {
        let mut sub = self.sub(text);
        let parts = sub.parse_parts(&Stop::End, false, false)?;
        Ok(Word::new(parts).with_raw(text))
    }

    /// Returns whether the extended glob group opens at the position.
    fn extglob_open(&self, literal: &str, stop: &Stop) -> bool {
        self.dialect == Dialect::Bash
            && (self.extglob || matches!(stop, Stop::Cond))
            && literal
                .chars()
                .last()
                .is_some_and(|c| matches!(c, '?' | '*' | '+' | '@' | '!'))
    }

    /// Returns whether the character stops the word.
    fn is_stop(
        &self,
        stop: &Stop,
        c: char,
        literal: &str,
        at_start: bool,
        depth: &mut usize,
    ) -> bool {
        match stop {
            Stop::End => false,
            Stop::Chars(set) => set.contains(&c),
            Stop::Meta | Stop::Cond => match c {
                ' ' | '\t' | '\n' | ';' | '&' | '|' | ')' => true,
                '(' => !self.extglob_open(literal, stop),
                '<' | '>' => {
                    !(at_start
                        && literal.is_empty()
                        && self.dialect == Dialect::Bash
                        && self.peek_at(1) == Some('('))
                }
                _ => false,
            },
            Stop::Regex => match c {
                ' ' | '\t' | '\n' => *depth == 0,
                '(' => {
                    *depth += 1;
                    false
                }
                ')' => {
                    if *depth == 0 {
                        true
                    } else {
                        *depth -= 1;
                        false
                    }
                }
                _ => false,
            },
        }
    }

    /// Reads the parts of a word up to the end given by `stop`.
    ///
    /// `quoted` is true inside double quotes, where single quotes are ordinary
    /// characters. `assignment` allows a tilde after a colon.
    pub(super) fn parse_parts(
        &mut self,
        stop: &Stop,
        quoted: bool,
        assignment: bool,
    ) -> Result<Vec<WordPart>, ParseError> {
        let mut parts: Vec<WordPart> = Vec::new();
        let mut literal = String::new();
        let mut depth = 0_usize;
        // A word of the form `name=value` gets tildes expanded after `=` and
        // after colons, also as an argument of a command.
        let mut looks_like_assignment = false;
        while let Some(c) = self.peek() {
            if self.is_stop(stop, c, &literal, parts.is_empty(), &mut depth) {
                break;
            }
            match c {
                '\\' => self.parse_backslash(quoted, &mut parts, &mut literal),
                '\'' if !quoted => {
                    flush(&mut parts, &mut literal);
                    self.bump();
                    let text = self.read_single_quoted()?;
                    parts.push(WordPart::SingleQuoted(text));
                }
                '"' => {
                    if self.heredoc_mode {
                        literal.push('"');
                        self.bump();
                    } else {
                        flush(&mut parts, &mut literal);
                        let part = self.parse_double_quoted()?;
                        parts.push(part);
                    }
                }
                '$' => self.parse_dollar(quoted, &mut parts, &mut literal)?,
                '`' => {
                    flush(&mut parts, &mut literal);
                    let list = self.parse_backquote(quoted)?;
                    parts.push(WordPart::CommandSub(list));
                }
                '~' if !quoted
                    && ((parts.is_empty() && literal.is_empty())
                        || (assignment && literal.ends_with(':'))
                        || (looks_like_assignment
                            && ((parts.is_empty() && literal.ends_with('='))
                                || literal.ends_with(':')))) =>
                {
                    if let Some(prefix) = self.try_tilde(assignment || looks_like_assignment) {
                        flush(&mut parts, &mut literal);
                        parts.push(WordPart::Tilde(prefix));
                    } else {
                        literal.push('~');
                        self.bump();
                    }
                }
                '(' if !quoted
                    && !matches!(stop, Stop::Regex)
                    && self.extglob_open(&literal, stop) =>
                {
                    self.parse_extglob_group(&mut parts, &mut literal)?;
                }
                '<' | '>'
                    if !quoted
                        && matches!(stop, Stop::Meta | Stop::Cond)
                        && self.dialect == Dialect::Bash
                        && self.peek_at(1) == Some('(')
                        && parts.is_empty()
                        && literal.is_empty() =>
                {
                    self.bump();
                    self.bump();
                    let list = self.parse_nested_list()?;
                    parts.push(WordPart::ProcessSub {
                        output: c == '>',
                        list,
                    });
                }
                _ => {
                    if c == '='
                        && parts.is_empty()
                        && matches!(stop, Stop::Meta)
                        && self.dialect == Dialect::Bash
                        && super::command::is_name(&literal)
                    {
                        looks_like_assignment = true;
                    }
                    literal.push(c);
                    self.bump();
                }
            }
        }
        flush(&mut parts, &mut literal);
        Ok(parts)
    }

    /// Parses the escape that starts with a backslash.
    fn parse_backslash(&mut self, quoted: bool, parts: &mut Vec<WordPart>, literal: &mut String) {
        self.bump();
        match self.peek() {
            None => literal.push('\\'),
            Some('\n') => {
                self.bump();
            }
            Some(next) => {
                if quoted {
                    let escapable = matches!(next, '$' | '`' | '\\')
                        || (next == '"' && !self.heredoc_mode)
                        || (self.brace_quoted > 0 && matches!(next, '}' | '/'));
                    if escapable {
                        literal.push(next);
                        self.bump();
                    } else {
                        literal.push('\\');
                    }
                } else {
                    flush(parts, literal);
                    parts.push(WordPart::Escaped(next.to_string()));
                    self.bump();
                }
            }
        }
    }

    /// Reads the single quoted text.
    fn read_single_quoted(&mut self) -> Result<String, ParseError> {
        let mut text = String::new();
        let start_line = self.line;
        loop {
            match self.bump() {
                None => return Err(self.quote_error('\'', start_line)),
                Some('\'') => return Ok(text),
                Some(c) => text.push(c),
            }
        }
    }

    /// Parses the double quoted part of the word.
    fn parse_double_quoted(&mut self) -> Result<WordPart, ParseError> {
        let start_line = self.line;
        self.bump();
        let parts = self.parse_parts(&Stop::Chars(vec!['"']), true, false)?;
        if self.peek() != Some('"') {
            return Err(self.quote_error('"', start_line));
        }
        self.bump();
        Ok(WordPart::DoubleQuoted(parts))
    }

    /// Tries to parse the tilde prefix.
    fn try_tilde(&mut self, assignment: bool) -> Option<String> {
        let mut i = self.pos + 1;
        let mut prefix = String::new();
        while let Some(&c) = self.src.get(i) {
            if c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | '+') {
                prefix.push(c);
                i += 1;
            } else {
                break;
            }
        }
        let accepted = match self.src.get(i) {
            None => true,
            Some(&c) => {
                c == '/'
                    || (assignment && c == ':')
                    || matches!(
                        c,
                        ' ' | '\t' | '\n' | ';' | '&' | '|' | ')' | '(' | '<' | '>' | '}'
                    )
            }
        };
        if !accepted {
            return None;
        }
        self.jump(i);
        Some(prefix)
    }

    /// Parses the extended glob group.
    fn parse_extglob_group(
        &mut self,
        parts: &mut Vec<WordPart>,
        literal: &mut String,
    ) -> Result<(), ParseError> {
        literal.push('(');
        self.bump();
        flush(parts, literal);
        loop {
            let inner = self.parse_parts(&Stop::Chars(vec!['|', ')']), false, false)?;
            parts.extend(inner);
            match self.peek() {
                Some('|') => {
                    self.bump();
                    parts.push(WordPart::Literal("|".to_owned()));
                }
                Some(')') => {
                    self.bump();
                    parts.push(WordPart::Literal(")".to_owned()));
                    return Ok(());
                }
                _ => return Err(self.eof_error()),
            }
        }
    }

    /// Parses the nested list of a substitution.
    pub(super) fn parse_nested_list(&mut self) -> Result<List, ParseError> {
        // The commands inside `$( )` are read as commands, also when the
        // substitution stands in the text of a here-document.
        let saved = std::mem::replace(&mut self.heredoc_mode, false);
        let result = self.parse_nested_list_inner();
        self.heredoc_mode = saved;
        result
    }

    /// Parses the nested list and tracks the nesting depth.
    fn parse_nested_list_inner(&mut self) -> Result<List, ParseError> {
        self.depth += 1;
        self.check_depth()?;
        let items = self.parse_items(&[], false)?;
        self.skip_newlines();
        if self.peek().is_none() {
            return Err(self.quote_error(')', self.line));
        }
        if self.peek() != Some(')') {
            return Err(self.token_err());
        }
        self.bump();
        self.depth -= 1;
        Ok(List { items })
    }

    /// Parses the command substitution in backquotes.
    fn parse_backquote(&mut self, quoted: bool) -> Result<List, ParseError> {
        let start_line = self.line;
        self.bump();
        let mut raw = String::new();
        loop {
            match self.bump() {
                None => return Err(self.quote_error('`', start_line)),
                Some('`') => break,
                Some('\\') => match self.peek() {
                    Some(next) if matches!(next, '`' | '\\' | '$') || (next == '"' && quoted) => {
                        raw.push(next);
                        self.bump();
                    }
                    _ => raw.push('\\'),
                },
                Some(c) => raw.push(c),
            }
        }
        let mut sub = self.sub(&raw);
        let items = sub.parse_items(&[], false)?;
        if sub.peek().is_some() {
            return Err(sub.token_err());
        }
        Ok(List { items })
    }

    /// Returns the index of the first `)` of the `))` that closes an
    /// arithmetic expression whose text starts at `start`.
    pub(super) fn scan_double_paren(&self, start: usize) -> Option<usize> {
        let mut i = start;
        let mut depth = 0_usize;
        while let Some(&c) = self.src.get(i) {
            match c {
                '\\' => i += 1,
                '\'' => {
                    i += 1;
                    while let Some(&d) = self.src.get(i) {
                        if d == '\'' {
                            break;
                        }
                        i += 1;
                    }
                }
                '"' => {
                    i += 1;
                    while let Some(&d) = self.src.get(i) {
                        if d == '\\' {
                            i += 1;
                        } else if d == '"' {
                            break;
                        }
                        i += 1;
                    }
                }
                '(' => depth += 1,
                ')' => {
                    if depth == 0 {
                        return (self.src.get(i + 1) == Some(&')')).then_some(i);
                    }
                    depth -= 1;
                }
                _ => {}
            }
            i += 1;
        }
        None
    }

    /// Parses the expansion that starts with a dollar sign.
    fn parse_dollar(
        &mut self,
        quoted: bool,
        parts: &mut Vec<WordPart>,
        literal: &mut String,
    ) -> Result<(), ParseError> {
        let bash = self.dialect == Dialect::Bash;
        match self.peek_at(1) {
            Some('(') => {
                flush(parts, literal);
                if self.peek_at(2) == Some('(')
                    && let Some(end) = self.scan_double_paren(self.pos + 3)
                {
                    let text = self.text_range(self.pos + 3, end);
                    self.jump(end + 2);
                    let expression = self.sub_word(&text)?;
                    parts.push(WordPart::Arith(expression));
                    return Ok(());
                }
                let start_line = self.line;
                let arithmetic_like = self.peek_at(2) == Some('(');
                self.bump();
                self.bump();
                match self.parse_nested_list() {
                    Ok(list) => parts.push(WordPart::CommandSub(list)),
                    Err(error) if arithmetic_like && error.incomplete => {
                        return Err(self.quote_error(')', start_line));
                    }
                    Err(mut error)
                        if error
                            .message
                            .starts_with("syntax error near unexpected token")
                            && !error.message.contains("while looking for matching") =>
                    {
                        error.message.push_str(" while looking for matching `)'");
                        return Err(error);
                    }
                    Err(error) => return Err(error),
                }
            }
            Some('{') => {
                flush(parts, literal);
                let (start, start_line) = (self.pos, self.line);
                let (saved_depth, saved_quoted) = (self.depth, self.brace_quoted);
                self.bump();
                self.bump();
                match self.parse_param_brace(quoted) {
                    Ok(expansion) => parts.push(WordPart::Param(Box::new(expansion))),
                    Err(error) if error.message == "bad substitution" => {
                        // Bash reports a bad substitution when it expands the
                        // word, so the text is kept for that moment.
                        let Some(end) = self.scan_brace_end(start + 2) else {
                            return Err(self.quote_error('}', start_line));
                        };
                        let text = self.text_range(start, end + 1);
                        self.pos = start;
                        self.line = start_line;
                        self.jump(end + 1);
                        self.depth = saved_depth;
                        self.brace_quoted = saved_quoted;
                        parts.push(WordPart::BadSubstitution(text));
                    }
                    Err(error) => return Err(error),
                }
            }
            Some('[') if bash => {
                // The deprecated form `$[expression]` of arithmetic expansion.
                let mut depth = 0_usize;
                let mut end = None;
                let mut i = self.pos + 2;
                while let Some(&d) = self.src.get(i) {
                    match d {
                        '[' => depth += 1,
                        ']' if depth == 0 => {
                            end = Some(i);
                            break;
                        }
                        ']' => depth -= 1,
                        _ => {}
                    }
                    i += 1;
                }
                match end {
                    Some(end) => {
                        flush(parts, literal);
                        let text = self.text_range(self.pos + 2, end);
                        self.jump(end + 1);
                        let expression = self.sub_word(&text)?;
                        parts.push(WordPart::Arith(expression));
                    }
                    None => {
                        literal.push('$');
                        self.bump();
                    }
                }
            }
            // Inside the operand of `${...}` in double quotes `$'...'` still
            // works, as `extquote` says.
            Some('\'') if (!quoted || self.brace_quoted > 0) && bash => {
                flush(parts, literal);
                self.bump();
                self.bump();
                let text = self.read_ansi_c()?;
                parts.push(WordPart::AnsiC(text));
            }
            Some('"') if !quoted && bash => {
                flush(parts, literal);
                self.bump();
                let part = self.parse_double_quoted()?;
                parts.push(part);
            }
            Some(c) if c.is_ascii_alphabetic() || c == '_' => {
                flush(parts, literal);
                self.bump();
                let mut name = String::new();
                while let Some(d) = self.peek() {
                    if d.is_ascii_alphanumeric() || d == '_' {
                        name.push(d);
                        self.bump();
                    } else {
                        break;
                    }
                }
                parts.push(simple_param(name));
            }
            Some(c)
                if c.is_ascii_digit() || matches!(c, '@' | '*' | '#' | '?' | '-' | '$' | '!') =>
            {
                flush(parts, literal);
                self.bump();
                self.bump();
                parts.push(simple_param(c.to_string()));
            }
            _ => {
                literal.push('$');
                self.bump();
            }
        }
        Ok(())
    }

    /// Returns the index of the `}` that closes the expansion whose body
    /// starts at `start`, skipping quotes, escapes and nested expansions.
    fn scan_brace_end(&self, start: usize) -> Option<usize> {
        let mut depth = 1_usize;
        let mut i = start;
        while let Some(&c) = self.src.get(i) {
            match c {
                '\\' => i += 1,
                '\'' => {
                    i += 1;
                    while self.src.get(i).is_some_and(|d| *d != '\'') {
                        i += 1;
                    }
                }
                '"' => {
                    i += 1;
                    while let Some(&d) = self.src.get(i) {
                        if d == '\\' {
                            i += 1;
                        } else if d == '"' {
                            break;
                        }
                        i += 1;
                    }
                }
                '$' if self.src.get(i + 1) == Some(&'{') => {
                    depth += 1;
                    i += 1;
                }
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        return Some(i);
                    }
                }
                _ => {}
            }
            i += 1;
        }
        None
    }

    /// Builds the error for the bad substitution.
    fn bad_substitution(&self) -> ParseError {
        if self.peek().is_none() {
            self.eof_error()
        } else {
            self.error("bad substitution")
        }
    }

    /// Reads the name of the parameter.
    fn read_param_name(&mut self) -> Result<String, ParseError> {
        let mut name = String::new();
        match self.peek() {
            Some(c) if c.is_ascii_digit() => {
                while let Some(d) = self.peek() {
                    if d.is_ascii_digit() {
                        name.push(d);
                        self.bump();
                    } else {
                        break;
                    }
                }
            }
            Some(c) if c.is_ascii_alphabetic() || c == '_' => {
                while let Some(d) = self.peek() {
                    if d.is_ascii_alphanumeric() || d == '_' {
                        name.push(d);
                        self.bump();
                    } else {
                        break;
                    }
                }
            }
            Some(c) if matches!(c, '@' | '*' | '#' | '?' | '-' | '$' | '!') => {
                name.push(c);
                self.bump();
            }
            _ => return Err(self.bad_substitution()),
        }
        Ok(name)
    }

    #[allow(
        clippy::cognitive_complexity,
        reason = "the function handles the cases of the syntax or of the command one after another"
    )]
    /// Parses the parameter expansion in braces.
    fn parse_param_brace(&mut self, quoted: bool) -> Result<ParamExp, ParseError> {
        let mut length = false;
        let mut indirect = false;
        if let (Some(first), Some(second)) = (self.peek(), self.peek_at(1)) {
            let name_char = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '@' | '*');
            // `${#-}` and `${#?}` give the length of a special parameter; with a
            // word after it the `#` names the parameter `$#` instead.
            let special_length = matches!(second, '-' | '?' | '$' | '!' | '#')
                && self.peek_at(2) == Some('}')
                && self.dialect == Dialect::Bash;
            if first == '#' && second != '}' && (name_char(second) || special_length) {
                length = true;
                self.bump();
            } else if first == '!'
                && second != '}'
                && (name_char(second) || second == '#')
                && self.dialect == Dialect::Bash
            {
                indirect = true;
                self.bump();
            }
        }
        let name = self.read_param_name()?;
        let mut subscript = None;
        if self.dialect == Dialect::Bash && self.peek() == Some('[') {
            self.bump();
            let parts = self.parse_parts(&Stop::Chars(vec![']']), false, false)?;
            if self.peek() != Some(']') {
                return Err(self.bad_substitution());
            }
            self.bump();
            let special = match parts.as_slice() {
                [WordPart::Literal(text)] if text == "@" => Some(Subscript::At),
                [WordPart::Literal(text)] if text == "*" => Some(Subscript::Star),
                _ => None,
            };
            subscript = Some(special.unwrap_or_else(|| Subscript::Index(Word::new(parts))));
        }
        let op = if length {
            ParamOp::Length
        } else if indirect
            && self.peek() == Some('}')
            && matches!(subscript, Some(Subscript::At | Subscript::Star))
        {
            ParamOp::Keys {
                at: matches!(subscript, Some(Subscript::At)),
            }
        } else if indirect
            && subscript.is_none()
            && matches!(self.peek(), Some('*' | '@'))
            && self.peek_at(1) == Some('}')
        {
            let at = self.peek() == Some('@');
            self.bump();
            ParamOp::NamesWithPrefix { at }
        } else {
            if quoted {
                self.brace_quoted += 1;
            }
            let op = self.parse_param_operator(quoted);
            if quoted {
                self.brace_quoted -= 1;
            }
            op?
        };
        if self.peek() != Some('}') {
            return Err(self.bad_substitution());
        }
        self.bump();
        let indirect =
            indirect && !matches!(op, ParamOp::Keys { .. } | ParamOp::NamesWithPrefix { .. });
        Ok(ParamExp {
            name,
            subscript,
            indirect,
            braced: true,
            op,
        })
    }

    /// Parses the word inside the braces.
    fn parse_brace_word(&mut self, quoted: bool) -> Result<Word, ParseError> {
        let parts = self.parse_parts(&Stop::Chars(vec!['}']), quoted, false)?;
        Ok(Word::new(parts))
    }

    /// Parses the operator of the parameter expansion.
    fn parse_param_operator(&mut self, quoted: bool) -> Result<ParamOp, ParseError> {
        let Some(c) = self.peek() else {
            return Err(self.eof_error());
        };
        match c {
            '}' => Ok(ParamOp::Value),
            ':' => match self.peek_at(1) {
                Some(op @ ('-' | '=' | '?' | '+')) => {
                    self.bump();
                    self.bump();
                    let word = self.parse_brace_word(quoted)?;
                    Ok(conditional_operator(op, true, word))
                }
                _ => {
                    self.bump();
                    if self.peek() == Some('}') {
                        return Err(self.bad_substitution());
                    }
                    let offset =
                        Word::new(self.parse_parts(&Stop::Chars(vec![':', '}']), true, false)?);
                    let length = if self.peek() == Some(':') {
                        self.bump();
                        Some(Word::new(self.parse_parts(
                            &Stop::Chars(vec!['}']),
                            true,
                            false,
                        )?))
                    } else {
                        None
                    };
                    Ok(ParamOp::Substring { offset, length })
                }
            },
            '-' | '=' | '?' | '+' => {
                self.bump();
                let word = self.parse_brace_word(quoted)?;
                Ok(conditional_operator(c, false, word))
            }
            '#' | '%' => {
                self.bump();
                let longest = self.peek() == Some(c);
                if longest {
                    self.bump();
                }
                let pattern = self.parse_brace_word(quoted)?;
                Ok(if c == '#' {
                    ParamOp::TrimPrefix { longest, pattern }
                } else {
                    ParamOp::TrimSuffix { longest, pattern }
                })
            }
            '/' => {
                self.bump();
                let mut all = false;
                let mut anchor = ReplaceAnchor::None;
                match self.peek() {
                    Some('/') => {
                        all = true;
                        self.bump();
                    }
                    Some('#') => {
                        anchor = ReplaceAnchor::Start;
                        self.bump();
                    }
                    Some('%') => {
                        anchor = ReplaceAnchor::End;
                        self.bump();
                    }
                    _ => {}
                }
                // Inside double quotes the pattern and the replacement still
                // lose their backslashes and quotes, as in unquoted text.
                let _ = quoted;
                let pattern =
                    Word::new(self.parse_parts(&Stop::Chars(vec!['/', '}']), false, false)?);
                let replacement = if self.peek() == Some('/') {
                    self.bump();
                    Some(Word::new(self.parse_parts(
                        &Stop::Chars(vec!['}']),
                        false,
                        false,
                    )?))
                } else {
                    None
                };
                Ok(ParamOp::Replace {
                    all,
                    anchor,
                    pattern,
                    replacement,
                })
            }
            '^' | ',' | '~' => {
                self.bump();
                let all = self.peek() == Some(c);
                if all {
                    self.bump();
                }
                let pattern = if self.peek() == Some('}') {
                    None
                } else {
                    Some(self.parse_brace_word(quoted)?)
                };
                if c == '~' {
                    return Ok(ParamOp::ToggleCase { all, pattern });
                }
                Ok(ParamOp::CaseChange {
                    upper: c == '^',
                    all,
                    pattern,
                })
            }
            '@' => {
                self.bump();
                let Some(kind) = self.bump() else {
                    return Err(self.eof_error());
                };
                Ok(ParamOp::Transform(kind))
            }
            _ => Err(self.bad_substitution()),
        }
    }

    /// Reads the text of `$'...'` after the opening quote and decodes its escapes.
    fn read_ansi_c(&mut self) -> Result<String, ParseError> {
        let start_line = self.line;
        match crate::ansic::decode(&self.src, self.pos, true) {
            Some((text, end)) => {
                self.jump(end);
                Ok(text)
            }
            None => Err(self.quote_error('\'', start_line)),
        }
    }
}

/// Builds the part of the word for the simple parameter.
fn simple_param(name: String) -> WordPart {
    WordPart::Param(Box::new(ParamExp {
        name,
        subscript: None,
        indirect: false,
        braced: false,
        op: ParamOp::Value,
    }))
}

/// Builds the conditional operator of the parameter expansion.
fn conditional_operator(op: char, colon: bool, word: Word) -> ParamOp {
    match op {
        '-' => ParamOp::Default { colon, word },
        '=' => ParamOp::Assign { colon, word },
        '?' => ParamOp::Error { colon, word },
        _ => ParamOp::Alternative { colon, word },
    }
}

#[cfg(test)]
mod tests {
    use crate::ast::{Command, ParamOp, Subscript, Word, WordPart};
    use crate::dialect::Dialect;
    use crate::parser::parse;

    /// Parses the text and returns its words for the tests.
    fn words(text: &str) -> Vec<Word> {
        let program = parse(text, Dialect::Bash).unwrap();
        match &program.items[0].and_or.first.commands[0] {
            Command::Simple(simple) => simple.words.clone(),
            other => panic!("unexpected {other:?}"),
        }
    }

    /// Covers the case: reads quotes and escapes.
    #[test]
    fn reads_quotes_and_escapes() {
        let w = words("echo 'a b' \"c $d\" e\\ f $'x\\ty'");
        assert_eq!(w[1].static_text().as_deref(), Some("a b"));
        assert!(matches!(w[2].parts[0], WordPart::DoubleQuoted(_)));
        assert_eq!(w[3].static_text().as_deref(), Some("e f"));
        assert_eq!(w[4].static_text().as_deref(), Some("x\ty"));
    }

    #[test]
    #[allow(
        clippy::cognitive_complexity,
        reason = "the function handles the cases of the syntax or of the command one after another"
    )]
    /// Covers the case: the parser reads the parameter forms.
    fn reads_parameter_forms() {
        let w = words("echo ${a:-b} ${#a} ${a[@]} ${a[1]} ${!a} ${a//x/y} ${a:1:2} ${a^^} ${a@Q}");
        let op = |index: usize| match &w[index].parts[0] {
            WordPart::Param(p) => p.clone(),
            other => panic!("unexpected {other:?}"),
        };
        assert!(matches!(op(1).op, ParamOp::Default { colon: true, .. }));
        assert!(matches!(op(2).op, ParamOp::Length));
        assert_eq!(op(3).subscript, Some(Subscript::At));
        assert!(matches!(op(4).subscript, Some(Subscript::Index(_))));
        assert!(op(5).indirect);
        assert!(matches!(op(6).op, ParamOp::Replace { all: true, .. }));
        assert!(matches!(op(7).op, ParamOp::Substring { .. }));
        assert!(matches!(
            op(8).op,
            ParamOp::CaseChange {
                upper: true,
                all: true,
                ..
            }
        ));
        assert!(matches!(op(9).op, ParamOp::Transform('Q')));
    }

    /// Covers the case: reads substitutions.
    #[test]
    fn reads_substitutions() {
        let w = words("echo $(date) `uname` $((1 + 2)) <(ls) ~/x ~root");
        assert!(matches!(w[1].parts[0], WordPart::CommandSub(_)));
        assert!(matches!(w[2].parts[0], WordPart::CommandSub(_)));
        assert!(matches!(w[3].parts[0], WordPart::Arith(_)));
        assert!(matches!(
            w[4].parts[0],
            WordPart::ProcessSub { output: false, .. }
        ));
        assert!(matches!(w[5].parts[0], WordPart::Tilde(ref t) if t.is_empty()));
        assert!(matches!(w[6].parts[0], WordPart::Tilde(ref t) if t == "root"));
    }

    /// Covers the case: reads extglob groups.
    #[test]
    fn reads_extglob_groups() {
        let w = words("echo @(a|b)* !(x)");
        assert_eq!(w[1].static_text().as_deref(), Some("@(a|b)*"));
        assert_eq!(w[2].static_text().as_deref(), Some("!(x)"));
    }

    /// Covers the case: nested substitution depth is limited.
    #[test]
    fn nested_substitution_depth_is_limited() {
        let deep = format!("{}echo{}", "$(".repeat(400), ")".repeat(400));
        assert!(parse(&deep, Dialect::Bash).is_err());
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
