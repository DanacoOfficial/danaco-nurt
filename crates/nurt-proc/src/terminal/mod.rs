// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-proc::terminal
// Responsibility:   Pseudoterminals for programs that need a terminal, and the jobs they form.
// Dependencies:     attachment, nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Pseudoterminals for programs that need a terminal, and the jobs they form.
//!
//! A program started with `terminal: true` runs on the slave side of a
//! pseudoterminal (`openpty` on Linux and macOS, ConPTY on Windows) and is the
//! leader of its own session, so the pseudoterminal is its controlling
//! terminal: `/dev/tty` opens, password prompts work, and the line discipline
//! turns Ctrl-C, Ctrl-Z and Ctrl-\ into signals of the program.
//!
//! The master side is used in one of two ways:
//!
//! * capture: the console reads it as the output of the program and writes the
//!   text of `stdin` to it, so programs that insist on a terminal run under an
//!   agent that has none;
//! * attach: in an interactive session the console connects it to the terminal
//!   of the user. The terminal of the user is switched to raw mode, its size
//!   follows the window, and its state is restored when the program ends or
//!   stops.
//!
//! An attached program that stops (Ctrl-Z, or a stop signal) returns the
//! terminal to the console and stays in the table of terminal jobs, from which
//! [`foreground`] gives the terminal back to it and [`background`] lets it run
//! without the terminal.

use std::sync::Arc;

use crate::iface::OutputSink;

mod answers;
mod attachment;
mod decide;
mod modes;
mod policy;
mod registry;
#[cfg(unix)]
pub(crate) mod unix;
#[cfg(windows)]
pub(crate) mod windows;

pub(crate) use answers::{Prompter, compile as compile_answers};
pub(crate) use attachment::{Attachment, TreeControl};
pub(crate) use decide::{Offer, decide};
pub(crate) use policy::job_control_enabled;
pub use policy::{SessionGuard, enter_interactive_session, session_is_interactive};
pub(crate) use registry::register;
pub use registry::{
    ForegroundOutcome, JobNotice, TerminalJob, TerminalJobState, background, foreground, jobs,
    kill, set_foreign_job_numbers, take_notices,
};

/// Serialises the tests that change the process-wide state of the terminal:
/// the interactive session and the terminal of the user.
#[cfg(test)]
pub(crate) static TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Pseudoterminal of the system the console runs on.
#[cfg(unix)]
pub(crate) type Device = unix::Pty;
/// Pseudoterminal of the system the console runs on.
#[cfg(windows)]
pub(crate) type Device = windows::Console;

/// Everything the pump of an attached program needs.
#[cfg_attr(
    windows,
    allow(
        dead_code,
        reason = "the pseudoconsole of Windows ends the pump by itself; only the Unix pump polls `stopped` and `exited`"
    )
)]
pub(crate) struct PumpParts {
    /// Pseudoterminal of the program.
    pub(crate) device: Device,
    /// State shared with the commands of the session.
    pub(crate) attachment: Arc<Attachment>,
    /// Receiver of the output while the program has no terminal.
    pub(crate) sink: Arc<dyn OutputSink>,
    /// Bytes written to the program before any key.
    pub(crate) input: Vec<u8>,
    /// Identifier of the main process, which leads the process group and the
    /// session of the program.
    pub(crate) leader: u32,
    /// Whether the main process of the program is stopped.
    pub(crate) stopped: Box<dyn Fn() -> bool + Send>,
    /// Whether the main process of the program ended.
    pub(crate) exited: Box<dyn Fn() -> bool + Send>,
}

/// Moves bytes between the pseudoterminal of an attached program and the
/// terminal of the user until the program has gone. The terminal of the user
/// is restored, and the attachment marked as ended, when the function returns.
pub(crate) fn run_pump(parts: PumpParts) {
    #[cfg(unix)]
    unix::Pump {
        pty: parts.device,
        user: unix::UserTerminal::current(),
        attachment: parts.attachment,
        sink: parts.sink,
        input: parts.input,
        leader: parts.leader,
        stopped: parts.stopped,
        exited: parts.exited,
    }
    .run();
    #[cfg(windows)]
    windows::run(parts);
}

/// Tells the pumps of attached programs that the state of a program or of a
/// job changed, so that they look at it now instead of at their next timer.
/// The pseudoconsole of Windows ends the pump by itself, so there is nothing
/// to wake there.
pub(crate) fn notify_state_change() {
    #[cfg(unix)]
    unix::wake_all();
}

/// Rows of the pseudoterminal of a captured run.
pub(crate) const CAPTURE_ROWS: u16 = 50;
/// Columns of the pseudoterminal of a captured run.
pub(crate) const CAPTURE_COLUMNS: u16 = 200;
/// Value of `TERM` given to a program on the terminal of the user when
/// neither the call nor the console has a usable one.
#[cfg(unix)]
pub(crate) const DEFAULT_TERM: &str = "xterm";
/// Value of `TERM` given to a program on a captured terminal that has none in
/// its environment: no control sequences in the output.
#[cfg(unix)]
pub(crate) const CAPTURE_TERM: &str = "dumb";

/// Size of a terminal in character cells.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TerminalSize {
    /// Number of rows.
    pub rows: u16,
    /// Number of columns.
    pub columns: u16,
}

impl TerminalSize {
    /// Size of the pseudoterminal of a captured run.
    pub(crate) const fn capture() -> Self {
        Self {
            rows: CAPTURE_ROWS,
            columns: CAPTURE_COLUMNS,
        }
    }

    /// Size of a terminal that does not report its own.
    pub(crate) const fn fallback() -> Self {
        Self {
            rows: 24,
            columns: 80,
        }
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
