// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-shcompat::parser::cond
// Responsibility:   Parsing of the conditional expression `[[ ... ]]`.
// Dependencies:     ast, parser, parser::word
// Author:           Danaco Official
// Version:          0.1.6, 2026-12-03
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Parsing of the conditional expression `[[ ... ]]`.

use super::Parser;
use super::word::Stop;
use crate::ast::{CondExpr, Word};
use crate::error::ParseError;

/// Unary operators of `[[ ]]`.
const UNARY_OPERATORS: [&str; 26] = [
    "-a", "-b", "-c", "-d", "-e", "-f", "-g", "-h", "-k", "-p", "-r", "-s", "-t", "-u", "-w", "-x",
    "-G", "-L", "-N", "-O", "-S", "-z", "-n", "-o", "-v", "-R",
];

/// Binary operators of `[[ ]]` that are words.
const BINARY_OPERATORS: [&str; 13] = [
    "==", "=", "!=", "=~", "-eq", "-ne", "-lt", "-le", "-gt", "-ge", "-nt", "-ot", "-ef",
];

impl Parser {
    /// Reads the expression after `[[` and the closing `]]`.
    pub(super) fn parse_cond_expression(&mut self) -> Result<CondExpr, ParseError> {
        self.depth += 1;
        self.check_depth()?;
        let expression = self.cond_or()?;
        self.cond_skip();
        if !self.cond_at_close() {
            return Err(self.token_err());
        }
        self.bump();
        self.bump();
        self.depth -= 1;
        Ok(expression)
    }

    fn cond_skip(&mut self) {
        self.skip_newlines();
    }

    fn cond_at_close(&self) -> bool {
        self.starts_with("]]")
            && matches!(
                self.peek_at(2),
                None | Some(' ' | '\t' | '\n' | ';' | '&' | '|' | ')' | '<' | '>')
            )
    }

    fn cond_or(&mut self) -> Result<CondExpr, ParseError> {
        let mut left = self.cond_and()?;
        loop {
            self.cond_skip();
            if self.starts_with("||") {
                self.bump();
                self.bump();
                let right = self.cond_and()?;
                left = CondExpr::Or(Box::new(left), Box::new(right));
            } else {
                return Ok(left);
            }
        }
    }

    fn cond_and(&mut self) -> Result<CondExpr, ParseError> {
        let mut left = self.cond_not()?;
        loop {
            self.cond_skip();
            if self.starts_with("&&") {
                self.bump();
                self.bump();
                let right = self.cond_not()?;
                left = CondExpr::And(Box::new(left), Box::new(right));
            } else {
                return Ok(left);
            }
        }
    }

    fn cond_not(&mut self) -> Result<CondExpr, ParseError> {
        self.cond_skip();
        if self.peek() == Some('!') && matches!(self.peek_at(1), Some(' ' | '\t' | '\n')) {
            self.bump();
            let inner = self.cond_not()?;
            return Ok(CondExpr::Not(Box::new(inner)));
        }
        self.cond_primary()
    }

    fn cond_word(&mut self, stop: &Stop) -> Result<Word, ParseError> {
        self.cond_skip();
        let parts = self.parse_parts(stop, false, false)?;
        let word = Word::new(parts);
        if word.is_empty() {
            return Err(self.token_err());
        }
        Ok(word)
    }

    fn cond_at_end_of_operand(&mut self) -> bool {
        self.cond_skip();
        self.cond_at_close()
            || self.starts_with("&&")
            || self.starts_with("||")
            || self.peek() == Some(')')
    }

    fn cond_primary(&mut self) -> Result<CondExpr, ParseError> {
        self.cond_skip();
        if self.peek() == Some('(') {
            self.bump();
            let inner = self.cond_or()?;
            self.cond_skip();
            if self.peek() != Some(')') {
                return Err(self.token_err());
            }
            self.bump();
            return Ok(inner);
        }
        if self.cond_at_close() {
            return Err(self.token_err());
        }
        let first = self.cond_word(&Stop::Cond)?;
        let first_text = first.plain_text().map(str::to_owned);
        if let Some(text) = &first_text {
            if UNARY_OPERATORS.contains(&text.as_str()) && !self.cond_at_end_of_operand() {
                let next_is_binary = self.cond_next_is_binary();
                if !next_is_binary {
                    let arg = self.cond_word(&Stop::Cond)?;
                    return Ok(CondExpr::Unary {
                        op: text.clone(),
                        arg,
                    });
                }
            }
        }
        if self.cond_at_end_of_operand() {
            return Ok(CondExpr::Word(first));
        }
        if matches!(self.peek(), Some('<' | '>')) {
            let op = self.bump().map(String::from).unwrap_or_default();
            let rhs = self.cond_word(&Stop::Cond)?;
            return Ok(CondExpr::Binary {
                op,
                lhs: first,
                rhs,
            });
        }
        let op_word = self.cond_word(&Stop::Cond)?;
        let Some(op) = op_word
            .plain_text()
            .filter(|text| BINARY_OPERATORS.contains(text))
            .map(str::to_owned)
        else {
            return Err(self.token_err());
        };
        let rhs = if op == "=~" {
            self.cond_word(&Stop::Regex)?
        } else {
            self.cond_word(&Stop::Cond)?
        };
        Ok(CondExpr::Binary {
            op,
            lhs: first,
            rhs,
        })
    }

    /// Returns whether the word that follows is a binary operator, so that a
    /// unary operator name before it is an ordinary operand.
    fn cond_next_is_binary(&mut self) -> bool {
        let saved = (self.pos, self.line);
        self.cond_skip();
        let mut next = String::new();
        let mut i = self.pos;
        while let Some(&c) = self.src.get(i) {
            if matches!(c, ' ' | '\t' | '\n') {
                break;
            }
            next.push(c);
            i += 1;
        }
        self.pos = saved.0;
        self.line = saved.1;
        BINARY_OPERATORS.contains(&next.as_str()) || next == "<" || next == ">"
    }
}

#[cfg(test)]
mod tests {
    use crate::ast::{Command, Compound, CondExpr};
    use crate::dialect::Dialect;
    use crate::parser::parse;

    fn condition(text: &str) -> CondExpr {
        let program = parse(text, Dialect::Bash).unwrap();
        match &program.items[0].and_or.first.commands[0] {
            Command::Compound(compound) => match &compound.kind {
                Compound::Cond(expression) => expression.clone(),
                other => panic!("unexpected {other:?}"),
            },
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn reads_unary_binary_and_words() {
        assert!(matches!(condition("[[ -f x ]]"), CondExpr::Unary { .. }));
        assert!(matches!(
            condition("[[ a == b* ]]"),
            CondExpr::Binary { .. }
        ));
        assert!(matches!(condition("[[ $a ]]"), CondExpr::Word(_)));
        assert!(matches!(condition("[[ -z ]]"), CondExpr::Word(_)));
    }

    #[test]
    fn reads_logical_operators_and_grouping() {
        assert!(matches!(condition("[[ a && b || c ]]"), CondExpr::Or(..)));
        assert!(matches!(condition("[[ ! -e x ]]"), CondExpr::Not(_)));
        assert!(matches!(
            condition("[[ ( a || b ) && c ]]"),
            CondExpr::And(..)
        ));
    }

    #[test]
    fn reads_regular_expressions_with_parentheses() {
        match condition("[[ $x =~ ^(a|b)+$ ]]") {
            CondExpr::Binary { op, rhs, .. } => {
                assert_eq!(op, "=~");
                assert_eq!(rhs.static_text().as_deref(), Some("^(a|b)+$"));
            }
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn reads_extglob_patterns() {
        assert!(matches!(
            condition("[[ $f == @(a|b).txt ]]"),
            CondExpr::Binary { .. }
        ));
    }

    #[test]
    fn rejects_missing_terminator() {
        assert!(parse("[[ a == b", Dialect::Bash).is_err());
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
