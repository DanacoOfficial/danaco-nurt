// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-syntax::parser::configuration
// Responsibility:   The `configuration Name { … }` statement of desired state configuration.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! `configuration Name { … }`: the body is a script block; the resource
//! statements inside it (`Node 'a' { File F { Path = 'x' } }`) parse as
//! commands whose arguments are a name and a script block of `Name = value`
//! commands, and the runtime reads them as resources.

use std::sync::Arc;

use super::Parser;
use super::stmt::token_text;
use crate::ast::{
    ConfigurationDefinitionAst, ExpressionAst, StatementAst, StringConstantExpressionAst,
    StringConstantType,
};
use crate::lexer::Mode;
use crate::token::TokenKind;

impl Parser<'_> {
    /// Parses a statement that starts with `configuration`.
    pub(super) fn parse_configuration(&mut self) -> StatementAst {
        let keyword = self.bump(Mode::Statement);
        let name_token = self.peek(Mode::Command);
        let name = if matches!(
            name_token.kind,
            TokenKind::Generic | TokenKind::StringLiteral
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
        let instance_name = ExpressionAst::StringConstant(StringConstantExpressionAst {
            span: name_token.span,
            value: name,
            string_constant_type: StringConstantType::BareWord,
        });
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
                "MissingStatementBlock",
                "Missing statement block in the configuration.",
                &open,
            );
            self.empty_script_block(open.span.start)
        };
        StatementAst::Configuration(ConfigurationDefinitionAst {
            span: self.span_from(keyword.span.start),
            instance_name,
            body: Arc::new(body),
            invocation: false,
        })
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
