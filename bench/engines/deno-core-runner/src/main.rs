// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           deno-core-runner
// Responsibility:   Runs a JavaScript file as a classic script with deno_core and V8 and drains the event loop.
// Dependencies:     deno_core, tokio
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Runs a JavaScript file as a classic script with `deno_core` and V8 and
//! drains the event loop.
//!
//! The program is the V8 subject of the engine measurement of Danaco Nurt
//! (`spec/node-engine-benchmark.md`). It has the command line of the other
//! engine programs: `deno-core-runner file.js`. The global `console.log`
//! comes from the minimal console of `deno_core`. The exit code is 0 when the
//! script and the event loop end without an error, 1 for a JavaScript error
//! (its message goes to standard error), and 2 for a wrong command line.

use std::path::Path;
use std::process::ExitCode;

use deno_core::{JsRuntime, PollEventLoopOptions, RuntimeOptions};

/// Name under which V8 reports the script in error messages.
const SCRIPT_NAME: &str = "script.js";

fn run(path: &Path) -> Result<(), String> {
    let source = std::fs::read_to_string(path)
        .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    let mut runtime = JsRuntime::new(RuntimeOptions::default());
    runtime
        .execute_script(SCRIPT_NAME, source)
        .map_err(|error| error.to_string())?;
    let executor = tokio::runtime::Builder::new_current_thread()
        .build()
        .map_err(|error| format!("cannot start the event loop: {error}"))?;
    executor
        .block_on(runtime.run_event_loop(PollEventLoopOptions::default()))
        .map_err(|error| error.to_string())
}

fn main() -> ExitCode {
    let mut arguments = std::env::args_os().skip(1);
    let (Some(path), None) = (arguments.next(), arguments.next()) else {
        eprintln!("usage: deno-core-runner FILE");
        return ExitCode::from(2);
    };
    match run(Path::new(&path)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
