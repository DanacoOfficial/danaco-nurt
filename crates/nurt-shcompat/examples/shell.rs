// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-shcompat::examples::shell
// Responsibility:   A small program that runs the interpreter, for the tests and for the conformance runs.
// Dependencies:     nurt_shcompat
// Author:           Danaco Official
// Version:          0.1.6, 2026-12-03
// License:          see the LICENSE file or https://www.danaco-group.pl

//! A small program that runs the interpreter as `sh` or as `bash`.
//!
//! The first argument names the dialect (`sh` or `bash`); the rest is the
//! command line of the shell. The tests of the crate and the conformance runs
//! start this program.

use std::io::Write;
use std::process::ExitCode;

use nurt_shcompat::{CommandLine, Dialect, execute_in_process, parse_command_line};

fn main() -> ExitCode {
    let mut arguments: Vec<String> = std::env::args().skip(1).collect();
    if arguments.is_empty() {
        let _ = std::io::stderr().write_all(b"usage: shell sh|bash [shell arguments]\n");
        return ExitCode::from(2);
    }
    let name = arguments.remove(0);
    let dialect = if name == "sh" {
        Dialect::Sh
    } else {
        Dialect::Bash
    };
    match parse_command_line(dialect, &name, &arguments) {
        Ok(CommandLine::Run(request)) => {
            let status = execute_in_process(&request);
            ExitCode::from(u8::try_from(status & 0xff).unwrap_or(1))
        }
        Ok(CommandLine::Print { text, status }) => {
            let _ = std::io::stdout().write_all(text.as_bytes());
            ExitCode::from(u8::try_from(status & 0xff).unwrap_or(1))
        }
        Err(message) => {
            let _ = std::io::stderr().write_all(format!("{name}: {message}\n").as_bytes());
            ExitCode::from(2)
        }
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
