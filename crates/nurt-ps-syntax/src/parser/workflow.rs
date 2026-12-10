// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-syntax::parser::workflow
// Responsibility:   The block statements of a workflow: parallel, sequence and InlineScript.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! `parallel { }`, `sequence { }` and `InlineScript { }`.

use super::Parser;
use crate::ast::{BlockStatementAst, BlockStatementKind, StatementAst};
use crate::lexer::Mode;
use crate::token::TokenKind;

impl Parser<'_> {
    /// Parses a statement that starts with `parallel`, `sequence` or
    /// `InlineScript` and holds one statement block.
    pub(super) fn parse_block_statement(&mut self) -> StatementAst {
        let keyword = self.bump(Mode::Statement);
        let kind = match keyword.kind {
            TokenKind::Parallel => BlockStatementKind::Parallel,
            TokenKind::Sequence => BlockStatementKind::Sequence,
            _ => BlockStatementKind::InlineScript,
        };
        let body = self.parse_block();
        StatementAst::Block(BlockStatementAst {
            span: self.span_from(keyword.span.start),
            kind,
            body,
        })
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
