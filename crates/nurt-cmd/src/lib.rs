// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cmd
// Responsibility:   Interpreter of batch files and cmd command lines for Danaco Nurt.
// Dependencies:     builtins, encoding, env, expand, interp, limits, os, parse, reader
// Author:           Danaco Official
// Version:          0.1.7, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Interpreter of batch files and `cmd` command lines for Danaco Nurt.
//!
//! The crate follows the phases of `cmd.exe`:
//!
//! | Phase | Task | Module |
//! |---|---|---|
//! | 0 | logical lines, continuation with `^`, blocks, labels | [`reader`] |
//! | 1 | percent expansion: `%%`, `%1`, `%*`, `%~dp0`, `%x%`, `%x:a=b%`, `%x:~n,m%` | [`expand`] |
//! | 2 | escapes, operators, blocks, `if`, `for` and redirections into a tree | [`parse`] |
//! | 3 | delayed expansion `!x!`, when a command runs | [`expand`] |
//! | 5-7 | display of echo, redirections, internal commands | [`interp`] |
//! | 7 | programs, batch files, pipes between processes, `start` | [`launch`] |
//! | 7 | `where`, `find`, `findstr`, `sort`, `more`, `timeout`, `choice`, `clip` run inside the process | `native` |
//!
//! The environment of the interpreter and its dynamic variables are in
//! [`env`](mod@env), the limits of `cmd.exe` in [`limits`] and the decoding of the
//! code pages of the console in [`encoding`]. The [`interp::Interpreter`]
//! runs batch files and command lines, and [`launch::ProcessLauncher`] lets
//! it start programs.
//! Unsafe code is limited to the module `os`, which wraps the path, process,
//! console and shell functions of the Windows API and the signal functions of
//! Unix; every block documents its safety conditions.

#![deny(missing_docs)]

pub mod changes;
pub mod encoding;
pub mod env;
pub mod expand;
pub mod interp;
pub mod launch;
pub mod limits;
pub mod parse;
pub mod reader;

mod builtins;
mod for_loop;
mod front;
mod native;
mod os;
mod pattern;
mod strip_quotes;

/// Runs the interpreter for one start of the program `cmd` and returns the
/// exit code of the process. The file commands change files directly; see
/// [`run_with_changes`] for a journaled layer.
#[must_use]
pub fn run(invocation: nurt_interp_host::Invocation) -> i32 {
    front::run(&invocation, None)
}

/// Runs the interpreter as [`run`] does, with `changes` as the layer through
/// which the file commands change files, when given.
#[must_use]
pub fn run_with_changes(
    invocation: nurt_interp_host::Invocation,
    changes: Option<std::sync::Arc<dyn changes::FileChanges>>,
) -> i32 {
    front::run(&invocation, changes)
}

/// Runs the interpreter for the command line `command_line`, the text that
/// follows `cmd.exe` (`/d /s /c "..."`), with the given environment and
/// handles, as the program does when it is started with that line. Returns
/// the exit code. Hosts and tests use it to run a call of another program
/// without a process.
#[must_use]
pub fn run_command_line(command_line: &str, environment: env::Environment, io: interp::Io) -> i32 {
    front::run_line(command_line, "cmd.exe", environment, io, None)
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
