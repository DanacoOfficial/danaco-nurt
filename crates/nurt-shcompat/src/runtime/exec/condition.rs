// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-shcompat::runtime::exec::condition
// Responsibility:   Evaluation of the conditional expression `[[ ... ]]`.
// Dependencies:     expand, pattern, shell, testexpr
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Evaluation of the conditional expression `[[ ... ]]`.

use std::collections::BTreeMap;

use regex::RegexBuilder;

use crate::ast::CondExpr;
use crate::expand::{arithmetic, arithmetic_prefixed, expand_pattern, expand_regex, expand_word};
use crate::flow::{Flow, Interrupt};
use crate::pattern::Pattern;
use crate::runtime::builtins;
use crate::runtime::shell::Shell;
use crate::runtime::testexpr::{compare_numbers, file_compare, file_test};
use crate::vars::Value;

impl Shell {
    /// Evaluates a conditional expression and returns a status: 0 for true,
    /// 1 for false and 2 for an error.
    pub(crate) fn eval_cond(&mut self, expression: &CondExpr) -> Flow<i32> {
        match expression {
            CondExpr::Word(word) => {
                let text = expand_word(self, word)?;
                self.trace_text(&format!("[[ {text} ]]"));
                Ok(i32::from(text.is_empty()))
            }
            CondExpr::Group(inner) => self.eval_cond(inner),
            CondExpr::Not(inner) => Ok(match self.eval_cond(inner)? {
                0 => 1,
                1 => 0,
                other => other,
            }),
            CondExpr::And(left, right) => {
                let first = self.eval_cond(left)?;
                if first != 0 {
                    return Ok(first);
                }
                self.eval_cond(right)
            }
            CondExpr::Or(left, right) => {
                let first = self.eval_cond(left)?;
                if first == 0 {
                    return Ok(0);
                }
                let second = self.eval_cond(right)?;
                Ok(if first == 2 && second == 1 { 2 } else { second })
            }
            CondExpr::Unary { op, arg } => {
                let text = expand_word(self, arg)?;
                self.trace_text(&format!("[[ {op} {text} ]]"));
                Ok(i32::from(!self.cond_unary(op, &text)))
            }
            CondExpr::Binary { op, lhs, rhs } => self.cond_binary(op, lhs, rhs),
        }
    }

    /// Evaluates the unary operator of the conditional expression.
    fn cond_unary(&mut self, op: &str, text: &str) -> bool {
        match op {
            "-z" => text.is_empty(),
            "-n" => !text.is_empty(),
            "-v" => self.variable_is_set(text),
            "-o" => builtins::option_enabled(self, text) == Some(true),
            "-R" => self
                .state
                .vars
                .snapshot(text)
                .is_some_and(|variable| variable.nameref && variable.value.is_some()),
            other => file_test(other, text).unwrap_or(false),
        }
    }

    /// Returns whether a variable or an array element is set.
    pub(crate) fn variable_is_set(&mut self, text: &str) -> bool {
        if let Some(open) = text.find('[')
            && let Some(subscript) = text[open + 1..].strip_suffix(']')
        {
            let name = &text[..open];
            if subscript == "@" || subscript == "*" {
                return self
                    .state
                    .vars
                    .get(name)
                    .is_some_and(|variable| variable.value.is_some());
            }
            let assoc = matches!(
                self.state
                    .vars
                    .get(name)
                    .and_then(|variable| variable.value.as_ref()),
                Some(Value::Assoc(_))
            );
            if assoc {
                return self.state.vars.element_by_key(name, subscript).is_some();
            }
            let Ok(mut index) = arithmetic(self, subscript) else {
                return false;
            };
            if index < 0 {
                index += self.state.vars.max_index(name).unwrap_or(-1) + 1;
            }
            return self.state.vars.element_by_index(name, index).is_some();
        }
        if !text.is_empty() && text.chars().all(|c| c.is_ascii_digit()) {
            return text
                .parse::<usize>()
                .ok()
                .is_some_and(|number| number == 0 || number <= self.state.positional.len());
        }
        self.state.get_var(text).is_some() || self.state.vars.is_set(text)
    }

    /// Evaluates the binary operator of the conditional expression.
    fn cond_binary(
        &mut self,
        op: &str,
        lhs: &crate::ast::Word,
        rhs: &crate::ast::Word,
    ) -> Flow<i32> {
        match op {
            "==" | "=" | "!=" => {
                let left = expand_word(self, lhs)?;
                let pattern = expand_pattern(self, rhs)?;
                self.trace_text(&format!("[[ {left} {op} {pattern} ]]"));
                let nocase = self.state.options.shopt("nocasematch");
                let matched = Pattern::parse(&pattern, true, nocase).matches(&left);
                Ok(i32::from(matched == (op == "!=")))
            }
            "=~" => self.cond_regex(lhs, rhs),
            "<" | ">" => {
                let left = expand_word(self, lhs)?;
                let right = expand_word(self, rhs)?;
                let holds = if op == "<" {
                    left < right
                } else {
                    left > right
                };
                Ok(i32::from(!holds))
            }
            "-nt" | "-ot" | "-ef" => {
                let left = expand_word(self, lhs)?;
                let right = expand_word(self, rhs)?;
                Ok(i32::from(!file_compare(op, &left, &right).unwrap_or(false)))
            }
            _ => {
                let left_text = expand_word(self, lhs)?;
                let right_text = expand_word(self, rhs)?;
                self.trace_text(&format!("[[ {left_text} {op} {right_text} ]]"));
                // An error in an operand makes the test fail; the script goes on.
                let left = match arithmetic_prefixed(self, &left_text, "[[: ") {
                    Ok(value) => value,
                    Err(Interrupt::Discard(_)) => return Ok(1),
                    Err(other) => return Err(other),
                };
                let right = match arithmetic_prefixed(self, &right_text, "[[: ") {
                    Ok(value) => value,
                    Err(Interrupt::Discard(_)) => return Ok(1),
                    Err(other) => return Err(other),
                };
                match compare_numbers(op, left, right) {
                    Some(result) => Ok(i32::from(!result)),
                    None => {
                        self.error(&format!("conditional binary operator expected: {op}"));
                        Ok(2)
                    }
                }
            }
        }
    }

    /// Evaluates the regular expression match of the conditional expression.
    fn cond_regex(&mut self, lhs: &crate::ast::Word, rhs: &crate::ast::Word) -> Flow<i32> {
        let text = expand_word(self, lhs)?;
        let pattern = expand_regex(self, rhs)?;
        let nocase = self.state.options.shopt("nocasematch");
        let compiled = RegexBuilder::new(&pattern).case_insensitive(nocase).build();
        match compiled {
            Ok(regex) => match regex.captures(&text) {
                Some(captures) => {
                    let groups: BTreeMap<i64, String> = (0..captures.len())
                        .map(|index| {
                            (
                                i64::try_from(index).unwrap_or(0),
                                captures
                                    .get(index)
                                    .map_or_else(String::new, |found| found.as_str().to_owned()),
                            )
                        })
                        .collect();
                    self.state
                        .vars
                        .set_value("BASH_REMATCH", Value::Indexed(groups))
                        .ok();
                    Ok(0)
                }
                None => {
                    self.state
                        .vars
                        .set_value("BASH_REMATCH", Value::Indexed(BTreeMap::new()))
                        .ok();
                    Ok(1)
                }
            },
            Err(error) => {
                self.error(&format!(
                    "[[: invalid regular expression `{pattern}': {error}"
                ));
                Ok(2)
            }
        }
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
