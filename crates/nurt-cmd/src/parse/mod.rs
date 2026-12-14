// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cmd::parse
// Responsibility:   Phase 2 of cmd.exe: special characters, blocks and redirections into a syntax tree.
// Dependencies:     ast, lexer, parser
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Phase 2 of `cmd.exe`: special characters, blocks and redirections into a
//! syntax tree.
//!
//! [`parse_line`] reads one logical line after percent expansion and returns
//! a [`Line`]. The tree is described in [`ast`]; the rules for `^` and
//! quotes are in [`lexer`].

pub mod ast;
pub mod lexer;

mod parser;

pub use ast::Line;
pub use parser::{ParseError, ParseOptions, parse_line};

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
