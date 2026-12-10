// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cmd::os::unix
// Responsibility:   Signal and process-group calls of Unix systems behind safe functions.
// Dependencies:     the C library linked by the standard library
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! `signal` and `kill` behind safe functions.
//!
//! The functions are declared here and not taken from the `libc` crate, which
//! the crate does not depend on; the C library is linked by the standard
//! library.

use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::process::{Command, ExitStatus};
use std::sync::atomic::Ordering;

use super::{ChildKind, INTERRUPTED, STATUS_CONTROL_C_EXIT};

/// The interrupt signal, `SIGINT`, which is 2 on every Unix system.
const SIGINT: i32 = 2;

/// The `SIG_IGN` disposition.
const SIG_IGN: usize = 1;

unsafe extern "C" {
    /// `signal(2)`: installs `handler` for `signum` and returns the previous
    /// disposition.
    fn signal(signum: i32, handler: usize) -> usize;

    /// `kill(2)`: sends `sig` to the process `pid`, or to the process group
    /// `-pid` when `pid` is negative.
    fn kill(pid: i32, sig: i32) -> i32;
}

/// The handler of `SIGINT`: records the event and does nothing else, which
/// is all that a signal handler may safely do.
extern "C" fn on_interrupt(_signal: i32) {
    INTERRUPTED.store(true, Ordering::SeqCst);
}

/// Installs [`on_interrupt`] for `SIGINT`. A handler function is reset to the
/// default disposition by `exec`, so programs that the interpreter starts react
/// to Ctrl+C as usual.
pub(super) fn install_interrupt_handler() {
    let handler = on_interrupt as extern "C" fn(i32) as usize;
    // SAFETY: `signal` is called with a valid signal number and with the
    // address of an `extern "C"` function that only stores into an atomic.
    let _ = unsafe { signal(SIGINT, handler) };
}

/// Sets up `command` for `kind`: a background program ignores `SIGINT`, a
/// detached program leads a process group of its own.
pub(super) fn prepare_child(command: &mut Command, kind: ChildKind) {
    match kind {
        ChildKind::Foreground => {}
        ChildKind::Background => {
            // SAFETY: the closure runs between `fork` and `exec` and only
            // calls `signal`, which is async-signal-safe, with a valid signal
            // number and `SIG_IGN`.
            unsafe {
                command.pre_exec(|| {
                    let _ = signal(SIGINT, SIG_IGN);
                    Ok(())
                });
            }
        }
        ChildKind::Detached => {
            command.process_group(0);
        }
    }
}

/// Sends `SIGINT` to the process group that process `id` leads.
pub(super) fn interrupt_group(id: u32) {
    let Ok(group) = i32::try_from(id) else {
        return;
    };
    // SAFETY: `kill` takes plain integers; a negative `pid` addresses the
    // process group, and a group that does not exist is reported by the
    // return value, which is not needed here.
    let _ = unsafe { kill(-group, SIGINT) };
}

/// The exit code of a program that ended with `status`.
pub(super) fn exit_code(status: ExitStatus) -> i32 {
    match (status.code(), status.signal()) {
        (Some(code), _) => code,
        (None, Some(SIGINT)) => STATUS_CONTROL_C_EXIT,
        (None, Some(number)) => 128 + number,
        (None, None) => 1,
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
