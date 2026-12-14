// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-nodehost
// Responsibility:   Entry point of the node personality: options, runtime, event loop, exit codes.
// Dependencies:     nurt_interp_host, nurt_js, nurt_node_bindings, nurt_node_resolve
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Host of the node personality of Danaco Nurt.
//!
//! The crate starts a JavaScript runtime through `nurt-js`, installs the
//! environment and the bindings of `nurt-node-bindings`, runs the script that
//! the command line names and drives the event loop until nothing is left to
//! do. The entry point is [`run`], the function that the contract of the
//! compatibility interpreters prescribes: it returns the exit code of the
//! process.
//!
//! * [`options`]: the grammar of the command line;
//! * [`exit_code`]: the exit codes;
//! * [`version`]: the version of Node that the personality reports.
//!
//! # Exit sequence
//!
//! When the loop has nothing left to do the host emits `beforeExit` on
//! `process`; when the handlers start new work the loop runs again and the
//! event repeats. Then it emits `exit` and returns `process.exitCode` (zero
//! when unset). `process.exit(n)` emits `exit` and ends the process at once.
//! An exception that no script catches runs the `uncaughtException` listeners;
//! without a listener the host emits `exit` with code 1, prints the error and
//! returns the code 1, or 7 when a listener itself threw. A promise that is
//! rejected without a handler is raised as an uncaught exception after the
//! microtasks drained (the mode `throw` of Node).

#![deny(missing_docs)]

pub mod bootstrap;
pub mod exit_code;
mod host;
mod loaders;
pub mod options;
mod signals;
pub mod version;

use crate::host::write_stream;

const USAGE: &str = "Usage: node [options] [ script.js ] [arguments]\n\n\
Options:\n\
  -                           read the script from the standard input\n\
  --                          end of the options\n\
  -c, --check                 check the syntax of the script and exit\n\
  -e, --eval <script>         evaluate the script\n\
  -h, --help                  print this help\n\
  -p, --print <script>        evaluate the script and print the result\n\
  -v, --version               print the version\n\
  -r, --require <module>      preload the CommonJS module before the script\n\
  --import <module>           preload the ES module before the script\n\
  --env-file <file>           load the environment variables of the file\n\
  --input-type <type>         type of the code of -e and of the standard input: commonjs or module\n\
  --max-old-space-size <MiB>  limit of the heap\n\
  --stack-size <KiB>          limit of the stack\n\
  --unhandled-rejections <m>  throw, strict, warn, none or warn-with-error-code\n";

/// Runs the node personality for one invocation and returns the process exit
/// code.
pub fn run(invocation: nurt_interp_host::Invocation) -> i32 {
    let program = invocation.program.to_string_lossy().into_owned();
    let arguments: Vec<String> = invocation
        .args
        .iter()
        .map(|argument| argument.to_string_lossy().into_owned())
        .collect();
    let parsed = match options::parse_args(&arguments) {
        Ok(parsed) => parsed,
        Err(error) => {
            write_stream(2, &format!("{error}\n"));
            return error.exit_code();
        }
    };
    if parsed.show_version {
        write_stream(1, &format!("{}\n", version::version_string()));
        return exit_code::SUCCESS;
    }
    if parsed.show_help {
        write_stream(1, USAGE);
        return exit_code::SUCCESS;
    }
    let stack = parsed
        .flags
        .stack_size_kib
        .saturating_mul(1024)
        .saturating_add(64 * 1024 * 1024);
    let spawned = std::thread::Builder::new()
        .name("nurt-node-main".to_owned())
        .stack_size(stack)
        .spawn(move || host::execute(parsed, &program));
    match spawned {
        Ok(handle) => match handle.join() {
            Ok(code) => code,
            Err(_) => {
                write_stream(2, "node: the host stopped after an internal failure\n");
                exit_code::UNCAUGHT_EXCEPTION
            }
        },
        Err(error) => {
            write_stream(2, &format!("node: cannot start the main thread: {error}\n"));
            exit_code::UNCAUGHT_EXCEPTION
        }
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
