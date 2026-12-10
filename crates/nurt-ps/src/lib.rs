// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps
// Responsibility:   The pwsh and powershell.exe personality of Danaco Nurt: the entry point of the PowerShell 7 interpreter.
// Dependencies:     nurt_interp_host, nurt_ps_runtime, nurt_ps_syntax, nurt_ps_bcl, nurt_ps_cmdlets, nurt_ps_modules, reedline, crossterm, base64
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `pwsh` and `powershell.exe` personality of Danaco Nurt.
//!
//! [`run`] is the entry point named by the contract of the compatibility
//! interpreters: `nurt-cli` calls it when the program is started as `pwsh`,
//! `powershell` or `pwsh-preview`, or with `NURT_PERSONALITY=pwsh`, and
//! exits with the code it returns.
//!
//! The crate contains no interpreter. It reads the command line of `pwsh`
//! (`-Command`, `-File`, `-EncodedCommand`, `-NoProfile`, `-NonInteractive`,
//! `-NoLogo`, `-NoExit`, `-ExecutionPolicy`, `-WorkingDirectory`,
//! `-InputFormat`, `-OutputFormat`, `-Version`, `-?`), assembles a session
//! from the crates of the interpreter, reads the profile of an interactive
//! session, runs the script, runs the interactive loop when there is no
//! script and the streams are a terminal, and writes and reads CLIXML for
//! `-OutputFormat xml` and `-InputFormat xml`.
//!
//! | Crate | What it gives the session |
//! |---|---|
//! | `nurt-ps-runtime` | the interpreter: values, operators, statements, functions, pipelines, classes, jobs |
//! | `nurt-ps-bcl` | the emulated types of the base class library |
//! | `nurt-ps-cmdlets` | the utility, management and administration cmdlets, the COM objects, CLIXML, the gateway to the Nurt engine |
//! | `nurt-ps-modules` | the module loader, the manifests and the gallery cmdlets |

#![forbid(unsafe_code)]
#![allow(
    dead_code,
    unused_imports,
    clippy::enum_variant_names,
    clippy::result_large_err,
    clippy::cognitive_complexity,
    clippy::type_complexity,
    reason = "the error of the PowerShell runtime carries the full error record, and the members follow the .NET API one to one; parts wait for the platforms and cmdlets that use them"
)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

mod app;
mod assembly;
mod clixml;
mod command;
mod help;
mod host;
mod options;
mod repl;
mod version;

use nurt_interp_host::Invocation;
use nurt_ps_runtime::{PsHost, SessionOptions};

/// The options of a session as `pwsh` assembles it around `host`: the
/// types of the base class library, the cmdlets, the module loader and the
/// gateway to the Nurt engine. The caller may change them, such as the
/// location or the environment, before `Session::new`.
///
/// # Examples
///
/// ```
/// use nurt_ps_runtime::{BufferHost, Session};
///
/// let host = BufferHost::new();
/// let mut session = Session::new(nurt_ps::session_options(Box::new(host.clone())));
/// let parsed = nurt_ps_syntax::parse_input("1..3 | Measure-Object | ForEach-Object Count");
/// session.execute(&parsed, Vec::new());
/// assert_eq!(host.output_text().trim(), "3");
/// ```
///
/// The example runs a pipeline in a session built from these options.
#[must_use]
pub fn session_options(host: Box<dyn PsHost>) -> SessionOptions {
    assembly::options(host).0
}

/// Runs the PowerShell interpreter for one invocation and returns the exit
/// code of the process.
///
/// The arguments of the invocation are the command line of `pwsh` after
/// `argv[0]`. The exit code is 0 for success, 1 after a terminating error or
/// a failed last statement of `-Command`, N after `exit N`, and 64 when the
/// command line is wrong.
#[must_use]
pub fn run(invocation: Invocation) -> i32 {
    let arguments: Vec<String> = invocation
        .args
        .iter()
        .map(|argument| argument.to_string_lossy().into_owned())
        .collect();
    match options::parse(&arguments) {
        Ok(options) => app::execute(options),
        Err(message) => {
            host::write_stderr(&format!("{message}\n"));
            app::EXIT_USAGE
        }
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
