// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-syntax::script
// Responsibility:   Result of parsing one PowerShell source text.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Result of parsing one PowerShell source text.

use std::path::PathBuf;
use std::sync::Arc;

use crate::ast::ScriptBlockAst;
use crate::error::ParseError;
use crate::token::Token;

/// A parsed source: the counterpart of the three results of
/// `Parser.ParseInput` (tree, tokens, errors) together with the source.
#[derive(Clone, Debug, PartialEq)]
pub struct ParsedScript {
    /// Source text exactly as given to the parser; spans index into it.
    pub source: Arc<str>,
    /// File the source was read from, when it came from a file.
    pub file: Option<PathBuf>,
    /// Syntax tree; present even when there are errors.
    pub ast: Arc<ScriptBlockAst>,
    /// Tokens in source order, comments and line breaks included, ending
    /// with [`crate::token::TokenKind::EndOfInput`].
    pub tokens: Vec<Token>,
    /// Syntax errors in source order.
    pub errors: Vec<ParseError>,
}

impl ParsedScript {
    /// Whether the source parsed without errors.
    #[must_use]
    pub fn is_valid(&self) -> bool {
        self.errors.is_empty()
    }

    /// Whether every error is caused by input that ended too early, so an
    /// interactive session should read another line.
    #[must_use]
    pub fn is_incomplete(&self) -> bool {
        !self.errors.is_empty() && self.errors.iter().all(|error| error.incomplete_input)
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
