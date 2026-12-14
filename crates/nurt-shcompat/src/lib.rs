// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-shcompat
// Responsibility:   POSIX sh and bash compatible interpreter built into Danaco Nurt.
// Dependencies:     ansic, api, arith, ast, brace, cli, dialect, error, expand, flow, glob, parser, pattern, prompt, request, runtime, state, vars
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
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
//! [`Request`] to run text, the [`Outcome`] of a run and the [`ParseError`]),
//! the parser, which turns text into the syntax tree of the [`ast`] module, and
//! the functions [`execute`] and [`execute_in_process`], which run a request.
//! The function [`run`] is the entry point of the executable when it runs as
//! `sh` or `bash`, and [`compat_label`] gives the note `compat: sh` or
//! `compat: bash` for a report. The interpreter needs a Unix system; on other
//! systems only the parser is available.

#![deny(missing_docs)]
#![deny(unsafe_code)]

mod ansic;
mod api;
#[cfg(unix)]
mod arith;
pub mod ast;
#[cfg(unix)]
mod brace;
mod cli;
mod dialect;
mod error;
#[cfg(unix)]
mod expand;
#[cfg(unix)]
mod flow;
#[cfg(unix)]
mod format;
#[cfg(unix)]
mod glob;
mod host;
mod parser;
#[cfg(unix)]
mod pattern;
#[cfg(unix)]
mod prompt;
mod request;
#[cfg(unix)]
mod runtime;
#[cfg(unix)]
mod state;
#[cfg(unix)]
mod vars;

pub use api::{execute, execute_in_process};
pub use cli::{CommandLine, parse_command_line};
pub use dialect::Dialect;
pub use error::ParseError;
pub use host::{compat_label, run};
pub use parser::{Parser, parse, parse_quoted_text};
pub use request::{Outcome, Request, ShellOptions, Source};

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
