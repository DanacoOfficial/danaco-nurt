// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-shcompat
// Responsibility:   POSIX sh and bash compatible interpreter built into Danaco Nurt.
// Dependencies:     ansic, ast, dialect, error, parser, request
// Author:           Danaco Official
// Version:          0.1.6, 2026-12-03
// License:          see the LICENSE file or https://www.danaco-group.pl

//! POSIX sh and bash compatible interpreter built into Danaco Nurt.
//!
//! The crate runs scripts and command lines written for `sh` and `bash`
//! without another shell: it parses the text, expands the words and runs the
//! commands itself, and starts external programs directly. The language, the
//! builtin commands and the process model are specified in
//! `spec/shell-compat.md`.
//!
//! The crate holds the types of the interface (the [`Dialect`], the
//! [`Request`] to run text, the [`Outcome`] of a run and the [`ParseError`])
//! and the parser, which turns text into the syntax tree of the [`ast`]
//! module.

#![deny(missing_docs)]
#![forbid(unsafe_code)]

mod ansic;
pub mod ast;
mod dialect;
mod error;
mod parser;
mod request;

pub use dialect::Dialect;
pub use error::ParseError;
pub use parser::{Parser, parse};
pub use request::{Outcome, Request, ShellOptions, Source};

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
