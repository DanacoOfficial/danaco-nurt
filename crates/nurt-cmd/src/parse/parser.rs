// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cmd::parse::parser
// Responsibility:   Phase 2 of cmd.exe: the syntax tree of a logical line.
// Dependencies:     ast, lexer
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Phase 2 of `cmd.exe`: the syntax tree of a logical line.
//!
//! The grammar, from the weakest operator to the strongest:
//!
//! ```text
//! line        = blank | label | comment | sequence
//! sequence    = conditional { "&" conditional }
//! conditional = pipeline { ("&&" | "||") pipeline }
//! pipeline    = unit { "|" unit }
//! unit        = { "@" } ( block | if | for | rem | simple )
//! block       = "(" { sequence NEWLINE } ")" { redirection }
//! if          = "if" [ "/i" ] [ "not" ] condition sequence
//!               [ "else" sequence ]            (else only after a block)
//! for         = "for" [ switch ] "%" var "in" "(" set ")" "do" sequence
//! rem         = "rem" text-to-end-of-line
//! simple      = { word | redirection }
//! ```
//!
//! A `)` closes the innermost open block wherever it stands outside quotes
//! and is not escaped, even inside the arguments of a command, as in
//! `cmd.exe`; outside any block it is an ordinary character.

use std::fmt;

use crate::parse::ast::{
    Block, Command, CommandKind, CompareOperator, Compound, Condition, ForCommand, ForKind,
    IfCommand, Line, Operator, Redirection, RedirectionKind, SimpleCommand,
};
use crate::parse::lexer::Lexer;

/// Options of the parser.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParseOptions {
    /// Whether command extensions are enabled. Without them `if` accepts
    /// neither `defined`, `cmdextversion` nor the comparison operators
    /// `equ`, `neq`, `lss`, `leq`, `gtr` and `geq`, and `for` accepts no
    /// switch.
    pub extensions: bool,
}

impl Default for ParseOptions {
    /// Command extensions enabled, the default of `cmd.exe`.
    fn default() -> Self {
        Self { extensions: true }
    }
}

/// Failure of parsing, with the message that `cmd.exe` writes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseError {
    /// The text at this place is not allowed. `cmd.exe` writes
    /// `<token> was unexpected at this time.`
    UnexpectedToken(String),
    /// The command is malformed: a missing operand, command, parenthesis or
    /// keyword. `cmd.exe` writes `The syntax of the command is incorrect.`
    Syntax,
}

impl fmt::Display for ParseError {
    /// Writes the description of the error.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnexpectedToken(token) => {
                write!(formatter, "{token} was unexpected at this time.")
            }
            Self::Syntax => formatter.write_str("The syntax of the command is incorrect."),
        }
    }
}

impl std::error::Error for ParseError {}

/// Parses one logical line.
///
/// `text` is a logical line from [`crate::reader`] after percent expansion:
/// one command line, or a block whose physical lines are separated by `\n`.
/// Delayed expansion is not part of parsing; the tree keeps the text that it
/// needs.
///
/// # Errors
///
/// Returns [`ParseError`] when the line is not valid: an operator without a
/// command, an `if` or `for` that is incomplete, a block that is not closed
/// or text after a complete command.
///
/// # Examples
///
/// ```
/// use nurt_cmd::parse::{Line, ParseOptions, parse_line};
///
/// let options = ParseOptions::default();
/// assert_eq!(parse_line("   ", &options), Ok(Line::Blank));
/// assert_eq!(parse_line(":start", &options), Ok(Line::Label("start".to_owned())));
/// assert!(parse_line("echo a && echo b || echo c", &options).is_ok());
/// assert!(parse_line("echo a &&", &options).is_err());
/// ```
/// The example shows the use of `parse_line`.
pub fn parse_line(text: &str, options: &ParseOptions) -> Result<Line, ParseError> {
    Parser {
        lexer: Lexer::new(text),
        options: *options,
        depth: 0,
    }
    .line()
}

/// State of the parser: the cursor, the options and the nesting of blocks.
struct Parser {
    lexer: Lexer,
    options: ParseOptions,
    depth: usize,
}

/// Whether `c` separates the words of a command.
fn is_separator(c: char) -> bool {
    matches!(c, ' ' | '\t' | ',' | ';' | '=')
}

impl Parser {
    /// Parses a line.
    fn line(&mut self) -> Result<Line, ParseError> {
        self.lexer.skip_blanks();
        match self.lexer.peek() {
            None => Ok(Line::Blank),
            Some(':') => Ok(self.label_or_comment()),
            Some(_) => {
                let command = self.sequence()?;
                self.lexer.skip_blanks();
                if self.lexer.peek().is_some() {
                    return Err(self.unexpected());
                }
                Ok(Line::Command(command))
            }
        }
    }

    /// Parses a label or a comment line.
    fn label_or_comment(&mut self) -> Line {
        self.lexer.advance();
        if self.lexer.peek() == Some(':') {
            self.lexer.advance();
            return Line::Comment(self.lexer.rest_of_line());
        }
        let mut name = String::new();
        while let Some(c) = self.lexer.peek() {
            if c.is_whitespace() || matches!(c, ',' | ';' | '=') {
                break;
            }
            name.push(c);
            self.lexer.advance();
        }
        Line::Label(name)
    }

    /// The error for the text at the cursor, named as `cmd.exe` names it.
    fn unexpected(&self) -> ParseError {
        let first = self.lexer.peek().unwrap_or(' ');
        let token = match first {
            '&' | '|' if self.lexer.peek_at(1) == Some(first) => format!("{first}{first}"),
            '&' | '|' | '<' | '>' | '(' | ')' => first.to_string(),
            _ => self.lexer.peek_token(),
        };
        ParseError::UnexpectedToken(token)
    }

    /// Whether a command cannot start at the cursor: the end of the text, the
    /// end of a line, or the `)` that closes the open block.
    fn at_terminator(&self) -> bool {
        match self.lexer.peek() {
            None | Some('\n') => true,
            Some(')') => self.depth > 0,
            Some(_) => false,
        }
    }

    /// The operator at the cursor and its width in characters.
    fn peek_operator(&self) -> Option<(Operator, usize)> {
        let first = self.lexer.peek()?;
        let doubled = self.lexer.peek_at(1) == Some(first);
        match (first, doubled) {
            ('&', true) => Some((Operator::And, 2)),
            ('&', false) => Some((Operator::Sequence, 1)),
            ('|', true) => Some((Operator::Or, 2)),
            ('|', false) => Some((Operator::Pipe, 1)),
            _ => None,
        }
    }

    /// Parses a sequence of commands joined by the ampersand.
    fn sequence(&mut self) -> Result<Command, ParseError> {
        let mut left = self.conditional()?;
        loop {
            self.lexer.skip_blanks();
            let Some((Operator::Sequence, width)) = self.peek_operator() else {
                return Ok(left);
            };
            self.lexer.skip(width);
            self.lexer.skip_blanks();
            if self.at_terminator() {
                return Ok(left);
            }
            let right = self.conditional()?;
            left = compound(Operator::Sequence, left, right);
        }
    }

    /// Parses a sequence of commands joined by conditional operators.
    fn conditional(&mut self) -> Result<Command, ParseError> {
        let mut left = self.pipeline()?;
        loop {
            self.lexer.skip_blanks();
            let operator = match self.peek_operator() {
                Some((operator @ (Operator::And | Operator::Or), width)) => {
                    self.lexer.skip(width);
                    operator
                }
                _ => return Ok(left),
            };
            let right = self.operand_command(Self::pipeline)?;
            left = compound(operator, left, right);
        }
    }

    /// Parses a pipeline.
    fn pipeline(&mut self) -> Result<Command, ParseError> {
        let mut left = self.unit()?;
        loop {
            self.lexer.skip_blanks();
            let Some((Operator::Pipe, width)) = self.peek_operator() else {
                return Ok(left);
            };
            self.lexer.skip(width);
            let right = self.operand_command(Self::unit)?;
            left = compound(Operator::Pipe, left, right);
        }
    }

    /// Parses the right operand of an operator with `parse`; a missing
    /// operand is a syntax error.
    fn operand_command(
        &mut self,
        parse: fn(&mut Self) -> Result<Command, ParseError>,
    ) -> Result<Command, ParseError> {
        self.lexer.skip_blanks();
        if self.at_terminator() {
            return Err(ParseError::Syntax);
        }
        parse(self)
    }

    /// Parses a single unit of a pipeline.
    fn unit(&mut self) -> Result<Command, ParseError> {
        self.lexer.skip_leading();
        let mut silent = false;
        while self.lexer.peek() == Some('@') {
            silent = true;
            self.lexer.advance();
            self.lexer.skip_leading();
        }
        let kind = self.unit_kind()?;
        Ok(Command { silent, kind })
    }

    /// Parses the kind of the unit.
    fn unit_kind(&mut self) -> Result<CommandKind, ParseError> {
        match self.lexer.peek() {
            None | Some('\n') => Err(ParseError::Syntax),
            Some('&' | '|') => Err(self.unexpected()),
            Some(')') if self.depth > 0 => Err(self.unexpected()),
            Some('(') => self.block().map(CommandKind::Block),
            Some(_) => self.keyword_or_simple(),
        }
    }

    /// Parses a keyword command or a simple command.
    fn keyword_or_simple(&mut self) -> Result<CommandKind, ParseError> {
        match self.lexer.peek_word().as_str() {
            "if" => {
                self.lexer.skip(2);
                self.if_command()
            }
            "for" => {
                self.lexer.skip(3);
                self.for_command()
            }
            "rem" => {
                self.lexer.skip(3);
                let mut text = self.lexer.rest_of_line();
                // In a block a closing parenthesis at the end of the remark
                // is dropped; it does not close the block.
                if self.depth > 0
                    && let Some(kept) = text.strip_suffix(')')
                {
                    text = kept.to_owned();
                }
                Ok(CommandKind::Rem(text))
            }
            _ => self.simple().map(CommandKind::Simple),
        }
    }

    // ---- simple commands and redirections ----

    /// Parses a simple command.
    fn simple(&mut self) -> Result<SimpleCommand, ParseError> {
        let mut name = String::new();
        let mut arguments = String::new();
        let mut redirections = Vec::new();
        let mut name_done = false;
        let mut in_quote = false;
        while let Some(c) = self.lexer.peek() {
            if c == '\n' {
                break;
            }
            if in_quote {
                let target = buffer(name_done, &mut name, &mut arguments);
                self.lexer.take_plain(target, &mut in_quote);
                continue;
            }
            match c {
                '&' | '|' => break,
                ')' if self.depth > 0 => break,
                '<' | '>' => {
                    let handle = pop_handle(name_done, &mut name, &mut arguments);
                    redirections.push(self.redirection(handle)?);
                    name_done = name_done || !name.is_empty();
                }
                c if is_separator(c) => {
                    name_done = name_done || !name.is_empty();
                    if name_done {
                        arguments.push(c);
                    }
                    self.lexer.advance();
                }
                _ => {
                    let target = buffer(name_done, &mut name, &mut arguments);
                    self.lexer.take_plain(target, &mut in_quote);
                }
            }
        }
        Ok(SimpleCommand {
            name,
            arguments,
            redirections,
        })
    }

    /// Parses the redirection at the cursor (`<`, `>`, `>>`, `>&n`, `<&n`).
    /// `handle` is the number written before the operator, if any.
    fn redirection(&mut self, handle: Option<u8>) -> Result<Redirection, ParseError> {
        let input = self.lexer.peek() == Some('<');
        self.lexer.advance();
        let append = !input && self.lexer.peek() == Some('>');
        if append {
            self.lexer.advance();
        }
        let handle = handle.unwrap_or(if input { 0 } else { 1 });
        if self.lexer.peek() == Some('&') {
            if append {
                return Err(ParseError::Syntax);
            }
            self.lexer.advance();
            return self.duplication(handle, input);
        }
        self.lexer.skip_blanks();
        let target = self.operand(false)?;
        let kind = match (input, append) {
            (true, _) => RedirectionKind::Read(target),
            (false, true) => RedirectionKind::Append(target),
            (false, false) => RedirectionKind::Write(target),
        };
        Ok(Redirection { handle, kind })
    }

    /// Parses the handle after `>&` or `<&`: a digit, or `-` to close.
    fn duplication(&mut self, handle: u8, input: bool) -> Result<Redirection, ParseError> {
        let kind = match self.lexer.peek() {
            Some('-') => RedirectionKind::Close,
            Some(c) if c.is_ascii_digit() => {
                let source = c.to_digit(10).and_then(|d| u8::try_from(d).ok());
                match (source, input) {
                    (Some(source), true) => RedirectionKind::DuplicateInput(source),
                    (Some(source), false) => RedirectionKind::DuplicateOutput(source),
                    (None, _) => return Err(ParseError::Syntax),
                }
            }
            _ => return Err(ParseError::Syntax),
        };
        self.lexer.advance();
        Ok(Redirection { handle, kind })
    }

    /// Redirections that follow the closing parenthesis of a block.
    fn trailing_redirections(&mut self) -> Result<Vec<Redirection>, ParseError> {
        let mut redirections = Vec::new();
        loop {
            self.lexer.skip_blanks();
            let handle = match (self.lexer.peek(), self.lexer.peek_at(1)) {
                (Some('<' | '>'), _) => None,
                (Some(digit), Some('<' | '>')) if digit.is_ascii_digit() => {
                    let number = digit.to_digit(10).and_then(|d| u8::try_from(d).ok());
                    self.lexer.advance();
                    number
                }
                _ => return Ok(redirections),
            };
            redirections.push(self.redirection(handle)?);
        }
    }

    /// Reads one operand: text up to a blank, an operator or a redirection
    /// outside quotes, with `^` escapes resolved. With `stop_at_equals` it
    /// also stops at `==`. An empty operand is a syntax error.
    fn operand(&mut self, stop_at_equals: bool) -> Result<String, ParseError> {
        let mut text = String::new();
        let mut in_quote = false;
        while let Some(c) = self.lexer.peek() {
            if c == '\n' {
                break;
            }
            if !in_quote && self.ends_operand(c, stop_at_equals) {
                break;
            }
            self.lexer.take_plain(&mut text, &mut in_quote);
        }
        if text.is_empty() {
            Err(ParseError::Syntax)
        } else {
            Ok(text)
        }
    }

    /// Reports whether the character ends an operand.
    fn ends_operand(&self, c: char, stop_at_equals: bool) -> bool {
        match c {
            ' ' | '\t' | '&' | '|' | '<' | '>' => true,
            ')' => self.depth > 0,
            '=' => stop_at_equals && self.lexer.peek_at(1) == Some('='),
            _ => false,
        }
    }

    // ---- blocks ----

    /// Parses a block in parentheses.
    fn block(&mut self) -> Result<Block, ParseError> {
        self.lexer.advance();
        self.depth += 1;
        let mut commands = Vec::new();
        loop {
            self.skip_block_gaps();
            match self.lexer.peek() {
                None => return Err(ParseError::Syntax),
                Some(')') => {
                    self.lexer.advance();
                    break;
                }
                Some(_) => {}
            }
            commands.push(self.sequence()?);
            self.lexer.skip_blanks();
            match self.lexer.peek() {
                Some('\n' | ')') => {}
                None => return Err(ParseError::Syntax),
                Some(_) => return Err(self.unexpected()),
            }
        }
        self.depth -= 1;
        let redirections = self.trailing_redirections()?;
        Ok(Block {
            commands,
            redirections,
        })
    }

    /// Skips blanks, line feeds and the label and comment lines between the
    /// commands of a block.
    fn skip_block_gaps(&mut self) {
        loop {
            self.lexer.skip_blanks();
            match self.lexer.peek() {
                Some('\n') => self.lexer.advance(),
                Some(':') if self.lexer.at_line_start() => {
                    self.lexer.rest_of_line();
                }
                _ => return,
            }
        }
    }

    // ---- if ----

    /// Parses the if command.
    fn if_command(&mut self) -> Result<CommandKind, ParseError> {
        let (case_insensitive, negated) = self.if_flags();
        let condition = self.condition()?;
        self.lexer.skip_blanks();
        if self.at_terminator() {
            return Err(ParseError::Syntax);
        }
        let then_branch = Box::new(self.sequence()?);
        let else_branch = if matches!(then_branch.kind, CommandKind::Block(_)) {
            self.else_branch()?
        } else {
            None
        };
        Ok(CommandKind::If(IfCommand {
            case_insensitive,
            negated,
            condition,
            then_branch,
            else_branch,
        }))
    }

    /// Reads `/i` and `not` in front of a condition, in either order.
    fn if_flags(&mut self) -> (bool, bool) {
        let mut case_insensitive = false;
        let mut negated = false;
        loop {
            self.lexer.skip_blanks();
            if self.lexer.consume_switch('i') {
                case_insensitive = true;
            } else if !negated && self.lexer.consume_keyword("not") {
                negated = true;
            } else {
                return (case_insensitive, negated);
            }
        }
    }

    /// Parses the condition of the if command.
    fn condition(&mut self) -> Result<Condition, ParseError> {
        self.lexer.skip_blanks();
        let extensions = self.options.extensions;
        match self.lexer.peek_word().as_str() {
            "exist" => self.keyword_condition(5, Condition::Exist),
            "errorlevel" => self.keyword_condition(10, Condition::ErrorLevel),
            "defined" if extensions => self.keyword_condition(7, Condition::Defined),
            "cmdextversion" if extensions => self.keyword_condition(13, Condition::CmdExtVersion),
            _ => self.comparison(),
        }
    }

    /// Parses a condition that starts with a keyword of the given length.
    fn keyword_condition(
        &mut self,
        length: usize,
        make: fn(String) -> Condition,
    ) -> Result<Condition, ParseError> {
        self.lexer.skip(length);
        self.lexer.skip_blanks();
        Ok(make(self.operand(false)?))
    }

    /// Parses a comparison condition.
    fn comparison(&mut self) -> Result<Condition, ParseError> {
        let left = self.operand(true)?;
        self.lexer.skip_blanks();
        let operator = if self.lexer.peek() == Some('=') && self.lexer.peek_at(1) == Some('=') {
            self.lexer.skip(2);
            CompareOperator::StringEqual
        } else {
            self.compare_word()?
        };
        self.lexer.skip_blanks();
        let right = self.operand(false)?;
        Ok(Condition::Compare {
            left,
            operator,
            right,
        })
    }

    /// Reads `equ`, `neq`, `lss`, `leq`, `gtr` or `geq`.
    fn compare_word(&mut self) -> Result<CompareOperator, ParseError> {
        if !self.options.extensions {
            return Err(self.unexpected());
        }
        let operator = match self.lexer.peek_word().as_str() {
            "equ" => CompareOperator::Equal,
            "neq" => CompareOperator::NotEqual,
            "lss" => CompareOperator::Less,
            "leq" => CompareOperator::LessOrEqual,
            "gtr" => CompareOperator::Greater,
            "geq" => CompareOperator::GreaterOrEqual,
            _ => return Err(self.unexpected()),
        };
        self.lexer.skip(3);
        Ok(operator)
    }

    /// Reads `else` and the command after it, when `else` follows.
    fn else_branch(&mut self) -> Result<Option<Box<Command>>, ParseError> {
        let saved = self.lexer.position();
        self.lexer.skip_blanks();
        if !self.lexer.consume_keyword("else") {
            self.lexer.set_position(saved);
            return Ok(None);
        }
        self.lexer.skip_blanks();
        if self.at_terminator() {
            return Err(ParseError::Syntax);
        }
        Ok(Some(Box::new(self.sequence()?)))
    }

    // ---- for ----

    /// Parses the for command.
    fn for_command(&mut self) -> Result<CommandKind, ParseError> {
        let kind = self.for_kind()?;
        let variable = self.for_variable()?;
        self.lexer.skip_blanks();
        if !self.lexer.consume_keyword("in") {
            return Err(ParseError::Syntax);
        }
        self.lexer.skip_blanks();
        let set = self.for_set()?;
        self.lexer.skip_blanks();
        if !self.lexer.consume_keyword("do") {
            return Err(ParseError::Syntax);
        }
        self.lexer.skip_blanks();
        if self.at_terminator() {
            return Err(ParseError::Syntax);
        }
        let body = Box::new(self.sequence()?);
        Ok(CommandKind::For(ForCommand {
            kind,
            variable,
            set,
            body,
        }))
    }

    /// Parses the kind of the for command.
    fn for_kind(&mut self) -> Result<ForKind, ParseError> {
        self.lexer.skip_blanks();
        if self.lexer.peek() != Some('/') {
            return Ok(ForKind::Items);
        }
        if !self.options.extensions {
            return Err(ParseError::Syntax);
        }
        let switch = self
            .lexer
            .peek_at(1)
            .map(|c| c.to_ascii_lowercase())
            .ok_or(ParseError::Syntax)?;
        self.lexer.skip(2);
        match switch {
            'd' => Ok(ForKind::Directories),
            'l' => Ok(ForKind::Numeric),
            'r' => Ok(ForKind::Recursive {
                root: self.optional_operand()?,
            }),
            'f' => Ok(ForKind::Lines {
                options: self.optional_operand()?,
            }),
            _ => Err(ParseError::Syntax),
        }
    }

    /// Reads the operand of a `for` switch that is not the loop variable.
    fn optional_operand(&mut self) -> Result<Option<String>, ParseError> {
        self.lexer.skip_blanks();
        if matches!(self.lexer.peek(), None | Some('%')) {
            return Ok(None);
        }
        self.operand(false).map(Some)
    }

    /// Parses the variable of the for command.
    fn for_variable(&mut self) -> Result<char, ParseError> {
        self.lexer.skip_blanks();
        if self.lexer.peek() != Some('%') {
            return Err(ParseError::Syntax);
        }
        self.lexer.advance();
        if self.lexer.peek() == Some('%') {
            self.lexer.advance();
        }
        match self.lexer.peek() {
            Some(c) if !c.is_whitespace() => {
                self.lexer.advance();
                Ok(c)
            }
            _ => Err(ParseError::Syntax),
        }
    }

    /// Reads the set between the parentheses after `in`, as written.
    fn for_set(&mut self) -> Result<String, ParseError> {
        if self.lexer.peek() != Some('(') {
            return Err(ParseError::Syntax);
        }
        self.lexer.advance();
        let mut text = String::new();
        let mut quoted = false;
        while let Some(c) = self.lexer.peek() {
            self.lexer.advance();
            if quoted {
                text.push(c);
                quoted = c != '"';
            } else if c == ')' {
                return Ok(text);
            } else {
                text.push(c);
                quoted = c == '"';
                if c == '^' {
                    self.copy_escaped(&mut text);
                }
            }
        }
        Err(ParseError::Syntax)
    }

    /// Copies the character after a caret unchanged.
    fn copy_escaped(&mut self, text: &mut String) {
        if let Some(next) = self.lexer.peek() {
            text.push(next);
            self.lexer.advance();
        }
    }
}

/// The text buffer that receives the next characters: the arguments once the
/// name is complete, the name before.
fn buffer<'a>(name_done: bool, name: &'a mut String, arguments: &'a mut String) -> &'a mut String {
    if name_done { arguments } else { name }
}

/// Removes a handle number that stands directly in front of a redirection
/// operator from the text read so far and returns it. A digit is a handle
/// only when it is a word of its own: the whole name, or preceded by a
/// separator in the arguments.
fn pop_handle(name_done: bool, name: &mut String, arguments: &mut String) -> Option<u8> {
    let text = buffer(name_done, name, arguments);
    let mut reversed = text.chars().rev();
    let digit = reversed.next().filter(char::is_ascii_digit)?;
    let isolated = match reversed.next() {
        None => true,
        Some(previous) => name_done && is_separator(previous),
    };
    if !isolated {
        return None;
    }
    text.pop();
    digit
        .to_digit(10)
        .and_then(|number| u8::try_from(number).ok())
}

/// A command made of two commands and an operator.
fn compound(operator: Operator, left: Command, right: Command) -> Command {
    Command {
        silent: false,
        kind: CommandKind::Compound(Compound {
            operator,
            left: Box::new(left),
            right: Box::new(right),
        }),
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
