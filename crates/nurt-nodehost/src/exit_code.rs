// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-nodehost/src/exit_code.rs
// Responsibility:   Process exit codes of the node personality.
// Dependencies:     std
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Exit codes of the node personality.
//!
//! The codes are those of Node.js: 0 for success, 1 for an uncaught
//! exception, 7 when the handler of uncaught exceptions itself fails, 9 for
//! an invalid argument, 12 for an inspector option, and `128 + n` for a
//! process that a signal `n` ended. A script sets its own code with
//! `process.exitCode` or `process.exit(n)`.

/// The script ended normally.
pub const SUCCESS: i32 = 0;

/// An uncaught exception ended the script, or an unhandled rejection in the
/// mode `throw`.
pub const UNCAUGHT_EXCEPTION: i32 = 1;

/// A usage error: an option-like argument in a position where the host cannot
/// interpret it.
pub const USAGE: i32 = 2;

/// The handler of uncaught exceptions (`process.on('uncaughtException')`) threw.
pub const EXCEPTION_HANDLER_FAILURE: i32 = 7;

/// An option is unknown or has an invalid value.
pub const INVALID_ARGUMENT: i32 = 9;

/// An inspector option was given; the inspector is not supported.
pub const INSPECTOR_UNSUPPORTED: i32 = 12;

/// The main ES module waits on a promise that nothing can settle any more
/// (`kUnsettledTopLevelAwait`).
pub const UNSETTLED_TOP_LEVEL_AWAIT: i32 = 13;

/// Offset that a signal adds to its number in the code of a process ended by
/// the signal.
pub const SIGNAL_BASE: i32 = 128;

/// Code of a process that signal `signal` ended.
pub const fn from_signal(signal: i32) -> i32 {
    SIGNAL_BASE + signal
}

/// Reduces a code to the range that the operating system keeps. Unix keeps the
/// low eight bits; Windows keeps all 32 bits as an unsigned value.
pub const fn normalize(code: i32) -> i32 {
    if cfg!(windows) { code } else { code & 0xff }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
