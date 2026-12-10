// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-syntax
// Responsibility:   Tokenizer, parser and syntax tree of the PowerShell 7 language.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Tokenizer, parser and syntax tree of the PowerShell 7 language.
//!
//! The crate is the first stage of the PowerShell interpreter of Danaco Nurt
//! (`nurt pwsh`). It is written in Rust from the documented behaviour of
//! PowerShell 7.5; the names of tokens and nodes follow
//! `System.Management.Automation.Language` so that results can be compared
//! with those of PowerShell itself.
//!
//! The crate has no dependencies and no access to the system.

#![deny(missing_docs)]
#![forbid(unsafe_code)]

pub mod ast;
pub mod error;
pub mod json;
pub mod lexer;
pub mod literal;
pub mod manifest;
pub mod parser;
pub mod position;
pub mod script;
pub mod token;

pub use crate::error::ParseError;
pub use crate::json::ast_to_json;
pub use crate::lexer::{Checkpoint, Mode, Tokenizer, tokenize};
pub use crate::literal::{Constant, ScopeQualifier, VariablePath};
pub use crate::manifest::{DataValue, parse_data};
pub use crate::parser::{parse_file, parse_input};
pub use crate::position::{Position, Span};
pub use crate::script::ParsedScript;
pub use crate::token::{Redirection, RedirectionStream, Token, TokenFlags, TokenKind, TokenValue};

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
