// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-proc/examples/proc_fixture/jobs.rs
// Responsibility:   Modes for the tests of background jobs.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-11-30
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Modes for the tests of background jobs and of repeated runs.
//!
//! | Mode | Arguments | Behaviour |
//! |---|---|---|
//! | `flaky` | counter file, failures, message | counts its runs in the file; for the first `failures` runs writes the message to standard error and exits with 7, later it writes `recovered` and exits with 0 |

use std::io::Write;
use std::process::ExitCode;

/// Exit code for missing or malformed arguments.
const BAD_ARGUMENTS: u8 = 65;

/// Exit code of a failing run of `flaky`.
const FAILURE: u8 = 7;

/// Runs `mode` when it belongs to this area.
pub(crate) fn run(mode: &str, args: &[String]) -> Option<ExitCode> {
    match mode {
        "flaky" => Some(flaky(args).unwrap_or(ExitCode::from(BAD_ARGUMENTS))),
        _ => None,
    }
}

/// Fails until the counter file reaches the requested number of attempts.
fn flaky(args: &[String]) -> Option<ExitCode> {
    let counter = args.first()?;
    let failures: u32 = args.get(1)?.parse().ok()?;
    let message = args.get(2)?;
    let seen: u32 = std::fs::read_to_string(counter)
        .ok()
        .and_then(|text| text.trim().parse().ok())
        .unwrap_or(0);
    std::fs::write(counter, (seen + 1).to_string()).ok()?;
    if seen < failures {
        writeln!(std::io::stderr(), "{message}").ok()?;
        return Some(ExitCode::from(FAILURE));
    }
    writeln!(std::io::stdout(), "recovered").ok()?;
    Some(ExitCode::SUCCESS)
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
