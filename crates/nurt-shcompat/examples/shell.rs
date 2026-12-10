// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-shcompat::examples::shell
// Responsibility:   A small program that runs the interpreter, for the tests and for the conformance runs.
// Dependencies:     nurt_shcompat
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! A small program that runs the interpreter as `sh` or as `bash`.
//!
//! The program is a multi-call binary: the name that started it selects the
//! shell. Started as `sh` it is a POSIX shell, started as `bash` or `rbash` it is
//! bash (`rbash` is restricted). Started under any other name (`shell`), the
//! first argument names the dialect (`sh` or `bash`) and the rest is the command
//! line of the shell. The tests of the crate and the conformance runs start this
//! program, the conformance runs through links named `bash`, `rbash` and `sh`.

use std::io::Write;
use std::process::ExitCode;

use nurt_shcompat::{CommandLine, Dialect, execute_in_process, parse_command_line};

/// Returns the dialect that the program name selects.
fn dialect_of(name: &str) -> Dialect {
    if name == "sh" {
        Dialect::Sh
    } else {
        Dialect::Bash
    }
}

/// Runs the shell example with the script and the arguments from the command line.
fn main() -> ExitCode {
    let mut arguments: Vec<String> = std::env::args().skip(1).collect();
    let invoked = std::env::args().next().unwrap_or_default();
    let base = invoked.rsplit('/').next().unwrap_or_default().to_owned();
    let mut name = if base.trim_start_matches('-') == "shell" {
        if arguments.is_empty() {
            std::io::stderr()
                .write_all(b"usage: shell sh|bash [shell arguments]\n")
                .ok();
            return ExitCode::from(2);
        }
        arguments.remove(0)
    } else {
        invoked
    };
    let dialect = dialect_of(
        name.rsplit('/')
            .next()
            .unwrap_or_default()
            .trim_start_matches('-'),
    );
    match parse_command_line(dialect, &name, &arguments) {
        Ok(CommandLine::Run(request)) => {
            let status = execute_in_process(&request);
            ExitCode::from(u8::try_from(status & 0xff).unwrap_or(1))
        }
        Ok(CommandLine::Print { text, status }) => {
            std::io::stdout().write_all(text.as_bytes()).ok();
            ExitCode::from(u8::try_from(status & 0xff).unwrap_or(1))
        }
        Err(message) => {
            name = name.trim_start_matches('-').to_owned();
            std::io::stderr()
                .write_all(format!("{name}: {message}\n").as_bytes())
                .ok();
            ExitCode::from(2)
        }
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
