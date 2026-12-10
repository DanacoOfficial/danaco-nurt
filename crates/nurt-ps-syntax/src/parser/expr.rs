// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-syntax::parser::expr
// Responsibility:   Expressions of the PowerShell parser.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Expressions: operators with the precedence of PowerShell, member access,
//! indexing, casts, strings, arrays and hashtables.
//!
//! From the lowest to the highest precedence: `?:`, `??`, `-and -or -xor`,
//! `-band -bor -bxor -shl -shr`, the comparison operators together with
//! `-is -isnot -as -join -split`, `+ -`, `* / %`, `-f`, `..`, the comma
//! operator, the unary operators and casts, then member access, indexing and
//! the postfix `++ --`.

use std::sync::Arc;

use super::Parser;
use crate::ast::{
    ArrayExpressionAst, ArrayLiteralAst, AttributeBaseAst, AttributedExpressionAst,
    BinaryExpressionAst, BinaryOperator, ConstantExpressionAst, ConvertExpressionAst,
    ErrorStatementAst, ExpandablePart, ExpandableStringExpressionAst, ExpressionAst, HashtableAst,
    IndexExpressionAst, InvokeMemberExpressionAst, MemberExpressionAst, ParenExpressionAst,
    PipelineBaseAst, ScriptBlockExpressionAst, StatementAst, StringConstantExpressionAst,
    StringConstantType, SubExpressionAst, TernaryExpressionAst, TypeExpressionAst,
    UnaryExpressionAst, UnaryOperator, UsingExpressionAst, VariableExpressionAst,
};
use crate::lexer::{Mode, negate_constant, unescape_expandable};
use crate::literal::ScopeQualifier;
use crate::position::Span;
use crate::token::{Token, TokenKind, TokenValue};

const LOGICAL: &[TokenKind] = &[TokenKind::And, TokenKind::Or, TokenKind::Xor];
const BITWISE: &[TokenKind] = &[
    TokenKind::Band,
    TokenKind::Bor,
    TokenKind::Bxor,
    TokenKind::Shl,
    TokenKind::Shr,
];
const COMPARISON: &[TokenKind] = &[
    TokenKind::Ieq,
    TokenKind::Ine,
    TokenKind::Ige,
    TokenKind::Igt,
    TokenKind::Ilt,
    TokenKind::Ile,
    TokenKind::Ilike,
    TokenKind::Inotlike,
    TokenKind::Imatch,
    TokenKind::Inotmatch,
    TokenKind::Ireplace,
    TokenKind::Icontains,
    TokenKind::Inotcontains,
    TokenKind::Iin,
    TokenKind::Inotin,
    TokenKind::Isplit,
    TokenKind::Ceq,
    TokenKind::Cne,
    TokenKind::Cge,
    TokenKind::Cgt,
    TokenKind::Clt,
    TokenKind::Cle,
    TokenKind::Clike,
    TokenKind::Cnotlike,
    TokenKind::Cmatch,
    TokenKind::Cnotmatch,
    TokenKind::Creplace,
    TokenKind::Ccontains,
    TokenKind::Cnotcontains,
    TokenKind::Cin,
    TokenKind::Cnotin,
    TokenKind::Csplit,
    TokenKind::Is,
    TokenKind::IsNot,
    TokenKind::As,
    TokenKind::Join,
];
const ADDITIVE: &[TokenKind] = &[TokenKind::Plus, TokenKind::Minus];
const MULTIPLICATIVE: &[TokenKind] = &[TokenKind::Multiply, TokenKind::Divide, TokenKind::Rem];
const FORMAT: &[TokenKind] = &[TokenKind::Format];
const RANGE: &[TokenKind] = &[TokenKind::DotDot];

/// Returns the binary operator of the token kind.
fn binary_operator(kind: TokenKind) -> Option<BinaryOperator> {
    use BinaryOperator as B;
    use TokenKind as K;
    Some(match kind {
        K::And => B::And,
        K::Or => B::Or,
        K::Xor => B::Xor,
        K::Band => B::Band,
        K::Bor => B::Bor,
        K::Bxor => B::Bxor,
        K::Shl => B::Shl,
        K::Shr => B::Shr,
        K::Plus => B::Plus,
        K::Minus => B::Minus,
        K::Multiply => B::Multiply,
        K::Divide => B::Divide,
        K::Rem => B::Rem,
        K::Format => B::Format,
        K::DotDot => B::DotDot,
        K::Join => B::Join,
        K::Is => B::Is,
        K::IsNot => B::IsNot,
        K::As => B::As,
        K::QuestionQuestion => B::QuestionQuestion,
        K::Ieq => B::Ieq,
        K::Ine => B::Ine,
        K::Ige => B::Ige,
        K::Igt => B::Igt,
        K::Ilt => B::Ilt,
        K::Ile => B::Ile,
        K::Ilike => B::Ilike,
        K::Inotlike => B::Inotlike,
        K::Imatch => B::Imatch,
        K::Inotmatch => B::Inotmatch,
        K::Ireplace => B::Ireplace,
        K::Icontains => B::Icontains,
        K::Inotcontains => B::Inotcontains,
        K::Iin => B::Iin,
        K::Inotin => B::Inotin,
        K::Isplit => B::Isplit,
        K::Ceq => B::Ceq,
        K::Cne => B::Cne,
        K::Cge => B::Cge,
        K::Cgt => B::Cgt,
        K::Clt => B::Clt,
        K::Cle => B::Cle,
        K::Clike => B::Clike,
        K::Cnotlike => B::Cnotlike,
        K::Cmatch => B::Cmatch,
        K::Cnotmatch => B::Cnotmatch,
        K::Creplace => B::Creplace,
        K::Ccontains => B::Ccontains,
        K::Cnotcontains => B::Cnotcontains,
        K::Cin => B::Cin,
        K::Cnotin => B::Cnotin,
        K::Csplit => B::Csplit,
        _ => return None,
    })
}

/// Byte range of the text between the quotes of a string token.
fn string_body_range(token: &Token, source: &str, here: bool) -> (usize, usize) {
    let start = token.span.start.offset as usize;
    let end = token.span.end.offset as usize;
    let text = source.get(start..end).unwrap_or("");
    if here {
        let mut chars = text.char_indices().skip(2).peekable();
        let mut body_start = end;
        while let Some((index, c)) = chars.next() {
            if c == '\n' {
                body_start = start + index + 1;
                break;
            }
            if c == '\r' {
                let extra = usize::from(matches!(chars.peek(), Some((_, '\n'))));
                body_start = start + index + 1 + extra;
                break;
            }
        }
        if token.flags.has_error || body_start >= end {
            return (body_start.min(end), end);
        }
        let footer = text.chars().rev().nth(1).map_or(1, char::len_utf8) + 1;
        let mut body_end = end.saturating_sub(footer);
        let before = source.get(body_start..body_end).unwrap_or("");
        if before.ends_with("\r\n") {
            body_end -= 2;
        } else if before.ends_with('\n') || before.ends_with('\r') {
            body_end -= 1;
        }
        return (body_start, body_end.max(body_start));
    }
    let first = text.chars().next();
    let quoted = first.is_some_and(|c| matches!(c, '"' | '\u{201C}' | '\u{201D}' | '\u{201E}'));
    if !quoted {
        return (start, end);
    }
    let open = first.map_or(1, char::len_utf8);
    let close = if token.flags.has_error {
        0
    } else {
        text.chars().next_back().map_or(0, char::len_utf8)
    };
    (start + open, (end - close).max(start + open))
}

impl<'a> Parser<'a> {
    /// Parses an expression, the comma operator included unless the parser
    /// is in a list that uses the comma as a separator.
    pub(crate) fn parse_expression(&mut self) -> ExpressionAst {
        self.parse_ternary()
    }

    /// Whether the next token can start an operand.
    pub(crate) fn operand_follows(&mut self) -> bool {
        matches!(
            self.peek_kind(Mode::Expression),
            TokenKind::Variable
                | TokenKind::SplattedVariable
                | TokenKind::Number
                | TokenKind::StringLiteral
                | TokenKind::StringExpandable
                | TokenKind::HereStringLiteral
                | TokenKind::HereStringExpandable
                | TokenKind::LParen
                | TokenKind::DollarParen
                | TokenKind::AtParen
                | TokenKind::AtCurly
                | TokenKind::LCurly
                | TokenKind::LBracket
                | TokenKind::Not
                | TokenKind::Exclaim
                | TokenKind::Bnot
                | TokenKind::Plus
                | TokenKind::Minus
                | TokenKind::PlusPlus
                | TokenKind::MinusMinus
                | TokenKind::Comma
                | TokenKind::Join
                | TokenKind::Isplit
                | TokenKind::Csplit
        )
    }

    /// Reports the missing operand of the operator and returns an error expression.
    fn missing_operand(&mut self, operator: &Token) -> ExpressionAst {
        let next = self.peek(Mode::Expression);
        self.report_token(
            "MissingExpressionAfterOperator",
            &format!(
                "Missing expression after '{}' in expression.",
                operator.text
            ),
            &next,
        );
        self.error_expression(next.span.start)
    }

    /// Parses a ternary expression.
    fn parse_ternary(&mut self) -> ExpressionAst {
        let condition = self.parse_coalesce();
        if self.peek_kind(Mode::Expression) != TokenKind::QuestionMark {
            return condition;
        }
        let question = self.bump(Mode::Expression);
        self.skip_newlines();
        let if_true = if self.operand_follows() {
            self.parse_ternary()
        } else {
            self.missing_operand(&question)
        };
        self.skip_newlines();
        let colon = self.peek(Mode::Expression);
        let if_false = if colon.kind == TokenKind::Colon {
            self.bump(Mode::Expression);
            self.skip_newlines();
            if self.operand_follows() {
                self.parse_ternary()
            } else {
                self.missing_operand(&colon)
            }
        } else {
            self.report_token(
                "MissingColonInTernaryExpression",
                "Missing ':' in the ternary expression.",
                &colon,
            );
            self.error_expression(colon.span.start)
        };
        let span = condition.span().cover(if_false.span());
        ExpressionAst::Ternary(TernaryExpressionAst {
            span,
            condition: Box::new(condition),
            if_true: Box::new(if_true),
            if_false: Box::new(if_false),
        })
    }

    /// Parses a null coalescing expression.
    fn parse_coalesce(&mut self) -> ExpressionAst {
        let left = self.parse_logical();
        let op = self.peek(Mode::Expression);
        if op.kind != TokenKind::QuestionQuestion {
            return left;
        }
        self.bump(Mode::Expression);
        self.skip_newlines();
        let right = if self.operand_follows() {
            self.parse_coalesce()
        } else {
            self.missing_operand(&op)
        };
        let span = left.span().cover(right.span());
        ExpressionAst::Binary(BinaryExpressionAst {
            span,
            operator: BinaryOperator::QuestionQuestion,
            error_position: op.span,
            left: Box::new(left),
            right: Box::new(right),
        })
    }

    /// Parses a binary level of the operators with the parser of the next level.
    fn binary_level(
        &mut self,
        operators: &[TokenKind],
        next: fn(&mut Parser<'a>) -> ExpressionAst,
    ) -> ExpressionAst {
        let mut left = next(self);
        loop {
            let op = self.peek(Mode::Expression);
            if !operators.contains(&op.kind) {
                break;
            }
            let Some(operator) = binary_operator(op.kind) else {
                break;
            };
            self.bump(Mode::Expression);
            self.skip_newlines();
            let right = if self.operand_follows() {
                next(self)
            } else {
                self.missing_operand(&op)
            };
            let span = left.span().cover(right.span());
            left = ExpressionAst::Binary(BinaryExpressionAst {
                span,
                operator,
                error_position: op.span,
                left: Box::new(left),
                right: Box::new(right),
            });
        }
        left
    }

    /// Parses a logical expression.
    fn parse_logical(&mut self) -> ExpressionAst {
        self.binary_level(LOGICAL, Parser::parse_bitwise)
    }

    /// Parses a bitwise expression.
    fn parse_bitwise(&mut self) -> ExpressionAst {
        self.binary_level(BITWISE, Parser::parse_comparison)
    }

    /// Parses a comparison expression.
    fn parse_comparison(&mut self) -> ExpressionAst {
        self.binary_level(COMPARISON, Parser::parse_additive)
    }

    /// Parses an additive expression.
    fn parse_additive(&mut self) -> ExpressionAst {
        self.binary_level(ADDITIVE, Parser::parse_multiplicative)
    }

    /// Parses a multiplicative expression.
    fn parse_multiplicative(&mut self) -> ExpressionAst {
        self.binary_level(MULTIPLICATIVE, Parser::parse_format)
    }

    /// Parses a format expression.
    fn parse_format(&mut self) -> ExpressionAst {
        self.binary_level(FORMAT, Parser::parse_range)
    }

    /// Parses a range expression.
    fn parse_range(&mut self) -> ExpressionAst {
        self.binary_level(RANGE, Parser::parse_array_literal)
    }

    /// Parses `a, b, c`; a single element is returned as it is.
    pub(crate) fn parse_array_literal(&mut self) -> ExpressionAst {
        let first = self.parse_unary();
        if self.no_comma || self.peek_kind(Mode::Expression) != TokenKind::Comma {
            return first;
        }
        let mut span = first.span();
        let mut elements = vec![first];
        while self.peek_kind(Mode::Expression) == TokenKind::Comma {
            let comma = self.bump(Mode::Expression);
            self.skip_newlines();
            if !self.operand_follows() {
                let missing = self.missing_operand(&comma);
                span = span.cover(missing.span());
                elements.push(missing);
                break;
            }
            let element = self.parse_unary();
            span = span.cover(element.span());
            elements.push(element);
        }
        ExpressionAst::ArrayLiteral(ArrayLiteralAst { span, elements })
    }

    /// Parses a unary operation, a cast or a primary expression with its
    /// member accesses.
    pub(crate) fn parse_unary(&mut self) -> ExpressionAst {
        if !self.enter() {
            let at = self.peek(Mode::Expression).span.start;
            return self.error_expression(at);
        }
        let result = self.parse_unary_inner();
        self.leave();
        result
    }

    /// Folds a negative sign into the number that follows it, if there is one.
    fn fold_negative(&mut self, minus: &Token) -> Option<ExpressionAst> {
        let number = self.peek(Mode::Expression);
        if number.kind != TokenKind::Number || number.flags.preceded_by_space {
            return None;
        }
        let TokenValue::Number(value) = &number.value else {
            return None;
        };
        let negated = negate_constant(value)?;
        self.bump(Mode::Expression);
        Some(ExpressionAst::Constant(ConstantExpressionAst {
            span: minus.span.cover(number.span),
            value: negated,
        }))
    }

    /// Parses a unary expression.
    fn parse_unary_inner(&mut self) -> ExpressionAst {
        let token = self.peek(Mode::Expression);
        let operator = match token.kind {
            TokenKind::Not => Some(UnaryOperator::Not),
            TokenKind::Exclaim => Some(UnaryOperator::Exclaim),
            TokenKind::Bnot => Some(UnaryOperator::Bnot),
            TokenKind::Plus => Some(UnaryOperator::Plus),
            TokenKind::Minus => Some(UnaryOperator::Minus),
            TokenKind::PlusPlus => Some(UnaryOperator::PlusPlus),
            TokenKind::MinusMinus => Some(UnaryOperator::MinusMinus),
            TokenKind::Comma => Some(UnaryOperator::Comma),
            TokenKind::Join => Some(UnaryOperator::Join),
            TokenKind::Isplit => Some(UnaryOperator::Isplit),
            TokenKind::Csplit => Some(UnaryOperator::Csplit),
            _ => None,
        };
        if let Some(operator) = operator {
            self.bump(Mode::Expression);
            if operator == UnaryOperator::Minus
                && let Some(folded) = self.fold_negative(&token)
            {
                return folded;
            }
            if !self.operand_follows() {
                return self.missing_operand(&token);
            }
            let child = if matches!(
                operator,
                UnaryOperator::Join | UnaryOperator::Isplit | UnaryOperator::Csplit
            ) {
                self.parse_array_literal()
            } else {
                self.parse_unary()
            };
            return ExpressionAst::Unary(UnaryExpressionAst {
                span: token.span.cover(child.span()),
                operator,
                child: Box::new(child),
            });
        }
        let primary = self.parse_primary();
        self.parse_postfix(primary)
    }

    /// Parses a primary expression: a literal, a variable, a group, an
    /// array, a hashtable, a script block or a type.
    pub(crate) fn parse_primary(&mut self) -> ExpressionAst {
        let token = self.peek(Mode::Expression);
        match token.kind {
            TokenKind::Number => {
                self.bump(Mode::Expression);
                self.number_expression(&token)
            }
            TokenKind::StringLiteral
            | TokenKind::StringExpandable
            | TokenKind::HereStringLiteral
            | TokenKind::HereStringExpandable => {
                self.bump(Mode::Expression);
                self.build_string(&token)
            }
            TokenKind::Variable | TokenKind::SplattedVariable => {
                self.bump(Mode::Expression);
                self.variable_expression(&token)
            }
            TokenKind::LParen => self.parse_paren_expression(),
            TokenKind::DollarParen => self.parse_sub_expression(),
            TokenKind::AtParen => self.parse_array_expression(),
            TokenKind::AtCurly => self.parse_hashtable(),
            TokenKind::LCurly => self.parse_script_block_expression(),
            TokenKind::LBracket => self.parse_bracket_expression(),
            _ => {
                self.report_token("ExpectedExpression", "An expression was expected.", &token);
                self.error_expression(token.span.start)
            }
        }
    }

    /// Creates the expression of a number token.
    pub(crate) fn number_expression(&mut self, token: &Token) -> ExpressionAst {
        match &token.value {
            TokenValue::Number(value) => ExpressionAst::Constant(ConstantExpressionAst {
                span: token.span,
                value: value.clone(),
            }),
            _ => ExpressionAst::Error(crate::ast::ErrorExpressionAst {
                span: token.span,
                nested: Vec::new(),
            }),
        }
    }

    /// The variable of a variable token.
    pub(crate) fn variable_node(&self, token: &Token) -> VariableExpressionAst {
        let path = match &token.value {
            TokenValue::Variable(path) => path.clone(),
            _ => crate::literal::VariablePath::parse(&token.text, false),
        };
        VariableExpressionAst {
            span: token.span,
            variable_path: path,
            splatted: token.kind == TokenKind::SplattedVariable,
        }
    }

    /// Creates the expression of a variable token.
    pub(crate) fn variable_expression(&mut self, token: &Token) -> ExpressionAst {
        let variable = self.variable_node(token);
        if variable.variable_path.scope == Some(ScopeQualifier::Using) {
            return ExpressionAst::Using(UsingExpressionAst {
                span: variable.span,
                sub_expression: Box::new(ExpressionAst::Variable(variable)),
            });
        }
        ExpressionAst::Variable(variable)
    }

    /// Builds the expression of a string token or of a generic word.
    pub(crate) fn build_string(&mut self, token: &Token) -> ExpressionAst {
        let span = token.span;
        match (&token.kind, &token.value) {
            (TokenKind::StringLiteral, TokenValue::Text(value)) => {
                ExpressionAst::StringConstant(StringConstantExpressionAst {
                    span,
                    value: value.clone(),
                    string_constant_type: StringConstantType::SingleQuoted,
                })
            }
            (TokenKind::HereStringLiteral, TokenValue::Text(value)) => {
                ExpressionAst::StringConstant(StringConstantExpressionAst {
                    span,
                    value: value.clone(),
                    string_constant_type: StringConstantType::SingleQuotedHereString,
                })
            }
            (TokenKind::Generic, TokenValue::Text(value)) => {
                ExpressionAst::StringConstant(StringConstantExpressionAst {
                    span,
                    value: value.clone(),
                    string_constant_type: StringConstantType::BareWord,
                })
            }
            (
                TokenKind::StringExpandable | TokenKind::HereStringExpandable,
                TokenValue::Expandable { value, nested },
            ) => {
                let here = token.kind == TokenKind::HereStringExpandable;
                let kind = if here {
                    StringConstantType::DoubleQuotedHereString
                } else if token.flags.command_mode
                    && !token
                        .text
                        .starts_with(['"', '\u{201C}', '\u{201D}', '\u{201E}'])
                {
                    StringConstantType::BareWord
                } else {
                    StringConstantType::DoubleQuoted
                };
                if nested.is_empty() {
                    return ExpressionAst::StringConstant(StringConstantExpressionAst {
                        span,
                        value: value.clone(),
                        string_constant_type: kind,
                    });
                }
                let parts = self.expandable_parts(token, nested, here);
                ExpressionAst::ExpandableString(ExpandableStringExpressionAst {
                    span,
                    value: value.clone(),
                    string_constant_type: kind,
                    parts,
                })
            }
            _ => ExpressionAst::Error(crate::ast::ErrorExpressionAst {
                span,
                nested: Vec::new(),
            }),
        }
    }

    /// Parses the parts of an expandable string.
    fn expandable_parts(
        &mut self,
        token: &Token,
        nested: &[Token],
        here: bool,
    ) -> Vec<ExpandablePart> {
        let (body_start, body_end) = string_body_range(token, self.src, here);
        let mut parts = Vec::new();
        let mut cursor = body_start;
        for part in nested {
            let start = part.span.start.offset as usize;
            let end = part.span.end.offset as usize;
            if start > cursor {
                let text = self.src.get(cursor..start).unwrap_or("");
                parts.push(ExpandablePart::Text(unescape_expandable(text, here)));
            }
            let expression = match part.kind {
                TokenKind::Variable => self.variable_expression(part),
                TokenKind::DollarParen => self.parse_nested_sub_expression(part),
                _ => self.error_expression(part.span.start),
            };
            parts.push(ExpandablePart::Expression(expression));
            cursor = end;
        }
        if body_end > cursor {
            let text = self.src.get(cursor..body_end).unwrap_or("");
            parts.push(ExpandablePart::Text(unescape_expandable(text, here)));
        }
        parts
    }

    /// Parses the `$( … )` found inside a string.
    fn parse_nested_sub_expression(&mut self, token: &Token) -> ExpressionAst {
        let start = token.span.start.offset as usize + 2;
        let end = if token.flags.has_error {
            token.span.end.offset as usize
        } else {
            (token.span.end.offset as usize).saturating_sub(1)
        };
        let mut inner = Parser::new(self.src, start, end.max(start));
        inner.depth = self.depth;
        let statements = inner.parse_statements(TokenKind::EndOfInput);
        let (statements, traps) = super::stmt::split_traps(statements);
        let mut errors = inner.tz.take_errors();
        errors.append(&mut inner.errors);
        self.errors.append(&mut errors);
        ExpressionAst::SubExpression(SubExpressionAst {
            span: token.span,
            sub_expression: crate::ast::StatementBlockAst {
                span: token.span,
                statements,
                traps,
            },
        })
    }

    /// Parses an expression in parentheses.
    pub(crate) fn parse_paren_expression(&mut self) -> ExpressionAst {
        let open = self.bump(Mode::Expression);
        let saved = std::mem::replace(&mut self.no_comma, false);
        self.skip_newlines();
        let inner = if self.peek_kind(Mode::Statement) == TokenKind::RParen {
            let next = self.peek(Mode::Statement);
            self.report_token("ExpectedExpression", "An expression was expected.", &next);
            PipelineBaseAst::Error(ErrorStatementAst {
                span: Span::empty(next.span.start),
                nested: Vec::new(),
            })
        } else {
            self.parse_pipeline_base()
        };
        self.skip_newlines();
        self.expect_token(
            Mode::Expression,
            TokenKind::RParen,
            "MissingEndParenthesisInExpression",
            "Missing closing ')' in expression.",
        );
        self.no_comma = saved;
        ExpressionAst::Paren(ParenExpressionAst {
            span: self.span_from(open.span.start),
            pipeline: Box::new(inner),
        })
    }

    /// Parses a sub-expression.
    pub(crate) fn parse_sub_expression(&mut self) -> ExpressionAst {
        let open = self.bump(Mode::Expression);
        let saved = std::mem::replace(&mut self.no_comma, false);
        let block = self.parse_block_until(
            open.span.start,
            TokenKind::RParen,
            "MissingEndParenthesisInSubexpression",
            "The contents of the subexpression block are missing a closing ')'.",
        );
        self.no_comma = saved;
        ExpressionAst::SubExpression(SubExpressionAst {
            span: block.span,
            sub_expression: block,
        })
    }

    /// Parses an array expression.
    pub(crate) fn parse_array_expression(&mut self) -> ExpressionAst {
        let open = self.bump(Mode::Expression);
        let saved = std::mem::replace(&mut self.no_comma, false);
        let block = self.parse_block_until(
            open.span.start,
            TokenKind::RParen,
            "MissingEndParenthesisInExpression",
            "Missing closing ')' in expression.",
        );
        self.no_comma = saved;
        ExpressionAst::Array(ArrayExpressionAst {
            span: block.span,
            sub_expression: block,
        })
    }

    /// Parses the key of a hashtable entry.
    fn parse_hash_key(&mut self) -> ExpressionAst {
        let token = self.peek(Mode::Member);
        let numeric = token.text.starts_with(|c: char| c.is_ascii_digit());
        if token.kind == TokenKind::Identifier && !numeric {
            self.bump(Mode::Member);
            return ExpressionAst::StringConstant(StringConstantExpressionAst {
                span: token.span,
                value: token.text.clone(),
                string_constant_type: StringConstantType::BareWord,
            });
        }
        self.parse_unary()
    }

    /// Parses a hashtable.
    pub(crate) fn parse_hashtable(&mut self) -> ExpressionAst {
        let open = self.bump(Mode::Expression);
        let saved = std::mem::replace(&mut self.no_comma, false);
        let mut pairs: Vec<(ExpressionAst, StatementAst)> = Vec::new();
        loop {
            self.skip_separators();
            let token = self.peek(Mode::Expression);
            if matches!(token.kind, TokenKind::RCurly | TokenKind::EndOfInput) {
                break;
            }
            let before = self.tz.offset();
            let key = self.parse_hash_key();
            if self.peek_kind(Mode::Expression) == TokenKind::Equals {
                self.bump(Mode::Expression);
                self.skip_newlines();
                let value = match self.parse_statement() {
                    Some(statement) => statement,
                    None => {
                        let at = self.peek(Mode::Statement).span.start;
                        StatementAst::Pipeline(PipelineBaseAst::Error(ErrorStatementAst {
                            span: Span::empty(at),
                            nested: Vec::new(),
                        }))
                    }
                };
                pairs.push((key, value));
            } else {
                let next = self.peek(Mode::Expression);
                self.report_token(
                    "MissingEqualsInHashLiteral",
                    "Missing '=' operator after key in hash literal.",
                    &next,
                );
                self.recover_statement();
            }
            if self.tz.offset() <= before {
                self.bump(Mode::Expression);
            }
        }
        self.expect_token(
            Mode::Expression,
            TokenKind::RCurly,
            "MissingEndCurlyBrace",
            "Missing closing '}' in statement block or type definition.",
        );
        self.no_comma = saved;
        ExpressionAst::Hashtable(HashtableAst {
            span: self.span_from(open.span.start),
            key_value_pairs: pairs,
        })
    }

    /// Parses a script block expression.
    pub(crate) fn parse_script_block_expression(&mut self) -> ExpressionAst {
        let open = self.bump(Mode::Expression);
        let saved = std::mem::replace(&mut self.no_comma, false);
        let mut block = self.parse_script_block(false, TokenKind::RCurly);
        self.expect_token(
            Mode::Expression,
            TokenKind::RCurly,
            "MissingEndCurlyBrace",
            "Missing closing '}' in statement block or type definition.",
        );
        self.no_comma = saved;
        block.span = self.span_from(open.span.start);
        ExpressionAst::ScriptBlock(ScriptBlockExpressionAst {
            span: block.span,
            script_block: Arc::new(block),
        })
    }

    /// Reports whether the token can start the operand of a cast.
    fn starts_cast_operand(token: &Token) -> bool {
        match token.kind {
            TokenKind::Variable
            | TokenKind::SplattedVariable
            | TokenKind::Number
            | TokenKind::StringLiteral
            | TokenKind::StringExpandable
            | TokenKind::HereStringLiteral
            | TokenKind::HereStringExpandable
            | TokenKind::LParen
            | TokenKind::DollarParen
            | TokenKind::AtParen
            | TokenKind::AtCurly
            | TokenKind::LCurly
            | TokenKind::LBracket => true,
            TokenKind::Exclaim
            | TokenKind::Not
            | TokenKind::Bnot
            | TokenKind::Minus
            | TokenKind::Plus => !token.flags.preceded_by_space,
            _ => false,
        }
    }

    /// Parses `[type]`, `[type]operand` and `[Attribute(…)]operand`.
    pub(crate) fn parse_bracket_expression(&mut self) -> ExpressionAst {
        let start = self.peek(Mode::Expression).span.start;
        match self.parse_bracketed() {
            None => self.error_expression(start),
            Some(AttributeBaseAst::Attribute(attribute)) => {
                let child = if self.operand_follows() {
                    self.parse_unary()
                } else {
                    let next = self.peek(Mode::Expression);
                    self.report_token(
                        "MissingExpressionAfterAttribute",
                        "Missing expression after the attribute.",
                        &next,
                    );
                    self.error_expression(next.span.start)
                };
                ExpressionAst::Attributed(AttributedExpressionAst {
                    span: self.span_from(start),
                    attribute,
                    child: Box::new(child),
                })
            }
            Some(AttributeBaseAst::TypeConstraint(constraint)) => {
                let next = self.peek(Mode::Expression);
                if Self::starts_cast_operand(&next) {
                    let child = self.parse_unary();
                    ExpressionAst::Convert(ConvertExpressionAst {
                        span: self.span_from(start),
                        type_constraint: constraint,
                        child: Box::new(child),
                    })
                } else {
                    ExpressionAst::Type(TypeExpressionAst {
                        span: constraint.span,
                        type_name: constraint.type_name,
                    })
                }
            }
        }
    }

    /// Applies member access, invocation, indexing and the postfix `++` and
    /// `--` to `expression`.
    pub(crate) fn parse_postfix(&mut self, mut expression: ExpressionAst) -> ExpressionAst {
        loop {
            let token = self.peek(Mode::Expression);
            match token.kind {
                TokenKind::Dot | TokenKind::QuestionDot | TokenKind::ColonColon
                    if !token.flags.preceded_by_space =>
                {
                    expression = self.parse_member(expression);
                }
                TokenKind::LBracket | TokenKind::QuestionLBracket
                    if !token.flags.preceded_by_space =>
                {
                    expression = self.parse_index(expression);
                }
                TokenKind::PlusPlus | TokenKind::MinusMinus if !token.flags.preceded_by_space => {
                    self.bump(Mode::Expression);
                    let operator = if token.kind == TokenKind::PlusPlus {
                        UnaryOperator::PostfixPlusPlus
                    } else {
                        UnaryOperator::PostfixMinusMinus
                    };
                    return ExpressionAst::Unary(UnaryExpressionAst {
                        span: expression.span().cover(token.span),
                        operator,
                        child: Box::new(expression),
                    });
                }
                _ => break,
            }
        }
        expression
    }

    /// Parses an index of the target.
    fn parse_index(&mut self, target: ExpressionAst) -> ExpressionAst {
        let open = self.bump(Mode::Expression);
        let saved = std::mem::replace(&mut self.no_comma, false);
        self.skip_newlines();
        let index = if self.operand_follows() {
            self.parse_expression()
        } else {
            let next = self.peek(Mode::Expression);
            self.report_token(
                "MissingArrayIndexExpression",
                "An expression was expected after '['.",
                &next,
            );
            self.error_expression(next.span.start)
        };
        self.skip_newlines();
        self.expect_token(
            Mode::Expression,
            TokenKind::RBracket,
            "MissingEndSquareBracket",
            "Missing ']' after array index expression.",
        );
        self.no_comma = saved;
        ExpressionAst::Index(IndexExpressionAst {
            span: self.span_from(target.span().start),
            target: Box::new(target),
            index: Box::new(index),
            null_conditional: open.kind == TokenKind::QuestionLBracket,
        })
    }

    /// Parses a member access of the target.
    fn parse_member(&mut self, target: ExpressionAst) -> ExpressionAst {
        let operator = self.bump(Mode::Expression);
        let is_static = operator.kind == TokenKind::ColonColon;
        let null_conditional = operator.kind == TokenKind::QuestionDot;
        let token = self.peek(Mode::Member);
        let member = match token.kind {
            TokenKind::Identifier => {
                self.bump(Mode::Member);
                ExpressionAst::StringConstant(StringConstantExpressionAst {
                    span: token.span,
                    value: token.text.clone(),
                    string_constant_type: StringConstantType::BareWord,
                })
            }
            TokenKind::Variable => {
                self.bump(Mode::Member);
                self.variable_expression(&token)
            }
            TokenKind::StringLiteral
            | TokenKind::StringExpandable
            | TokenKind::HereStringLiteral
            | TokenKind::HereStringExpandable => {
                self.bump(Mode::Member);
                self.build_string(&token)
            }
            TokenKind::LParen => self.parse_paren_expression(),
            TokenKind::DollarParen => self.parse_sub_expression(),
            _ => {
                self.report_token(
                    "MissingPropertyName",
                    "Missing property name after reference operator.",
                    &token,
                );
                return ExpressionAst::Error(crate::ast::ErrorExpressionAst {
                    span: target.span().cover(operator.span),
                    nested: vec![target],
                });
            }
        };
        let next = self.peek(Mode::Expression);
        let mut generic_type_arguments = Vec::new();
        let mut invoke = next.kind == TokenKind::LParen && !next.flags.preceded_by_space;
        if !invoke
            && next.kind == TokenKind::LBracket
            && !next.flags.preceded_by_space
            && let Some(arguments) = self.try_parse_generic_arguments()
        {
            generic_type_arguments = arguments;
            invoke = true;
        }
        if invoke {
            self.bump(Mode::Expression);
            let arguments = self.parse_call_arguments();
            return ExpressionAst::InvokeMember(InvokeMemberExpressionAst {
                span: self.span_from(target.span().start),
                expression: Box::new(target),
                member: Box::new(member),
                arguments,
                generic_type_arguments,
                is_static,
                null_conditional,
            });
        }
        ExpressionAst::Member(MemberExpressionAst {
            span: self.span_from(target.span().start),
            expression: Box::new(target),
            member: Box::new(member),
            is_static,
            null_conditional,
        })
    }

    /// Parses `[T1, T2]` before the `(` of a generic method call. Restores
    /// the parser and returns `None` when no `(` follows the brackets.
    fn try_parse_generic_arguments(&mut self) -> Option<Vec<crate::ast::TypeName>> {
        let saved = self.save();
        self.bump(Mode::Expression);
        let mut arguments = Vec::new();
        loop {
            let Some(token) = self.scan_type_token() else {
                self.restore(saved);
                return None;
            };
            arguments.push(super::types::parse_type_name_text(&token.text, token.span));
            match self.peek_kind(Mode::Expression) {
                TokenKind::Comma => {
                    self.bump(Mode::Expression);
                }
                TokenKind::RBracket => {
                    self.bump(Mode::Expression);
                    break;
                }
                _ => {
                    self.restore(saved);
                    return None;
                }
            }
        }
        let next = self.peek(Mode::Expression);
        if next.kind == TokenKind::LParen && !next.flags.preceded_by_space {
            Some(arguments)
        } else {
            self.restore(saved);
            None
        }
    }

    /// Parses the arguments of a call after the `(`, through the `)`.
    pub(crate) fn parse_call_arguments(&mut self) -> Vec<ExpressionAst> {
        let saved = std::mem::replace(&mut self.no_comma, true);
        let mut arguments = Vec::new();
        loop {
            self.skip_newlines();
            if matches!(
                self.peek_kind(Mode::Expression),
                TokenKind::RParen | TokenKind::EndOfInput
            ) {
                break;
            }
            let before = self.tz.offset();
            arguments.push(self.parse_expression());
            self.skip_newlines();
            if self.peek_kind(Mode::Expression) == TokenKind::Comma {
                self.bump(Mode::Expression);
            } else {
                break;
            }
            if self.tz.offset() <= before {
                break;
            }
        }
        self.no_comma = saved;
        self.expect_token(
            Mode::Expression,
            TokenKind::RParen,
            "MissingEndParenthesisInMethodCall",
            "Missing ')' in method call.",
        );
        arguments
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
