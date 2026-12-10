// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-proc::terminal::policy
// Responsibility:   Whether the terminal of the user is offered to the programs the console starts.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Whether the terminal of the user is offered to the programs the console
//! starts.
//!
//! The terminal belongs to the process, so the decision is made by the front
//! end that owns it: the interactive session (`nurt repl`) and a command line
//! that runs from a terminal enter an interactive session, the protocol
//! servers never do. A process that has not entered one starts programs with
//! pipes or, on request, with a captured pseudoterminal; it never lends the
//! terminal it may have been started from.

use std::io::IsTerminal;
use std::sync::atomic::{AtomicU8, Ordering};

/// The terminal is not offered.
const OFF: u8 = 0;
/// The terminal is offered; a stopped program is continued at once.
const SESSION: u8 = 1;
/// The terminal is offered and a stopped program becomes a job.
const SESSION_WITH_JOB_CONTROL: u8 = 2;

static MODE: AtomicU8 = AtomicU8::new(OFF);

/// Ends an interactive session of the process when dropped.
#[derive(Debug)]
#[must_use = "the session ends when the guard is dropped"]
pub struct SessionGuard {
    previous: u8,
}

impl Drop for SessionGuard {
    /// Restores the previous mode when the guard is dropped.
    fn drop(&mut self) {
        MODE.store(self.previous, Ordering::SeqCst);
    }
}

/// Offers the terminal of the process to the programs that need one, until
/// the guard is dropped.
///
/// With `job_control` a program that stops (Ctrl-Z) leaves the terminal and
/// stays as a job that [`foreground`](super::foreground) and
/// [`background`](super::background) continue. Without it, as in a command
/// line that runs one program, a stop signal is answered with a continue
/// signal at once.
///
/// A process whose standard input or output is not a terminal gets no
/// terminal programs: [`session_is_interactive`] is false for it.
///
/// # Examples
///
/// ```
/// let guard = nurt_proc::terminal::enter_interactive_session(true);
/// drop(guard);
/// assert!(!nurt_proc::terminal::session_is_interactive());
/// ```
/// The example shows the use of `enter_interactive_session`.
pub fn enter_interactive_session(job_control: bool) -> SessionGuard {
    let mode = if job_control {
        SESSION_WITH_JOB_CONTROL
    } else {
        SESSION
    };
    SessionGuard {
        previous: MODE.swap(mode, Ordering::SeqCst),
    }
}

/// Whether programs that need a terminal get the terminal of the user: the
/// process entered an interactive session and both its standard input and its
/// standard output are terminals.
#[must_use]
pub fn session_is_interactive() -> bool {
    MODE.load(Ordering::SeqCst) != OFF && user_terminal_available()
}

/// Whether a stopped program becomes a job.
pub(crate) fn job_control_enabled() -> bool {
    MODE.load(Ordering::SeqCst) == SESSION_WITH_JOB_CONTROL
}

/// Whether the standard input and output of the process are terminals.
pub(crate) fn user_terminal_available() -> bool {
    std::io::stdin().is_terminal() && std::io::stdout().is_terminal()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Covers the case: the guard restores the previous mode.
    #[test]
    fn the_guard_restores_the_previous_mode() {
        let _lock = crate::terminal::TEST_LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let outer = enter_interactive_session(true);
        assert_eq!(MODE.load(Ordering::SeqCst), SESSION_WITH_JOB_CONTROL);
        let inner = enter_interactive_session(false);
        assert_eq!(MODE.load(Ordering::SeqCst), SESSION);
        drop(inner);
        assert_eq!(MODE.load(Ordering::SeqCst), SESSION_WITH_JOB_CONTROL);
        drop(outer);
        assert_eq!(MODE.load(Ordering::SeqCst), OFF);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
