// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-shcompat::arith
// Responsibility:   Evaluation of shell arithmetic expressions.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Evaluation of shell arithmetic expressions.
//!
//! The evaluator follows the operators, the precedence and the integer rules of
//! bash: signed 64-bit integers with wrapping, the constants `0x..`, `0..` and
//! `base#digits`, assignments, `++` and `--`, the conditional operator and the
//! comma operator. A variable that holds text is evaluated as an expression.

/// Deepest nesting of variables whose values are expressions.
const MAX_DEPTH: usize = 32;

/// The variables that an expression reads and writes.
pub(crate) trait ArithEnv {
    /// Returns the value of a variable or of an element `name[subscript]`;
    /// the empty string when it is unset.
    ///
    /// # Errors
    ///
    /// Returns the message of the failure, for example an unbound variable.
    fn get_var(&mut self, name: &str, subscript: Option<&str>) -> Result<String, String>;

    /// Assigns a variable or an element `name[subscript]`.
    ///
    /// # Errors
    ///
    /// Returns the message of the failure, for example a read-only variable.
    fn set_var(&mut self, name: &str, subscript: Option<&str>, value: i64) -> Result<(), String>;

    /// Evaluates the subscript of an element once, so that an element that is
    /// read and written (`a[i++]++`) keeps one index. The result is the text
    /// to pass to [`ArithEnv::get_var`] and [`ArithEnv::set_var`]; the default
    /// leaves the text as it is.
    ///
    /// # Errors
    ///
    /// Returns the message of the failure of the evaluation.
    fn canonical_subscript(&mut self, _name: &str, text: &str) -> Result<String, String> {
        Ok(text.to_owned())
    }
}

/// Evaluates `text` and returns its value.
///
/// An empty expression is 0.
///
/// # Errors
///
/// Returns a message in the form `EXPRESSION: problem (error token is "REST")`.
pub(crate) fn evaluate(env: &mut dyn ArithEnv, text: &str) -> Result<i64, String> {
    evaluate_at_depth(env, text, 0)
}

/// Evaluates the expression with the limit of the nesting depth.
fn evaluate_at_depth(env: &mut dyn ArithEnv, text: &str, depth: usize) -> Result<i64, String> {
    if depth > MAX_DEPTH {
        let shown = text.trim();
        return Err(format!(
            "{shown}: expression recursion level exceeded (error token is \"{shown}\")"
        ));
    }
    let mut evaluator = Evaluator {
        env,
        chars: text.chars().collect(),
        pos: 0,
        op_pos: 0,
        depth,
        skip: 0,
        operand_start: 0,
    };
    evaluator.skip_blanks();
    if evaluator.at_end() {
        return Ok(0);
    }
    let result = evaluator.comma().and_then(|value| {
        evaluator.skip_blanks();
        if evaluator.at_end() {
            Ok(value)
        } else {
            let operator_like = evaluator.peek().is_some_and(|c| {
                c.is_alphanumeric() || c == '_' || "+-*/%<>=!~&|^?:,()".contains(c)
            });
            Err(evaluator.fail(if operator_like {
                "arithmetic syntax error in expression"
            } else {
                "arithmetic syntax error: invalid arithmetic operator"
            }))
        }
    });
    result.map_err(|failure| {
        if failure.message.ends_with("unbound variable") || failure.message.is_empty() {
            failure.message
        } else if let Some(complete) = failure.message.strip_prefix('\u{1}') {
            // The message of an expression nested in a variable value is final.
            complete.to_owned()
        } else {
            format!(
                "{}: {}",
                text.trim_start(),
                failure.render(&evaluator.chars)
            )
        }
    })
}

/// A failure with the position of the token where it was detected.
struct Failure {
    message: String,
    token: usize,
}

impl Failure {
    /// Renders the rest of the expression from the failing token.
    fn render(&self, chars: &[char]) -> String {
        let rest: String = chars
            .get(self.token..)
            .unwrap_or_default()
            .iter()
            .collect::<String>()
            .trim_start()
            .to_owned();
        if rest.is_empty() {
            self.message.clone()
        } else {
            format!("{} (error token is \"{rest}\")", self.message)
        }
    }
}

struct Evaluator<'a> {
    env: &'a mut dyn ArithEnv,
    chars: Vec<char>,
    pos: usize,
    /// Position of the operator that was read last.
    op_pos: usize,
    depth: usize,
    skip: usize,
    /// Position where the operand that was read last starts.
    operand_start: usize,
}

/// Operators that assign.
const ASSIGNMENT_OPERATORS: [&str; 11] = [
    "<<=", ">>=", "+=", "-=", "*=", "/=", "%=", "&=", "^=", "|=", "=",
];

impl Evaluator<'_> {
    /// Returns whether the parser reached the end of the expression.
    fn at_end(&self) -> bool {
        self.pos >= self.chars.len()
    }

    /// Returns the current character without consuming it.
    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    /// Returns the character at the offset without consuming it.
    fn peek_at(&self, offset: usize) -> Option<char> {
        self.chars.get(self.pos + offset).copied()
    }

    /// Skips the blank characters.
    fn skip_blanks(&mut self) {
        while self.peek().is_some_and(char::is_whitespace) {
            self.pos += 1;
        }
    }

    /// Builds the failure with the message at the current position.
    fn fail(&self, message: &str) -> Failure {
        Failure {
            message: message.to_owned(),
            token: self.pos,
        }
    }

    /// Builds the failure for the missing operand.
    fn operand_expected(&self) -> Failure {
        Failure {
            message: "arithmetic syntax error: operand expected".to_owned(),
            token: self.op_pos,
        }
    }

    /// Returns whether the remaining input starts with the text.
    fn starts_with(&self, text: &str) -> bool {
        text.chars()
            .enumerate()
            .all(|(offset, c)| self.peek_at(offset) == Some(c))
    }

    /// Returns whether the operator `op` at the position continues into a
    /// longer operator.
    fn extends(&self, op: &str) -> bool {
        let next = self.peek_at(op.chars().count());
        match op {
            "+" => matches!(next, Some('+' | '=')),
            "-" => matches!(next, Some('-' | '=')),
            "*" => matches!(next, Some('*' | '=')),
            "/" | "%" | "^" | "<<" | ">>" => next == Some('='),
            "<" => matches!(next, Some('<' | '=')),
            ">" => matches!(next, Some('>' | '=')),
            "&" => matches!(next, Some('&' | '=')),
            "|" => matches!(next, Some('|' | '=')),
            _ => false,
        }
    }

    /// Consumes the first matching operator of the candidates.
    fn match_op(&mut self, candidates: &[&'static str]) -> Option<&'static str> {
        self.skip_blanks();
        for &candidate in candidates {
            if self.starts_with(candidate) && !self.extends(candidate) {
                self.op_pos = self.pos;
                self.pos += candidate.chars().count();
                return Some(candidate);
            }
        }
        None
    }

    /// Parses the comma operator.
    fn comma(&mut self) -> Result<i64, Failure> {
        let mut value = self.assignment()?;
        while self.match_op(&[","]).is_some() {
            value = self.assignment()?;
        }
        Ok(value)
    }

    /// Reads `name` or `name[subscript]` at the position without moving it.
    fn scan_lvalue(&self) -> Option<(String, Option<String>, usize)> {
        let mut i = self.pos;
        let first = *self.chars.get(i)?;
        if !(first.is_ascii_alphabetic() || first == '_') {
            return None;
        }
        let mut name = String::new();
        while let Some(&c) = self.chars.get(i) {
            if c.is_ascii_alphanumeric() || c == '_' {
                name.push(c);
                i += 1;
            } else {
                break;
            }
        }
        let mut subscript = None;
        if self.chars.get(i) == Some(&'[') {
            let start = i + 1;
            let mut depth = 0_usize;
            let mut j = i;
            loop {
                match *self.chars.get(j)? {
                    '[' => depth += 1,
                    ']' => {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    }
                    _ => {}
                }
                j += 1;
            }
            subscript = Some(
                self.chars
                    .get(start..j)
                    .unwrap_or_default()
                    .iter()
                    .collect::<String>(),
            );
            i = j + 1;
        }
        Some((name, subscript, i))
    }

    /// Parses the assignment operators.
    fn assignment(&mut self) -> Result<i64, Failure> {
        self.skip_blanks();
        let saved = self.pos;
        if let Some((name, subscript, end)) = self.scan_lvalue() {
            self.pos = end;
            if let Some(op) = self.match_op(&ASSIGNMENT_OPERATORS) {
                if op == "=" && self.peek() == Some('=') {
                    self.pos = saved;
                } else {
                    let right = self.assignment()?;
                    return self.apply_assignment(&name, subscript.as_deref(), op, right);
                }
            } else {
                self.pos = saved;
            }
        }
        self.pos = saved;
        self.conditional()
    }

    /// Applies the assignment operator to the variable.
    fn apply_assignment(
        &mut self,
        name: &str,
        subscript: Option<&str>,
        op: &str,
        right: i64,
    ) -> Result<i64, Failure> {
        if self.skip > 0 {
            return Ok(right);
        }
        let canonical = self.canonical(name, subscript)?;
        let subscript = canonical.as_deref();
        let value = if op == "=" {
            right
        } else {
            let current = self.read_variable(name, subscript)?;
            self.binary(op.trim_end_matches('='), current, right)?
        };
        self.env
            .set_var(name, subscript, value)
            .map_err(|message| Failure {
                message,
                token: self.pos,
            })?;
        Ok(value)
    }

    /// Parses the conditional operator.
    fn conditional(&mut self) -> Result<i64, Failure> {
        let condition = self.logical_or()?;
        self.skip_blanks();
        let assignment_ahead =
            ASSIGNMENT_OPERATORS.iter().any(|op| self.starts_with(op)) && !self.starts_with("==");
        if assignment_ahead {
            return Err(self.fail("attempted assignment to non-variable"));
        }
        if self.match_op(&["?"]).is_none() {
            return Ok(condition);
        }
        let take_first = condition != 0;
        if !take_first {
            self.skip += 1;
        }
        let first = self.assignment();
        if !take_first {
            self.skip -= 1;
        }
        let first = first?;
        if self.match_op(&[":"]).is_none() {
            return Err(Failure {
                message: "`:' expected for conditional expression".to_owned(),
                token: self.operand_start,
            });
        }
        if take_first {
            self.skip += 1;
        }
        let second = self.assignment();
        if take_first {
            self.skip -= 1;
        }
        let second = second?;
        Ok(if take_first { first } else { second })
    }

    /// Parses the logical or operator.
    fn logical_or(&mut self) -> Result<i64, Failure> {
        let mut left = self.logical_and()?;
        while self.match_op(&["||"]).is_some() {
            if left != 0 {
                self.skip += 1;
            }
            let right = self.logical_and();
            if left != 0 {
                self.skip -= 1;
            }
            left = i64::from(left != 0 || right? != 0);
        }
        Ok(left)
    }

    /// Parses the logical and operator.
    fn logical_and(&mut self) -> Result<i64, Failure> {
        let mut left = self.bit_or()?;
        while self.match_op(&["&&"]).is_some() {
            if left == 0 {
                self.skip += 1;
            }
            let right = self.bit_or();
            if left == 0 {
                self.skip -= 1;
            }
            left = i64::from(left != 0 && right? != 0);
        }
        Ok(left)
    }

    /// Parses the bitwise or operator.
    fn bit_or(&mut self) -> Result<i64, Failure> {
        let mut left = self.bit_xor()?;
        while self.match_op(&["|"]).is_some() {
            left |= self.bit_xor()?;
        }
        Ok(left)
    }

    /// Parses the bitwise exclusive or operator.
    fn bit_xor(&mut self) -> Result<i64, Failure> {
        let mut left = self.bit_and()?;
        while self.match_op(&["^"]).is_some() {
            left ^= self.bit_and()?;
        }
        Ok(left)
    }

    /// Parses the bitwise and operator.
    fn bit_and(&mut self) -> Result<i64, Failure> {
        let mut left = self.equality()?;
        while self.match_op(&["&"]).is_some() {
            left &= self.equality()?;
        }
        Ok(left)
    }

    /// Parses the equality operators.
    fn equality(&mut self) -> Result<i64, Failure> {
        let mut left = self.relational()?;
        while let Some(op) = self.match_op(&["==", "!="]) {
            let right = self.relational()?;
            left = i64::from(if op == "==" {
                left == right
            } else {
                left != right
            });
        }
        Ok(left)
    }

    /// Parses the relational operators.
    fn relational(&mut self) -> Result<i64, Failure> {
        let mut left = self.shift()?;
        while let Some(op) = self.match_op(&["<=", ">=", "<", ">"]) {
            let right = self.shift()?;
            left = i64::from(match op {
                "<=" => left <= right,
                ">=" => left >= right,
                "<" => left < right,
                _ => left > right,
            });
        }
        Ok(left)
    }

    /// Parses the shift operators.
    fn shift(&mut self) -> Result<i64, Failure> {
        let mut left = self.additive()?;
        while let Some(op) = self.match_op(&["<<", ">>"]) {
            let right = self.additive()?;
            left = self.binary(op, left, right)?;
        }
        Ok(left)
    }

    /// Parses the additive operators.
    fn additive(&mut self) -> Result<i64, Failure> {
        let mut left = self.multiplicative()?;
        while let Some(op) = self.match_op(&["+", "-"]) {
            let right = self.multiplicative()?;
            left = self.binary(op, left, right)?;
        }
        Ok(left)
    }

    /// Parses the multiplicative operators.
    fn multiplicative(&mut self) -> Result<i64, Failure> {
        let mut left = self.power()?;
        while let Some(op) = self.match_op(&["*", "/", "%"]) {
            let right = self.power()?;
            left = self.binary(op, left, right)?;
        }
        Ok(left)
    }

    /// Parses the power operator.
    fn power(&mut self) -> Result<i64, Failure> {
        let base = self.bang_tilde()?;
        if self.match_op(&["**"]).is_some() {
            let exponent = self.power()?;
            return self.binary("**", base, exponent);
        }
        Ok(base)
    }

    /// Parses the logical negation and the bitwise complement.
    fn bang_tilde(&mut self) -> Result<i64, Failure> {
        self.skip_blanks();
        match self.peek() {
            Some('!') if self.peek_at(1) != Some('=') => {
                self.pos += 1;
                Ok(i64::from(self.bang_tilde()? == 0))
            }
            Some('~') => {
                self.pos += 1;
                Ok(!self.bang_tilde()?)
            }
            _ => self.unary(),
        }
    }

    /// Parses the unary operators and the increments.
    fn unary(&mut self) -> Result<i64, Failure> {
        self.skip_blanks();
        if self.starts_with("++") || self.starts_with("--") {
            let delta = if self.starts_with("++") { 1 } else { -1 };
            self.pos += 2;
            self.skip_blanks();
            let Some((name, subscript, end)) = self.scan_lvalue() else {
                return Err(self.operand_expected());
            };
            self.pos = end;
            let subscript = self.canonical(&name, subscript.as_deref())?;
            let current = self.read_variable(&name, subscript.as_deref())?;
            let updated = current.wrapping_add(delta);
            self.store(&name, subscript.as_deref(), updated)?;
            return Ok(updated);
        }
        match self.peek() {
            Some('+') => {
                self.pos += 1;
                self.bang_tilde()
            }
            Some('-') => {
                self.pos += 1;
                Ok(self.bang_tilde()?.wrapping_neg())
            }
            _ => self.primary(),
        }
    }

    /// Evaluates the subscript of an element once; see
    /// [`ArithEnv::canonical_subscript`].
    fn canonical(
        &mut self,
        name: &str,
        subscript: Option<&str>,
    ) -> Result<Option<String>, Failure> {
        match subscript {
            Some(text) if self.skip == 0 => self
                .env
                .canonical_subscript(name, text)
                .map(Some)
                .map_err(|message| Failure {
                    message,
                    token: self.pos,
                }),
            other => Ok(other.map(str::to_owned)),
        }
    }

    /// Stores the value in the variable.
    fn store(&mut self, name: &str, subscript: Option<&str>, value: i64) -> Result<(), Failure> {
        if self.skip > 0 {
            return Ok(());
        }
        self.env
            .set_var(name, subscript, value)
            .map_err(|message| Failure {
                message,
                token: self.pos,
            })
    }

    /// Reads the numeric value of the variable.
    fn read_variable(&mut self, name: &str, subscript: Option<&str>) -> Result<i64, Failure> {
        let text = self
            .env
            .get_var(name, subscript)
            .map_err(|message| Failure {
                message,
                token: self.pos,
            })?;
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return Ok(0);
        }
        if let Ok(number) = parse_constant(trimmed) {
            return Ok(number);
        }
        evaluate_at_depth(self.env, trimmed, self.depth + 1).map_err(|message| Failure {
            message: if message.ends_with("unbound variable") {
                message
            } else {
                format!("\u{1}{message}")
            },
            token: self.chars.len(),
        })
    }

    /// Parses the primary expression: a number, a variable or a group.
    fn primary(&mut self) -> Result<i64, Failure> {
        self.skip_blanks();
        self.operand_start = self.pos;
        match self.peek() {
            None => Err(self.operand_expected()),
            Some('(') => {
                self.pos += 1;
                let value = self.comma()?;
                self.skip_blanks();
                if self.peek() != Some(')') {
                    return Err(self.fail("missing `)'"));
                }
                self.pos += 1;
                Ok(value)
            }
            Some(c) if c.is_ascii_digit() => {
                let start = self.pos;
                while self
                    .peek()
                    .is_some_and(|d| d.is_ascii_alphanumeric() || matches!(d, '#' | '@' | '_'))
                {
                    self.pos += 1;
                }
                let text: String = self
                    .chars
                    .get(start..self.pos)
                    .unwrap_or_default()
                    .iter()
                    .collect();
                parse_constant(&text).map_err(|message| Failure {
                    message,
                    token: start,
                })
            }
            Some(c) if c.is_ascii_alphabetic() || c == '_' => {
                let Some((name, subscript, end)) = self.scan_lvalue() else {
                    let mut ahead = self.pos;
                    while self
                        .chars
                        .get(ahead)
                        .is_some_and(|d| d.is_ascii_alphanumeric() || *d == '_')
                    {
                        ahead += 1;
                    }
                    if self.chars.get(ahead) == Some(&'[') {
                        return Err(Failure {
                            message: "bad array subscript".to_owned(),
                            token: self.operand_start,
                        });
                    }
                    return Err(self.operand_expected());
                };
                self.pos = end;
                self.skip_blanks();
                let subscript = if self.starts_with("++") || self.starts_with("--") {
                    self.canonical(&name, subscript.as_deref())?
                } else {
                    subscript
                };
                let value = self.read_variable(&name, subscript.as_deref())?;
                self.skip_blanks();
                if self.starts_with("++") || self.starts_with("--") {
                    let delta = if self.starts_with("++") { 1 } else { -1 };
                    self.pos += 2;
                    self.store(&name, subscript.as_deref(), value.wrapping_add(delta))?;
                }
                Ok(value)
            }
            Some(_) => Err(self.operand_expected()),
        }
    }

    /// Applies the binary operator to the operands.
    fn binary(&self, op: &str, left: i64, right: i64) -> Result<i64, Failure> {
        Ok(match op {
            "+" => left.wrapping_add(right),
            "-" => left.wrapping_sub(right),
            "*" => left.wrapping_mul(right),
            "/" | "%" => {
                if right == 0 {
                    if self.skip > 0 {
                        return Ok(0);
                    }
                    return Err(Failure {
                        message: "division by 0".to_owned(),
                        token: self.operand_start,
                    });
                }
                if op == "/" {
                    left.wrapping_div(right)
                } else {
                    left.wrapping_rem(right)
                }
            }
            "<<" => left.wrapping_shl(u32::try_from(right).unwrap_or(u32::MAX)),
            ">>" => left.wrapping_shr(u32::try_from(right).unwrap_or(u32::MAX)),
            "&" => left & right,
            "^" => left ^ right,
            "|" => left | right,
            "**" => {
                if right < 0 {
                    if self.skip > 0 {
                        return Ok(0);
                    }
                    return Err(Failure {
                        message: "exponent less than 0".to_owned(),
                        token: self.operand_start,
                    });
                }
                left.wrapping_pow(u32::try_from(right).unwrap_or(u32::MAX))
            }
            _ => {
                return Err(self.fail("arithmetic syntax error: invalid arithmetic operator"));
            }
        })
    }
}

/// Parses an integer constant: decimal, `0x` hexadecimal, `0` octal or `base#digits`.
fn parse_constant(text: &str) -> Result<i64, String> {
    let (radix, digits) = if let Some((base, digits)) = text.split_once('#') {
        let base: u32 = base
            .parse()
            .map_err(|_| "invalid arithmetic base".to_owned())?;
        if !(2..=64).contains(&base) {
            return Err("invalid arithmetic base".to_owned());
        }
        (base, digits)
    } else if let Some(hex) = text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
        (16, hex)
    } else if text.len() > 1 && text.starts_with('0') {
        (8, &text[1..])
    } else {
        (10, text)
    };
    if digits.is_empty() {
        // Bash reads a bare `0x` as 0.
        return if text.eq_ignore_ascii_case("0x") {
            Ok(0)
        } else {
            Err("invalid number".to_owned())
        };
    }
    let mut value = 0_i64;
    for c in digits.chars() {
        let digit = digit_value(c, radix).ok_or_else(|| {
            if c.is_ascii_alphanumeric() {
                "value too great for base".to_owned()
            } else {
                "invalid number".to_owned()
            }
        })?;
        value = value
            .wrapping_mul(i64::from(radix))
            .wrapping_add(i64::from(digit));
    }
    Ok(value)
}

/// Returns the value of the digit in the radix.
fn digit_value(c: char, radix: u32) -> Option<u32> {
    let value = match c {
        '0'..='9' => c as u32 - '0' as u32,
        'a'..='z' => c as u32 - 'a' as u32 + 10,
        'A'..='Z' => {
            if radix <= 36 {
                c as u32 - 'A' as u32 + 10
            } else {
                c as u32 - 'A' as u32 + 36
            }
        }
        '@' => 62,
        '_' => 63,
        _ => return None,
    };
    (value < radix).then_some(value)
}

#[cfg(test)]
mod tests {
    use super::{ArithEnv, evaluate};
    use std::collections::HashMap;

    #[derive(Default)]
    struct Env {
        vars: HashMap<String, String>,
    }

    impl ArithEnv for Env {
        /// Reads the variable for the tests.
        fn get_var(&mut self, name: &str, subscript: Option<&str>) -> Result<String, String> {
            let key = match subscript {
                Some(sub) => format!("{name}[{sub}]"),
                None => name.to_owned(),
            };
            Ok(self.vars.get(&key).cloned().unwrap_or_default())
        }

        /// Writes the variable for the tests.
        fn set_var(
            &mut self,
            name: &str,
            subscript: Option<&str>,
            value: i64,
        ) -> Result<(), String> {
            let key = match subscript {
                Some(sub) => format!("{name}[{sub}]"),
                None => name.to_owned(),
            };
            self.vars.insert(key, value.to_string());
            Ok(())
        }
    }

    /// Evaluates the expression with the empty environment for the tests.
    fn eval(text: &str) -> Result<i64, String> {
        evaluate(&mut Env::default(), text)
    }

    /// Covers the case: evaluates operators with bash precedence.
    #[test]
    fn evaluates_operators_with_bash_precedence() {
        assert_eq!(eval("1 + 2 * 3"), Ok(7));
        assert_eq!(eval("(1 + 2) * 3"), Ok(9));
        assert_eq!(eval("2 ** 3 ** 2"), Ok(512));
        assert_eq!(eval("-2 ** 2"), Ok(4));
        assert_eq!(eval("7 % 3 + 10 / 3"), Ok(4));
        assert_eq!(eval("1 << 4 | 3"), Ok(19));
        assert_eq!(eval("5 > 3 && 2 >= 2"), Ok(1));
        assert_eq!(eval("!0 + ~0"), Ok(0));
        assert_eq!(eval("1 ? 2 : 3"), Ok(2));
        assert_eq!(eval("0 ? 2 : 3, 9"), Ok(9));
    }

    /// Covers the case: reads all constant forms.
    #[test]
    fn reads_all_constant_forms() {
        assert_eq!(eval("0x1f + 010 + 2#101 + 36#z"), Ok(31 + 8 + 5 + 35));
        assert!(eval("09").unwrap_err().contains("value too great for base"));
        assert!(
            eval("2#12")
                .unwrap_err()
                .contains("value too great for base")
        );
    }

    /// Covers the case: assigns and updates variables.
    #[test]
    fn assigns_and_updates_variables() {
        let mut env = Env::default();
        assert_eq!(evaluate(&mut env, "a = 5, a += 2, a++, ++a"), Ok(9));
        assert_eq!(env.vars.get("a").map(String::as_str), Some("9"));
        assert_eq!(evaluate(&mut env, "b[2] = 7"), Ok(7));
        assert_eq!(env.vars.get("b[2]").map(String::as_str), Some("7"));
        assert_eq!(evaluate(&mut env, "a == 9"), Ok(1));
    }

    /// Covers the case: evaluates variables that hold expressions.
    #[test]
    fn evaluates_variables_that_hold_expressions() {
        let mut env = Env::default();
        env.vars.insert("x".to_owned(), "y + 1".to_owned());
        env.vars.insert("y".to_owned(), "4".to_owned());
        assert_eq!(evaluate(&mut env, "x * 2"), Ok(10));
        assert_eq!(evaluate(&mut env, "unset_variable"), Ok(0));
    }

    /// Covers the case: short circuit skips side effects and errors.
    #[test]
    fn short_circuit_skips_side_effects_and_errors() {
        let mut env = Env::default();
        assert_eq!(evaluate(&mut env, "0 && (a = 1)"), Ok(0));
        assert!(!env.vars.contains_key("a"));
        assert_eq!(evaluate(&mut env, "1 || 1 / 0"), Ok(1));
        assert_eq!(evaluate(&mut env, "1 ? 2 : 1 / 0"), Ok(2));
    }

    /// Covers the case: reports errors in the wording of bash.
    #[test]
    fn reports_errors_in_the_wording_of_bash() {
        assert_eq!(
            eval("1 / 0").unwrap_err(),
            "1 / 0: division by 0 (error token is \"0\")"
        );
        assert!(eval("1 +").unwrap_err().contains("operand expected"));
        assert!(
            eval("1 2")
                .unwrap_err()
                .contains("syntax error in expression")
        );
        assert_eq!(eval(""), Ok(0));
        assert_eq!(
            eval("2 ** -1").unwrap_err(),
            "2 ** -1: exponent less than 0 (error token is \"1\")"
        );
    }

    /// Covers the case: wraps on overflow.
    #[test]
    fn wraps_on_overflow() {
        assert_eq!(eval("9223372036854775807 + 1"), Ok(i64::MIN));
        assert_eq!(eval("-9223372036854775807 - 2"), Ok(i64::MAX));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
