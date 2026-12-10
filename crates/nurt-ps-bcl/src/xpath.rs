// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-bcl::xpath
// Responsibility:   XPath 1.0 evaluation over the emulated XmlDocument tree.
// Dependencies:     nurt-ps-bcl::xml
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! XPath 1.0 for `SelectNodes` and `SelectSingleNode`.
//!
//! Supported: absolute, relative and `//` paths; the axes `child`,
//! `attribute`, `descendant`, `descendant-or-self`, `parent`, `ancestor`,
//! `ancestor-or-self`, `self`, `following`, `following-sibling`, `preceding`,
//! `preceding-sibling`; the abbreviations `@`, `.`, `..`; the node tests
//! `*`, `name`, `prefix:*`, `text()`, `node()`, `comment()` and
//! `processing-instruction()`; predicates; unions; the operators `or`, `and`,
//! `=`, `!=`, `<`, `<=`, `>`, `>=`, `+`, `-`, `*`, `div`, `mod` and unary
//! minus; and the core functions listed in [`call_function`]. Names are
//! compared as written, so a prefix in an expression must be the prefix used
//! in the document; there is no namespace manager.

use std::cmp::Ordering;

use crate::xml::{Kind, Tree};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Axis {
    Child,
    Attribute,
    Descendant,
    DescendantOrSelf,
    Parent,
    Ancestor,
    AncestorOrSelf,
    SelfAxis,
    Following,
    FollowingSibling,
    Preceding,
    PrecedingSibling,
}

#[derive(Clone, Debug)]
enum Test {
    AnyNode,
    Text,
    Comment,
    Instruction,
    Star,
    PrefixStar(String),
    Name(String),
}

#[derive(Clone, Debug)]
struct Step {
    axis: Axis,
    test: Test,
    predicates: Vec<Expr>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BinOp {
    Or,
    And,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    Add,
    Sub,
    Mul,
    Div,
    Mod,
}

#[derive(Clone, Debug)]
enum Expr {
    Binary(BinOp, Box<Expr>, Box<Expr>),
    Negate(Box<Expr>),
    Union(Vec<Expr>),
    Literal(String),
    Number(f64),
    Call(String, Vec<Expr>),
    Root,
    Path(Box<Expr>, Vec<Step>),
    Filter(Box<Expr>, Vec<Expr>),
}

/// The value of an XPath expression.
#[derive(Clone, Debug)]
enum XValue {
    Nodes(Vec<usize>),
    Text(String),
    Number(f64),
    Boolean(bool),
}

struct Parser {
    chars: Vec<char>,
    at: usize,
}

/// Returns whether the character can start a name.
fn is_name_start(c: char) -> bool {
    c.is_alphabetic() || c == '_'
}

/// Returns whether the character can be part of a name.
fn is_name_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '-' || c == '.'
}

impl Parser {
    /// Returns the current character without consuming it.
    fn peek(&self) -> Option<char> {
        self.chars.get(self.at).copied()
    }

    /// Returns the character at the offset from the current position.
    fn peek_at(&self, offset: usize) -> Option<char> {
        self.chars.get(self.at + offset).copied()
    }

    /// Skips the white space.
    fn skip_space(&mut self) {
        while self.peek().is_some_and(char::is_whitespace) {
            self.at += 1;
        }
    }

    /// Returns whether the rest of the expression starts with the characters.
    fn rest_starts_with(&self, wanted: &[char]) -> bool {
        self.chars
            .get(self.at..)
            .is_some_and(|rest| rest.starts_with(wanted))
    }

    /// Consumes the text when the expression continues with it.
    fn eat(&mut self, text: &str) -> bool {
        self.skip_space();
        let wanted: Vec<char> = text.chars().collect();
        if self.rest_starts_with(&wanted) {
            self.at += wanted.len();
            true
        } else {
            false
        }
    }

    /// Consumes the word when the expression continues with it as a whole word.
    fn eat_word(&mut self, word: &str) -> bool {
        self.skip_space();
        let wanted: Vec<char> = word.chars().collect();
        if !self.rest_starts_with(&wanted) {
            return false;
        }
        match self.chars.get(self.at + wanted.len()) {
            Some(c) if is_name_char(*c) || *c == ':' => false,
            _ => {
                self.at += wanted.len();
                true
            }
        }
    }

    /// Builds the error that reports what was expected at the current position.
    fn fail<T>(&self, what: &str) -> Result<T, String> {
        let text: String = self.chars.iter().collect();
        Err(format!("'{text}' has an invalid token: {what}."))
    }

    /// Reads the name at the current position.
    fn read_name(&mut self) -> Option<String> {
        let first = self.peek()?;
        if !is_name_start(first) {
            return None;
        }
        let mut name = String::new();
        while let Some(c) = self.peek() {
            if is_name_char(c) {
                name.push(c);
                self.at += 1;
            } else if c == ':' && self.peek_at(1) != Some(':') && !name.contains(':') {
                match self.peek_at(1) {
                    Some(next) if is_name_start(next) || next == '*' => {
                        name.push(':');
                        self.at += 1;
                    }
                    _ => break,
                }
            } else {
                break;
            }
        }
        Some(name)
    }

    /// Parses the whole expression.
    fn parse_expression(&mut self) -> Result<Expr, String> {
        let expr = self.parse_or()?;
        self.skip_space();
        if self.at < self.chars.len() {
            return self.fail("unexpected character");
        }
        Ok(expr)
    }

    /// Parses the or expression.
    fn parse_or(&mut self) -> Result<Expr, String> {
        let mut left = self.parse_and()?;
        while self.eat_word("or") {
            let right = self.parse_and()?;
            left = Expr::Binary(BinOp::Or, Box::new(left), Box::new(right));
        }
        Ok(left)
    }

    /// Parses the and expression.
    fn parse_and(&mut self) -> Result<Expr, String> {
        let mut left = self.parse_equality()?;
        while self.eat_word("and") {
            let right = self.parse_equality()?;
            left = Expr::Binary(BinOp::And, Box::new(left), Box::new(right));
        }
        Ok(left)
    }

    /// Parses the equality expression.
    fn parse_equality(&mut self) -> Result<Expr, String> {
        let mut left = self.parse_relational()?;
        loop {
            let op = if self.eat("!=") {
                BinOp::Ne
            } else if self.eat("=") {
                BinOp::Eq
            } else {
                return Ok(left);
            };
            let right = self.parse_relational()?;
            left = Expr::Binary(op, Box::new(left), Box::new(right));
        }
    }

    /// Parses the relational expression.
    fn parse_relational(&mut self) -> Result<Expr, String> {
        let mut left = self.parse_additive()?;
        loop {
            let op = if self.eat("<=") {
                BinOp::Le
            } else if self.eat(">=") {
                BinOp::Ge
            } else if self.eat("<") {
                BinOp::Lt
            } else if self.eat(">") {
                BinOp::Gt
            } else {
                return Ok(left);
            };
            let right = self.parse_additive()?;
            left = Expr::Binary(op, Box::new(left), Box::new(right));
        }
    }

    /// Parses the additive expression.
    fn parse_additive(&mut self) -> Result<Expr, String> {
        let mut left = self.parse_multiplicative()?;
        loop {
            let op = if self.eat("+") {
                BinOp::Add
            } else if self.eat("-") {
                BinOp::Sub
            } else {
                return Ok(left);
            };
            let right = self.parse_multiplicative()?;
            left = Expr::Binary(op, Box::new(left), Box::new(right));
        }
    }

    /// Parses the multiplicative expression.
    fn parse_multiplicative(&mut self) -> Result<Expr, String> {
        let mut left = self.parse_unary()?;
        loop {
            let op = if self.eat("*") {
                BinOp::Mul
            } else if self.eat_word("div") {
                BinOp::Div
            } else if self.eat_word("mod") {
                BinOp::Mod
            } else {
                return Ok(left);
            };
            let right = self.parse_unary()?;
            left = Expr::Binary(op, Box::new(left), Box::new(right));
        }
    }

    /// Parses the unary expression.
    fn parse_unary(&mut self) -> Result<Expr, String> {
        if self.eat("-") {
            let inner = self.parse_unary()?;
            return Ok(Expr::Negate(Box::new(inner)));
        }
        self.parse_union()
    }

    /// Parses the union expression.
    fn parse_union(&mut self) -> Result<Expr, String> {
        let first = self.parse_path()?;
        let mut parts = vec![first];
        while self.eat("|") {
            parts.push(self.parse_path()?);
        }
        if parts.len() == 1 {
            Ok(parts.remove(0))
        } else {
            Ok(Expr::Union(parts))
        }
    }

    /// Returns whether a primary expression starts at the current position.
    fn at_primary(&mut self) -> bool {
        self.skip_space();
        match self.peek() {
            Some('"' | '\'' | '(') => true,
            Some(c) if c.is_ascii_digit() => true,
            Some('.') => self.peek_at(1).is_some_and(|d| d.is_ascii_digit()),
            Some(c) if is_name_start(c) => {
                let save = self.at;
                let name = self.read_name();
                let mut index = self.at;
                while self.chars.get(index).is_some_and(|c| c.is_whitespace()) {
                    index += 1;
                }
                let is_call = self.chars.get(index) == Some(&'(');
                self.at = save;
                is_call
                    && !matches!(
                        name.as_deref(),
                        Some("text" | "node" | "comment" | "processing-instruction")
                    )
            }
            _ => false,
        }
    }

    /// Parses the path expression.
    fn parse_path(&mut self) -> Result<Expr, String> {
        self.skip_space();
        if self.peek() == Some('/') {
            let mut steps = Vec::new();
            if self.peek_at(1) == Some('/') {
                self.at += 2;
                steps.push(Step {
                    axis: Axis::DescendantOrSelf,
                    test: Test::AnyNode,
                    predicates: Vec::new(),
                });
                steps.push(self.parse_step()?);
            } else {
                self.at += 1;
                self.skip_space();
                if self.at_step_start() {
                    steps.push(self.parse_step()?);
                } else {
                    return Ok(Expr::Root);
                }
            }
            self.parse_more_steps(&mut steps)?;
            return Ok(Expr::Path(Box::new(Expr::Root), steps));
        }
        if self.at_primary() {
            let mut base = self.parse_primary()?;
            let mut predicates = Vec::new();
            while self.peek_after_space() == Some('[') {
                predicates.push(self.parse_predicate()?);
            }
            if !predicates.is_empty() {
                base = Expr::Filter(Box::new(base), predicates);
            }
            let mut steps = Vec::new();
            self.parse_more_steps(&mut steps)?;
            if steps.is_empty() {
                return Ok(base);
            }
            return Ok(Expr::Path(Box::new(base), steps));
        }
        let mut steps = vec![self.parse_step()?];
        self.parse_more_steps(&mut steps)?;
        Ok(Expr::Path(
            Box::new(Expr::Call(".".to_owned(), Vec::new())),
            steps,
        ))
    }

    /// Returns the next character after skipping white space.
    fn peek_after_space(&mut self) -> Option<char> {
        self.skip_space();
        self.peek()
    }

    /// Returns whether a step starts at the current position.
    fn at_step_start(&self) -> bool {
        match self.peek() {
            Some(c) => is_name_start(c) || c == '*' || c == '@' || c == '.',
            None => false,
        }
    }

    /// Parses the further steps of the path.
    fn parse_more_steps(&mut self, steps: &mut Vec<Step>) -> Result<(), String> {
        loop {
            self.skip_space();
            if self.peek() != Some('/') {
                return Ok(());
            }
            if self.peek_at(1) == Some('/') {
                self.at += 2;
                steps.push(Step {
                    axis: Axis::DescendantOrSelf,
                    test: Test::AnyNode,
                    predicates: Vec::new(),
                });
            } else {
                self.at += 1;
            }
            steps.push(self.parse_step()?);
        }
    }

    /// Parses the primary expression.
    fn parse_primary(&mut self) -> Result<Expr, String> {
        self.skip_space();
        match self.peek() {
            Some(quote @ ('"' | '\'')) => {
                self.at += 1;
                let mut text = String::new();
                loop {
                    match self.peek() {
                        Some(c) if c == quote => {
                            self.at += 1;
                            return Ok(Expr::Literal(text));
                        }
                        Some(c) => {
                            text.push(c);
                            self.at += 1;
                        }
                        None => return self.fail("unterminated string"),
                    }
                }
            }
            Some('(') => {
                self.at += 1;
                let inner = self.parse_or()?;
                if !self.eat(")") {
                    return self.fail("expected ')'");
                }
                Ok(inner)
            }
            Some(c) if c.is_ascii_digit() || c == '.' => {
                let start = self.at;
                while self.peek().is_some_and(|d| d.is_ascii_digit()) {
                    self.at += 1;
                }
                if self.peek() == Some('.') {
                    self.at += 1;
                    while self.peek().is_some_and(|d| d.is_ascii_digit()) {
                        self.at += 1;
                    }
                }
                let text: String = self
                    .chars
                    .get(start..self.at)
                    .unwrap_or_default()
                    .iter()
                    .collect();
                match text.parse::<f64>() {
                    Ok(number) => Ok(Expr::Number(number)),
                    Err(_) => self.fail("invalid number"),
                }
            }
            _ => {
                let Some(name) = self.read_name() else {
                    return self.fail("unexpected character");
                };
                if !self.eat("(") {
                    return self.fail("expected '('");
                }
                let mut args = Vec::new();
                if !self.eat(")") {
                    loop {
                        args.push(self.parse_or()?);
                        if self.eat(",") {
                            continue;
                        }
                        if self.eat(")") {
                            break;
                        }
                        return self.fail("expected ')' or ','");
                    }
                }
                Ok(Expr::Call(name, args))
            }
        }
    }

    /// Parses the predicate.
    fn parse_predicate(&mut self) -> Result<Expr, String> {
        if !self.eat("[") {
            return self.fail("expected '['");
        }
        let inner = self.parse_or()?;
        if !self.eat("]") {
            return self.fail("expected ']'");
        }
        Ok(inner)
    }

    /// Parses the step.
    fn parse_step(&mut self) -> Result<Step, String> {
        self.skip_space();
        if self.peek() == Some('.') {
            if self.peek_at(1) == Some('.') {
                self.at += 2;
                return Ok(Step {
                    axis: Axis::Parent,
                    test: Test::AnyNode,
                    predicates: Vec::new(),
                });
            }
            self.at += 1;
            return Ok(Step {
                axis: Axis::SelfAxis,
                test: Test::AnyNode,
                predicates: self.parse_predicates()?,
            });
        }
        let mut axis = Axis::Child;
        if self.peek() == Some('@') {
            self.at += 1;
            axis = Axis::Attribute;
        } else {
            let save = self.at;
            if let Some(word) = self.read_name() {
                self.skip_space();
                if self.peek() == Some(':') && self.peek_at(1) == Some(':') {
                    self.at += 2;
                    axis = match word.as_str() {
                        "child" => Axis::Child,
                        "attribute" => Axis::Attribute,
                        "descendant" => Axis::Descendant,
                        "descendant-or-self" => Axis::DescendantOrSelf,
                        "parent" => Axis::Parent,
                        "ancestor" => Axis::Ancestor,
                        "ancestor-or-self" => Axis::AncestorOrSelf,
                        "self" => Axis::SelfAxis,
                        "following" => Axis::Following,
                        "following-sibling" => Axis::FollowingSibling,
                        "preceding" => Axis::Preceding,
                        "preceding-sibling" => Axis::PrecedingSibling,
                        _ => return self.fail("unknown axis"),
                    };
                } else {
                    self.at = save;
                }
            } else {
                self.at = save;
            }
        }
        self.skip_space();
        let test = self.parse_test()?;
        Ok(Step {
            axis,
            test,
            predicates: self.parse_predicates()?,
        })
    }

    /// Parses the predicates that follow a step.
    fn parse_predicates(&mut self) -> Result<Vec<Expr>, String> {
        let mut predicates = Vec::new();
        while self.peek_after_space() == Some('[') {
            predicates.push(self.parse_predicate()?);
        }
        Ok(predicates)
    }

    /// Parses the node test of a step.
    fn parse_test(&mut self) -> Result<Test, String> {
        if self.peek() == Some('*') {
            self.at += 1;
            return Ok(Test::Star);
        }
        let Some(name) = self.read_name() else {
            return self.fail("expected a name test");
        };
        let save = self.at;
        if self.eat("(") {
            let test = match name.as_str() {
                "text" => Test::Text,
                "node" => Test::AnyNode,
                "comment" => Test::Comment,
                "processing-instruction" => Test::Instruction,
                _ => {
                    self.at = save;
                    return self.fail("unknown node test");
                }
            };
            if !self.eat(")") {
                return self.fail("expected ')'");
            }
            return Ok(test);
        }
        if let Some(prefix) = name.strip_suffix(":*") {
            return Ok(Test::PrefixStar(prefix.to_owned()));
        }
        Ok(Test::Name(name))
    }
}

#[derive(Clone, Copy)]
struct Context {
    node: usize,
    position: usize,
    size: usize,
}

struct Evaluator<'a> {
    tree: &'a Tree,
}

/// Formats the number as XPath text.
fn number_text(number: f64) -> String {
    if number.is_nan() {
        "NaN".to_owned()
    } else if number.is_infinite() {
        if number > 0.0 {
            "Infinity"
        } else {
            "-Infinity"
        }
        .to_owned()
    } else if number.partial_cmp(&number.trunc()) == Some(std::cmp::Ordering::Equal)
        && number.abs() < 1e15
    {
        format!("{}", num_traits::AsPrimitive::<i64>::as_(number))
    } else {
        format!("{number}")
    }
}

/// Converts the text into a number, which is not a number when the text is invalid.
fn text_number(text: &str) -> f64 {
    let trimmed = text.trim();
    if trimmed.is_empty()
        || !trimmed
            .chars()
            .all(|c| c.is_ascii_digit() || c == '.' || c == '-')
    {
        return f64::NAN;
    }
    trimmed.parse::<f64>().unwrap_or(f64::NAN)
}

/// Rounds the number to the nearest integer, rounding halves up.
fn round_half_up(number: f64) -> f64 {
    if number.is_nan() || number.is_infinite() {
        number
    } else {
        (number + 0.5).floor()
    }
}

impl Evaluator<'_> {
    /// Converts the value into text.
    fn string_of(&self, value: &XValue) -> String {
        match value {
            XValue::Text(text) => text.clone(),
            XValue::Number(number) => number_text(*number),
            XValue::Boolean(flag) => flag.to_string(),
            XValue::Nodes(nodes) => nodes
                .first()
                .map(|id| self.tree.string_value(*id))
                .unwrap_or_default(),
        }
    }

    /// Converts the value into a number.
    fn number_of(&self, value: &XValue) -> f64 {
        match value {
            XValue::Number(number) => *number,
            XValue::Boolean(flag) => f64::from(u8::from(*flag)),
            other => text_number(&self.string_of(other)),
        }
    }

    /// Converts the value into a boolean.
    fn bool_of(&self, value: &XValue) -> bool {
        match value {
            XValue::Boolean(flag) => *flag,
            XValue::Number(number) => *number != 0.0 && !number.is_nan(),
            XValue::Text(text) => !text.is_empty(),
            XValue::Nodes(nodes) => !nodes.is_empty(),
        }
    }

    /// Compares the two scalar values with the operator.
    fn compare_scalar(&self, op: BinOp, left: &XValue, right: &XValue) -> bool {
        let relational = matches!(op, BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge);
        if relational {
            let (a, b) = (self.number_of(left), self.number_of(right));
            return match op {
                BinOp::Lt => a < b,
                BinOp::Le => a <= b,
                BinOp::Gt => a > b,
                _ => a >= b,
            };
        }
        let equal = if matches!(left, XValue::Boolean(_)) || matches!(right, XValue::Boolean(_)) {
            self.bool_of(left) == self.bool_of(right)
        } else if matches!(left, XValue::Number(_)) || matches!(right, XValue::Number(_)) {
            self.number_of(left).partial_cmp(&self.number_of(right))
                == Some(std::cmp::Ordering::Equal)
        } else {
            self.string_of(left) == self.string_of(right)
        };
        if op == BinOp::Eq { equal } else { !equal }
    }

    /// Compares the two values with the operator.
    fn compare(&self, op: BinOp, left: &XValue, right: &XValue) -> bool {
        match (left, right) {
            (XValue::Nodes(a), XValue::Nodes(b)) => a.iter().any(|x| {
                let left_text = XValue::Text(self.tree.string_value(*x));
                b.iter().any(|y| {
                    let right_text = XValue::Text(self.tree.string_value(*y));
                    self.compare_scalar(op, &left_text, &right_text)
                })
            }),
            (XValue::Nodes(nodes), other) => {
                if matches!(other, XValue::Boolean(_)) {
                    return self.compare_scalar(op, &XValue::Boolean(!nodes.is_empty()), other);
                }
                nodes.iter().any(|id| {
                    let item = XValue::Text(self.tree.string_value(*id));
                    self.compare_scalar(op, &item, other)
                })
            }
            (other, XValue::Nodes(nodes)) => {
                if matches!(other, XValue::Boolean(_)) {
                    return self.compare_scalar(op, other, &XValue::Boolean(!nodes.is_empty()));
                }
                nodes.iter().any(|id| {
                    let item = XValue::Text(self.tree.string_value(*id));
                    self.compare_scalar(op, other, &item)
                })
            }
            _ => self.compare_scalar(op, left, right),
        }
    }

    /// Evaluates the expression in the context.
    fn eval(&self, expr: &Expr, ctx: Context) -> Result<XValue, String> {
        match expr {
            Expr::Literal(text) => Ok(XValue::Text(text.clone())),
            Expr::Number(number) => Ok(XValue::Number(*number)),
            Expr::Root => Ok(XValue::Nodes(vec![self.tree.root_of(ctx.node)])),
            Expr::Negate(inner) => {
                let value = self.eval(inner, ctx)?;
                Ok(XValue::Number(-self.number_of(&value)))
            }
            Expr::Binary(op, left, right) => self.eval_binary(*op, left, right, ctx),
            Expr::Union(parts) => {
                let mut all: Vec<usize> = Vec::new();
                for part in parts {
                    match self.eval(part, ctx)? {
                        XValue::Nodes(nodes) => all.extend(nodes),
                        _ => return Err("Expression must evaluate to a node-set.".to_owned()),
                    }
                }
                Ok(XValue::Nodes(self.tree.sort_unique(all)))
            }
            Expr::Filter(base, predicates) => {
                let XValue::Nodes(nodes) = self.eval(base, ctx)? else {
                    return Err("Expression must evaluate to a node-set.".to_owned());
                };
                let kept = self.filter(nodes, predicates)?;
                Ok(XValue::Nodes(kept))
            }
            Expr::Path(base, steps) => {
                let start = match &**base {
                    Expr::Call(name, args) if name == "." && args.is_empty() => {
                        XValue::Nodes(vec![ctx.node])
                    }
                    other => self.eval(other, ctx)?,
                };
                let XValue::Nodes(mut current) = start else {
                    return Err("Expression must evaluate to a node-set.".to_owned());
                };
                for step in steps {
                    let mut next: Vec<usize> = Vec::new();
                    for origin in &current {
                        next.extend(self.apply_step(*origin, step)?);
                    }
                    current = self.tree.sort_unique(next);
                }
                Ok(XValue::Nodes(current))
            }
            Expr::Call(name, args) => self.call_function(name, args, ctx),
        }
    }

    /// Evaluates the binary expression with the operator.
    fn eval_binary(
        &self,
        op: BinOp,
        left: &Expr,
        right: &Expr,
        ctx: Context,
    ) -> Result<XValue, String> {
        match op {
            BinOp::Or => {
                let first = self.eval(left, ctx)?;
                if self.bool_of(&first) {
                    return Ok(XValue::Boolean(true));
                }
                let second = self.eval(right, ctx)?;
                Ok(XValue::Boolean(self.bool_of(&second)))
            }
            BinOp::And => {
                let first = self.eval(left, ctx)?;
                if !self.bool_of(&first) {
                    return Ok(XValue::Boolean(false));
                }
                let second = self.eval(right, ctx)?;
                Ok(XValue::Boolean(self.bool_of(&second)))
            }
            BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
                let a = self.eval(left, ctx)?;
                let b = self.eval(right, ctx)?;
                Ok(XValue::Boolean(self.compare(op, &a, &b)))
            }
            BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Mod => {
                let a = self.eval(left, ctx)?;
                let b = self.eval(right, ctx)?;
                let (x, y) = (self.number_of(&a), self.number_of(&b));
                Ok(XValue::Number(match op {
                    BinOp::Add => x + y,
                    BinOp::Sub => x - y,
                    BinOp::Mul => x * y,
                    BinOp::Div => x / y,
                    _ => x % y,
                }))
            }
        }
    }

    /// Keeps the nodes that satisfy the predicates.
    fn filter(&self, nodes: Vec<usize>, predicates: &[Expr]) -> Result<Vec<usize>, String> {
        let mut current = nodes;
        for predicate in predicates {
            let size = current.len();
            let mut kept = Vec::new();
            for (index, node) in current.iter().enumerate() {
                let ctx = Context {
                    node: *node,
                    position: index + 1,
                    size,
                };
                let keep = match self.eval(predicate, ctx)? {
                    XValue::Number(number) => {
                        number.partial_cmp(&((index + 1) as f64)) == Some(std::cmp::Ordering::Equal)
                    }
                    other => self.bool_of(&other),
                };
                if keep {
                    kept.push(*node);
                }
            }
            current = kept;
        }
        Ok(current)
    }

    /// Returns the nodes of the axis from the origin.
    fn axis_nodes(&self, origin: usize, axis: Axis) -> Vec<usize> {
        let tree = self.tree;
        match axis {
            Axis::Child => tree.rec(origin).children.clone(),
            Axis::Attribute => tree.rec(origin).attrs.clone(),
            Axis::SelfAxis => vec![origin],
            Axis::Parent => tree.rec(origin).parent.into_iter().collect(),
            Axis::Descendant => tree.descendants(origin),
            Axis::DescendantOrSelf => {
                let mut all = vec![origin];
                all.extend(tree.descendants(origin));
                all
            }
            Axis::Ancestor => tree.ancestors(origin),
            Axis::AncestorOrSelf => {
                let mut all = vec![origin];
                all.extend(tree.ancestors(origin));
                all
            }
            Axis::FollowingSibling => tree.siblings(origin, true),
            Axis::PrecedingSibling => {
                let mut before = tree.siblings(origin, false);
                before.reverse();
                before
            }
            Axis::Following => {
                let mut out = Vec::new();
                let mut chain = vec![origin];
                chain.extend(tree.ancestors(origin));
                for node in chain {
                    if tree.rec(node).kind == Kind::Attribute {
                        continue;
                    }
                    for sibling in tree.siblings(node, true) {
                        out.push(sibling);
                        out.extend(tree.descendants(sibling));
                    }
                }
                out
            }
            Axis::Preceding => {
                let ancestors = tree.ancestors(origin);
                let mut out = Vec::new();
                let mut chain = vec![origin];
                chain.extend(ancestors.iter().copied());
                for node in chain {
                    if tree.rec(node).kind == Kind::Attribute {
                        continue;
                    }
                    let mut before = tree.siblings(node, false);
                    before.reverse();
                    for sibling in before {
                        let mut subtree = tree.descendants(sibling);
                        subtree.reverse();
                        out.push(sibling);
                        out.extend(subtree);
                    }
                }
                out
            }
        }
    }

    /// Returns whether the node on the axis satisfies the test.
    fn matches(&self, node: usize, axis: Axis, test: &Test) -> bool {
        let rec = self.tree.rec(node);
        let principal = if axis == Axis::Attribute {
            Kind::Attribute
        } else {
            Kind::Element
        };
        match test {
            Test::AnyNode => true,
            Test::Text => matches!(rec.kind, Kind::Text | Kind::CData),
            Test::Comment => rec.kind == Kind::Comment,
            Test::Instruction => rec.kind == Kind::Instruction,
            Test::Star => rec.kind == principal,
            Test::PrefixStar(prefix) => {
                rec.kind == principal
                    && rec
                        .name
                        .split_once(':')
                        .is_some_and(|(found, _)| found == prefix)
            }
            Test::Name(name) => rec.kind == principal && rec.name == *name,
        }
    }

    /// Applies the step to the origin and returns the selected nodes.
    fn apply_step(&self, origin: usize, step: &Step) -> Result<Vec<usize>, String> {
        let candidates: Vec<usize> = self
            .axis_nodes(origin, step.axis)
            .into_iter()
            .filter(|node| self.matches(*node, step.axis, &step.test))
            .collect();
        self.filter(candidates, &step.predicates)
    }

    /// Returns the text of the argument at the index.
    fn text_arg(&self, args: &[Expr], index: usize, ctx: Context) -> Result<String, String> {
        match args.get(index) {
            Some(expr) => {
                let value = self.eval(expr, ctx)?;
                Ok(self.string_of(&value))
            }
            None => Ok(self.tree.string_value(ctx.node)),
        }
    }

    /// Returns the number of the argument at the index.
    fn number_arg(&self, args: &[Expr], index: usize, ctx: Context) -> Result<f64, String> {
        match args.get(index) {
            Some(expr) => {
                let value = self.eval(expr, ctx)?;
                Ok(self.number_of(&value))
            }
            None => Ok(text_number(&self.tree.string_value(ctx.node))),
        }
    }

    /// Returns the first node of the arguments when there is one.
    fn first_node(&self, args: &[Expr], ctx: Context) -> Result<Option<usize>, String> {
        match args.first() {
            Some(expr) => match self.eval(expr, ctx)? {
                XValue::Nodes(nodes) => Ok(nodes.first().copied()),
                _ => Err("Expression must evaluate to a node-set.".to_owned()),
            },
            None => Ok(Some(ctx.node)),
        }
    }

    /// The core functions: `last`, `position`, `count`, `sum`, `name`,
    /// `local-name`, `string`, `concat`, `starts-with`, `ends-with`,
    /// `contains`, `substring`, `substring-before`, `substring-after`,
    /// `string-length`, `normalize-space`, `translate`, `upper-case`,
    /// `lower-case`, `not`, `true`, `false`, `boolean`, `number`, `floor`,
    /// `ceiling` and `round`.
    fn call_function(&self, name: &str, args: &[Expr], ctx: Context) -> Result<XValue, String> {
        let arity_error = || format!("Function '{name}' has an invalid number of arguments.");
        match name {
            "last" => Ok(XValue::Number(ctx.size as f64)),
            "position" => Ok(XValue::Number(ctx.position as f64)),
            "count" => match args.first().map(|e| self.eval(e, ctx)) {
                Some(Ok(XValue::Nodes(nodes))) => Ok(XValue::Number(nodes.len() as f64)),
                Some(Err(error)) => Err(error),
                _ => Err(arity_error()),
            },
            "sum" => match args.first().map(|e| self.eval(e, ctx)) {
                Some(Ok(XValue::Nodes(nodes))) => Ok(XValue::Number(
                    nodes
                        .iter()
                        .map(|id| text_number(&self.tree.string_value(*id)))
                        .sum(),
                )),
                Some(Err(error)) => Err(error),
                _ => Err(arity_error()),
            },
            "name" | "local-name" => {
                let node = self.first_node(args, ctx)?;
                let qualified = node
                    .map(|id| {
                        let rec = self.tree.rec(id);
                        match rec.kind {
                            Kind::Element | Kind::Attribute | Kind::Instruction => rec.name.clone(),
                            _ => String::new(),
                        }
                    })
                    .unwrap_or_default();
                if name == "local-name" {
                    Ok(XValue::Text(
                        qualified
                            .rsplit_once(':')
                            .map_or(qualified.clone(), |(_, local)| local.to_owned()),
                    ))
                } else {
                    Ok(XValue::Text(qualified))
                }
            }
            "string" => Ok(XValue::Text(self.text_arg(args, 0, ctx)?)),
            "concat" => {
                if args.len() < 2 {
                    return Err(arity_error());
                }
                let mut joined = String::new();
                for index in 0..args.len() {
                    joined.push_str(&self.text_arg(args, index, ctx)?);
                }
                Ok(XValue::Text(joined))
            }
            "starts-with" | "ends-with" | "contains" | "substring-before" | "substring-after" => {
                if args.len() != 2 {
                    return Err(arity_error());
                }
                let (hay, needle) = (self.text_arg(args, 0, ctx)?, self.text_arg(args, 1, ctx)?);
                Ok(match name {
                    "starts-with" => XValue::Boolean(hay.starts_with(&needle)),
                    "ends-with" => XValue::Boolean(hay.ends_with(&needle)),
                    "contains" => XValue::Boolean(hay.contains(&needle)),
                    "substring-before" => XValue::Text(
                        hay.find(&needle)
                            .map(|at| hay[..at].to_owned())
                            .unwrap_or_default(),
                    ),
                    _ => XValue::Text(
                        hay.find(&needle)
                            .map(|at| hay[at + needle.len()..].to_owned())
                            .unwrap_or_default(),
                    ),
                })
            }
            "substring" => {
                if args.len() < 2 || args.len() > 3 {
                    return Err(arity_error());
                }
                let text: Vec<char> = self.text_arg(args, 0, ctx)?.chars().collect();
                let start = round_half_up(self.number_arg(args, 1, ctx)?);
                let end = if args.len() == 3 {
                    start + round_half_up(self.number_arg(args, 2, ctx)?)
                } else {
                    f64::INFINITY
                };
                let picked: String = text
                    .iter()
                    .enumerate()
                    .filter(|(index, _)| {
                        let position = (*index + 1) as f64;
                        position >= start && position < end
                    })
                    .map(|(_, c)| *c)
                    .collect();
                Ok(XValue::Text(picked))
            }
            "string-length" => Ok(XValue::Number(
                self.text_arg(args, 0, ctx)?.chars().count() as f64
            )),
            "normalize-space" => {
                let text = self.text_arg(args, 0, ctx)?;
                Ok(XValue::Text(
                    text.split_whitespace().collect::<Vec<_>>().join(" "),
                ))
            }
            "upper-case" => Ok(XValue::Text(self.text_arg(args, 0, ctx)?.to_uppercase())),
            "lower-case" => Ok(XValue::Text(self.text_arg(args, 0, ctx)?.to_lowercase())),
            "translate" => {
                if args.len() != 3 {
                    return Err(arity_error());
                }
                let text = self.text_arg(args, 0, ctx)?;
                let from: Vec<char> = self.text_arg(args, 1, ctx)?.chars().collect();
                let to: Vec<char> = self.text_arg(args, 2, ctx)?.chars().collect();
                let mut out = String::new();
                for c in text.chars() {
                    match from.iter().position(|f| *f == c) {
                        Some(at) => {
                            if let Some(replacement) = to.get(at) {
                                out.push(*replacement);
                            }
                        }
                        None => out.push(c),
                    }
                }
                Ok(XValue::Text(out))
            }
            "not" => match args.first().map(|e| self.eval(e, ctx)) {
                Some(Ok(value)) => Ok(XValue::Boolean(!self.bool_of(&value))),
                Some(Err(error)) => Err(error),
                None => Err(arity_error()),
            },
            "boolean" => match args.first().map(|e| self.eval(e, ctx)) {
                Some(Ok(value)) => Ok(XValue::Boolean(self.bool_of(&value))),
                Some(Err(error)) => Err(error),
                None => Err(arity_error()),
            },
            "true" => Ok(XValue::Boolean(true)),
            "false" => Ok(XValue::Boolean(false)),
            "number" => Ok(XValue::Number(self.number_arg(args, 0, ctx)?)),
            "floor" => Ok(XValue::Number(self.number_arg(args, 0, ctx)?.floor())),
            "ceiling" => Ok(XValue::Number(self.number_arg(args, 0, ctx)?.ceil())),
            "round" => Ok(XValue::Number(round_half_up(
                self.number_arg(args, 0, ctx)?,
            ))),
            _ => Err(format!("Function '{name}' is not supported.")),
        }
    }
}

/// Evaluates `expression` with `context` as the context node and returns the
/// selected nodes in document order.
///
/// # Errors
///
/// A message when the expression is malformed, uses an unsupported function
/// or does not evaluate to a node-set.
pub(crate) fn select(tree: &Tree, context: usize, expression: &str) -> Result<Vec<usize>, String> {
    let mut parser = Parser {
        chars: expression.chars().collect(),
        at: 0,
    };
    let expr = parser.parse_expression()?;
    let evaluator = Evaluator { tree };
    let start = Context {
        node: context,
        position: 1,
        size: 1,
    };
    match evaluator.eval(&expr, start)? {
        XValue::Nodes(nodes) => Ok(nodes),
        _ => Err("Expression must evaluate to a node-set.".to_owned()),
    }
}

/// Document order of two nodes of one tree.
pub(crate) fn document_order(tree: &Tree, left: usize, right: usize) -> Ordering {
    tree.order_key(left).cmp(&tree.order_key(right))
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
