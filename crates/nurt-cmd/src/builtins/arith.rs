// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cmd::builtins::arith
// Responsibility:   Expression evaluator of the cmd.exe command set /a.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Expression evaluator of the cmd.exe command `set /a`.
//!
//! The evaluator works on 32-bit signed integers with two's complement
//! wrapping, like cmd.exe. Operators from the highest to the lowest priority:
//!
//! 1. parentheses `( )`;
//! 2. unary `!` `~` `-` (a unary `+` is accepted);
//! 3. `*` `/` `%`;
//! 4. `+` `-`;
//! 5. `<<` `>>` (arithmetic shift, the count is taken modulo 32);
//! 6. `&`;
//! 7. `^`;
//! 8. the bitwise or, written with the vertical bar;
//! 9. the assignments `=` `*=` `/=` `%=` `+=` `-=` `&=` `^=` `<<=` `>>=` and
//!    the compound or-assignment (right associative);
//! 10. the comma (the value of the last expression is the result).
//!
//! Numbers are decimal (`17`), hexadecimal (`0x11`) or octal (`021`). A decimal
//! constant above 2147483647 and a hexadecimal or octal constant above
//! `0xFFFFFFFF` are invalid; hexadecimal and octal constants from 2147483648
//! up to `0xFFFFFFFF` wrap to negative values (`0xFFFFFFFF` is -1). A name is
//! every other run of characters that contains no operator and no white
//! space; its value is the leading number of the variable text, or 0 when the
//! variable is undefined or the text starts with no number. Quotation marks
//! and white space between tokens are ignored.
//!
//! Assignments are stored through [`ArithVariables::set`] at the moment they
//! are evaluated, so a later error leaves the earlier assignments in place.
//!
//! The error codes returned by [`ArithError::errorlevel`] are the values that
//! cmd.exe is expected to set as ERRORLEVEL. They are provisional until the
//! recording of the reference interpreter (oracle) of the compatibility suite
//! confirms them; only the messages are covered by the tests of this module.

/// Access of the evaluator to the environment variables of the interpreter.
pub(crate) trait ArithVariables {
    /// Returns the text of the variable `name`, or `None` when it is not
    /// defined. The implementation compares names without regard to case.
    fn get(&self, name: &str) -> Option<String>;

    /// Stores `value`, written in decimal, as the value of the variable `name`.
    fn set(&mut self, name: &str, value: i32);
}

/// Error of the evaluation of an expression of `set /a`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ArithError {
    /// An operand is missing: `Missing operand.`
    MissingOperand,
    /// Two operands follow each other without an operator: `Missing operator.`
    MissingOperator,
    /// Division or remainder by zero: `Divide by zero error.`
    DivideByZero,
    /// A parenthesis has no partner: `Unbalanced parenthesis.`
    UnbalancedParenthesis,
    /// A numeric constant is not valid: `Invalid number.  Numeric constants ...`
    InvalidNumber,
}

impl ArithError {
    /// Returns the exact message that cmd.exe prints for the error, without a
    /// line terminator.
    pub(crate) fn message(self) -> &'static str {
        match self {
            Self::MissingOperand => "Missing operand.",
            Self::MissingOperator => "Missing operator.",
            Self::DivideByZero => "Divide by zero error.",
            Self::UnbalancedParenthesis => "Unbalanced parenthesis.",
            Self::InvalidNumber => {
                "Invalid number.  Numeric constants are either decimal (17), hexadecimal (0x11), or octal (021)."
            }
        }
    }

    /// Returns the ERRORLEVEL that cmd.exe sets after the error.
    ///
    /// The values are provisional: the recording of the oracle confirms or
    /// replaces them.
    pub(crate) fn errorlevel(self) -> i32 {
        match self {
            Self::MissingOperand => 1_073_750_988,
            Self::MissingOperator => 1_073_750_989,
            Self::UnbalancedParenthesis => 1_073_750_990,
            Self::InvalidNumber => 1_073_750_991,
            Self::DivideByZero => 9167,
        }
    }
}

impl std::fmt::Display for ArithError {
    /// Writes the message of the arithmetic error.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.message())
    }
}

impl std::error::Error for ArithError {}

/// Evaluates the expression `expr` of `set /a` and returns the value of its
/// last expression. Assignments are stored in `vars` as they are evaluated.
///
/// An empty expression is the error `Missing operand.`; the command `set /a`
/// without an expression is rejected by the caller before the call.
pub(crate) fn evaluate(expr: &str, vars: &mut dyn ArithVariables) -> Result<i32, ArithError> {
    let mut parser = Parser {
        toks: tokenize(expr),
        pos: 0,
        depth: 0,
        vars,
    };
    let value = parser.comma()?;
    match parser.toks.get(parser.pos) {
        None => Ok(value),
        Some(Tok::Close) => Err(ArithError::UnbalancedParenthesis),
        Some(_) => Err(ArithError::MissingOperator),
    }
}

/// Binary operator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BinOp {
    /// `+`
    Add,
    /// `-`
    Sub,
    /// `*`
    Mul,
    /// `/`
    Div,
    /// `%`
    Rem,
    /// `<<`
    Shl,
    /// `>>`
    Shr,
    /// `&`
    And,
    /// `^`
    Xor,
    /// `|`
    Or,
}

/// Binary operators grouped by priority, from the lowest to the highest.
const LEVELS: [&[BinOp]; 6] = [
    &[BinOp::Or],
    &[BinOp::Xor],
    &[BinOp::And],
    &[BinOp::Shl, BinOp::Shr],
    &[BinOp::Add, BinOp::Sub],
    &[BinOp::Mul, BinOp::Div, BinOp::Rem],
];

/// Token of an expression.
#[derive(Debug, Clone, PartialEq)]
enum Tok {
    /// Valid numeric constant.
    Num(i32),
    /// Numeric constant that is not valid; the error is raised when the
    /// parser reaches it.
    BadNum,
    /// Variable name.
    Name(String),
    /// Binary operator, which is also the unary `+` or `-` in the operand position.
    Bin(BinOp),
    /// Assignment: `=` (`None`) or a compound operator such as `+=`.
    Assign(Option<BinOp>),
    /// `!`
    Not,
    /// `~`
    Compl,
    /// `(`
    Open,
    /// `)`
    Close,
    /// `,`
    Comma,
    /// A lone `<` or `>`, which is no operator.
    Stray,
}

/// Splits `expr` into tokens.
fn tokenize(expr: &str) -> Vec<Tok> {
    let chars: Vec<char> = expr.chars().collect();
    let mut toks = Vec::new();
    let mut at = 0;
    while let Some(&c) = chars.get(at) {
        if c.is_whitespace() || c == '"' {
            at += 1;
            continue;
        }
        let (tok, used) = lex_one(&chars, at);
        toks.push(tok);
        at += used;
    }
    toks
}

/// Reads the token that starts at `at` and returns it with its length in characters.
fn lex_one(chars: &[char], at: usize) -> (Tok, usize) {
    let c = chars.get(at).copied().unwrap_or(' ');
    let next = chars.get(at + 1).copied();
    let third = chars.get(at + 2).copied();
    match c {
        '(' => (Tok::Open, 1),
        ')' => (Tok::Close, 1),
        ',' => (Tok::Comma, 1),
        '!' => (Tok::Not, 1),
        '~' => (Tok::Compl, 1),
        '=' => (Tok::Assign(None), 1),
        '<' | '>' => lex_shift(c, next, third),
        _ => match binary_of(c) {
            Some(op) if next == Some('=') => (Tok::Assign(Some(op)), 2),
            Some(op) => (Tok::Bin(op), 1),
            None => lex_word(chars, at),
        },
    }
}

/// Returns the binary operator written with the single character `c`.
fn binary_of(c: char) -> Option<BinOp> {
    match c {
        '+' => Some(BinOp::Add),
        '-' => Some(BinOp::Sub),
        '*' => Some(BinOp::Mul),
        '/' => Some(BinOp::Div),
        '%' => Some(BinOp::Rem),
        '&' => Some(BinOp::And),
        '^' => Some(BinOp::Xor),
        '|' => Some(BinOp::Or),
        _ => None,
    }
}

/// Reads `<<`, `>>`, `<<=` or `>>=`; `c` is the first character, `next` and
/// `third` are the two characters after it.
fn lex_shift(c: char, next: Option<char>, third: Option<char>) -> (Tok, usize) {
    let op = if c == '<' { BinOp::Shl } else { BinOp::Shr };
    match (next == Some(c), third == Some('=')) {
        (false, _) => (Tok::Stray, 1),
        (true, true) => (Tok::Assign(Some(op)), 3),
        (true, false) => (Tok::Bin(op), 2),
    }
}

/// Reports whether `c` can be a part of a name or of a numeric constant.
fn is_word_char(c: char) -> bool {
    !(c.is_whitespace() || "\"+-*/%()!~&|^=,<>".contains(c))
}

/// Reads a name or a numeric constant that starts at `at`.
fn lex_word(chars: &[char], at: usize) -> (Tok, usize) {
    let rest = chars.get(at..).unwrap_or(&[]);
    let len = rest.iter().take_while(|c| is_word_char(**c)).count().max(1);
    let text: String = rest.iter().take(len).collect();
    if text.starts_with(|c: char| c.is_ascii_digit()) {
        let tok = parse_literal(&text).map_or(Tok::BadNum, Tok::Num);
        (tok, len)
    } else {
        (Tok::Name(text), len)
    }
}

/// Parses a numeric constant: decimal, hexadecimal (`0x`) or octal (leading 0).
fn parse_literal(text: &str) -> Option<i32> {
    if let Some(hex) = text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
        return parse_radix(hex, 16, true);
    }
    if let Some(octal) = text.strip_prefix('0')
        && !octal.is_empty()
    {
        return parse_radix(octal, 8, true);
    }
    parse_radix(text, 10, false)
}

/// Parses `digits` in `radix`. With `wrap`, values up to `0xFFFFFFFF` wrap to
/// negative numbers; otherwise the value must fit in `i32`.
fn parse_radix(digits: &str, radix: u32, wrap: bool) -> Option<i32> {
    if digits.is_empty() || !digits.chars().all(|c| c.is_digit(radix)) {
        return None;
    }
    let value = u32::from_str_radix(digits, radix).ok()?;
    if wrap {
        Some(num_traits::AsPrimitive::<i32>::as_(value))
    } else {
        i32::try_from(value).ok()
    }
}

/// Converts the text of a variable to a number the way the C function
/// `strtol` does: leading white space and a sign are skipped, the prefix `0x`
/// selects hexadecimal, a leading 0 selects octal, and the conversion stops
/// at the first character that is not a digit. Text with no number is 0.
/// Values out of range are limited to the range of `i32`.
fn variable_value(text: &str) -> i32 {
    let trimmed = text.trim_start();
    let (negative, unsigned) = match trimmed.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, trimmed.strip_prefix('+').unwrap_or(trimmed)),
    };
    let (radix, digits) = split_radix(unsigned);
    let magnitude = digits
        .chars()
        .map_while(|c| c.to_digit(radix))
        .fold(0_u64, |sum, digit| {
            sum.saturating_mul(u64::from(radix))
                .saturating_add(u64::from(digit))
        });
    limit_to_i32(magnitude, negative, radix)
}

/// Splits the radix prefix off the text of a variable.
fn split_radix(text: &str) -> (u32, &str) {
    if let Some(hex) = text.strip_prefix("0x").or_else(|| text.strip_prefix("0X"))
        && hex.starts_with(|c: char| c.is_ascii_hexdigit())
    {
        return (16, hex);
    }
    if text.starts_with('0') {
        (8, text)
    } else {
        (10, text)
    }
}

/// Applies the sign and limits `magnitude` to the range of `i32`. A
/// hexadecimal or octal value up to `0xFFFFFFFF` wraps to a negative number.
fn limit_to_i32(magnitude: u64, negative: bool, radix: u32) -> i32 {
    if negative {
        return match i32::try_from(magnitude) {
            Ok(value) => -value,
            Err(_) => i32::MIN,
        };
    }
    if radix != 10
        && let Ok(word) = u32::try_from(magnitude)
    {
        return num_traits::AsPrimitive::<i32>::as_(word);
    }
    i32::try_from(magnitude).unwrap_or(i32::MAX)
}

/// Applies the binary operator `op`; the arithmetic wraps and the shift count
/// is taken modulo 32.
fn apply(op: BinOp, left: i32, right: i32) -> Result<i32, ArithError> {
    match op {
        BinOp::Add => Ok(left.wrapping_add(right)),
        BinOp::Sub => Ok(left.wrapping_sub(right)),
        BinOp::Mul => Ok(left.wrapping_mul(right)),
        BinOp::Div if right == 0 => Err(ArithError::DivideByZero),
        BinOp::Div => Ok(left.wrapping_div(right)),
        BinOp::Rem if right == 0 => Err(ArithError::DivideByZero),
        BinOp::Rem => Ok(left.wrapping_rem(right)),
        BinOp::Shl => Ok(left.wrapping_shl(num_traits::AsPrimitive::<u32>::as_(right))),
        BinOp::Shr => Ok(left.wrapping_shr(num_traits::AsPrimitive::<u32>::as_(right))),
        BinOp::And => Ok(left & right),
        BinOp::Xor => Ok(left ^ right),
        BinOp::Or => Ok(left | right),
    }
}

/// Recursive descent parser that evaluates the expression while it reads it.
struct Parser<'a> {
    /// Tokens of the expression.
    toks: Vec<Tok>,
    /// Index of the next token.
    pos: usize,
    /// Number of the parentheses that are open.
    depth: usize,
    /// Variables of the interpreter.
    vars: &'a mut dyn ArithVariables,
}

impl Parser<'_> {
    /// Returns the next token without consuming it.
    fn peek(&self) -> Option<&Tok> {
        self.toks.get(self.pos)
    }

    /// Consumes and returns the next token.
    fn advance(&mut self) -> Option<Tok> {
        let tok = self.toks.get(self.pos).cloned();
        if tok.is_some() {
            self.pos += 1;
        }
        tok
    }

    /// Returns the numeric value of the variable `name`.
    fn variable(&self, name: &str) -> i32 {
        self.vars.get(name).map_or(0, |text| variable_value(&text))
    }

    /// Reads expressions separated by commas; the value of the last one is the result.
    fn comma(&mut self) -> Result<i32, ArithError> {
        let mut value = self.assignment()?;
        while matches!(self.peek(), Some(Tok::Comma)) {
            self.pos += 1;
            value = self.assignment()?;
        }
        Ok(value)
    }

    /// Reads an assignment, or an expression when no assignment follows.
    fn assignment(&mut self) -> Result<i32, ArithError> {
        let target = match (self.toks.get(self.pos), self.toks.get(self.pos + 1)) {
            (Some(Tok::Name(name)), Some(Tok::Assign(op))) => Some((name.clone(), *op)),
            _ => None,
        };
        let Some((name, op)) = target else {
            return self.binary(0);
        };
        self.pos += 2;
        let current = self.variable(&name);
        let right = self.assignment()?;
        let value = match op {
            Some(op) => apply(op, current, right)?,
            None => right,
        };
        self.vars.set(&name, value);
        Ok(value)
    }

    /// Reads the binary operators of the priority level `level` of [`LEVELS`]
    /// and, below it, of the higher levels.
    fn binary(&mut self, level: usize) -> Result<i32, ArithError> {
        let Some(ops) = LEVELS.get(level) else {
            return self.unary();
        };
        let mut left = self.binary(level + 1)?;
        while let Some(Tok::Bin(op)) = self.peek().cloned()
            && ops.contains(&op)
        {
            self.pos += 1;
            let right = self.binary(level + 1)?;
            left = apply(op, left, right)?;
        }
        Ok(left)
    }

    /// Reads the unary operators `! ~ -` and `+`, then an operand.
    fn unary(&mut self) -> Result<i32, ArithError> {
        let kind = self.peek().cloned();
        match kind {
            Some(Tok::Not) => {
                self.pos += 1;
                Ok(i32::from(self.unary()? == 0))
            }
            Some(Tok::Compl) => {
                self.pos += 1;
                Ok(!self.unary()?)
            }
            Some(Tok::Bin(BinOp::Sub)) => {
                self.pos += 1;
                Ok(self.unary()?.wrapping_neg())
            }
            Some(Tok::Bin(BinOp::Add)) => {
                self.pos += 1;
                self.unary()
            }
            _ => self.primary(),
        }
    }

    /// Reads a number, a variable or a parenthesized expression.
    fn primary(&mut self) -> Result<i32, ArithError> {
        match self.advance() {
            Some(Tok::Num(value)) => Ok(value),
            Some(Tok::BadNum) => Err(ArithError::InvalidNumber),
            Some(Tok::Name(name)) => Ok(self.variable(&name)),
            Some(Tok::Open) => self.group(),
            Some(Tok::Close) if self.depth == 0 => Err(ArithError::UnbalancedParenthesis),
            _ => Err(ArithError::MissingOperand),
        }
    }

    /// Reads the expression of a parenthesis whose `(` is consumed, and the `)`.
    fn group(&mut self) -> Result<i32, ArithError> {
        self.depth += 1;
        let inner = self.comma();
        self.depth -= 1;
        let value = inner?;
        match self.advance() {
            Some(Tok::Close) => Ok(value),
            None => Err(ArithError::UnbalancedParenthesis),
            Some(_) => Err(ArithError::MissingOperator),
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "tests assert by unwrapping")]
mod tests {
    use super::*;
    use serde::Deserialize;
    use std::collections::{BTreeMap, BTreeSet};

    /// Variable store of the tests; names are kept in upper case.
    #[derive(Default)]
    struct Store {
        /// Current variables.
        vars: BTreeMap<String, String>,
        /// Values stored by assignments.
        assigned: BTreeMap<String, i32>,
    }

    impl ArithVariables for Store {
        /// Returns the value of the variable as text.
        fn get(&self, name: &str) -> Option<String> {
            self.vars.get(&name.to_uppercase()).cloned()
        }

        /// Sets the variable to the number.
        fn set(&mut self, name: &str, value: i32) {
            self.vars.insert(name.to_uppercase(), value.to_string());
            self.assigned.insert(name.to_uppercase(), value);
        }
    }

    /// Row of the case table.
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Case {
        /// Identifier of the case.
        id: String,
        /// Expression.
        expr: String,
        /// Initial variables.
        #[serde(default)]
        vars: BTreeMap<String, String>,
        /// Expected value.
        result: Option<i32>,
        /// Expected message of the error.
        error: Option<String>,
        /// Expected assignments.
        #[serde(default)]
        assigned: BTreeMap<String, i32>,
    }

    /// Case table.
    #[derive(Deserialize)]
    struct Table {
        /// Rows.
        case: Vec<Case>,
    }

    /// Evaluates the expression with an empty store for the tests.
    fn eval(expr: &str) -> Result<i32, ArithError> {
        evaluate(expr, &mut Store::default())
    }

    /// Covers the case: table cases match.
    #[test]
    fn table_cases_match() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tests/cmd/units/set-a.toml"
        );
        let text = std::fs::read_to_string(path).unwrap();
        let table: Table = toml::from_str(&text).unwrap();
        assert!(
            table.case.len() >= 150,
            "the table has {} cases",
            table.case.len()
        );
        let mut ids = BTreeSet::new();
        for case in &table.case {
            assert!(ids.insert(case.id.clone()), "duplicate id {}", case.id);
            let mut store = Store::default();
            for (name, text) in &case.vars {
                store.vars.insert(name.to_uppercase(), text.clone());
            }
            let outcome = evaluate(&case.expr, &mut store);
            match (&case.result, &case.error) {
                (Some(expected), None) => {
                    assert_eq!(outcome, Ok(*expected), "case {}", case.id);
                }
                (None, Some(message)) => {
                    let got = outcome.map_err(ArithError::message);
                    assert_eq!(got, Err(message.as_str()), "case {}", case.id);
                }
                _ => panic!("case {} needs exactly one of result and error", case.id),
            }
            let expected: BTreeMap<String, i32> = case
                .assigned
                .iter()
                .map(|(name, value)| (name.to_uppercase(), *value))
                .collect();
            assert_eq!(store.assigned, expected, "assignments of case {}", case.id);
        }
    }

    /// Covers the case: messages are the texts of cmd.
    #[test]
    fn messages_are_the_texts_of_cmd() {
        assert_eq!(ArithError::MissingOperand.message(), "Missing operand.");
        assert_eq!(ArithError::MissingOperator.message(), "Missing operator.");
        assert_eq!(ArithError::DivideByZero.message(), "Divide by zero error.");
        assert_eq!(
            ArithError::UnbalancedParenthesis.message(),
            "Unbalanced parenthesis."
        );
        assert_eq!(
            ArithError::InvalidNumber.message(),
            "Invalid number.  Numeric constants are either decimal (17), hexadecimal (0x11), or octal (021)."
        );
        assert_eq!(
            ArithError::DivideByZero.to_string(),
            "Divide by zero error."
        );
    }

    /// Covers the case: errorlevels are distinct and not zero.
    #[test]
    fn errorlevels_are_distinct_and_not_zero() {
        let all = [
            ArithError::MissingOperand,
            ArithError::MissingOperator,
            ArithError::DivideByZero,
            ArithError::UnbalancedParenthesis,
            ArithError::InvalidNumber,
        ];
        let levels: BTreeSet<i32> = all.iter().map(|e| e.errorlevel()).collect();
        assert_eq!(levels.len(), all.len());
        assert!(levels.iter().all(|level| *level != 0));
    }

    /// Covers the case: quotation marks are ignored.
    #[test]
    fn quotation_marks_are_ignored() {
        assert_eq!(eval("\"1+2\""), Ok(3));
        assert_eq!(eval("\"x=4\" "), Ok(4));
    }

    /// Covers the case: unary plus is accepted.
    #[test]
    fn unary_plus_is_accepted() {
        assert_eq!(eval("+5"), Ok(5));
        assert_eq!(eval("5++3"), Ok(8));
    }

    /// Covers the case: shift count is taken modulo 32.
    #[test]
    fn shift_count_is_taken_modulo_32() {
        assert_eq!(eval("1<<32"), Ok(1));
        assert_eq!(eval("1<<33"), Ok(2));
        assert_eq!(eval("-16>>33"), Ok(-8));
    }

    /// Covers the case: minimum divided by minus one wraps.
    #[test]
    fn minimum_divided_by_minus_one_wraps() {
        let mut store = Store::default();
        store.vars.insert("M".into(), "-2147483648".into());
        assert_eq!(evaluate("m/-1", &mut store), Ok(i32::MIN));
        assert_eq!(evaluate("m%-1", &mut store), Ok(0));
    }

    /// Covers the case: lone angle bracket is not an operator.
    #[test]
    fn lone_angle_bracket_is_not_an_operator() {
        assert_eq!(eval("1<2"), Err(ArithError::MissingOperator));
        assert_eq!(eval("<2"), Err(ArithError::MissingOperand));
        assert_eq!(eval("1>"), Err(ArithError::MissingOperator));
    }

    /// Covers the case: parenthesis errors depend on the position.
    #[test]
    fn parenthesis_errors_depend_on_the_position() {
        assert_eq!(eval(")"), Err(ArithError::UnbalancedParenthesis));
        assert_eq!(eval("(1+)"), Err(ArithError::MissingOperand));
        assert_eq!(eval("(1 2)"), Err(ArithError::MissingOperator));
        assert_eq!(eval("()"), Err(ArithError::MissingOperand));
        assert_eq!(eval("(1,2)+3"), Ok(5));
    }

    /// Covers the case: error in the second expression keeps the first assignment.
    #[test]
    fn error_in_the_second_expression_keeps_the_first_assignment() {
        let mut store = Store::default();
        assert_eq!(
            evaluate("a=1,b=1/0", &mut store),
            Err(ArithError::DivideByZero)
        );
        assert_eq!(store.assigned.get("A"), Some(&1));
        assert_eq!(store.assigned.get("B"), None);
    }

    #[test]
    #[allow(
        clippy::cognitive_complexity,
        reason = "the function handles the cases of the syntax or of the command one after another"
    )]
    /// Covers the case: the value of a variable is read the way strtol reads it.
    fn variable_value_follows_strtol() {
        assert_eq!(variable_value(""), 0);
        assert_eq!(variable_value("abc"), 0);
        assert_eq!(variable_value("12abc"), 12);
        assert_eq!(variable_value("  7"), 7);
        assert_eq!(variable_value("-5"), -5);
        assert_eq!(variable_value("+5"), 5);
        assert_eq!(variable_value("- 5"), 0);
        assert_eq!(variable_value("0x1F"), 31);
        assert_eq!(variable_value("0X1f"), 31);
        assert_eq!(variable_value("0x"), 0);
        assert_eq!(variable_value("0xg"), 0);
        assert_eq!(variable_value("010"), 8);
        assert_eq!(variable_value("08"), 0);
        assert_eq!(variable_value("0789"), 7);
        assert_eq!(variable_value("3.9"), 3);
        assert_eq!(variable_value("1+2"), 1);
        assert_eq!(variable_value("2147483647"), i32::MAX);
        assert_eq!(variable_value("2147483648"), i32::MAX);
        assert_eq!(variable_value("99999999999999999999999"), i32::MAX);
        assert_eq!(variable_value("-2147483648"), i32::MIN);
        assert_eq!(variable_value("-99999999999"), i32::MIN);
        assert_eq!(variable_value("0xFFFFFFFF"), -1);
        assert_eq!(variable_value("0x1FFFFFFFF"), i32::MAX);
    }

    /// Covers the case: literal parser covers the limits.
    #[test]
    fn literal_parser_covers_the_limits() {
        assert_eq!(parse_literal("0"), Some(0));
        assert_eq!(parse_literal("00"), Some(0));
        assert_eq!(parse_literal("2147483647"), Some(i32::MAX));
        assert_eq!(parse_literal("2147483648"), None);
        assert_eq!(parse_literal("0x80000000"), Some(i32::MIN));
        assert_eq!(parse_literal("0x100000000"), None);
        assert_eq!(parse_literal("0x"), None);
        assert_eq!(parse_literal("08"), None);
        assert_eq!(parse_literal("1_0"), None);
        assert_eq!(parse_literal("\u{661}"), None);
    }

    /// Covers the case: names may contain punctuation.
    #[test]
    fn names_may_contain_punctuation() {
        let mut store = Store::default();
        store.vars.insert("A.B".into(), "6".into());
        store.vars.insert("C#".into(), "7".into());
        assert_eq!(evaluate("a.b*c#", &mut store), Ok(42));
    }

    /// Covers the case: assignment reads the variable before the right side.
    #[test]
    fn assignment_reads_the_variable_before_the_right_side() {
        let mut store = Store::default();
        store.vars.insert("X".into(), "1".into());
        assert_eq!(evaluate("x+=x=10", &mut store), Ok(11));
        assert_eq!(store.assigned.get("X"), Some(&11));
    }

    /// Covers the case: assignment through the trait object is case insensitive.
    #[test]
    fn assignment_through_the_trait_object_is_case_insensitive() {
        let mut store = Store::default();
        let vars: &mut dyn ArithVariables = &mut store;
        assert_eq!(evaluate("Total=2", vars), Ok(2));
        assert_eq!(evaluate("TOTAL*5", vars), Ok(10));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
