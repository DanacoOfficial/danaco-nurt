// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cli
// Responsibility:   Command line interface of Danaco Nurt.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Command line interface of Danaco Nurt.
//!
//! The `nurt` executable runs programs given as arguments or files, offers an
//! interactive session, and hosts the protocol servers (`serve`, `mcp`, `lsp`)
//! and the background service in the same executable. Started as `sh`, `bash`,
//! `cmd`, `pwsh`, `node`, `npm` or `npx`, with `NURT_PERSONALITY` naming one of
//! them or with that name as the first argument, it runs the compatibility
//! interpreter of that name and ends with its exit code.

#![forbid(unsafe_code)]

use std::process::ExitCode;

/// Variable of glibc that bounds the number of its memory arenas.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
const ARENA_VARIABLE: &str = "MALLOC_ARENA_MAX";

/// Arenas of a long-running server: glibc gives every thread that allocates
/// an arena of its own, up to eight per processor, and keeps the memory a
/// finished request freed in it, so that `nurt serve` grew to gigabytes.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
const SERVER_ARENAS: &str = "2";

/// Starts a long-running server (`serve`, `mcp`, `lsp`) again with the
/// arenas of glibc bounded, unless the environment already bounds them; the
/// variable is read by glibc only when the process starts. When the start
/// fails the server runs as it is.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
fn bound_server_arenas() {
    use std::os::unix::process::CommandExt;
    let mut args = std::env::args_os().skip(1);
    let server = args
        .next()
        .is_some_and(|first| matches!(first.to_str(), Some("serve" | "mcp" | "lsp")));
    if !server || std::env::var_os(ARENA_VARIABLE).is_some() {
        return;
    }
    let Ok(program) = std::env::current_exe() else {
        return;
    };
    let mut command = std::process::Command::new(program);
    if let Some(name) = std::env::args_os().next() {
        command.arg0(name);
    }
    // `exec` returns only when the start failed.
    let _ = command
        .args(std::env::args_os().skip(1))
        .env(ARENA_VARIABLE, SERVER_ARENAS)
        .exec();
}

/// Runs the program and returns the exit code.
fn main() -> ExitCode {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    bound_server_arenas();
    match nurt_cli::interpreters::select_for_process() {
        Some(invocation) => {
            let code = nurt_cli::interpreters::run_process(invocation);
            std::process::exit(code)
        }
        None => nurt_cli::main_with_program(std::env::args_os()),
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
