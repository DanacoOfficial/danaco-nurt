// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-correct::bash::value
// Responsibility:   Values of shell words: `$VAR` in text, parameter expansions `${v#p}` and arithmetic `$(( ))` as expressions.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Values of shell words: `$VAR` in text, parameter expansions `${v#p}` and
//! arithmetic `$(( ))` as expressions.
//!
//! A word that holds expansions becomes one expression. Literal parts and
//! values are joined by `format`, which the printer writes as a text with
//! places for values (`"$dir/file"` is `"{@dir}/file"`); a word that is one
//! value is that value. A variable is a named result of an earlier `let`:
//! the shell variable `DIR` is the name `dir`.

use nurt_contracts::ast::{Arg, BinOp, Expr, Head, Pipeline, Ref, Span, Stage, UnOp};
use nurt_contracts::error::{Error, ErrorCode};
use nurt_contracts::report::CorrectionClass;

use super::lex::{Word, WordPart};
use super::session::Session;
use super::syntax::Located;
use super::template::Bound;

/// Deepest nesting of parentheses and operators in an arithmetic expression.
const MAX_ARITHMETIC_DEPTH: usize = 64;

/// Largest value of `$RANDOM` of bash.
const RANDOM_LIMIT: i64 = 32_767;

/// Milliseconds in a second, the unit of a duration literal.
const MILLIS_PER_SECOND: u64 = 1_000;

/// A part of a word: literal text, or the expression of an expansion.
enum Piece {
    Text(String),
    Value(Expr),
}

impl Session<'_> {
    /// The expression of a word that holds expansions: the value itself when
    /// the word is one expansion, otherwise a call of `format`.
    pub(crate) fn value_word(&self, word: &Located<Word>) -> Result<Expr, Error> {
        let mut pieces = Vec::new();
        for part in &word.value.parts {
            match part {
                WordPart::Literal { text, .. } => pieces.push(Piece::Text(text.clone())),
                WordPart::Variable { name, .. } => {
                    pieces.push(Piece::Value(self.expansion(name, word)?));
                }
                WordPart::Substitution {
                    body,
                    arithmetic: true,
                    ..
                } => pieces.push(Piece::Value(self.arithmetic(body, word.span)?)),
                _ => return Err(self.unsupported(word.span, "a command substitution in text")),
            }
        }
        Ok(join_pieces(pieces, word.span))
    }

    /// Whether every variable of the word is a named result, so that the
    /// word has a translation; otherwise the error of an unknown variable is
    /// the answer.
    pub(crate) fn names_known(&self, word: &Word) -> bool {
        word.parts.iter().all(|part| match part {
            WordPart::Variable { name, .. } => {
                if is_special_variable(name) {
                    return true;
                }
                let content = name.strip_prefix('#').unwrap_or(name);
                let end = content
                    .find(|c: char| !(c == '_' || c.is_ascii_alphanumeric()))
                    .unwrap_or(content.len());
                let base = &content[..end];
                if content[end..].starts_with(":=") {
                    return is_plain_name(base);
                }
                is_plain_name(base) && self.is_named(&base.to_ascii_lowercase())
            }
            _ => true,
        })
    }

    /// The expression of the content of `${…}` or the name of `$name`.
    pub(crate) fn expansion(&self, name: &str, word: &Located<Word>) -> Result<Expr, Error> {
        if is_plain_name(name)
            || name.chars().count() == 1
            || name.chars().all(|c| c.is_ascii_digit())
        {
            return self.reference(name, word);
        }
        let span = word.span;
        if let Some(subject) = name.strip_prefix('#') {
            let reference = self.reference(subject, word)?;
            return Ok(call("len", vec![reference]));
        }
        let end = name
            .find(|c: char| !(c == '_' || c.is_ascii_alphanumeric()))
            .unwrap_or(name.len());
        let (variable, operator) = name.split_at(end);
        if variable.is_empty() || !is_plain_name(variable) {
            return Err(self.unsupported(span, "this parameter expansion"));
        }
        if let Some(fallback) = operator.strip_prefix(":=") {
            return Ok(self.assign_default(variable, fallback, span));
        }
        let subject = self.reference(variable, word)?;
        self.apply_operator(subject, operator, span)
    }

    /// Builds the reference to the variable.
    fn reference(&self, name: &str, word: &Located<Word>) -> Result<Expr, Error> {
        let Bound::Node(expr) = self.variable(name, word)? else {
            return Err(self.unsupported(word.span, "this variable"));
        };
        Ok(expr)
    }

    /// Applies the operator of a parameter expansion to the subject.
    fn apply_operator(&self, subject: Expr, operator: &str, span: Span) -> Result<Expr, Error> {
        let operand = |text: &str| text_of(unquote(text));
        let expr = match operator {
            "^^" => call("upper", vec![subject]),
            ",," => call("lower", vec![subject]),
            "^" => call("upper_first", vec![subject]),
            "," => call("lower_first", vec![subject]),
            _ if operator.starts_with(":-") => {
                call("default", vec![subject, operand(&operator[2..])])
            }
            _ if operator.starts_with(":?") => {
                let message = match &operator[2..] {
                    "" => "parameter is empty or not set",
                    text => text,
                };
                call("require", vec![subject, operand(message)])
            }
            _ if operator.starts_with(":+") => {
                let present = Expr::Bin {
                    op: BinOp::Ne,
                    l: Box::new(call("default", vec![subject, text_of(String::new())])),
                    r: Box::new(text_of(String::new())),
                    span: None,
                };
                call(
                    "choose",
                    vec![present, operand(&operator[2..]), text_of(String::new())],
                )
            }
            _ if operator.starts_with("##") => {
                self.strip("strip_prefix", subject, &operator[2..], true, span)?
            }
            _ if operator.starts_with('#') => {
                self.strip("strip_prefix", subject, &operator[1..], false, span)?
            }
            _ if operator.starts_with("%%") => {
                self.strip("strip_suffix", subject, &operator[2..], true, span)?
            }
            _ if operator.starts_with('%') => {
                self.strip("strip_suffix", subject, &operator[1..], false, span)?
            }
            _ if operator.starts_with("//") => {
                self.replace("replace_text", subject, &operator[2..], span)?
            }
            _ if operator.starts_with('/') => {
                self.replace("replace_first", subject, &operator[1..], span)?
            }
            _ if operator.starts_with(':') => self.slice(subject, &operator[1..], span)?,
            _ => return Err(self.unsupported(span, "this parameter expansion")),
        };
        Ok(expr)
    }

    /// `${v#p}` and its forms: the pattern is a glob when it holds pattern
    /// characters and text otherwise.
    fn strip(
        &self,
        function: &str,
        subject: Expr,
        pattern: &str,
        longest: bool,
        span: Span,
    ) -> Result<Expr, Error> {
        if pattern.contains(['$', '`']) {
            return Err(self.unsupported(span, "an expansion inside a pattern"));
        }
        let pattern = unquote(pattern);
        let matcher = if pattern.contains(['*', '?', '[']) {
            call("glob", vec![text_of(pattern)])
        } else {
            text_of(pattern)
        };
        let mut args = vec![subject, matcher];
        if longest {
            args.push(Expr::Bool {
                v: true,
                span: None,
            });
        }
        Ok(call(function, args))
    }

    /// `${v/a/b}` and `${v//a/b}`: the pattern is read as text.
    fn replace(
        &self,
        function: &str,
        subject: Expr,
        rest: &str,
        span: Span,
    ) -> Result<Expr, Error> {
        let (from, to) = rest.split_once('/').unwrap_or((rest, ""));
        if from.is_empty() || from.contains(['*', '?', '[', '$', '`']) || to.contains(['$', '`']) {
            return Err(self.unsupported(span, "a pattern or an expansion in a replacement"));
        }
        Ok(call(
            function,
            vec![subject, text_of(unquote(from)), text_of(unquote(to))],
        ))
    }

    /// `${v:off}` and `${v:off:len}` with integer literals.
    fn slice(&self, subject: Expr, rest: &str, span: Span) -> Result<Expr, Error> {
        let mut numbers = Vec::new();
        for part in rest.splitn(2, ':') {
            let value: i64 = part.trim().parse().map_err(|_| {
                self.unsupported(span, "an offset or a length that is not an integer")
            })?;
            numbers.push(integer(value));
        }
        let mut args = vec![subject];
        args.extend(numbers);
        Ok(call("substring", args))
    }

    /// `${v:=x}`: the named value `let v = default(@v, "x")`, which the
    /// expansion then reads. A variable that no earlier statement set is
    /// unset, so the value is the fallback alone.
    fn assign_default(&self, variable: &str, fallback: &str, span: Span) -> Expr {
        let name = variable.to_ascii_lowercase();
        let fallback = text_of(unquote(fallback));
        let value = if self.is_named(&name) {
            call("default", vec![named(&name), fallback])
        } else {
            fallback
        };
        let written = self.bind_named_let(&name, evaluate(value));
        self.record("B26", CorrectionClass::Certain, span, written, "ref");
        named(&name)
    }

    /// An assignment inside `$(( … ))`: the named value that the assignment
    /// sets, then the value that the arithmetic expression has.
    fn change(&self, found: Assigned<'_>, span: Span) -> Result<Expr, Error> {
        let (name, value, result) = match found {
            Assigned::Operation {
                name,
                operator,
                operand,
            } => {
                let operand = self.parse_arithmetic(operand, span)?;
                let value = match compound(operator) {
                    Some(operation) => operation.apply(self.current(name, span)?, operand),
                    None => operand,
                };
                (name, value, named(&name.to_ascii_lowercase()))
            }
            Assigned::Step { name, up, post } => {
                let step = if up { BinOp::Add } else { BinOp::Sub };
                let value = Operation::Node(step).apply(self.current(name, span)?, integer(1));
                let undo = if up { BinOp::Sub } else { BinOp::Add };
                let result = if post {
                    Operation::Node(undo).apply(named(&name.to_ascii_lowercase()), integer(1))
                } else {
                    named(&name.to_ascii_lowercase())
                };
                (name, value, result)
            }
        };
        let written = self.bind_named_let(&name.to_ascii_lowercase(), evaluate(value));
        self.record("B26", CorrectionClass::Certain, span, written, "ref");
        Ok(result)
    }

    /// The reference to a variable that an assignment reads, or the error of
    /// an unknown variable.
    fn current(&self, name: &str, span: Span) -> Result<Expr, Error> {
        let lower = name.to_ascii_lowercase();
        if self.is_named(&lower) {
            return Ok(named(&lower));
        }
        Err(self.unknown_variable(name, span, "unknown_variable"))
    }

    /// Parses the body of an arithmetic expansion.
    fn parse_arithmetic(&self, body: &str, span: Span) -> Result<Expr, Error> {
        let mut parser = Arithmetic {
            session: self,
            chars: body.chars().collect(),
            at: 0,
            depth: 0,
            span,
        };
        let expr = parser.ternary()?;
        parser.skip_blanks();
        if parser.at < parser.chars.len() {
            return Err(self.unsupported(span, "this arithmetic expression"));
        }
        Ok(expr)
    }

    /// The expression of the body of `$(( … ))`; an assignment inside it
    /// binds the named value first.
    pub(crate) fn arithmetic(&self, body: &str, span: Span) -> Result<Expr, Error> {
        let expr = match assigned(body) {
            Some(found) => self.change(found, span)?,
            None => self.parse_arithmetic(body, span)?,
        };
        self.record(
            "B25",
            CorrectionClass::Certain,
            span,
            "expression".to_owned(),
            "expression",
        );
        Ok(expr)
    }

    /// The value of a variable that the shell sets itself and the running
    /// program tells: `$$`, `$PPID`, `$HOSTNAME` and `$RANDOM`.
    pub(crate) fn special_variable(&self, name: &str, span: Span) -> Option<Expr> {
        let (expr, written) = match name {
            "$" => (call("pid", Vec::new()), "pid()"),
            "PPID" => (call("parent_pid", Vec::new()), "parent_pid()"),
            "HOSTNAME" => (call("hostname", Vec::new()), "hostname()"),
            "RANDOM" => (
                call(
                    "random",
                    vec![Expr::Range {
                        lo: Some(0),
                        hi: Some(RANDOM_LIMIT),
                        span: None,
                    }],
                ),
                "random(0..32767)",
            ),
            "SECONDS" => (elapsed_seconds(), "to_int(elapsed() / 1s)"),
            _ => return None,
        };
        self.record(
            "B25",
            CorrectionClass::Certain,
            span,
            written.to_owned(),
            "ref",
        );
        Some(expr)
    }

    /// Builds the error of an unsupported construct.
    pub(crate) fn unsupported(&self, span: Span, reason: &str) -> Error {
        self.error(
            ErrorCode::Uncorrectable,
            "unsupported_construct",
            span,
            &[("reason", reason)],
        )
    }
}

/// Whether every part of the word is a literal, a variable or an arithmetic
/// expansion, so that [`Session::value_word`] reads it.
pub(crate) fn is_value_word(word: &Word) -> bool {
    word.parts.iter().all(|part| {
        matches!(
            part,
            WordPart::Literal { .. }
                | WordPart::Variable { .. }
                | WordPart::Substitution {
                    arithmetic: true,
                    ..
                }
        )
    })
}

/// Whether the name is a shell variable name: letters, digits and `_`, not
/// starting with a digit.
pub(crate) fn is_plain_name(name: &str) -> bool {
    let mut chars = name.chars();
    chars
        .next()
        .is_some_and(|c| c == '_' || c.is_ascii_alphabetic())
        && chars.all(|c| c == '_' || c.is_ascii_alphanumeric())
}

/// The pipeline `evaluate EXPRESSION`.
pub(crate) fn evaluate(expr: Expr) -> Pipeline {
    Pipeline {
        head: Head::Stage(Stage {
            name: "evaluate".to_owned(),
            args: vec![Arg {
                name: None,
                value: expr,
                span: None,
            }],
            span: None,
        }),
        stages: Vec::new(),
        span: None,
    }
}

/// Whether `name` is a variable that [`Session::special_variable`] reads.
fn is_special_variable(name: &str) -> bool {
    matches!(name, "$" | "PPID" | "HOSTNAME" | "RANDOM" | "SECONDS")
}

/// The whole seconds since the program started, which is `$SECONDS`.
fn elapsed_seconds() -> Expr {
    call(
        "to_int",
        vec![Expr::Bin {
            op: BinOp::Div,
            l: Box::new(call("elapsed", Vec::new())),
            r: Box::new(Expr::Dur {
                v: MILLIS_PER_SECOND,
                span: None,
            }),
            span: None,
        }],
    )
}

/// The reference `@name` to a named value.
fn named(name: &str) -> Expr {
    Expr::Ref(Ref {
        name: name.to_owned(),
        fields: Vec::new(),
        span: None,
    })
}

/// An assignment that is the whole body of `$(( … ))`.
enum Assigned<'t> {
    /// `name = operand` (empty operator) or `name += operand` and its kin.
    Operation {
        name: &'t str,
        operator: &'t str,
        operand: &'t str,
    },
    /// `++name`, `name--` and their kin; `post` tells that the expression
    /// has the value from before the step.
    Step { name: &'t str, up: bool, post: bool },
}

/// Operators of compound assignment, the longest first.
const ASSIGNMENT_OPERATORS: [&str; 12] = [
    "<<=", ">>=", "**=", "+=", "-=", "*=", "/=", "%=", "&=", "|=", "^=", "=",
];

/// The assignment that makes the whole body, when it is one.
fn assigned(body: &str) -> Option<Assigned<'_>> {
    let body = body.trim();
    for (mark, up) in [("++", true), ("--", false)] {
        if let Some(name) = body.strip_prefix(mark).map(str::trim)
            && is_plain_name(name)
        {
            return Some(Assigned::Step {
                name,
                up,
                post: false,
            });
        }
        if let Some(name) = body.strip_suffix(mark).map(str::trim)
            && is_plain_name(name)
        {
            return Some(Assigned::Step {
                name,
                up,
                post: true,
            });
        }
    }
    let end = body
        .find(|c: char| !(c == '_' || c.is_ascii_alphanumeric()))
        .unwrap_or(body.len());
    let (name, rest) = body.split_at(end);
    if !is_plain_name(name) {
        return None;
    }
    let rest = rest.trim_start();
    let operator = ASSIGNMENT_OPERATORS
        .iter()
        .copied()
        .find(|operator| rest.starts_with(*operator))?;
    let operand = rest[operator.len()..].trim();
    if operand.is_empty() || operand.starts_with('=') {
        return None;
    }
    Some(Assigned::Operation {
        name,
        operator: &operator[..operator.len() - 1],
        operand,
    })
}

/// The operation of a compound assignment: `+` for `+=`.
fn compound(operator: &str) -> Option<Operation> {
    Some(match operator {
        "+" => Operation::Node(BinOp::Add),
        "-" => Operation::Node(BinOp::Sub),
        "*" => Operation::Node(BinOp::Mul),
        "/" => Operation::Function("quotient"),
        "%" => Operation::Function("mod"),
        "<<" => Operation::Function("shift_left"),
        ">>" => Operation::Function("shift_right"),
        "&" => Operation::Function("bit_and"),
        "|" => Operation::Function("bit_or"),
        "^" => Operation::Function("bit_xor"),
        "**" => Operation::Function("pow"),
        _ => return None,
    })
}

/// Builds a call of the function.
fn call(function: &str, args: Vec<Expr>) -> Expr {
    Expr::Call {
        function: function.to_owned(),
        args,
        names: Vec::new(),
        span: None,
    }
}

/// Builds a text expression of the text.
fn text_of(text: String) -> Expr {
    Expr::Text {
        v: text,
        span: None,
    }
}

/// Builds an integer expression, with a negation when needed.
fn integer(value: i64) -> Expr {
    let literal = Expr::Int {
        v: value.abs(),
        span: None,
    };
    if value < 0 {
        Expr::Un {
            op: UnOp::Neg,
            x: Box::new(literal),
            span: None,
        }
    } else {
        literal
    }
}

/// The text without one pair of quotes around it.
fn unquote(text: &str) -> String {
    for quote in ['"', '\''] {
        if let Some(inner) = text
            .strip_prefix(quote)
            .and_then(|rest| rest.strip_suffix(quote))
        {
            return inner.to_owned();
        }
    }
    text.to_owned()
}

/// The expression of the parts of a word: a text, one value, or the call of
/// `format` that joins the literal parts and the values.
fn join_pieces(pieces: Vec<Piece>, span: Span) -> Expr {
    let pieces: Vec<Piece> = pieces
        .into_iter()
        .filter(|piece| !matches!(piece, Piece::Text(text) if text.is_empty()))
        .collect();
    if pieces.iter().all(|piece| matches!(piece, Piece::Text(_))) {
        let text = pieces
            .into_iter()
            .filter_map(|piece| match piece {
                Piece::Text(text) => Some(text),
                Piece::Value(_) => None,
            })
            .collect();
        return Expr::Text {
            v: text,
            span: Some(span),
        };
    }
    if let [Piece::Value(_)] = pieces.as_slice() {
        return match pieces.into_iter().next() {
            Some(Piece::Value(expr)) => expr,
            _ => text_of(String::new()),
        };
    }
    let mut template = String::new();
    let mut values = Vec::new();
    for piece in pieces {
        match piece {
            Piece::Text(text) => template.push_str(&text.replace('{', "{{").replace('}', "}}")),
            Piece::Value(expr) => {
                template.push_str("{}");
                values.push(expr);
            }
        }
    }
    let mut args = vec![text_of(template)];
    args.extend(values);
    Expr::Call {
        function: "format".to_owned(),
        args,
        names: Vec::new(),
        span: Some(span),
    }
}

/// Parser of the arithmetic expression of the shell, by precedence.
struct Arithmetic<'s, 'a> {
    session: &'s Session<'a>,
    chars: Vec<char>,
    at: usize,
    depth: usize,
    span: Span,
}

impl Arithmetic<'_, '_> {
    /// Skips the blank characters.
    fn skip_blanks(&mut self) {
        while self.chars.get(self.at).is_some_and(|c| c.is_whitespace()) {
            self.at += 1;
        }
    }

    /// Consumes the operator when the text at the cursor starts with it and
    /// no longer operator of the same first character does.
    fn eat(&mut self, operator: &str) -> bool {
        self.skip_blanks();
        let width = operator.chars().count();
        let rest = self.chars.get(self.at..).unwrap_or_default();
        let present = rest.len() >= width && operator.chars().zip(rest).all(|(a, b)| a == *b);
        if !present {
            return false;
        }
        let next = rest.get(width).copied();
        let clash = match operator {
            "*" => next == Some('*'),
            "<" => matches!(next, Some('<' | '=')),
            ">" => matches!(next, Some('>' | '=')),
            "&" => next == Some('&'),
            "|" => next == Some('|'),
            "!" => next == Some('='),
            _ => false,
        };
        if clash {
            return false;
        }
        self.at += width;
        true
    }

    /// Builds the error of an unsupported arithmetic construct.
    fn unsupported(&self) -> Error {
        self.session
            .unsupported(self.span, "this arithmetic expression")
    }

    /// Enters a level of nesting and checks the limit.
    fn enter(&mut self) -> Result<(), Error> {
        self.depth += 1;
        if self.depth > MAX_ARITHMETIC_DEPTH {
            return Err(self.unsupported());
        }
        Ok(())
    }

    /// Parses a conditional expression.
    fn ternary(&mut self) -> Result<Expr, Error> {
        self.enter()?;
        let condition = self.binary(0)?;
        let result = if self.eat("?") {
            let then = self.ternary()?;
            if !self.eat(":") {
                return Err(self.unsupported());
            }
            let otherwise = self.ternary()?;
            call("choose", vec![condition, then, otherwise])
        } else {
            condition
        };
        self.depth -= 1;
        Ok(result)
    }

    /// Operators from the loosest, as `(text, function or operator)`.
    fn level(index: usize) -> &'static [(&'static str, Operation)] {
        const LEVELS: [&[(&str, Operation)]; 9] = [
            &[("||", Operation::Node(BinOp::Or))],
            &[("&&", Operation::Node(BinOp::And))],
            &[("|", Operation::Function("bit_or"))],
            &[("^", Operation::Function("bit_xor"))],
            &[("&", Operation::Function("bit_and"))],
            &[
                ("==", Operation::Node(BinOp::Eq)),
                ("!=", Operation::Node(BinOp::Ne)),
            ],
            &[
                ("<=", Operation::Node(BinOp::Le)),
                (">=", Operation::Node(BinOp::Ge)),
                ("<", Operation::Node(BinOp::Lt)),
                (">", Operation::Node(BinOp::Gt)),
            ],
            &[
                ("<<", Operation::Function("shift_left")),
                (">>", Operation::Function("shift_right")),
            ],
            &[
                ("+", Operation::Node(BinOp::Add)),
                ("-", Operation::Node(BinOp::Sub)),
            ],
        ];
        LEVELS.get(index).copied().unwrap_or(&[])
    }

    /// Parses a binary expression of the level.
    fn binary(&mut self, level: usize) -> Result<Expr, Error> {
        if level >= 9 {
            return self.product();
        }
        let mut left = self.binary(level + 1)?;
        'next: loop {
            for (text, operation) in Self::level(level) {
                if self.eat(text) {
                    let right = self.binary(level + 1)?;
                    left = operation.apply(left, right);
                    continue 'next;
                }
            }
            return Ok(left);
        }
    }

    /// Parses a product.
    fn product(&mut self) -> Result<Expr, Error> {
        let mut left = self.power()?;
        loop {
            let function = if self.eat("*") {
                None
            } else if self.eat("/") {
                Some("quotient")
            } else if self.eat("%") {
                Some("mod")
            } else {
                return Ok(left);
            };
            let right = self.power()?;
            left = match function {
                None => Operation::Node(BinOp::Mul).apply(left, right),
                Some(function) => call(function, vec![left, right]),
            };
        }
    }

    /// Parses a power.
    fn power(&mut self) -> Result<Expr, Error> {
        let base = self.unary()?;
        if self.eat("**") {
            let exponent = self.power()?;
            return Ok(call("pow", vec![base, exponent]));
        }
        Ok(base)
    }

    /// Parses a unary expression.
    fn unary(&mut self) -> Result<Expr, Error> {
        self.enter()?;
        let result = if self.eat("-") {
            Expr::Un {
                op: UnOp::Neg,
                x: Box::new(self.unary()?),
                span: None,
            }
        } else if self.eat("+") {
            self.unary()?
        } else if self.eat("!") {
            Expr::Un {
                op: UnOp::Not,
                x: Box::new(self.unary()?),
                span: None,
            }
        } else if self.eat("~") {
            call("bit_not", vec![self.unary()?])
        } else {
            self.primary()?
        };
        self.depth -= 1;
        Ok(result)
    }

    /// Parses a primary expression.
    fn primary(&mut self) -> Result<Expr, Error> {
        self.skip_blanks();
        if self.eat("(") {
            let inner = self.ternary()?;
            if !self.eat(")") {
                return Err(self.unsupported());
            }
            return Ok(inner);
        }
        let start = self.at;
        let dollar = self.chars.get(self.at) == Some(&'$');
        if dollar {
            self.at += 1;
        }
        let braced = dollar && self.chars.get(self.at) == Some(&'{');
        if braced {
            self.at += 1;
        }
        let word_start = self.at;
        while self
            .chars
            .get(self.at)
            .is_some_and(|c| c.is_ascii_alphanumeric() || *c == '_')
        {
            self.at += 1;
        }
        let word: String = self
            .chars
            .get(word_start..self.at)
            .unwrap_or_default()
            .iter()
            .collect();
        if braced {
            if self.chars.get(self.at) != Some(&'}') {
                return Err(self.unsupported());
            }
            self.at += 1;
        }
        if word.is_empty() {
            self.at = start;
            return Err(self.unsupported());
        }
        if word.chars().all(|c| c.is_ascii_digit()) {
            let text_digits = word.len() > 1 && word.starts_with('0');
            return match word.parse::<i64>() {
                Ok(value) if !text_digits && !dollar => Ok(integer(value)),
                _ => Err(self.unsupported()),
            };
        }
        if word.starts_with(|c: char| c.is_ascii_digit()) {
            return Err(self.unsupported());
        }
        let lower = word.to_ascii_lowercase();
        if !self.session.is_named(&lower) {
            if let Some(expr) = self.session.special_variable(&word, self.span) {
                return Ok(expr);
            }
            return Err(self
                .session
                .unknown_variable(&word, self.span, "unknown_variable"));
        }
        Ok(Expr::Ref(Ref {
            name: lower,
            fields: Vec::new(),
            span: None,
        }))
    }
}

/// An operator of arithmetic: a node of the tree or a function.
#[derive(Debug, Clone, Copy)]
enum Operation {
    Node(BinOp),
    Function(&'static str),
}

impl Operation {
    /// Builds the expression of the operator with the operands.
    fn apply(self, left: Expr, right: Expr) -> Expr {
        match self {
            Self::Node(op) => Expr::Bin {
                op,
                l: Box::new(left),
                r: Box::new(right),
                span: None,
            },
            Self::Function(function) => call(function, vec![left, right]),
        }
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
