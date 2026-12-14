// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cli
// Responsibility:   Command line interface of Danaco Nurt.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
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

/// Runs the program and returns the exit code.
fn main() -> ExitCode {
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
