// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cli
// Responsibility:   Library of the `nurt` command line interface.
// Dependencies:     app, interpreters
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Library of the `nurt` command line interface.
//!
//! [`main_with_args`] is the whole executable: it resolves the arguments to a
//! subcommand or to a program of the language, runs it on an engine and
//! returns the exit code ([`exit`]). The [`serve`] module implements the
//! protocol server started by `nurt serve`.

#![deny(missing_docs)]
#![forbid(unsafe_code)]

use std::ffi::OsString;
use std::io::{self, IsTerminal, Write};
use std::process::ExitCode;

pub mod app;
pub mod args;
pub mod banner;
#[cfg(feature = "cmd")]
pub mod cmd_changes;
pub mod commands;
pub mod complete;
pub mod doctor;
mod elevated;
pub mod exit;
pub mod integrations;
pub mod interpreters;
pub mod login;
#[cfg(feature = "node")]
pub mod npm_journal;
pub mod output;
pub mod params;
pub mod repl;
pub mod script_tests;
pub mod serve;
pub mod setup;
pub mod shell;
pub mod system;
pub mod text;
pub mod theme;
mod tool_definition;

pub use app::{CliError, Context, EngineSource, Io, SystemEngine, Terminal, run};

/// Runs the command line interface with the name under which the executable
/// was started followed by its arguments, and returns the exit code.
///
/// A name that starts with `-` (the form `login`, `su -` and `sshd` give to
/// the shell of an account) starts a login shell, and the name `sh` or `bash`
/// makes the executable the stand-in for the shell of the system; see
/// [`login`].
pub fn main_with_program<I: IntoIterator<Item = OsString>>(args: I) -> ExitCode {
    let mut args = args.into_iter();
    let program = args
        .next()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    main_with_args(login::entry_arguments(&program, args.collect()))
}

/// Longest wait for the answer of the service to the liveness test of its
/// link, the same as the `host` command waits.
#[cfg(feature = "service")]
const SERVICE_PING_TIMEOUT: std::time::Duration = std::time::Duration::from_millis(50);

/// Registers the link that the schedule commands use to reach the background
/// service of the account, so that `schedule.*` find the service that `host`
/// reports.
#[cfg(feature = "service")]
fn register_service_link() {
    nurt_core::register_service_link(|state_dir, max_age| {
        std::sync::Arc::new(nurt_service::ipc::client::ControlLink::new(
            nurt_service::ServicePaths::new(state_dir),
            max_age,
            SERVICE_PING_TIMEOUT,
        ))
    });
}

/// Without the service module the schedule commands see no service.
#[cfg(not(feature = "service"))]
fn register_service_link() {}

/// Runs the command line interface with the arguments that follow the name
/// of the executable and returns the exit code.
///
/// An argument that is not valid UTF-8 is a usage error.
pub fn main_with_args<I: IntoIterator<Item = OsString>>(args: I) -> ExitCode {
    // A drive without a medium must give an error, not a dialog of Windows
    // that waits for a person.
    nurt_core::system::return_device_errors();
    register_service_link();
    let mut words = Vec::new();
    for argument in args {
        match argument.into_string() {
            Ok(word) => words.push(word),
            Err(_) => {
                let _ = writeln!(io::stderr(), "nurt: an argument is not valid UTF-8");
                return ExitCode::from(exit::USAGE);
            }
        }
    }
    let stdin = io::stdin();
    let terminal = Terminal {
        stdin: stdin.is_terminal(),
        stdout: io::stdout().is_terminal(),
        stderr: io::stderr().is_terminal(),
    };
    // A console of Windows that is not Windows Terminal prints the escape
    // sequences of the colours as text until the process turns them on. A
    // console that refuses is left as it is.
    if terminal.stdout || terminal.stderr {
        let _ = nurt_core::system::enable_console_virtual_terminal();
    }
    // The lock of the standard input is taken per read: the servers of `mcp`
    // and `lsp` read the same stream from their own threads and would block
    // for ever behind a lock held for the whole process.
    let mut input = io::BufReader::new(stdin);
    let mut io = Io {
        out: &mut io::stdout(),
        err: &mut io::stderr(),
        input: &mut input,
        terminal,
    };
    app::run_process(&words, &mut io, &SystemEngine)
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
