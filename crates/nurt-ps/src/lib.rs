// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps
// Responsibility:   The pwsh and powershell.exe personality of Danaco Nurt: the entry point of the PowerShell 7 interpreter.
// Dependencies:     nurt_interp_host, nurt_ps_runtime, nurt_ps_syntax, nurt_ps_bcl, nurt_ps_cmdlets, nurt_ps_modules, reedline, crossterm, base64
// Author:           Danaco Official
// Version:          0.1.6, 2026-12-03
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
