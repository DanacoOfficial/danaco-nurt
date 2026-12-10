// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-proc::control::tests::limits
// Responsibility:   Tests of the mask, the limits and the priority that reach a started program.
// Dependencies:     libc, nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Tests of the mask, the limits and the priority that reach a started
//! program, with the shell of the system as the program that reports them.

use std::path::PathBuf;

use super::{finish, limits, request, start};
use crate::iface::{Priority, ProcessLimits, ResourceLimits};

/// Runs `script` with the shell of the system under `limits` and returns the
/// lines it wrote.
fn report(script: &str, limits: ProcessLimits) -> Vec<String> {
    let mut spawn = request(&["-c", script], limits);
    spawn.program = PathBuf::from("/bin/sh");
    let mut started = start(spawn);
    let end = finish(&mut started);
    assert_eq!(end.exit_code, Some(0), "{}", started.sink.stderr());
    started.sink.stdout().lines().map(str::to_owned).collect()
}

#[test]
fn the_mask_reaches_the_program() {
    let limited = ProcessLimits {
        rlimits: ResourceLimits {
            umask: Some(0o027),
            ..ResourceLimits::default()
        },
        ..limits()
    };
    assert_eq!(report("umask", limited), ["0027"]);
}

#[test]
fn the_limits_of_the_system_reach_the_program() {
    let limited = ProcessLimits {
        rlimits: ResourceLimits {
            max_open_files: Some(77),
            no_core_dump: true,
            ..ResourceLimits::default()
        },
        ..limits()
    };
    assert_eq!(report("ulimit -n; ulimit -c", limited), ["77", "0"]);
}

#[test]
fn a_niceness_reaches_the_program() {
    let limited = ProcessLimits {
        priority: Priority::Nice(19),
        ..limits()
    };
    // The `nice` of macOS prints no niceness without a program, so the shell
    // asks `ps` for its own.
    assert_eq!(report("ps -o nice= -p $$ | tr -d ' '", limited), ["19"]);
}

#[test]
#[allow(
    clippy::useless_conversion,
    reason = "`mode_t` is 16 bits wide on macOS and 32 bits wide on Linux"
)]
fn a_program_without_limits_keeps_the_inherited_mask() {
    let inherited = report("umask", limits());
    let own = {
        // SAFETY: `umask` takes a mode and returns the previous one; the
        // second call restores it.
        let mask = unsafe { libc::umask(0o077) };
        // SAFETY: as above.
        unsafe { libc::umask(mask) };
        format!("{:04o}", u32::from(mask))
    };
    assert_eq!(inherited, [own]);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
