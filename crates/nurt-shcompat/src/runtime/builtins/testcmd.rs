// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-shcompat::runtime::builtins::testcmd
// Responsibility:   The builtins `test` and `[`.
// Dependencies:     set, shell, testexpr
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The builtins `test` and `[`.

use super::set::option_enabled;
use crate::flow::Flow;
use crate::runtime::shell::Shell;
use crate::runtime::testexpr::{compare_numbers, file_compare, file_test, parse_integer};

const UNARY_OPERATORS: [&str; 26] = [
    "-a", "-b", "-c", "-d", "-e", "-f", "-g", "-h", "-k", "-p", "-r", "-s", "-t", "-u", "-w", "-x",
    "-G", "-L", "-N", "-O", "-S", "-z", "-n", "-o", "-v", "-R",
];

const BINARY_OPERATORS: [&str; 14] = [
    "=", "==", "!=", "<", ">", "-eq", "-ne", "-lt", "-le", "-gt", "-ge", "-nt", "-ot", "-ef",
];

type TestResult = Result<bool, String>;

struct Evaluator<'a> {
    shell: &'a mut Shell,
    tokens: &'a [String],
    pos: usize,
}

impl Evaluator<'_> {
    /// Returns the number of the remaining tokens.
    fn remaining(&self) -> usize {
        self.tokens.len() - self.pos
    }

    /// Returns the token at the offset without consuming it.
    fn peek(&self, offset: usize) -> Option<&str> {
        self.tokens.get(self.pos + offset).map(String::as_str)
    }

    /// Returns whether the token at the offset is a binary operator.
    fn is_binary(&self, offset: usize) -> bool {
        self.peek(offset)
            .is_some_and(|token| BINARY_OPERATORS.contains(&token))
    }

    /// Evaluates the or expression of the test.
    fn or(&mut self) -> TestResult {
        let mut value = self.and()?;
        while self.peek(0) == Some("-o") {
            self.pos += 1;
            let right = self.and()?;
            value = value || right;
        }
        Ok(value)
    }

    /// Evaluates the and expression of the test.
    fn and(&mut self) -> TestResult {
        let mut value = self.not()?;
        while self.peek(0) == Some("-a") {
            self.pos += 1;
            let right = self.not()?;
            value = value && right;
        }
        Ok(value)
    }

    /// Evaluates the negation of the test.
    fn not(&mut self) -> TestResult {
        if self.peek(0) == Some("!") && self.remaining() > 1 {
            self.pos += 1;
            return Ok(!self.not()?);
        }
        self.primary()
    }

    /// Evaluates the primary expression of the test.
    fn primary(&mut self) -> TestResult {
        let Some(token) = self.peek(0).map(str::to_owned) else {
            return Err("argument expected".to_owned());
        };
        if token == "(" && self.remaining() >= 3 {
            self.pos += 1;
            let value = self.or()?;
            if self.peek(0) != Some(")") {
                return Err("`)' expected".to_owned());
            }
            self.pos += 1;
            return Ok(value);
        }
        if self.remaining() >= 3 && self.is_binary(1) {
            let operator = self.peek(1).map(str::to_owned).unwrap_or_default();
            let right = self.peek(2).map(str::to_owned).unwrap_or_default();
            self.pos += 3;
            return self.binary(&token, &operator, &right);
        }
        if UNARY_OPERATORS.contains(&token.as_str()) && self.remaining() >= 2 {
            let argument = self.peek(1).map(str::to_owned).unwrap_or_default();
            self.pos += 2;
            return self.unary(&token, &argument);
        }
        self.pos += 1;
        Ok(!token.is_empty())
    }

    /// Evaluates exactly two arguments by the rules of bash: a leading `!`
    /// negates the second argument, otherwise the first must be a unary operator.
    fn two_arguments(&mut self, first: &str, second: &str) -> TestResult {
        if first == "!" {
            return Ok(second.is_empty());
        }
        if UNARY_OPERATORS.contains(&first) {
            return self.unary(first, second);
        }
        Err(format!("{first}: unary operator expected"))
    }

    /// Evaluates exactly three arguments by the rules of bash: a binary
    /// operator in the middle wins, then `-a` and `-o` join two strings, then a
    /// leading `!` or a pair of parentheses.
    fn three_arguments(&mut self, first: &str, second: &str, third: &str) -> TestResult {
        if BINARY_OPERATORS.contains(&second) {
            return self.binary(first, second, third);
        }
        if second == "-a" {
            return Ok(!first.is_empty() && !third.is_empty());
        }
        if second == "-o" {
            return Ok(!first.is_empty() || !third.is_empty());
        }
        if first == "!" {
            return self.two_arguments(second, third).map(|value| !value);
        }
        if first == "(" && third == ")" {
            return Ok(!second.is_empty());
        }
        Err(format!("{second}: binary operator expected"))
    }

    /// Evaluates the unary operator of the test.
    fn unary(&mut self, operator: &str, argument: &str) -> TestResult {
        Ok(match operator {
            "-z" => argument.is_empty(),
            "-n" => !argument.is_empty(),
            "-v" => self.shell.variable_is_set(argument),
            "-o" => option_enabled(self.shell, argument) == Some(true),
            "-R" => self
                .shell
                .state
                .vars
                .snapshot(argument)
                .is_some_and(|variable| variable.nameref && variable.value.is_some()),
            other => file_test(other, argument)
                .ok_or_else(|| format!("{other}: unary operator expected"))?,
        })
    }

    /// Evaluates the binary operator of the test.
    fn binary(&mut self, left: &str, operator: &str, right: &str) -> TestResult {
        Ok(match operator {
            "=" | "==" => left == right,
            "!=" => left != right,
            "<" => left < right,
            ">" => left > right,
            "-nt" | "-ot" | "-ef" => file_compare(operator, left, right).unwrap_or(false),
            _ => {
                let a = parse_integer(left).ok_or_else(|| format!("{left}: integer expected"))?;
                let b = parse_integer(right).ok_or_else(|| format!("{right}: integer expected"))?;
                compare_numbers(operator, a, b)
                    .ok_or_else(|| format!("{operator}: binary operator expected"))?
            }
        })
    }
}

/// Evaluates the arguments of `test`; the result is the status.
fn evaluate(shell: &mut Shell, name: &str, tokens: &[String]) -> i32 {
    if tokens.is_empty() {
        return 1;
    }
    let mut evaluator = Evaluator {
        shell,
        tokens,
        pos: 0,
    };
    let outcome = match tokens {
        [single] => Ok(!single.is_empty()),
        [first, second] => evaluator.two_arguments(first, second),
        [first, second, third] => evaluator.three_arguments(first, second, third),
        _ => evaluator.or().and_then(|value| {
            if evaluator.pos < tokens.len() {
                Err("too many arguments".to_owned())
            } else {
                Ok(value)
            }
        }),
    };
    match outcome {
        Ok(true) => 0,
        Ok(false) => 1,
        Err(message) => {
            evaluator.shell.builtin_error(name, &message);
            2
        }
    }
}

/// The builtin `test`.
pub(crate) fn test(shell: &mut Shell, name: &str, args: &[String]) -> Flow<i32> {
    Ok(evaluate(shell, name, args))
}

/// The builtin `[`.
pub(crate) fn bracket(shell: &mut Shell, name: &str, args: &[String]) -> Flow<i32> {
    match args.split_last() {
        Some((last, init)) if last == "]" => Ok(evaluate(shell, name, init)),
        _ => {
            shell.builtin_error(name, "missing `]'");
            Ok(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::dialect::Dialect;
    use crate::runtime::shell::Shell;

    /// Runs the test with the arguments and returns its status for the tests.
    fn status(args: &[&str]) -> i32 {
        let mut shell = Shell::new(Dialect::Bash, "test", Some(Vec::new()));
        let tokens: Vec<String> = args.iter().map(|a| (*a).to_owned()).collect();
        super::evaluate(&mut shell, "test", &tokens)
    }

    /// Covers the case: evaluates strings and integers.
    #[test]
    fn evaluates_strings_and_integers() {
        assert_eq!(status(&[]), 1);
        assert_eq!(status(&["x"]), 0);
        assert_eq!(status(&[""]), 1);
        assert_eq!(status(&["-n", "x"]), 0);
        assert_eq!(status(&["-z", "x"]), 1);
        assert_eq!(status(&["a", "=", "a"]), 0);
        assert_eq!(status(&["a", "!=", "a"]), 1);
        assert_eq!(status(&["3", "-lt", "10"]), 0);
        assert_eq!(status(&["3", "-gt", "10"]), 1);
        assert_eq!(status(&["abc", "<", "abd"]), 0);
    }

    /// Covers the case: evaluates logic and grouping.
    #[test]
    fn evaluates_logic_and_grouping() {
        assert_eq!(status(&["!", "x"]), 1);
        assert_eq!(status(&["!", "-z", "x"]), 0);
        assert_eq!(status(&["a", "=", "a", "-a", "b", "=", "b"]), 0);
        assert_eq!(status(&["a", "=", "b", "-o", "b", "=", "b"]), 0);
        assert_eq!(status(&["(", "a", "=", "b", ")", "-o", "x"]), 0);
        assert_eq!(status(&["-n"]), 0);
        assert_eq!(status(&["!"]), 0);
    }

    /// Covers the case: reports errors with status two.
    #[test]
    fn reports_errors_with_status_two() {
        assert_eq!(status(&["abc", "-eq", "1"]), 2);
        assert_eq!(status(&["a", "b"]), 2);
        assert_eq!(status(&["-f", "/nonexistent/x"]), 1);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
