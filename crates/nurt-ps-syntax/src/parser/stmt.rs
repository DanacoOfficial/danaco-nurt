// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-syntax::parser::stmt
// Responsibility:   Statements, blocks and script blocks of the PowerShell parser.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Statements: control flow, loops, `switch`, `try`, functions, `data`, and
//! the blocks that hold them.

use std::sync::Arc;

use super::Parser;
use crate::ast::{
    AttributeBaseAst, BlockKind, BreakStatementAst, CatchClauseAst, CommandBaseAst,
    CommandExpressionAst, ContinueStatementAst, DataStatementAst, DoUntilStatementAst,
    DoWhileStatementAst, ErrorStatementAst, ExitStatementAst, ExpressionAst, ForEachStatementAst,
    ForStatementAst, FunctionDefinitionAst, IfStatementAst, NamedBlockAst, ParamBlockAst,
    PipelineAst, PipelineBaseAst, ReturnStatementAst, ScriptBlockAst, StatementAst,
    StatementBlockAst, StringConstantExpressionAst, StringConstantType, SwitchFlags,
    SwitchStatementAst, ThrowStatementAst, TrapStatementAst, TryStatementAst, TypeConstraintAst,
    WhileStatementAst,
};
use crate::lexer::Mode;
use crate::position::{Position, Span};
use crate::token::{Token, TokenKind, TokenValue};

/// Moves the `trap` statements out of a statement list.
pub(crate) fn split_traps(
    statements: Vec<StatementAst>,
) -> (Vec<StatementAst>, Vec<TrapStatementAst>) {
    let mut kept = Vec::new();
    let mut traps = Vec::new();
    for statement in statements {
        match statement {
            StatementAst::Trap(trap) => traps.push(trap),
            other => kept.push(other),
        }
    }
    (kept, traps)
}

/// Returns the kind of block of the token kind.
fn block_kind(kind: TokenKind) -> Option<BlockKind> {
    match kind {
        TokenKind::Dynamicparam => Some(BlockKind::DynamicParam),
        TokenKind::Begin => Some(BlockKind::Begin),
        TokenKind::Process => Some(BlockKind::Process),
        TokenKind::End => Some(BlockKind::End),
        TokenKind::Clean => Some(BlockKind::Clean),
        _ => None,
    }
}

/// The text of a word or a string token.
pub(crate) fn token_text(token: &Token) -> String {
    match &token.value {
        TokenValue::Text(text) => text.clone(),
        TokenValue::Expandable { value, .. } => value.clone(),
        _ => token.text.clone(),
    }
}

/// Reports whether the token kind ends a statement.
fn is_statement_end(kind: TokenKind) -> bool {
    matches!(
        kind,
        TokenKind::NewLine
            | TokenKind::Semi
            | TokenKind::EndOfInput
            | TokenKind::RCurly
            | TokenKind::RParen
    )
}

impl<'a> Parser<'a> {
    /// Creates the error statement at the position.
    fn error_statement(&self, at: Position) -> StatementAst {
        StatementAst::Pipeline(PipelineBaseAst::Error(ErrorStatementAst {
            span: Span::empty(at),
            nested: Vec::new(),
        }))
    }

    /// Creates the error pipeline at the position.
    fn error_pipeline(&self, at: Position) -> PipelineBaseAst {
        PipelineBaseAst::Error(ErrorStatementAst {
            span: Span::empty(at),
            nested: Vec::new(),
        })
    }

    /// Parses the statements of a block up to `closer`, which is not
    /// consumed.
    pub(crate) fn parse_statements(&mut self, closer: TokenKind) -> Vec<StatementAst> {
        let mut statements = Vec::new();
        loop {
            self.skip_separators();
            let token = self.peek(Mode::Statement);
            if token.kind == TokenKind::EndOfInput || token.kind == closer {
                break;
            }
            if matches!(token.kind, TokenKind::RCurly | TokenKind::RParen) {
                self.report_token(
                    "UnexpectedToken",
                    &format!(
                        "Unexpected token '{}' in expression or statement.",
                        token.text
                    ),
                    &token,
                );
                self.bump(Mode::Statement);
                continue;
            }
            let before = self.tz.offset();
            if let Some(statement) = self.parse_statement() {
                statements.push(statement);
            }
            self.end_of_statement();
            if self.tz.offset() <= before {
                self.bump(Mode::Statement);
            }
        }
        statements
    }

    /// Consumes the end of a statement.
    pub(crate) fn end_of_statement(&mut self) {
        let token = self.peek(Mode::Expression);
        if is_statement_end(token.kind) {
            return;
        }
        if self
            .tokens
            .last()
            .is_some_and(|last| last.kind == TokenKind::Ampersand)
        {
            return;
        }
        self.report_token(
            "UnexpectedToken",
            &format!(
                "Unexpected token '{}' in expression or statement.",
                token.text
            ),
            &token,
        );
        self.recover_statement();
    }

    /// Parses statements up to `closer`, consumes it and returns the block;
    /// `start` is the position of the opening token.
    pub(crate) fn parse_block_until(
        &mut self,
        start: Position,
        closer: TokenKind,
        id: &str,
        message: &str,
    ) -> StatementBlockAst {
        let statements = self.parse_statements(closer);
        let (statements, traps) = split_traps(statements);
        self.expect_token(Mode::Expression, closer, id, message);
        StatementBlockAst {
            span: self.span_from(start),
            statements,
            traps,
        }
    }

    /// Parses a statement block in braces.
    pub(crate) fn parse_block(&mut self) -> StatementBlockAst {
        self.skip_newlines();
        let open = self.peek(Mode::Expression);
        if open.kind != TokenKind::LCurly {
            self.report_token("MissingStatementBlock", "Missing statement block.", &open);
            return StatementBlockAst {
                span: Span::empty(open.span.start),
                statements: Vec::new(),
                traps: Vec::new(),
            };
        }
        self.bump(Mode::Expression);
        let saved = std::mem::replace(&mut self.no_comma, false);
        let block = self.parse_block_until(
            open.span.start,
            TokenKind::RCurly,
            "MissingEndCurlyBrace",
            "Missing closing '}' in statement block or type definition.",
        );
        self.no_comma = saved;
        block
    }

    /// Parses one statement.
    pub(crate) fn parse_statement(&mut self) -> Option<StatementAst> {
        if !self.enter() {
            return None;
        }
        let result = self.parse_statement_inner();
        self.leave();
        result
    }

    /// Parses a statement.
    fn parse_statement_inner(&mut self) -> Option<StatementAst> {
        let token = self.peek(Mode::Statement);
        let statement = match token.kind {
            TokenKind::If => self.parse_if(),
            TokenKind::While => self.parse_while(None),
            TokenKind::Do => self.parse_do(None),
            TokenKind::For => self.parse_for(None),
            TokenKind::Foreach => self.parse_foreach(None),
            TokenKind::Switch => self.parse_switch(None),
            TokenKind::Label => self.parse_labeled(),
            TokenKind::Try => self.parse_try(),
            TokenKind::Trap => self.parse_trap(),
            TokenKind::Function | TokenKind::Filter => self.parse_function(),
            TokenKind::Class | TokenKind::Enum => self.parse_type_definition(),
            TokenKind::Using => StatementAst::Using(self.parse_using()),
            TokenKind::LBracket => match self.try_parse_attributed_type() {
                Some(statement) => statement,
                None => StatementAst::Pipeline(self.parse_pipeline_base()),
            },
            TokenKind::Data => self.parse_data(),
            TokenKind::Return => {
                let (span, pipeline) = self.parse_flow_operand();
                StatementAst::Return(ReturnStatementAst { span, pipeline })
            }
            TokenKind::Throw => {
                let (span, pipeline) = self.parse_flow_operand();
                StatementAst::Throw(ThrowStatementAst { span, pipeline })
            }
            TokenKind::Exit => {
                let (span, pipeline) = self.parse_flow_operand();
                StatementAst::Exit(ExitStatementAst { span, pipeline })
            }
            TokenKind::Break => {
                let (span, label) = self.parse_jump_label();
                StatementAst::Break(BreakStatementAst { span, label })
            }
            TokenKind::Continue => {
                let (span, label) = self.parse_jump_label();
                StatementAst::Continue(ContinueStatementAst { span, label })
            }
            TokenKind::Workflow => self.parse_function(),
            TokenKind::Parallel | TokenKind::Sequence | TokenKind::InlineScript => {
                self.parse_block_statement()
            }
            TokenKind::Configuration => self.parse_configuration(),
            TokenKind::Param => {
                let keyword = self.peek(Mode::Statement);
                self.report_token(
                    "ParamBlockNotAllowedHere",
                    "A param block is only allowed at the start of a script block.",
                    &keyword,
                );
                self.bump(Mode::Statement);
                self.recover_statement();
                self.error_statement(keyword.span.start)
            }
            _ => StatementAst::Pipeline(self.parse_pipeline_base()),
        };
        Some(statement)
    }

    /// Parses a labeled statement.
    fn parse_labeled(&mut self) -> StatementAst {
        let label_token = self.bump(Mode::Statement);
        let label = match &label_token.value {
            TokenValue::Label(name) => name.clone(),
            _ => label_token.text.trim_start_matches(':').to_owned(),
        };
        self.skip_newlines();
        let next = self.peek(Mode::Statement);

        match next.kind {
            TokenKind::While => self.parse_while(Some(label)),
            TokenKind::Do => self.parse_do(Some(label)),
            TokenKind::For => self.parse_for(Some(label)),
            TokenKind::Foreach => self.parse_foreach(Some(label)),
            TokenKind::Switch => self.parse_switch(Some(label)),
            _ => match self.parse_statement() {
                Some(statement) => statement,
                None => self.error_statement(next.span.start),
            },
        }
    }

    /// Parses `( pipeline )` after a keyword such as `if` or `while`.
    fn parse_paren_condition(&mut self, name: &str) -> PipelineBaseAst {
        self.skip_newlines();
        let open = self.peek(Mode::Expression);
        if open.kind != TokenKind::LParen {
            self.report_token(
                &format!("MissingOpenParenthesisIn{name}Statement"),
                &format!(
                    "Missing '(' after '{}' in {} statement.",
                    name.to_ascii_lowercase(),
                    name.to_ascii_lowercase()
                ),
                &open,
            );
            return self.error_pipeline(open.span.start);
        }
        self.bump(Mode::Expression);
        let saved = std::mem::replace(&mut self.no_comma, false);
        self.skip_newlines();
        let next = self.peek(Mode::Statement);
        let condition = if next.kind == TokenKind::RParen {
            self.report_token(
                &format!("{name}StatementMissingCondition"),
                &format!(
                    "Missing condition in {} statement.",
                    name.to_ascii_lowercase()
                ),
                &next,
            );
            self.error_pipeline(next.span.start)
        } else {
            self.parse_pipeline_base()
        };
        self.skip_newlines();
        self.expect_token(
            Mode::Expression,
            TokenKind::RParen,
            "MissingEndParenthesisAfterStatement",
            &format!(
                "Missing closing ')' after expression in '{}' statement.",
                name.to_ascii_lowercase()
            ),
        );
        self.no_comma = saved;
        condition
    }

    /// Parses an if statement.
    fn parse_if(&mut self) -> StatementAst {
        let keyword = self.bump(Mode::Statement);
        let mut clauses = Vec::new();
        let condition = self.parse_paren_condition("If");
        let body = self.parse_block();
        clauses.push((condition, body));
        let mut else_clause = None;
        loop {
            let saved = self.save();
            self.skip_newlines();
            let next = self.peek(Mode::Statement);
            match next.kind {
                TokenKind::ElseIf => {
                    self.bump(Mode::Statement);
                    let condition = self.parse_paren_condition("ElseIf");
                    let body = self.parse_block();
                    clauses.push((condition, body));
                }
                TokenKind::Else => {
                    self.bump(Mode::Statement);
                    else_clause = Some(self.parse_block());
                    break;
                }
                _ => {
                    self.restore(saved);
                    break;
                }
            }
        }
        StatementAst::If(IfStatementAst {
            span: self.span_from(keyword.span.start),
            clauses,
            else_clause,
        })
    }

    /// Parses a while statement.
    fn parse_while(&mut self, label: Option<String>) -> StatementAst {
        let keyword = self.bump(Mode::Statement);
        let condition = self.parse_paren_condition("While");
        let body = self.parse_block();
        StatementAst::While(WhileStatementAst {
            span: self.span_from(keyword.span.start),
            label,
            condition,
            body,
        })
    }

    /// Parses a do statement.
    fn parse_do(&mut self, label: Option<String>) -> StatementAst {
        let keyword = self.bump(Mode::Statement);
        let body = self.parse_block();
        let saved = self.save();
        self.skip_newlines();
        let next = self.peek(Mode::Statement);
        if next.kind != TokenKind::While && next.kind != TokenKind::Until {
            self.restore(saved);
            self.report_token(
                "MissingWhileOrUntilInDoWhile",
                "Missing 'while' or 'until' keyword in 'do' loop.",
                &next,
            );
            return StatementAst::DoWhile(DoWhileStatementAst {
                span: self.span_from(keyword.span.start),
                label,
                condition: self.error_pipeline(next.span.start),
                body,
            });
        }
        self.bump(Mode::Statement);
        let name = if next.kind == TokenKind::While {
            "While"
        } else {
            "Until"
        };
        let condition = self.parse_paren_condition(name);
        let span = self.span_from(keyword.span.start);
        if next.kind == TokenKind::While {
            StatementAst::DoWhile(DoWhileStatementAst {
                span,
                label,
                condition,
                body,
            })
        } else {
            StatementAst::DoUntil(DoUntilStatementAst {
                span,
                label,
                condition,
                body,
            })
        }
    }

    /// Parses a part of the header of a for statement.
    fn parse_for_part(&mut self) -> Option<PipelineBaseAst> {
        self.skip_newlines();
        let next = self.peek(Mode::Statement);
        if matches!(next.kind, TokenKind::Semi | TokenKind::RParen) {
            None
        } else {
            Some(self.parse_pipeline_base())
        }
    }

    /// Parses a for statement.
    fn parse_for(&mut self, label: Option<String>) -> StatementAst {
        let keyword = self.bump(Mode::Statement);
        self.skip_newlines();
        let open = self.peek(Mode::Expression);
        let mut initializer = None;
        let mut condition = None;
        let mut iterator = None;
        if open.kind == TokenKind::LParen {
            self.bump(Mode::Expression);
            let saved = std::mem::replace(&mut self.no_comma, false);
            initializer = self.parse_for_part();
            if self.peek_kind(Mode::Expression) == TokenKind::Semi {
                self.bump(Mode::Expression);
                condition = self.parse_for_part();
                if self.peek_kind(Mode::Expression) == TokenKind::Semi {
                    self.bump(Mode::Expression);
                    iterator = self.parse_for_part();
                }
            }
            self.skip_newlines();
            self.expect_token(
                Mode::Expression,
                TokenKind::RParen,
                "MissingEndParenthesisAfterStatement",
                "Missing closing ')' after expression in 'for' statement.",
            );
            self.no_comma = saved;
        } else {
            self.report_token(
                "MissingOpenParenthesisInForStatement",
                "Missing '(' after 'for' in for statement.",
                &open,
            );
        }
        let body = self.parse_block();
        StatementAst::For(ForStatementAst {
            span: self.span_from(keyword.span.start),
            label,
            initializer,
            condition,
            iterator,
            body,
        })
    }

    /// Parses a foreach statement.
    fn parse_foreach(&mut self, label: Option<String>) -> StatementAst {
        let keyword = self.bump(Mode::Statement);
        let mut parallel = false;
        let throttle_limit: Option<ExpressionAst> = None;
        let option = self.peek(Mode::Command);
        if option.kind == TokenKind::Parameter
            && let TokenValue::Parameter { name, .. } = &option.value
            && "parallel".starts_with(&name.to_ascii_lowercase())
            && !name.is_empty()
        {
            self.bump(Mode::Command);
            parallel = true;
        }
        self.skip_newlines();
        let open = self.peek(Mode::Expression);
        let mut variable = None;
        let mut condition = self.error_pipeline(open.span.start);
        if open.kind == TokenKind::LParen {
            self.bump(Mode::Expression);
            let saved = std::mem::replace(&mut self.no_comma, false);
            let var_token = self.peek(Mode::Expression);
            if var_token.kind == TokenKind::Variable {
                self.bump(Mode::Expression);
                variable = Some(self.variable_node(&var_token));
            } else {
                self.report_token(
                    "MissingVariableNameAfterForeach",
                    "Missing variable name after foreach.",
                    &var_token,
                );
            }
            let in_token = self.peek(Mode::Expression);
            if in_token.kind == TokenKind::In {
                self.bump(Mode::Expression);
                self.skip_newlines();
                condition = self.parse_pipeline_base();
            } else {
                self.report_token(
                    "MissingInInForeach",
                    "Missing 'in' after variable in foreach loop.",
                    &in_token,
                );
            }
            self.skip_newlines();
            self.expect_token(
                Mode::Expression,
                TokenKind::RParen,
                "MissingEndParenthesisAfterStatement",
                "Missing closing ')' after expression in 'foreach' statement.",
            );
            self.no_comma = saved;
        } else {
            self.report_token(
                "MissingOpenParenthesisInForeachStatement",
                "Missing '(' after 'foreach' in foreach statement.",
                &open,
            );
        }
        let body = self.parse_block();
        let variable = variable.unwrap_or_else(|| crate::ast::VariableExpressionAst {
            span: Span::empty(open.span.start),
            variable_path: crate::literal::VariablePath::parse("", false),
            splatted: false,
        });
        StatementAst::ForEach(ForEachStatementAst {
            span: self.span_from(keyword.span.start),
            label,
            variable,
            parallel,
            throttle_limit,
            condition,
            body,
        })
    }

    /// Wraps the expression in a pipeline.
    fn wrap_expression(&self, expression: ExpressionAst) -> PipelineBaseAst {
        let span = expression.span();
        PipelineBaseAst::Pipeline(PipelineAst {
            span,
            pipeline_elements: vec![CommandBaseAst::Expression(CommandExpressionAst {
                span,
                expression,
                redirections: Vec::new(),
            })],
            background: false,
        })
    }

    /// Parses a switch statement.
    fn parse_switch(&mut self, label: Option<String>) -> StatementAst {
        let keyword = self.bump(Mode::Statement);
        let mut flags = SwitchFlags::default();
        loop {
            let option = self.peek(Mode::Command);
            if option.kind != TokenKind::Parameter {
                break;
            }
            let name = match &option.value {
                TokenValue::Parameter { name, .. } => name.to_ascii_lowercase(),
                _ => String::new(),
            };
            let known = [
                "regex",
                "wildcard",
                "exact",
                "casesensitive",
                "parallel",
                "file",
            ];
            let Some(matched) = known
                .iter()
                .find(|candidate| !name.is_empty() && candidate.starts_with(name.as_str()))
            else {
                self.report_token(
                    "ParameterNotSupportedInSwitch",
                    &format!(
                        "The parameter '{}' is not supported by the switch statement.",
                        option.text
                    ),
                    &option,
                );
                self.bump(Mode::Command);
                continue;
            };
            self.bump(Mode::Command);
            match *matched {
                "regex" => flags.regex = true,
                "wildcard" => flags.wildcard = true,
                "exact" => flags.exact = true,
                "casesensitive" => flags.case_sensitive = true,
                "parallel" => flags.parallel = true,
                _ => {
                    flags.file = true;
                    break;
                }
            }
        }
        let condition = if flags.file {
            let argument = self.parse_argument_single();
            self.wrap_expression(argument)
        } else {
            self.parse_paren_condition("Switch")
        };
        let mut clauses: Vec<(ExpressionAst, StatementBlockAst)> = Vec::new();
        let mut default = None;
        self.skip_newlines();
        let open = self.peek(Mode::Expression);
        if open.kind == TokenKind::LCurly {
            self.bump(Mode::Expression);
            let saved = std::mem::replace(&mut self.no_comma, false);
            loop {
                self.skip_separators();
                let next = self.peek(Mode::Statement);
                if matches!(next.kind, TokenKind::RCurly | TokenKind::EndOfInput) {
                    break;
                }
                let before = self.tz.offset();
                if next.kind == TokenKind::Generic && next.text.eq_ignore_ascii_case("default") {
                    self.bump(Mode::Statement);
                    let body = self.parse_block();
                    if default.is_some() {
                        self.report_token(
                            "MultipleSwitchDefaultClauses",
                            "A switch statement can have only one default clause.",
                            &next,
                        );
                    }
                    default = Some(body);
                } else {
                    let test = self.parse_argument_single();
                    let body = self.parse_block();
                    clauses.push((test, body));
                }
                if self.tz.offset() <= before {
                    self.bump(Mode::Statement);
                }
            }
            self.expect_token(
                Mode::Expression,
                TokenKind::RCurly,
                "MissingEndCurlyBrace",
                "Missing closing '}' in statement block or type definition.",
            );
            self.no_comma = saved;
        } else {
            self.report_token(
                "MissingSwitchStatementClause",
                "Missing '{' in switch statement.",
                &open,
            );
        }
        StatementAst::Switch(SwitchStatementAst {
            span: self.span_from(keyword.span.start),
            label,
            flags,
            condition,
            clauses,
            default,
        })
    }

    /// Parses the types of a catch clause.
    fn parse_catch_types(&mut self) -> Vec<TypeConstraintAst> {
        let mut types = Vec::new();
        while self.peek_kind(Mode::Expression) == TokenKind::LBracket {
            match self.parse_bracketed() {
                Some(AttributeBaseAst::TypeConstraint(constraint)) => types.push(constraint),
                Some(AttributeBaseAst::Attribute(attribute)) => {
                    self.report_span(
                        "InvalidCatchType",
                        "A catch type must be a type name.",
                        attribute.span,
                        false,
                    );
                }
                None => break,
            }
            if self.peek_kind(Mode::Expression) == TokenKind::Comma {
                self.bump(Mode::Expression);
                self.skip_newlines();
            } else {
                break;
            }
        }
        types
    }

    /// Parses a try statement.
    fn parse_try(&mut self) -> StatementAst {
        let keyword = self.bump(Mode::Statement);
        let body = self.parse_block();
        let mut catch_clauses = Vec::new();
        let mut finally = None;
        loop {
            let saved = self.save();
            self.skip_newlines();
            let next = self.peek(Mode::Statement);
            match next.kind {
                TokenKind::Catch if finally.is_none() => {
                    self.bump(Mode::Statement);
                    let catch_types = self.parse_catch_types();
                    let clause_body = self.parse_block();
                    catch_clauses.push(CatchClauseAst {
                        span: self.span_from(next.span.start),
                        catch_types,
                        body: clause_body,
                    });
                }
                TokenKind::Finally if finally.is_none() => {
                    self.bump(Mode::Statement);
                    finally = Some(self.parse_block());
                }
                _ => {
                    self.restore(saved);
                    break;
                }
            }
        }
        if catch_clauses.is_empty() && finally.is_none() {
            let next = self.peek(Mode::Statement);
            self.report_token(
                "MissingCatchOrFinally",
                "The Try statement is missing its Catch or Finally block.",
                &next,
            );
        }
        StatementAst::Try(TryStatementAst {
            span: self.span_from(keyword.span.start),
            body,
            catch_clauses,
            finally,
        })
    }

    /// Parses a trap statement.
    fn parse_trap(&mut self) -> StatementAst {
        let keyword = self.bump(Mode::Statement);
        self.skip_newlines();
        let mut trap_type = None;
        if self.peek_kind(Mode::Expression) == TokenKind::LBracket
            && let Some(AttributeBaseAst::TypeConstraint(constraint)) = self.parse_bracketed()
        {
            trap_type = Some(constraint);
        }
        let body = self.parse_block();
        StatementAst::Trap(TrapStatementAst {
            span: self.span_from(keyword.span.start),
            trap_type,
            body,
        })
    }

    /// Parses the operand of a flow statement.
    fn parse_flow_operand(&mut self) -> (Span, Option<Box<PipelineBaseAst>>) {
        let keyword = self.bump(Mode::Statement);
        let next = self.peek(Mode::Statement);
        let pipeline = if is_statement_end(next.kind) {
            None
        } else {
            Some(Box::new(self.parse_pipeline_base()))
        };
        (self.span_from(keyword.span.start), pipeline)
    }

    /// Parses the label of a jump statement.
    fn parse_jump_label(&mut self) -> (Span, Option<ExpressionAst>) {
        let keyword = self.bump(Mode::Statement);
        let next = self.peek(Mode::Command);
        let label = match next.kind {
            TokenKind::Generic => {
                self.bump(Mode::Command);
                Some(ExpressionAst::StringConstant(StringConstantExpressionAst {
                    span: next.span,
                    value: token_text(&next),
                    string_constant_type: StringConstantType::BareWord,
                }))
            }
            TokenKind::Variable
            | TokenKind::StringLiteral
            | TokenKind::StringExpandable
            | TokenKind::LParen
            | TokenKind::DollarParen => Some(self.parse_argument_single()),
            _ => None,
        };
        (self.span_from(keyword.span.start), label)
    }

    /// Parses a function definition.
    fn parse_function(&mut self) -> StatementAst {
        let keyword = self.bump(Mode::Statement);
        let is_filter = keyword.kind == TokenKind::Filter;
        let name_token = self.peek(Mode::Command);
        let name = if matches!(
            name_token.kind,
            TokenKind::Generic | TokenKind::StringLiteral | TokenKind::StringExpandable
        ) {
            self.bump(Mode::Command);
            token_text(&name_token)
        } else {
            self.report_token(
                "MissingNameAfterKeyword",
                &format!("Missing name after '{}' keyword.", keyword.text),
                &name_token,
            );
            String::new()
        };
        let mut parameters = Vec::new();
        if self.peek_kind(Mode::Expression) == TokenKind::LParen {
            self.bump(Mode::Expression);
            let saved = std::mem::replace(&mut self.no_comma, false);
            parameters = self.parse_parameters();
            self.skip_newlines();
            self.expect_token(
                Mode::Expression,
                TokenKind::RParen,
                "MissingEndParenthesisInFunctionParameterList",
                "Missing ')' in function parameter list.",
            );
            self.no_comma = saved;
        }
        self.skip_newlines();
        let open = self.peek(Mode::Expression);
        let body = if open.kind == TokenKind::LCurly {
            self.bump(Mode::Expression);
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
            block
        } else {
            self.report_token(
                "MissingFunctionBody",
                "Missing function body in function declaration.",
                &open,
            );
            self.empty_script_block(open.span.start)
        };
        StatementAst::FunctionDefinition(FunctionDefinitionAst {
            span: self.span_from(keyword.span.start),
            name,
            is_filter,
            is_workflow: keyword.kind == TokenKind::Workflow,
            parameters,
            body: Arc::new(body),
        })
    }

    /// A script block without content, for recovery.
    pub(crate) fn empty_script_block(&self, at: Position) -> ScriptBlockAst {
        ScriptBlockAst {
            span: Span::empty(at),
            using_statements: Vec::new(),
            attributes: Vec::new(),
            param_block: None,
            dynamic_param_block: None,
            begin_block: None,
            process_block: None,
            end_block: None,
            clean_block: None,
            script_requirements: None,
        }
    }

    /// Parses a data section.
    fn parse_data(&mut self) -> StatementAst {
        let keyword = self.bump(Mode::Statement);
        let mut variable = None;
        let name = self.peek(Mode::Command);
        if name.kind == TokenKind::Generic {
            self.bump(Mode::Command);
            variable = Some(token_text(&name));
        }
        let mut commands_allowed = Vec::new();
        while self.peek_kind(Mode::Command) == TokenKind::Parameter {
            self.bump(Mode::Command);
            match self.parse_argument_list() {
                ExpressionAst::ArrayLiteral(list) => commands_allowed.extend(list.elements),
                other => commands_allowed.push(other),
            }
        }
        let body = self.parse_block();
        StatementAst::Data(DataStatementAst {
            span: self.span_from(keyword.span.start),
            variable,
            commands_allowed,
            body,
        })
    }

    /// Parses a param block, if one starts here.
    fn try_parse_param_block(&mut self) -> Option<ParamBlockAst> {
        let first = self.peek(Mode::Statement);
        let saved = self.save();
        let mut attributes = Vec::new();
        while self.peek_kind(Mode::Statement) == TokenKind::LBracket {
            match self.parse_bracketed() {
                Some(AttributeBaseAst::Attribute(attribute)) => attributes.push(attribute),
                _ => {
                    self.restore(saved);
                    return None;
                }
            }
            self.skip_newlines();
        }
        if self.peek_kind(Mode::Statement) != TokenKind::Param {
            self.restore(saved);
            return None;
        }
        self.bump(Mode::Statement);
        self.skip_newlines();
        let mut parameters = Vec::new();
        if self.peek_kind(Mode::Expression) == TokenKind::LParen {
            self.bump(Mode::Expression);
            let no_comma = std::mem::replace(&mut self.no_comma, false);
            parameters = self.parse_parameters();
            self.skip_newlines();
            self.expect_token(
                Mode::Expression,
                TokenKind::RParen,
                "MissingEndParenthesisInParamBlock",
                "Missing closing ')' in the param block.",
            );
            self.no_comma = no_comma;
        } else {
            let next = self.peek(Mode::Expression);
            self.report_token(
                "MissingOpenParenthesisInParamBlock",
                "Missing '(' after the param keyword.",
                &next,
            );
        }
        Some(ParamBlockAst {
            span: self.span_from(first.span.start),
            attributes,
            parameters,
        })
    }

    /// Parses the content of a script block up to `closer` (not consumed).
    /// `top` allows `using` statements, as at the start of a script.
    pub(crate) fn parse_script_block(&mut self, top: bool, closer: TokenKind) -> ScriptBlockAst {
        let start = self.peek(Mode::Statement).span.start;
        let mut block = self.empty_script_block(start);
        self.skip_separators();
        if top {
            while self.peek_kind(Mode::Statement) == TokenKind::Using {
                let using = self.parse_using();
                block.using_statements.push(using);
                self.skip_separators();
            }
        }
        block.param_block = self.try_parse_param_block();
        self.skip_separators();
        let next = self.peek(Mode::Statement);
        if block_kind(next.kind).is_some() {
            self.parse_named_blocks(&mut block, closer);
        } else {
            let statements = self.parse_statements(closer);
            let span = match (statements.first(), statements.last()) {
                (Some(first), Some(last)) => first.span().cover(last.span()),
                _ => Span::empty(next.span.start),
            };
            let (statements, traps) = split_traps(statements);
            block.end_block = Some(NamedBlockAst {
                span,
                kind: BlockKind::End,
                unnamed: true,
                statements,
                traps,
            });
        }
        block.span = self.span_from(start);
        block
    }

    /// Parses the named blocks of the script block until the closer.
    fn parse_named_blocks(&mut self, block: &mut ScriptBlockAst, closer: TokenKind) {
        loop {
            self.skip_separators();
            let keyword = self.peek(Mode::Statement);
            let Some(kind) = block_kind(keyword.kind) else {
                break;
            };
            self.bump(Mode::Statement);
            self.skip_newlines();
            let open = self.peek(Mode::Expression);
            let (statements, traps) = if open.kind == TokenKind::LCurly {
                self.bump(Mode::Expression);
                let saved = std::mem::replace(&mut self.no_comma, false);
                let statements = self.parse_statements(TokenKind::RCurly);
                self.expect_token(
                    Mode::Expression,
                    TokenKind::RCurly,
                    "MissingEndCurlyBrace",
                    "Missing closing '}' in statement block or type definition.",
                );
                self.no_comma = saved;
                split_traps(statements)
            } else {
                self.report_token(
                    "MissingNamedBlockOpenBrace",
                    &format!("Missing '{{' after the '{}' keyword.", keyword.text),
                    &open,
                );
                (Vec::new(), Vec::new())
            };
            let named = NamedBlockAst {
                span: self.span_from(keyword.span.start),
                kind,
                unnamed: false,
                statements,
                traps,
            };
            match kind {
                BlockKind::DynamicParam => block.dynamic_param_block = Some(named),
                BlockKind::Begin => block.begin_block = Some(named),
                BlockKind::Process => block.process_block = Some(named),
                BlockKind::End => block.end_block = Some(named),
                BlockKind::Clean => block.clean_block = Some(named),
            }
        }
        let next = self.peek(Mode::Statement);
        if next.kind != closer && next.kind != TokenKind::EndOfInput {
            self.report_token(
                "MissingNamedBlockKeyword",
                "Only named blocks (begin, process, end, clean, dynamicparam) are allowed after the first named block.",
                &next,
            );
            let _ = self.parse_statements(closer);
        }
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
