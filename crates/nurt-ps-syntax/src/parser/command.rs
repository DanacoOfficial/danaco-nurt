// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-syntax::parser::command
// Responsibility:   Pipelines, commands, assignments and redirections of the PowerShell parser.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Pipelines, pipeline chains, commands with their arguments, assignments and
//! redirections.
//!
//! A statement that starts with a bare word is a command and its arguments
//! are read in command mode; a statement that starts with anything else is an
//! expression. The first element of a pipeline decides which of the two
//! applies.

use super::Parser;
use crate::ast::{
    ArrayLiteralAst, AssignmentOperator, AssignmentStatementAst, ChainOperator, CommandAst,
    CommandBaseAst, CommandElementAst, CommandExpressionAst, CommandParameterAst,
    ErrorStatementAst, ExpressionAst, FileRedirectionAst, InvocationOperator,
    MergingRedirectionAst, PipelineAst, PipelineBaseAst, PipelineChainAst, RedirectionAst,
    StatementAst, StringConstantExpressionAst, StringConstantType,
};
use crate::lexer::Mode;
use crate::position::Span;
use crate::token::{Redirection, Token, TokenKind, TokenValue};

/// Returns the assignment operator of the token kind.
fn assignment_operator(kind: TokenKind) -> Option<AssignmentOperator> {
    match kind {
        TokenKind::Equals => Some(AssignmentOperator::Equals),
        TokenKind::PlusEquals => Some(AssignmentOperator::PlusEquals),
        TokenKind::MinusEquals => Some(AssignmentOperator::MinusEquals),
        TokenKind::MultiplyEquals => Some(AssignmentOperator::MultiplyEquals),
        TokenKind::DivideEquals => Some(AssignmentOperator::DivideEquals),
        TokenKind::RemainderEquals => Some(AssignmentOperator::RemainderEquals),
        TokenKind::QuestionQuestionEquals => Some(AssignmentOperator::QuestionQuestionEquals),
        _ => None,
    }
}

/// Reports whether the token kind can start an expression.
fn starts_expression(kind: TokenKind) -> bool {
    matches!(
        kind,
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

/// Reports whether the token kind ends a command.
fn is_terminator(kind: TokenKind) -> bool {
    matches!(
        kind,
        TokenKind::NewLine
            | TokenKind::Semi
            | TokenKind::EndOfInput
            | TokenKind::RCurly
            | TokenKind::RParen
            | TokenKind::Pipe
            | TokenKind::AndAnd
            | TokenKind::OrOr
    )
}

/// Reports whether the expression can be the target of an assignment.
fn is_assignable(expression: &ExpressionAst) -> bool {
    match expression {
        ExpressionAst::Variable(_)
        | ExpressionAst::Member(_)
        | ExpressionAst::Index(_)
        | ExpressionAst::Error(_) => true,
        ExpressionAst::ArrayLiteral(array) => array.elements.iter().all(is_assignable),
        ExpressionAst::Convert(convert) => is_assignable(&convert.child),
        ExpressionAst::Attributed(attributed) => is_assignable(&attributed.child),
        ExpressionAst::Using(using) => is_assignable(&using.sub_expression),
        _ => false,
    }
}

impl<'a> Parser<'a> {
    /// Parses a pipeline, a pipeline chain or an assignment.
    pub(crate) fn parse_pipeline_base(&mut self) -> PipelineBaseAst {
        let start = self.peek(Mode::Statement);
        let Some(first) = self.parse_element(true) else {
            if matches!(
                start.kind,
                TokenKind::EndOfInput
                    | TokenKind::NewLine
                    | TokenKind::Semi
                    | TokenKind::RCurly
                    | TokenKind::RParen
            ) {
                self.report_token("ExpectedExpression", "An expression was expected.", &start);
            } else {
                self.report_token(
                    "UnexpectedToken",
                    &format!(
                        "Unexpected token '{}' in expression or statement.",
                        start.text
                    ),
                    &start,
                );
                self.recover_statement();
            }
            return PipelineBaseAst::Error(ErrorStatementAst {
                span: Span::empty(start.span.start),
                nested: Vec::new(),
            });
        };
        let first = match first {
            CommandBaseAst::Expression(element) => {
                if element.redirections.is_empty() {
                    let token = self.peek(Mode::Expression);
                    if let Some(operator) = assignment_operator(token.kind) {
                        return self.finish_assignment(element.expression, operator);
                    }
                }
                CommandBaseAst::Expression(element)
            }
            other => other,
        };
        let pipeline = self.finish_pipeline(first);
        let mut base = PipelineBaseAst::Pipeline(pipeline);
        loop {
            let token = self.peek(Mode::Expression);
            let operator = match token.kind {
                TokenKind::AndAnd => ChainOperator::AndAnd,
                TokenKind::OrOr => ChainOperator::OrOr,
                _ => break,
            };
            self.bump(Mode::Expression);
            self.skip_newlines();
            let Some(element) = self.parse_element(true) else {
                let next = self.peek(Mode::Statement);
                self.report_token(
                    "EmptyPipeElement",
                    "An empty pipe element is not allowed.",
                    &next,
                );
                break;
            };
            let rhs = self.finish_pipeline(element);
            base = PipelineBaseAst::Chain(PipelineChainAst {
                span: base.span().cover(rhs.span),
                lhs_pipeline_chain: Box::new(base),
                rhs_pipeline: rhs,
                operator,
                background: false,
            });
        }
        if self.peek_kind(Mode::Expression) == TokenKind::Ampersand {
            self.bump(Mode::Expression);
            let end = self.last_end;
            match &mut base {
                PipelineBaseAst::Pipeline(pipeline) => {
                    pipeline.background = true;
                    pipeline.span = Span::new(pipeline.span.start, end);
                }
                PipelineBaseAst::Chain(chain) => {
                    chain.background = true;
                    chain.span = Span::new(chain.span.start, end);
                }
                _ => {}
            }
        }
        base
    }

    /// Finishes an assignment with the left side and the operator.
    fn finish_assignment(
        &mut self,
        left: ExpressionAst,
        operator: AssignmentOperator,
    ) -> PipelineBaseAst {
        let token = self.bump(Mode::Expression);
        if !is_assignable(&left) {
            self.report_span(
                "InvalidLeftHandSide",
                "The assignment expression is not valid. The input to an assignment operator must be an object that is able to accept assignments, such as a variable or a property.",
                left.span(),
                false,
            );
        }
        self.skip_newlines();
        let next = self.peek(Mode::Statement);
        let right = if matches!(
            next.kind,
            TokenKind::EndOfInput | TokenKind::Semi | TokenKind::RCurly | TokenKind::RParen
        ) {
            self.report_token(
                "MissingExpressionAfterOperator",
                &format!("Missing expression after '{}' in expression.", token.text),
                &next,
            );
            StatementAst::Pipeline(PipelineBaseAst::Error(ErrorStatementAst {
                span: Span::empty(next.span.start),
                nested: Vec::new(),
            }))
        } else {
            match self.parse_statement() {
                Some(statement) => statement,
                None => StatementAst::Pipeline(PipelineBaseAst::Error(ErrorStatementAst {
                    span: Span::empty(next.span.start),
                    nested: Vec::new(),
                })),
            }
        };
        PipelineBaseAst::Assignment(AssignmentStatementAst {
            span: self.span_from(left.span().start),
            left,
            operator,
            right: Box::new(right),
        })
    }

    /// Collects the elements after the first one: `| element | element`.
    pub(crate) fn finish_pipeline(&mut self, first: CommandBaseAst) -> PipelineAst {
        let mut span = first.span();
        let mut elements = vec![first];
        while self.peek_kind(Mode::Expression) == TokenKind::Pipe {
            self.bump(Mode::Expression);
            self.skip_newlines();
            let Some(element) = self.parse_element(false) else {
                let next = self.peek(Mode::Statement);
                self.report_token(
                    "EmptyPipeElement",
                    "An empty pipe element is not allowed.",
                    &next,
                );
                break;
            };
            if matches!(element, CommandBaseAst::Expression(_)) {
                self.report_span(
                    "ExpressionsMustBeFirstInPipeline",
                    "Expressions are only allowed as the first element of a pipeline.",
                    element.span(),
                    false,
                );
            }
            span = span.cover(element.span());
            elements.push(element);
        }
        PipelineAst {
            span,
            pipeline_elements: elements,
            background: false,
        }
    }

    /// Parses one pipeline element: a command or an expression.
    pub(crate) fn parse_element(&mut self, first: bool) -> Option<CommandBaseAst> {
        let token = self.peek(Mode::Statement);
        match token.kind {
            TokenKind::Ampersand => Some(CommandBaseAst::Command(
                self.parse_command(Some(InvocationOperator::Ampersand)),
            )),
            TokenKind::Dot => Some(CommandBaseAst::Command(
                self.parse_command(Some(InvocationOperator::Dot)),
            )),
            TokenKind::Generic => Some(CommandBaseAst::Command(self.parse_command(None))),
            TokenKind::StringExpandable if token.flags.command_mode => {
                Some(CommandBaseAst::Command(self.parse_command(None)))
            }
            kind if starts_expression(kind) => Some(self.parse_expression_element()),
            kind if kind.is_keyword() && !first => {
                Some(CommandBaseAst::Command(self.parse_command(None)))
            }
            _ => None,
        }
    }

    /// Parses an expression that is an element of a command.
    fn parse_expression_element(&mut self) -> CommandBaseAst {
        let expression = self.parse_expression();
        let mut span = expression.span();
        let mut redirections = Vec::new();
        while self.peek_kind(Mode::Expression) == TokenKind::Redirection {
            let redirection = self.parse_redirection(Mode::Expression);
            span = span.cover(redirection_span(&redirection));
            redirections.push(redirection);
        }
        CommandBaseAst::Expression(CommandExpressionAst {
            span,
            expression,
            redirections,
        })
    }

    /// Parses the expression that names the command.
    fn command_name_expression(&mut self, token: &Token) -> ExpressionAst {
        match (&token.kind, &token.value) {
            (TokenKind::Generic | TokenKind::StringExpandable, _) => self.build_string(token),
            _ => ExpressionAst::StringConstant(StringConstantExpressionAst {
                span: token.span,
                value: token.text.clone(),
                string_constant_type: StringConstantType::BareWord,
            }),
        }
    }

    /// Parses the target of an invocation.
    fn parse_invocation_target(&mut self) -> ExpressionAst {
        let token = self.peek(Mode::Statement);
        match token.kind {
            TokenKind::Generic => {
                self.bump(Mode::Statement);
                self.build_string(&token)
            }
            TokenKind::StringExpandable if token.flags.command_mode => {
                self.bump(Mode::Statement);
                self.build_string(&token)
            }
            _ => {
                let primary = self.parse_primary();
                self.parse_postfix(primary)
            }
        }
    }

    /// Parses a command.
    fn parse_command(&mut self, invocation: Option<InvocationOperator>) -> CommandAst {
        let start = self.peek(Mode::Statement).span.start;
        let mut elements = Vec::new();
        if invocation.is_some() {
            self.bump(Mode::Statement);
            let target = self.parse_invocation_target();
            elements.push(CommandElementAst::Expression(target));
        } else {
            let name = self.bump(Mode::Statement);
            let expression = self.command_name_expression(&name);
            elements.push(CommandElementAst::Expression(expression));
        }
        let mut redirections = Vec::new();
        loop {
            let token = self.peek(Mode::Command);
            if is_terminator(token.kind) || token.kind == TokenKind::Ampersand {
                break;
            }
            let before = self.tz.offset();
            match token.kind {
                TokenKind::Redirection => {
                    redirections.push(self.parse_redirection(Mode::Command));
                }
                TokenKind::Parameter => {
                    let parameter = self.parse_command_parameter();
                    let verbatim = parameter.parameter_name == "-%";
                    elements.push(CommandElementAst::Parameter(parameter));
                    if verbatim {
                        let rest = self.tz.scan_verbatim();
                        if !rest.text.is_empty() {
                            self.last_end = rest.span.end;
                            elements.push(CommandElementAst::Expression(
                                ExpressionAst::StringConstant(StringConstantExpressionAst {
                                    span: rest.span,
                                    value: rest.text.clone(),
                                    string_constant_type: StringConstantType::BareWord,
                                }),
                            ));
                            self.tokens.push(rest);
                        }
                    }
                }
                _ => {
                    let argument = self.parse_argument_list();
                    elements.push(CommandElementAst::Expression(argument));
                }
            }
            if self.tz.offset() <= before {
                self.bump(Mode::Command);
            }
        }
        CommandAst {
            span: self.span_from(start),
            command_elements: elements,
            invocation_operator: invocation,
            redirections,
        }
    }

    /// Parses a command parameter.
    fn parse_command_parameter(&mut self) -> CommandParameterAst {
        let token = self.bump(Mode::Command);
        let (name, uses_colon) = match &token.value {
            TokenValue::Parameter { name, uses_colon } => (name.clone(), *uses_colon),
            _ => (token.text.trim_start_matches('-').to_owned(), false),
        };
        let mut argument = None;
        if uses_colon {
            match self.tz.peek_char() {
                Some(c) if !c.is_whitespace() => {
                    argument = Some(Box::new(self.parse_argument_list()));
                }
                _ => {
                    self.report_span(
                        "ParameterRequiresArgument",
                        &format!("Parameter requires an argument: '{}'.", token.text),
                        token.span,
                        false,
                    );
                }
            }
        }
        CommandParameterAst {
            span: self.span_from(token.span.start),
            parameter_name: name,
            argument,
        }
    }

    /// Parses an argument of a command, or the comma-separated list of
    /// arguments that forms one array argument.
    pub(crate) fn parse_argument_list(&mut self) -> ExpressionAst {
        let first = self.parse_argument_single();
        if self.peek_kind(Mode::Command) != TokenKind::Comma {
            return first;
        }
        let mut span = first.span();
        let mut elements = vec![first];
        while self.peek_kind(Mode::Command) == TokenKind::Comma {
            let comma = self.bump(Mode::Command);
            self.skip_newlines();
            let next = self.peek(Mode::Command);
            if is_terminator(next.kind) {
                self.report_token(
                    "MissingExpressionAfterOperator",
                    &format!("Missing expression after '{}' in expression.", comma.text),
                    &next,
                );
                break;
            }
            let element = self.parse_argument_single();
            span = span.cover(element.span());
            elements.push(element);
        }
        ExpressionAst::ArrayLiteral(ArrayLiteralAst { span, elements })
    }

    /// Parses the postfix operators that follow the expression without space.
    fn adjacent_postfix(&mut self, expression: ExpressionAst) -> ExpressionAst {
        if matches!(self.tz.peek_char(), Some('.' | '[')) {
            self.parse_postfix(expression)
        } else {
            expression
        }
    }

    /// Parses one argument of a command.
    pub(crate) fn parse_argument_single(&mut self) -> ExpressionAst {
        let token = self.peek(Mode::Command);
        match token.kind {
            TokenKind::Generic
            | TokenKind::StringLiteral
            | TokenKind::StringExpandable
            | TokenKind::HereStringLiteral
            | TokenKind::HereStringExpandable => {
                self.bump(Mode::Command);
                self.build_string(&token)
            }
            TokenKind::Number => {
                self.bump(Mode::Command);
                self.number_expression(&token)
            }
            TokenKind::Variable | TokenKind::SplattedVariable => {
                self.bump(Mode::Command);
                let variable = self.variable_expression(&token);
                self.adjacent_postfix(variable)
            }
            TokenKind::LParen => {
                let group = self.parse_paren_expression();
                self.adjacent_postfix(group)
            }
            TokenKind::DollarParen => {
                let group = self.parse_sub_expression();
                self.adjacent_postfix(group)
            }
            TokenKind::AtParen => {
                let group = self.parse_array_expression();
                self.adjacent_postfix(group)
            }
            TokenKind::AtCurly => self.parse_hashtable(),
            TokenKind::LCurly => self.parse_script_block_expression(),
            TokenKind::LBracket => {
                let bracket = self.parse_bracket_expression();
                self.parse_postfix(bracket)
            }
            _ => {
                self.report_token(
                    "UnexpectedToken",
                    &format!(
                        "Unexpected token '{}' in expression or statement.",
                        token.text
                    ),
                    &token,
                );
                self.bump(Mode::Command);
                self.error_expression(token.span.start)
            }
        }
    }

    /// Parses a redirection operator and its target.
    pub(crate) fn parse_redirection(&mut self, mode: Mode) -> RedirectionAst {
        let token = self.bump(mode);
        let redirection = match token.value {
            TokenValue::Redirection(redirection) => redirection,
            _ => Redirection::File {
                from: crate::token::RedirectionStream::Output,
                append: false,
            },
        };
        match redirection {
            Redirection::Merge { from, to } => RedirectionAst::Merging(MergingRedirectionAst {
                span: token.span,
                from_stream: from,
                to_stream: to,
            }),
            Redirection::File { from, append } => {
                let next = self.peek(Mode::Command);
                let location = if is_terminator(next.kind) || next.kind == TokenKind::Redirection {
                    self.report_token(
                        "MissingFileSpecification",
                        "Missing file specification after redirection operator.",
                        &next,
                    );
                    self.error_expression(next.span.start)
                } else {
                    self.parse_argument_single()
                };
                RedirectionAst::File(FileRedirectionAst {
                    span: self.span_from(token.span.start),
                    from_stream: from,
                    location,
                    append,
                })
            }
        }
    }
}

/// Returns the span of the redirection.
fn redirection_span(redirection: &RedirectionAst) -> Span {
    match redirection {
        RedirectionAst::File(node) => node.span,
        RedirectionAst::Merging(node) => node.span,
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
