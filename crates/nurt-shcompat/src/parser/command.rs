// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-shcompat::parser::command
// Responsibility:   Parsing of simple and compound commands, assignments and redirections.
// Dependencies:     ast, parser, parser::word
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Parsing of simple and compound commands, assignments and redirections.

use std::cell::RefCell;
use std::rc::Rc;

use super::word::Stop;
use super::{META, Parser};
use crate::ast::{
    ArrayElement, AssignValue, Assignment, CaseClause, CaseEnd, Command, Compound, CompoundCommand,
    FunctionDef, HereDoc, IfClause, List, RedirFd, RedirKind, Redirect, SimpleCommand, Word,
    WordPart,
};
use crate::dialect::Dialect;
use crate::error::ParseError;

/// Names of the builtins whose arguments may be compound array assignments.
const DECLARATION_BUILTINS: [&str; 5] = ["declare", "typeset", "local", "export", "readonly"];

/// Operators of redirections, longest first.
const REDIRECT_OPERATORS: [(&str, RedirOp); 12] = [
    ("<<<", RedirOp::HereString),
    ("<<-", RedirOp::HereDoc(true)),
    ("<<", RedirOp::HereDoc(false)),
    ("<&", RedirOp::DupInput),
    ("<>", RedirOp::ReadWrite),
    ("<", RedirOp::Input),
    (">>", RedirOp::Append),
    (">&", RedirOp::DupOutput),
    (">|", RedirOp::Clobber),
    (">", RedirOp::Output),
    ("&>>", RedirOp::AppendOutputAndError),
    ("&>", RedirOp::OutputAndError),
];

#[derive(Debug, Clone, Copy)]
enum RedirOp {
    Input,
    Output,
    Clobber,
    Append,
    ReadWrite,
    DupInput,
    DupOutput,
    HereDoc(bool),
    HereString,
    OutputAndError,
    AppendOutputAndError,
}

/// The head of an assignment found by a look-ahead.
struct AssignHead {
    name: String,
    index: Option<String>,
    append: bool,
    end: usize,
}

/// Names the construct that the end of the text left open, the way bash does:
/// ``syntax error: unexpected end of file from `if' command on line 2``.
/// Other errors pass through.
fn name_open_construct(mut error: ParseError, word: &str, line: u32) -> ParseError {
    if error.message == "syntax error: unexpected end of file" {
        error.message =
            format!("syntax error: unexpected end of file from `{word}' command on line {line}");
    }
    error
}

/// Returns whether `text` is a valid variable name.
pub(super) fn is_name(text: &str) -> bool {
    let mut chars = text.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

impl Parser {
    /// Parses the command.
    pub(super) fn parse_command(&mut self) -> Result<Command, ParseError> {
        self.skip_blanks();
        self.depth += 1;
        let result = match self.check_depth() {
            Ok(()) => self.parse_command_inner(),
            Err(error) => Err(error),
        };
        self.depth -= 1;
        result
    }

    /// Parses the command after the blanks are skipped.
    fn parse_command_inner(&mut self) -> Result<Command, ParseError> {
        let line = self.line;
        match self.peek() {
            None => return Err(self.eof_error()),
            Some('(') => return self.parse_paren_command(line),
            _ => {}
        }
        let bash = self.dialect == Dialect::Bash;
        if let Some(word) = self.peek_word() {
            let parsed = match word.as_str() {
                "{" => Some(self.parse_group()),
                "if" => Some(self.parse_if()),
                "while" => Some(self.parse_while(false)),
                "until" => Some(self.parse_while(true)),
                "for" => Some(self.parse_for(false)),
                "select" if bash => Some(self.parse_for(true)),
                "case" => Some(self.parse_case()),
                "[[" if bash => Some(self.parse_cond_compound()),
                "coproc" if bash => Some(self.parse_coproc()),
                _ => None,
            };
            let kind = match parsed {
                Some(Ok(kind)) => Some(kind),
                Some(Err(error)) => return Err(name_open_construct(error, &word, line)),
                None => None,
            };
            if let Some(kind) = kind {
                let redirects = self.parse_trailing_redirects()?;
                return Ok(Command::Compound(Box::new(CompoundCommand {
                    kind,
                    redirects,
                    line,
                })));
            }
            if word == "function" && bash {
                return self.parse_function_keyword(line);
            }
            if Self::is_list_ender(&word) || word == "}" {
                return Err(self.token_err());
            }
        }
        if let Some(definition) = self.try_function_definition(line)? {
            return Ok(definition);
        }
        self.parse_simple_command()
    }

    /// Parses the command that starts with a parenthesis.
    fn parse_paren_command(&mut self, line: u32) -> Result<Command, ParseError> {
        if self.dialect == Dialect::Bash
            && self.peek_at(1) == Some('(')
            && let Some(end) = self.scan_double_paren(self.pos + 2)
        {
            let text = self.text_range(self.pos + 2, end);
            self.jump(end + 2);
            let expression = self.sub_word(&text)?;
            let redirects = self.parse_trailing_redirects()?;
            return Ok(Command::Compound(Box::new(CompoundCommand {
                kind: Compound::Arith(expression),
                redirects,
                line,
            })));
        }
        let arithmetic_like = self.peek_at(1) == Some('(');
        self.bump();
        let items = match self.parse_items(&[], false) {
            Ok(items) => items,
            Err(error) if arithmetic_like && error.incomplete => {
                return Err(self.quote_error(')', line));
            }
            Err(error) => return Err(name_open_construct(error, "(", line)),
        };
        if self.peek() != Some(')') {
            let error = self.token_err();
            if arithmetic_like && error.incomplete {
                return Err(self.quote_error(')', line));
            }
            return Err(name_open_construct(error, "(", line));
        }
        if items.is_empty() {
            return Err(self.token_err());
        }
        self.bump();
        let redirects = self.parse_trailing_redirects()?;
        Ok(Command::Compound(Box::new(CompoundCommand {
            kind: Compound::Subshell(List { items }),
            redirects,
            line,
        })))
    }

    /// Expects the word and consumes it.
    pub(super) fn expect_word(&mut self, word: &str) -> Result<(), ParseError> {
        self.skip_blanks();
        if self.peek_word().as_deref() == Some(word) {
            self.advance_word();
            Ok(())
        } else {
            Err(self.token_err())
        }
    }

    /// Parses the body that ends at one of the stop words.
    fn parse_body(&mut self, stops: &[&str]) -> Result<List, ParseError> {
        let items = self.parse_items(stops, false)?;
        if items.is_empty() {
            return Err(self.token_err());
        }
        Ok(List { items })
    }

    /// Parses the group command.
    fn parse_group(&mut self) -> Result<Compound, ParseError> {
        self.advance_word();
        let body = self.parse_body(&["}"])?;
        self.expect_word("}")?;
        Ok(Compound::Group(body))
    }

    /// Parses the if command.
    fn parse_if(&mut self) -> Result<Compound, ParseError> {
        self.advance_word();
        let mut branches = Vec::new();
        let mut else_body = None;
        let mut condition = self.parse_body(&["then"])?;
        loop {
            self.expect_word("then")?;
            let body = self.parse_body(&["elif", "else", "fi"])?;
            branches.push((condition, body));
            self.skip_blanks();
            match self.peek_word().as_deref() {
                Some("elif") => {
                    self.advance_word();
                    condition = self.parse_body(&["then"])?;
                }
                Some("else") => {
                    self.advance_word();
                    else_body = Some(self.parse_body(&["fi"])?);
                    self.expect_word("fi")?;
                    break;
                }
                _ => {
                    self.expect_word("fi")?;
                    break;
                }
            }
        }
        Ok(Compound::If(IfClause {
            branches,
            else_body,
        }))
    }

    /// Parses the while or the until loop.
    fn parse_while(&mut self, until: bool) -> Result<Compound, ParseError> {
        self.advance_word();
        let condition = self.parse_body(&["do"])?;
        self.expect_word("do")?;
        let body = self.parse_body(&["done"])?;
        self.expect_word("done")?;
        Ok(Compound::While {
            until,
            condition,
            body,
        })
    }

    /// Parses the for or the select loop.
    fn parse_for(&mut self, select: bool) -> Result<Compound, ParseError> {
        self.advance_word();
        self.skip_blanks();
        if !select && self.dialect == Dialect::Bash && self.starts_with("((") {
            return self.parse_arith_for();
        }
        let name_word = self.parse_word()?;
        // A name that is no identifier is reported when the loop runs.
        let variable = match name_word.static_text() {
            Some(name) if !name.is_empty() => name,
            _ => return Err(self.token_err()),
        };
        self.skip_newlines();
        let mut words = None;
        if self.peek_word().as_deref() == Some("in") {
            self.advance_word();
            let mut list = Vec::new();
            loop {
                self.skip_blanks();
                if matches!(self.peek(), None | Some('\n' | ';')) {
                    break;
                }
                let word = self.parse_word()?;
                if word.is_empty() {
                    return Err(self.token_err());
                }
                list.push(word);
            }
            words = Some(list);
        }
        self.skip_blanks();
        if self.peek() == Some(';') {
            self.bump();
        }
        self.skip_newlines();
        let body = self.parse_loop_body()?;
        if select {
            Ok(Compound::Select {
                variable,
                words,
                body,
            })
        } else {
            Ok(Compound::For {
                variable,
                words,
                body,
            })
        }
    }

    /// Reads the body of a `for` or `select` loop: `do ... done`, or in bash
    /// also a group `{ ... }`.
    fn parse_loop_body(&mut self) -> Result<List, ParseError> {
        if self.dialect == Dialect::Bash && self.peek_word().as_deref() == Some("{") {
            self.advance_word();
            let body = self.parse_body(&["}"])?;
            self.expect_word("}")?;
            return Ok(body);
        }
        self.expect_word("do")?;
        let body = self.parse_body(&["done"])?;
        self.expect_word("done")?;
        Ok(body)
    }

    /// Parses the arithmetic for loop.
    fn parse_arith_for(&mut self) -> Result<Compound, ParseError> {
        let start_line = self.line;
        let Some(end) = self.scan_double_paren(self.pos + 2) else {
            return Err(self.quote_error(')', start_line));
        };
        let text = self.text_range(self.pos + 2, end);
        let sections = split_arith_for(&text);
        let [init_text, condition_text, step_text] = sections.as_slice() else {
            return Err(self.error("syntax error: arithmetic for needs three expressions"));
        };
        self.jump(end + 2);
        let init = self.sub_word(init_text)?;
        let condition = self.sub_word(condition_text)?;
        let step = self.sub_word(step_text)?;
        self.skip_blanks();
        if self.peek() == Some(';') {
            self.bump();
        }
        self.skip_newlines();
        let body = self.parse_loop_body()?;
        Ok(Compound::ArithFor {
            init,
            condition,
            step,
            body,
        })
    }

    /// Parses the case command.
    fn parse_case(&mut self) -> Result<Compound, ParseError> {
        self.advance_word();
        self.skip_blanks();
        let word = self.parse_word()?;
        if word.is_empty() {
            return Err(self.token_err());
        }
        self.skip_newlines();
        self.expect_word("in")?;
        let mut clauses = Vec::new();
        loop {
            self.skip_newlines();
            if self.peek().is_none() {
                return Err(self.eof_error());
            }
            if self.peek_word().as_deref() == Some("esac") {
                self.advance_word();
                break;
            }
            if self.peek() == Some('(') {
                self.bump();
                self.skip_blanks();
            }
            let mut patterns = Vec::new();
            loop {
                self.skip_blanks();
                let pattern = self.parse_word()?;
                if pattern.is_empty() {
                    return Err(self.token_err());
                }
                patterns.push(pattern);
                self.skip_blanks();
                if self.peek() == Some('|') {
                    self.bump();
                } else {
                    break;
                }
            }
            if self.peek() != Some(')') {
                return Err(self.token_err());
            }
            self.bump();
            let items = self.parse_items(&["esac"], false)?;
            let end = if self.starts_with(";;&") {
                self.jump(self.pos + 3);
                CaseEnd::TestNext
            } else if self.starts_with(";&") {
                self.jump(self.pos + 2);
                CaseEnd::FallThrough
            } else if self.starts_with(";;") {
                self.jump(self.pos + 2);
                CaseEnd::Break
            } else {
                CaseEnd::Break
            };
            clauses.push(CaseClause {
                patterns,
                body: List { items },
                end,
            });
        }
        Ok(Compound::Case { word, clauses })
    }

    /// Parses the conditional command.
    fn parse_cond_compound(&mut self) -> Result<Compound, ParseError> {
        self.advance_word();
        let expression = self.parse_cond_expression()?;
        Ok(Compound::Cond(expression))
    }

    /// Parses the coproc command.
    fn parse_coproc(&mut self) -> Result<Compound, ParseError> {
        self.advance_word();
        self.skip_blanks();
        let mut name = None;
        if let Some(word) = self.peek_word() {
            let compound_starter = |w: Option<&str>| {
                matches!(
                    w,
                    Some("{" | "if" | "while" | "until" | "for" | "case" | "select" | "[[")
                )
            };
            if is_name(&word)
                && !compound_starter(Some(word.as_str()))
                && !Self::is_list_ender(&word)
            {
                let saved = (self.pos, self.line);
                self.advance_word();
                self.skip_blanks();
                if self.peek() == Some('(') || compound_starter(self.peek_word().as_deref()) {
                    name = Some(word);
                } else {
                    self.pos = saved.0;
                    self.line = saved.1;
                }
            }
        }
        let body = self.parse_command()?;
        Ok(Compound::Coproc {
            name,
            body: Box::new(body),
        })
    }

    /// Parses the function definition that starts with the function keyword.
    fn parse_function_keyword(&mut self, line: u32) -> Result<Command, ParseError> {
        self.advance_word();
        self.skip_blanks();
        let name_word = self.parse_word()?;
        let Some(name) = name_word.static_text().filter(|name| !name.is_empty()) else {
            return Err(self.token_err());
        };
        self.skip_blanks();
        if self.peek() == Some('(') {
            let saved = (self.pos, self.line);
            self.bump();
            self.skip_blanks();
            if self.peek() == Some(')') {
                self.bump();
            } else {
                // Without `)` the parenthesis opens the body: a subshell.
                self.pos = saved.0;
                self.line = saved.1;
            }
        }
        self.skip_newlines();
        self.finish_function(name, line)
    }

    /// Tries to parse the function definition with the parentheses.
    fn try_function_definition(&mut self, line: u32) -> Result<Option<Command>, ParseError> {
        let mut i = self.pos;
        let mut name = String::new();
        while let Some(&c) = self.src.get(i) {
            if META.contains(&c) || matches!(c, '"' | '\'' | '\\' | '$' | '`' | '=') {
                break;
            }
            name.push(c);
            i += 1;
        }
        if name.is_empty() {
            return Ok(None);
        }
        while matches!(self.src.get(i), Some(' ' | '\t')) {
            i += 1;
        }
        if self.src.get(i) != Some(&'(') {
            return Ok(None);
        }
        i += 1;
        while matches!(self.src.get(i), Some(' ' | '\t')) {
            i += 1;
        }
        if self.src.get(i) != Some(&')') {
            if is_name(&name) && self.dialect == Dialect::Bash {
                // `name (` starts a function definition, so the token after the
                // parenthesis is the one that bash blames.
                self.jump(i);
                if self.peek().is_none() {
                    return Err(self.error("syntax error near unexpected token `newline'"));
                }
                return Err(self.token_err());
            }
            return Ok(None);
        }
        self.jump(i + 1);
        self.skip_newlines();
        self.finish_function(name, line).map(Some)
    }

    /// Finishes the function definition after its name.
    fn finish_function(&mut self, name: String, line: u32) -> Result<Command, ParseError> {
        self.skip_blanks();
        let start = self.pos;
        let body = self.parse_command()?;
        if !matches!(body, Command::Compound(_)) {
            return Err(self.error("syntax error: function body must be a compound command"));
        }
        let source = self.text_range(start, self.pos);
        Ok(Command::Function(FunctionDef {
            name,
            body: Rc::new(body),
            source: source.trim().to_owned(),
            line,
        }))
    }

    /// Parses the simple command.
    fn parse_simple_command(&mut self) -> Result<Command, ParseError> {
        let mut command = SimpleCommand {
            line: self.line,
            ..SimpleCommand::default()
        };
        let mut declaration = false;
        self.skip_blanks();
        let text_start = self.pos;
        let mut text_end = text_start;
        loop {
            self.skip_blanks();
            if !self.process_substitution_ahead()
                && let Some(redirect) = self.parse_redirect_opt()?
            {
                command.redirects.push(redirect);
                text_end = self.pos;
                continue;
            }
            match self.peek() {
                None | Some('\n' | ';' | '&' | '|' | ')') => break,
                Some('(') => return Err(self.token_err()),
                _ => {}
            }
            if command.words.is_empty() {
                if let Some(assignment) = self.try_parse_assignment()? {
                    command.assignments.push(assignment);
                    text_end = self.pos;
                    continue;
                }
                if self.try_expand_alias() {
                    continue;
                }
            } else if self.alias_blank_end.is_some_and(|end| self.pos >= end) {
                // The alias before ended with a blank: the next word is
                // looked up as an alias as well.
                self.alias_blank_end = None;
                if self.try_expand_alias() {
                    continue;
                }
            } else if declaration && let Some(word) = self.try_parse_array_argument()? {
                command.words.push(word);
                text_end = self.pos;
                continue;
            }
            let word = self.parse_word()?;
            text_end = self.pos;
            if word.is_empty() {
                return Err(self.token_err());
            }
            if command.words.is_empty() {
                declaration = word
                    .static_text()
                    .is_some_and(|text| DECLARATION_BUILTINS.contains(&text.as_str()));
            }
            command.words.push(word);
        }
        if command.words.is_empty()
            && command.assignments.is_empty()
            && command.redirects.is_empty()
        {
            return Err(self.token_err());
        }
        command.text = self.text_range(text_start, text_end.max(text_start));
        Ok(Command::Simple(command))
    }

    /// Returns whether a process substitution starts at the position.
    fn process_substitution_ahead(&self) -> bool {
        self.dialect == Dialect::Bash
            && matches!(self.peek(), Some('<' | '>'))
            && self.peek_at(1) == Some('(')
    }

    /// Returns the head of the assignment at the position.
    fn assignment_head(&self) -> Option<AssignHead> {
        let mut i = self.pos;
        let first = *self.src.get(i)?;
        if !(first.is_ascii_alphabetic() || first == '_') {
            return None;
        }
        let mut name = String::new();
        while let Some(&c) = self.src.get(i) {
            if c.is_ascii_alphanumeric() || c == '_' {
                name.push(c);
                i += 1;
            } else {
                break;
            }
        }
        let mut index = None;
        if self.src.get(i) == Some(&'[') && self.dialect == Dialect::Bash {
            let start = i + 1;
            let mut depth = 0_i32;
            let mut j = i;
            loop {
                match *self.src.get(j)? {
                    '[' => depth += 1,
                    ']' => {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    }
                    '\n' => return None,
                    _ => {}
                }
                j += 1;
            }
            index = Some(self.text_range(start, j));
            i = j + 1;
        }
        let mut append = false;
        if self.dialect == Dialect::Bash
            && self.src.get(i) == Some(&'+')
            && self.src.get(i + 1) == Some(&'=')
        {
            append = true;
            i += 1;
        }
        if self.src.get(i) != Some(&'=') {
            return None;
        }
        Some(AssignHead {
            name,
            index,
            append,
            end: i + 1,
        })
    }

    /// Tries to parse the assignment.
    fn try_parse_assignment(&mut self) -> Result<Option<Assignment>, ParseError> {
        let Some(head) = self.assignment_head() else {
            return Ok(None);
        };
        let index = match &head.index {
            Some(text) => Some(self.subscript_word(text)?),
            None => None,
        };
        self.jump(head.end);
        if self.dialect == Dialect::Bash && self.peek() == Some('(') && index.is_none() {
            self.bump();
            let elements = self.parse_array_elements()?;
            return Ok(Some(Assignment {
                name: head.name,
                index: None,
                append: head.append,
                value: AssignValue::Array(elements),
            }));
        }
        let value_start = self.pos;
        let parts = self.parse_parts(&Stop::Meta, false, true)?;
        let value = Word::new(parts).with_raw(self.raw_text(value_start));
        Ok(Some(Assignment {
            name: head.name,
            index,
            append: head.append,
            value: AssignValue::Scalar(value),
        }))
    }

    /// Tries to parse the array argument of a declaration command.
    fn try_parse_array_argument(&mut self) -> Result<Option<Word>, ParseError> {
        if self.dialect != Dialect::Bash {
            return Ok(None);
        }
        let start = self.pos;
        let Some(head) = self.assignment_head() else {
            return Ok(None);
        };
        if head.index.is_some() || self.src.get(head.end) != Some(&'(') {
            return Ok(None);
        }
        self.jump(head.end + 1);
        let elements = self.parse_array_elements()?;
        let word = Word::new(vec![WordPart::ArrayLiteral {
            name: head.name,
            append: head.append,
            elements,
        }]);
        Ok(Some(word.with_raw(self.raw_text(start))))
    }

    /// Parses the elements of the array.
    fn parse_array_elements(&mut self) -> Result<Vec<ArrayElement>, ParseError> {
        let mut elements = Vec::new();
        loop {
            self.skip_newlines();
            match self.peek() {
                None => return Err(self.eof_error()),
                Some(')') => {
                    self.bump();
                    break;
                }
                _ => {}
            }
            let mut key = None;
            if self.peek() == Some('[')
                && let Some(close) = self.find_element_key_end()
            {
                let text = self.text_range(self.pos + 1, close);
                key = Some(self.subscript_word(&text)?);
                self.jump(close + 2);
            }
            let element_start = self.pos;
            let parts = self.parse_parts(&Stop::Meta, false, true)?;
            if parts.is_empty() && key.is_none() {
                return Err(self.token_err());
            }
            elements.push(ArrayElement {
                key,
                value: Word::new(parts).with_raw(self.raw_text(element_start)),
            });
        }
        Ok(elements)
    }

    /// Finds the end of the key of the array element.
    fn find_element_key_end(&self) -> Option<usize> {
        let mut depth = 0_i32;
        let mut quote: Option<char> = None;
        let mut i = self.pos;
        while let Some(&c) = self.src.get(i) {
            match c {
                '\\' => i += 1,
                '"' | '\'' if quote.is_none() => quote = Some(c),
                _ if Some(c) == quote => quote = None,
                _ if quote.is_some() => {}
                '[' => depth += 1,
                ']' => {
                    depth -= 1;
                    if depth == 0 {
                        return (self.src.get(i + 1) == Some(&'=')).then_some(i);
                    }
                }
                ' ' | '\t' | '\n' => return None,
                _ => {}
            }
            i += 1;
        }
        None
    }

    /// Tries to expand the alias at the position.
    fn try_expand_alias(&mut self) -> bool {
        if self.aliases.is_empty() {
            return false;
        }
        let len = self.plain_word_len();
        if len == 0 {
            return false;
        }
        let name = self.text_range(self.pos, self.pos + len);
        let Some(value) = self.aliases.get(&name).cloned() else {
            return false;
        };
        let start = i64::try_from(self.pos).unwrap_or(i64::MAX);
        if self
            .alias_guard
            .iter()
            .any(|(guarded, end)| guarded == &name && start < *end)
        {
            return false;
        }
        let replacement: Vec<char> = value.chars().collect();
        let old_len = i64::try_from(len).unwrap_or(0);
        let new_len = i64::try_from(replacement.len()).unwrap_or(0);
        let delta = new_len - old_len;
        let _removed: Vec<char> = self
            .src
            .splice(self.pos..self.pos + len, replacement)
            .collect();
        for (_, end) in &mut self.alias_guard {
            if *end > start {
                *end += delta;
            }
        }
        self.alias_guard.push((name, start + new_len));
        if value.ends_with([' ', '\t']) {
            self.alias_blank_end = usize::try_from(start + new_len).ok();
        }
        true
    }

    /// Parses the redirections that follow the command.
    pub(super) fn parse_trailing_redirects(&mut self) -> Result<Vec<Redirect>, ParseError> {
        let mut redirects = Vec::new();
        while let Some(redirect) = self.parse_redirect_opt()? {
            redirects.push(redirect);
        }
        Ok(redirects)
    }

    /// Reads a redirection at the position, or returns `None` and leaves the
    /// position unchanged when the text there is not a redirection.
    #[allow(
        clippy::cognitive_complexity,
        reason = "the function reads the prefix, the operator and the operand of one redirection in order"
    )]
    /// Parses the redirection when one starts at the position.
    pub(super) fn parse_redirect_opt(&mut self) -> Result<Option<Redirect>, ParseError> {
        self.skip_blanks();
        let start = (self.pos, self.line);
        let mut fd = RedirFd::Default;
        let mut i = self.pos;
        let mut digits = String::new();
        while let Some(&c) = self.src.get(i) {
            if c.is_ascii_digit() {
                digits.push(c);
                i += 1;
            } else {
                break;
            }
        }
        if !digits.is_empty() && matches!(self.src.get(i), Some('<' | '>')) {
            if let Ok(number) = digits.parse::<i32>() {
                fd = RedirFd::Number(number);
                self.jump(i);
            }
        } else if self.dialect == Dialect::Bash && self.peek() == Some('{') {
            let mut j = self.pos + 1;
            let mut name = String::new();
            while let Some(&c) = self.src.get(j) {
                if c.is_ascii_alphanumeric() || c == '_' {
                    name.push(c);
                    j += 1;
                } else {
                    break;
                }
            }
            // An array element such as `{C[1]}` names the variable too.
            if is_name(&name) && self.src.get(j) == Some(&'[') {
                let mut k = j + 1;
                let mut subscript = String::new();
                while let Some(&c) = self.src.get(k) {
                    if c.is_ascii_alphanumeric() || c == '_' {
                        subscript.push(c);
                        k += 1;
                    } else {
                        break;
                    }
                }
                if !subscript.is_empty() && self.src.get(k) == Some(&']') {
                    name = format!("{name}[{subscript}]");
                    j = k + 1;
                }
            }
            let base_name = name.split('[').next().unwrap_or_default();
            if is_name(base_name)
                && self.src.get(j) == Some(&'}')
                && matches!(self.src.get(j + 1), Some('<' | '>'))
            {
                fd = RedirFd::Variable(name);
                self.jump(j + 1);
            }
        }
        if self.process_substitution_ahead() {
            self.pos = start.0;
            self.line = start.1;
            return Ok(None);
        }
        let has_fd = !matches!(fd, RedirFd::Default);
        let bash = self.dialect == Dialect::Bash;
        let mut operator = None;
        for (text, op) in REDIRECT_OPERATORS {
            if text.starts_with('&') && (!bash || has_fd) {
                continue;
            }
            if self.starts_with(text) {
                self.jump(self.pos + text.len());
                operator = Some(op);
                break;
            }
        }
        let Some(operator) = operator else {
            self.pos = start.0;
            self.line = start.1;
            return Ok(None);
        };
        let kind = self.read_redirect_target(operator)?;
        Ok(Some(Redirect { fd, kind }))
    }

    /// Reads the target of the redirection.
    fn read_redirect_target(&mut self, operator: RedirOp) -> Result<RedirKind, ParseError> {
        self.skip_blanks();
        let word = self.parse_word()?;
        if word.is_empty() {
            return Err(self.token_err());
        }
        Ok(match operator {
            RedirOp::Input => RedirKind::Input(word),
            RedirOp::Output => RedirKind::Output(word),
            RedirOp::Clobber => RedirKind::Clobber(word),
            RedirOp::Append => RedirKind::Append(word),
            RedirOp::ReadWrite => RedirKind::ReadWrite(word),
            RedirOp::DupInput => RedirKind::DupInput(word),
            RedirOp::DupOutput => RedirKind::DupOutput(word),
            RedirOp::HereString => RedirKind::HereString(word),
            RedirOp::OutputAndError => RedirKind::OutputAndError(word),
            RedirOp::AppendOutputAndError => RedirKind::AppendOutputAndError(word),
            RedirOp::HereDoc(strip_tabs) => {
                let doc = HereDoc {
                    strip_tabs,
                    quoted: word.has_quotes(),
                    delimiter: word.static_text().unwrap_or_default(),
                    body: Rc::new(RefCell::new(Word::default())),
                    raw: Rc::new(RefCell::new(String::new())),
                    raw_delimiter: word
                        .raw
                        .clone()
                        .unwrap_or_else(|| word.static_text().unwrap_or_default()),
                };
                self.pending.push(doc.clone());
                self.pending_lines.push(self.line);
                RedirKind::HereDoc(doc)
            }
        })
    }
}

/// Splits the text of `for (( a; b; c ))` at the semicolons outside parentheses.
fn split_arith_for(text: &str) -> Vec<String> {
    let mut sections = Vec::new();
    let mut current = String::new();
    let mut depth = 0_usize;
    for c in text.chars() {
        match c {
            '(' => {
                depth += 1;
                current.push(c);
            }
            ')' => {
                depth = depth.saturating_sub(1);
                current.push(c);
            }
            ';' if depth == 0 => sections.push(std::mem::take(&mut current)),
            _ => current.push(c),
        }
    }
    sections.push(current);
    sections
}

#[cfg(test)]
mod tests {
    use super::{is_name, split_arith_for};
    use crate::ast::{AssignValue, Command, Compound, RedirFd, RedirKind};
    use crate::dialect::Dialect;
    use crate::parser::{Parser, parse};
    use std::collections::HashMap;

    /// Parses the text and returns its first command for the tests.
    fn first_command(text: &str) -> Command {
        let program = parse(text, Dialect::Bash).unwrap();
        program.items[0].and_or.first.commands[0].clone()
    }

    /// Covers the case: validates names.
    #[test]
    fn validates_names() {
        assert!(is_name("_a1"));
        assert!(!is_name("1a"));
        assert!(!is_name(""));
    }

    /// Covers the case: splits arithmetic for sections.
    #[test]
    fn splits_arithmetic_for_sections() {
        assert_eq!(split_arith_for("i=0; i<3; i++"), ["i=0", " i<3", " i++"]);
        assert_eq!(split_arith_for("; ;"), ["", " ", ""]);
    }

    /// Covers the case: reads assignments and arrays.
    #[test]
    fn reads_assignments_and_arrays() {
        match first_command("a=1 b+=2 c=(x [3]=y) cmd arg") {
            Command::Simple(simple) => {
                assert_eq!(simple.assignments.len(), 3);
                assert!(simple.assignments[1].append);
                assert!(
                    matches!(simple.assignments[2].value, AssignValue::Array(ref e) if e.len() == 2)
                );
                assert_eq!(simple.words.len(), 2);
            }
            other => panic!("unexpected {other:?}"),
        }
    }

    /// Covers the case: reads redirections with descriptors.
    #[test]
    fn reads_redirections_with_descriptors() {
        match first_command("cmd 2>&1 >out {fd}<in &>all") {
            Command::Simple(simple) => {
                assert_eq!(simple.redirects.len(), 4);
                assert_eq!(simple.redirects[0].fd, RedirFd::Number(2));
                assert!(matches!(simple.redirects[0].kind, RedirKind::DupOutput(_)));
                assert_eq!(simple.redirects[2].fd, RedirFd::Variable("fd".to_owned()));
                assert!(matches!(
                    simple.redirects[3].kind,
                    RedirKind::OutputAndError(_)
                ));
            }
            other => panic!("unexpected {other:?}"),
        }
    }

    /// Covers the case: reads function definitions.
    #[test]
    fn reads_function_definitions() {
        assert!(matches!(first_command("f() { :; }"), Command::Function(_)));
        assert!(matches!(
            first_command("function g { :; }"),
            Command::Function(_)
        ));
        assert!(matches!(
            first_command("h ()\n{ :; }"),
            Command::Function(_)
        ));
    }

    /// Covers the case: reads case with all terminators.
    #[test]
    fn reads_case_with_all_terminators() {
        match first_command("case $x in a|b) one;; (c) two;& d) three;;& *) four\nesac") {
            Command::Compound(compound) => match compound.kind {
                Compound::Case { clauses, .. } => {
                    assert_eq!(clauses.len(), 4);
                    assert_eq!(clauses[0].patterns.len(), 2);
                }
                other => panic!("unexpected {other:?}"),
            },
            other => panic!("unexpected {other:?}"),
        }
    }

    /// Covers the case: reads loops and arithmetic.
    #[test]
    fn reads_loops_and_arithmetic() {
        assert!(parse("for i in 1 2 3; do echo $i; done", Dialect::Sh).is_ok());
        assert!(parse("for ((i=0;i<3;i++)); do :; done", Dialect::Bash).is_ok());
        assert!(parse("while read x; do :; done < file", Dialect::Sh).is_ok());
        assert!(parse("(( x = 1 + 2 )) && ( cd / )", Dialect::Bash).is_ok());
        assert!(parse("[[ -f a && ( b == c* || ! -z d ) ]]", Dialect::Bash).is_ok());
    }

    /// Covers the case: expands aliases at command position.
    #[test]
    fn expands_aliases_at_command_position() {
        let mut parser = Parser::new("ll -a\n", Dialect::Bash);
        let mut aliases = HashMap::new();
        aliases.insert("ll".to_owned(), "ls -l".to_owned());
        aliases.insert("ls".to_owned(), "ls --color".to_owned());
        parser.set_aliases(aliases);
        let items = parser.next_line().unwrap().unwrap();
        match &items[0].and_or.first.commands[0] {
            Command::Simple(simple) => assert_eq!(simple.words.len(), 4),
            other => panic!("unexpected {other:?}"),
        }
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
