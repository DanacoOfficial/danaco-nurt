// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-syntax::parser::types
// Responsibility:   Type names, attributes, parameters, classes, enums and using statements of the PowerShell parser.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Type names, attributes, parameter lists, `class` and `enum` definitions
//! and `using` statements.

use std::sync::Arc;

use super::Parser;
use super::stmt::token_text;
use crate::ast::{
    AttributeAst, AttributeBaseAst, ConstructorCallAst, ConstructorCallKind, ExpressionAst,
    FunctionMemberAst, HashtableAst, MemberAst, MemberAttributes, NamedAttributeArgumentAst,
    ParameterAst, PropertyMemberAst, StatementAst, TypeConstraintAst, TypeDefinitionAst,
    TypeDefinitionKind, TypeName, UsingStatementAst, UsingStatementKind, VariableExpressionAst,
};
use crate::lexer::Mode;
use crate::literal::VariablePath;
use crate::position::Span;
use crate::token::{Token, TokenKind};

/// Splits `text` at the first comma outside brackets.
fn split_assembly(text: &str) -> (&str, Option<&str>) {
    let mut depth = 0usize;
    for (index, c) in text.char_indices() {
        match c {
            '[' => depth += 1,
            ']' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                let name = text.get(..index).unwrap_or(text);
                let assembly = text.get(index + 1..).unwrap_or("");
                return (name, Some(assembly));
            }
            _ => {}
        }
    }
    (text, None)
}

/// Splits `text` at every comma outside brackets.
fn split_arguments(text: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut depth = 0usize;
    let mut start = 0usize;
    for (index, c) in text.char_indices() {
        match c {
            '[' => depth += 1,
            ']' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                parts.push(text.get(start..index).unwrap_or(""));
                start = index + 1;
            }
            _ => {}
        }
    }
    parts.push(text.get(start..).unwrap_or(""));
    parts
}

/// Parses the text of a type name.
fn parse_core(text: &str, span: Span) -> TypeName {
    let text = text.trim();
    if text.ends_with(']') {
        let mut depth = 0usize;
        let mut open = None;
        for (index, c) in text.char_indices().rev() {
            match c {
                ']' => depth += 1,
                '[' => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        open = Some(index);
                        break;
                    }
                }
                _ => {}
            }
        }
        if let Some(open) = open {
            let prefix = text.get(..open).unwrap_or("").trim_end();
            let inner = text.get(open + 1..text.len() - 1).unwrap_or("");
            if !prefix.is_empty() {
                if inner.chars().all(|c| c == ',' || c.is_whitespace()) {
                    let rank = inner.matches(',').count() + 1;
                    return TypeName::Array {
                        span,
                        element: Box::new(parse_core(prefix, span)),
                        rank: u32::try_from(rank).unwrap_or(1),
                    };
                }
                let arguments = split_arguments(inner)
                    .into_iter()
                    .map(|part| parse_type_name_text(part, span))
                    .collect();
                return TypeName::Generic {
                    span,
                    base: Box::new(TypeName::Simple {
                        span,
                        name: prefix.to_owned(),
                        assembly: None,
                    }),
                    arguments,
                };
            }
        }
    }
    TypeName::Simple {
        span,
        name: text.to_owned(),
        assembly: None,
    }
}

/// Builds a type name from the text between the brackets of `[ … ]`:
/// `int`, `System.IO.File`, `List[string]`, `int[]`, `string[,]`,
/// `Type, Assembly`.
pub(crate) fn parse_type_name_text(text: &str, span: Span) -> TypeName {
    let (name, assembly) = split_assembly(text.trim());
    let parsed = parse_core(name, span);
    match (parsed, assembly) {
        (
            TypeName::Simple {
                span, name: simple, ..
            },
            Some(assembly),
        ) => TypeName::Simple {
            span,
            name: simple,
            assembly: Some(assembly.trim().to_owned()),
        },
        (other, _) => other,
    }
}

/// Reports whether the token is a word of a type name.
fn is_word(token: &Token) -> bool {
    token.kind == TokenKind::Generic || token.kind.is_keyword()
}

impl<'a> Parser<'a> {
    /// Parses `[ … ]` at the next token: an attribute with arguments or a
    /// type constraint.
    pub(crate) fn parse_bracketed(&mut self) -> Option<AttributeBaseAst> {
        let open = self.peek(Mode::Expression);
        if open.kind != TokenKind::LBracket {
            return None;
        }
        self.bump(Mode::Expression);
        let Some(name) = self.scan_type_token() else {
            let next = self.peek(Mode::Expression);
            self.report_token("MissingTypename", "Missing type name after '['.", &next);
            if next.kind == TokenKind::RBracket {
                self.bump(Mode::Expression);
            }
            return None;
        };
        let type_name = parse_type_name_text(&name.text, name.span);
        if self.peek_kind(Mode::Expression) == TokenKind::LParen {
            self.bump(Mode::Expression);
            let (positional_arguments, named_arguments) = self.parse_attribute_arguments();
            self.expect_token(
                Mode::Expression,
                TokenKind::RBracket,
                "EndSquareBracketExpectedAtEndOfAttribute",
                "Missing ']' at the end of the attribute.",
            );
            return Some(AttributeBaseAst::Attribute(AttributeAst {
                span: self.span_from(open.span.start),
                type_name,
                positional_arguments,
                named_arguments,
            }));
        }
        self.expect_token(
            Mode::Expression,
            TokenKind::RBracket,
            "EndSquareBracketExpectedAtEndOfType",
            "Missing ']' at the end of the type name.",
        );
        Some(AttributeBaseAst::TypeConstraint(TypeConstraintAst {
            span: self.span_from(open.span.start),
            type_name,
        }))
    }

    /// Parses the arguments of an attribute.
    fn parse_attribute_arguments(
        &mut self,
    ) -> (Vec<ExpressionAst>, Vec<NamedAttributeArgumentAst>) {
        let saved_comma = std::mem::replace(&mut self.no_comma, true);
        let mut positional = Vec::new();
        let mut named = Vec::new();
        loop {
            self.skip_newlines();
            let next = self.peek(Mode::Expression);
            if matches!(next.kind, TokenKind::RParen | TokenKind::EndOfInput) {
                break;
            }
            let before = self.tz.offset();
            let word = self.peek(Mode::Member);
            let mut handled = false;
            if word.kind == TokenKind::Identifier
                && !word.text.starts_with(|c: char| c.is_ascii_digit())
            {
                let saved = self.save();
                self.bump(Mode::Member);
                let after = self.peek(Mode::Expression);
                if after.kind == TokenKind::Equals {
                    self.bump(Mode::Expression);
                    self.skip_newlines();
                    let value = self.parse_expression();
                    named.push(NamedAttributeArgumentAst {
                        span: self.span_from(word.span.start),
                        argument_name: word.text.clone(),
                        argument: value,
                        expression_omitted: false,
                    });
                    handled = true;
                } else if matches!(after.kind, TokenKind::Comma | TokenKind::RParen) {
                    named.push(NamedAttributeArgumentAst {
                        span: word.span,
                        argument_name: word.text.clone(),
                        argument: ExpressionAst::Variable(VariableExpressionAst {
                            span: word.span,
                            variable_path: VariablePath::parse("true", false),
                            splatted: false,
                        }),
                        expression_omitted: true,
                    });
                    handled = true;
                } else {
                    self.restore(saved);
                }
            }
            if !handled {
                positional.push(self.parse_expression());
            }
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
        self.no_comma = saved_comma;
        self.expect_token(
            Mode::Expression,
            TokenKind::RParen,
            "MissingEndParenthesisInAttribute",
            "Missing ')' in the attribute argument list.",
        );
        (positional, named)
    }

    /// Parses the parameters of a `param` block or a function, up to the
    /// closing `)`, which is not consumed.
    pub(crate) fn parse_parameters(&mut self) -> Vec<ParameterAst> {
        let mut parameters = Vec::new();
        loop {
            self.skip_newlines();
            let next = self.peek(Mode::Expression);
            if matches!(next.kind, TokenKind::RParen | TokenKind::EndOfInput) {
                break;
            }
            let before = self.tz.offset();
            parameters.push(self.parse_parameter());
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
        parameters
    }

    /// Parses a parameter.
    fn parse_parameter(&mut self) -> ParameterAst {
        let first = self.peek(Mode::Expression);
        let mut attributes = Vec::new();
        while self.peek_kind(Mode::Expression) == TokenKind::LBracket {
            match self.parse_bracketed() {
                Some(attribute) => attributes.push(attribute),
                None => break,
            }
            self.skip_newlines();
        }
        let variable = self.peek(Mode::Expression);
        let name = if variable.kind == TokenKind::Variable {
            self.bump(Mode::Expression);
            self.variable_node(&variable)
        } else {
            self.report_token(
                "MissingVariableNameAfterAttributes",
                "Variable is not assigned in the parameter declaration.",
                &variable,
            );
            loop {
                let skip = self.peek(Mode::Expression);
                if matches!(
                    skip.kind,
                    TokenKind::Comma | TokenKind::RParen | TokenKind::EndOfInput
                ) {
                    break;
                }
                self.bump(Mode::Expression);
            }
            VariableExpressionAst {
                span: Span::empty(variable.span.start),
                variable_path: VariablePath::parse("", false),
                splatted: false,
            }
        };
        let mut default_value = None;
        if self.peek_kind(Mode::Expression) == TokenKind::Equals {
            self.bump(Mode::Expression);
            self.skip_newlines();
            let saved = std::mem::replace(&mut self.no_comma, true);
            let first_value = self.parse_expression();
            self.no_comma = saved;
            let mut span = first_value.span();
            let mut elements = vec![first_value];
            while self.peek_kind(Mode::Expression) == TokenKind::Comma {
                let state = self.save();
                self.bump(Mode::Expression);
                self.skip_newlines();
                if matches!(
                    self.peek_kind(Mode::Expression),
                    TokenKind::Variable
                        | TokenKind::LBracket
                        | TokenKind::RParen
                        | TokenKind::EndOfInput
                ) {
                    self.restore(state);
                    break;
                }
                let element = self.parse_unary();
                span = span.cover(element.span());
                elements.push(element);
            }
            default_value = if elements.len() == 1 {
                elements.pop()
            } else {
                Some(ExpressionAst::ArrayLiteral(crate::ast::ArrayLiteralAst {
                    span,
                    elements,
                }))
            };
        }
        ParameterAst {
            span: self.span_from(first.span.start),
            name,
            attributes,
            default_value,
        }
    }

    /// Parses a `using` statement.
    pub(crate) fn parse_using(&mut self) -> UsingStatementAst {
        let keyword = self.bump(Mode::Statement);
        let kind_token = self.peek(Mode::Command);
        let kind = match kind_token.text.to_ascii_lowercase().as_str() {
            "namespace" => Some(UsingStatementKind::Namespace),
            "module" => Some(UsingStatementKind::Module),
            "assembly" => Some(UsingStatementKind::Assembly),
            "command" => Some(UsingStatementKind::Command),
            "type" => Some(UsingStatementKind::Type),
            _ => None,
        };
        let Some(kind) = kind else {
            self.report_token(
                "InvalidUsingStatement",
                "A using statement must be followed by namespace, module, assembly, command or type.",
                &kind_token,
            );
            self.recover_statement();
            return UsingStatementAst {
                span: self.span_from(keyword.span.start),
                kind: UsingStatementKind::Namespace,
                name: None,
                alias: None,
                module_specification: None,
            };
        };
        self.bump(Mode::Command);
        let mut name = None;
        let mut module_specification: Option<HashtableAst> = None;
        let next = self.peek(Mode::Command);
        match next.kind {
            TokenKind::AtCurly => {
                if let ExpressionAst::Hashtable(table) = self.parse_hashtable() {
                    module_specification = Some(table);
                }
            }
            TokenKind::Generic | TokenKind::StringLiteral | TokenKind::StringExpandable => {
                if let ExpressionAst::StringConstant(text) = self.parse_argument_single() {
                    name = Some(text);
                }
            }
            _ => {
                self.report_token(
                    "MissingUsingItemName",
                    "Missing name in the using statement.",
                    &next,
                );
            }
        }
        UsingStatementAst {
            span: self.span_from(keyword.span.start),
            kind,
            name,
            alias: None,
            module_specification,
        }
    }

    /// Parses `[Attribute()]` lines followed by a `class` or `enum`
    /// definition; restores the parser and returns `None` otherwise.
    pub(crate) fn try_parse_attributed_type(&mut self) -> Option<StatementAst> {
        let saved = self.save();
        let start = self.peek(Mode::Statement).span.start;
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
        if !matches!(
            self.peek_kind(Mode::Statement),
            TokenKind::Class | TokenKind::Enum
        ) {
            self.restore(saved);
            return None;
        }
        let mut statement = self.parse_type_definition();
        if let StatementAst::TypeDefinition(definition) = &mut statement {
            definition.attributes = attributes;
            definition.span = Span::new(start, definition.span.end);
        }
        Some(statement)
    }

    /// Parses a `class` or an `enum` definition.
    pub(crate) fn parse_type_definition(&mut self) -> StatementAst {
        let keyword = self.bump(Mode::Statement);
        let is_enum = keyword.kind == TokenKind::Enum;
        let name_token = self.peek(Mode::Command);
        let mut name = if name_token.kind == TokenKind::Generic {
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
        let mut has_colon = false;
        if name.len() > 1 && name.ends_with(':') {
            name.pop();
            has_colon = true;
        }
        let mut base_types = Vec::new();
        if has_colon || self.peek_kind(Mode::Expression) == TokenKind::Colon {
            if !has_colon {
                self.bump(Mode::Expression);
            }
            loop {
                let base = self.peek(Mode::Command);
                if base.kind != TokenKind::Generic {
                    self.report_token(
                        "MissingBaseClassOrInterface",
                        "Missing base type name after ':'.",
                        &base,
                    );
                    break;
                }
                self.bump(Mode::Command);
                base_types.push(TypeConstraintAst {
                    span: base.span,
                    type_name: parse_type_name_text(&token_text(&base), base.span),
                });
                if self.peek_kind(Mode::Command) == TokenKind::Comma {
                    self.bump(Mode::Command);
                } else {
                    break;
                }
            }
        }
        self.skip_newlines();
        let open = self.peek(Mode::Expression);
        let mut members = Vec::new();
        if open.kind == TokenKind::LCurly {
            self.bump(Mode::Expression);
            let saved = std::mem::replace(&mut self.no_comma, false);
            if is_enum {
                self.parse_enum_members(&mut members);
            } else {
                self.parse_class_members(&name, &mut members);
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
                "MissingTypeBody",
                &format!("Missing body of the {} definition.", keyword.text),
                &open,
            );
        }
        StatementAst::TypeDefinition(TypeDefinitionAst {
            span: self.span_from(keyword.span.start),
            name,
            kind: if is_enum {
                TypeDefinitionKind::Enum
            } else {
                TypeDefinitionKind::Class
            },
            attributes: Vec::new(),
            base_types,
            members,
        })
    }

    /// Parses the members of an enum.
    fn parse_enum_members(&mut self, members: &mut Vec<MemberAst>) {
        loop {
            self.skip_separators();
            while self.peek_kind(Mode::Expression) == TokenKind::Comma {
                self.bump(Mode::Expression);
                self.skip_separators();
            }
            let token = self.peek(Mode::Statement);
            if matches!(token.kind, TokenKind::RCurly | TokenKind::EndOfInput) {
                break;
            }
            let before = self.tz.offset();
            if is_word(&token) {
                self.bump(Mode::Statement);
                let name = if token.kind == TokenKind::Generic {
                    token_text(&token)
                } else {
                    token.text.clone()
                };
                let mut initial_value = None;
                if self.peek_kind(Mode::Expression) == TokenKind::Equals {
                    self.bump(Mode::Expression);
                    self.skip_newlines();
                    let saved = std::mem::replace(&mut self.no_comma, true);
                    initial_value = Some(self.parse_expression());
                    self.no_comma = saved;
                }
                members.push(MemberAst::Property(PropertyMemberAst {
                    span: self.span_from(token.span.start),
                    name,
                    property_type: None,
                    attributes: Vec::new(),
                    modifiers: MemberAttributes::default(),
                    initial_value,
                }));
            } else {
                self.report_token(
                    "InvalidEnumMember",
                    &format!("Unexpected token '{}' in the enum definition.", token.text),
                    &token,
                );
                self.recover_statement();
            }
            if self.tz.offset() <= before {
                self.bump(Mode::Statement);
            }
        }
    }

    /// Parses the members of a class.
    fn parse_class_members(&mut self, class_name: &str, members: &mut Vec<MemberAst>) {
        loop {
            self.skip_separators();
            let token = self.peek(Mode::Statement);
            if matches!(token.kind, TokenKind::RCurly | TokenKind::EndOfInput) {
                break;
            }
            let before = self.tz.offset();
            match self.parse_class_member(class_name) {
                Some(member) => {
                    members.push(member);
                    self.end_of_statement();
                }
                None => self.recover_statement(),
            }
            if self.tz.offset() <= before {
                self.bump(Mode::Statement);
            }
        }
    }

    /// Parses a member of a class.
    fn parse_class_member(&mut self, class_name: &str) -> Option<MemberAst> {
        let start = self.peek(Mode::Statement).span.start;
        let mut attributes = Vec::new();
        let mut member_type: Option<TypeConstraintAst> = None;
        let mut modifiers = MemberAttributes::default();
        loop {
            let token = self.peek(Mode::Statement);
            if token.kind == TokenKind::LBracket {
                match self.parse_bracketed() {
                    Some(AttributeBaseAst::Attribute(attribute)) => {
                        attributes.push(attribute);
                        self.skip_newlines();
                    }
                    Some(AttributeBaseAst::TypeConstraint(constraint)) => {
                        if member_type.is_some() {
                            self.report_span(
                                "DuplicateMemberType",
                                "A class member can have only one type.",
                                constraint.span,
                                false,
                            );
                        }
                        member_type = Some(constraint);
                    }
                    None => return None,
                }
                continue;
            }
            if is_word(&token) {
                let lower = token.text.to_ascii_lowercase();
                if lower == "static" {
                    modifiers.is_static = true;
                    self.bump(Mode::Statement);
                    continue;
                }
                if lower == "hidden" {
                    modifiers.is_hidden = true;
                    self.bump(Mode::Statement);
                    continue;
                }
            }
            break;
        }
        let token = self.peek(Mode::Statement);
        if token.kind == TokenKind::Variable {
            self.bump(Mode::Statement);
            let variable = self.variable_node(&token);
            let mut initial_value = None;
            if self.peek_kind(Mode::Expression) == TokenKind::Equals {
                self.bump(Mode::Expression);
                self.skip_newlines();
                initial_value = Some(self.parse_expression());
            }
            return Some(MemberAst::Property(PropertyMemberAst {
                span: self.span_from(start),
                name: variable.variable_path.name,
                property_type: member_type,
                attributes,
                modifiers,
                initial_value,
            }));
        }
        if !is_word(&token) {
            self.report_token(
                "InvalidClassMember",
                &format!("Unexpected token '{}' in the class definition.", token.text),
                &token,
            );
            return None;
        }
        self.bump(Mode::Statement);
        let name = if token.kind == TokenKind::Generic {
            token_text(&token)
        } else {
            token.text.clone()
        };
        let open = self.peek(Mode::Expression);
        if open.kind != TokenKind::LParen {
            self.report_token(
                "MissingMethodParameterList",
                "Missing '(' after the method name.",
                &open,
            );
            return None;
        }
        self.bump(Mode::Expression);
        let saved = std::mem::replace(&mut self.no_comma, false);
        let parameters = self.parse_parameters();
        self.skip_newlines();
        self.expect_token(
            Mode::Expression,
            TokenKind::RParen,
            "MissingEndParenthesisInMethodDeclaration",
            "Missing ')' in the method declaration.",
        );
        self.no_comma = saved;
        let mut constructor_call = None;
        let colon = self.peek(Mode::Expression);
        if colon.kind == TokenKind::Colon {
            self.bump(Mode::Expression);
            let which = self.peek(Mode::Member);
            let call_kind = match which.text.to_ascii_lowercase().as_str() {
                "base" => Some(ConstructorCallKind::Base),
                "this" => Some(ConstructorCallKind::This),
                _ => None,
            };
            if let (Some(kind), TokenKind::Identifier) = (call_kind, which.kind) {
                self.bump(Mode::Member);
                if self.peek_kind(Mode::Expression) == TokenKind::LParen {
                    self.bump(Mode::Expression);
                    let arguments = self.parse_call_arguments();
                    constructor_call = Some(ConstructorCallAst {
                        span: self.span_from(colon.span.start),
                        kind,
                        arguments,
                    });
                }
            } else {
                self.report_token(
                    "InvalidConstructorInitializer",
                    "Expected 'base' or 'this' after ':' in the constructor.",
                    &which,
                );
            }
        }
        self.skip_newlines();
        let body_open = self.peek(Mode::Expression);
        if body_open.kind != TokenKind::LCurly {
            self.report_token(
                "MissingMethodBody",
                "Missing the body of the method.",
                &body_open,
            );
            return None;
        }
        self.bump(Mode::Expression);
        let saved = std::mem::replace(&mut self.no_comma, false);
        let mut body = self.parse_script_block(false, TokenKind::RCurly);
        self.expect_token(
            Mode::Expression,
            TokenKind::RCurly,
            "MissingEndCurlyBrace",
            "Missing closing '}' in statement block or type definition.",
        );
        self.no_comma = saved;
        body.span = self.span_from(body_open.span.start);
        let is_constructor = member_type.is_none() && name.eq_ignore_ascii_case(class_name);
        Some(MemberAst::Function(FunctionMemberAst {
            span: self.span_from(start),
            name,
            return_type: member_type,
            attributes,
            modifiers,
            parameters,
            is_constructor,
            constructor_call,
            body: Arc::new(body),
        }))
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
