// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cmd::os
// Responsibility:   Calls of the Windows API and of the signal functions of Unix behind safe functions.
// Dependencies:     windows_sys, libc symbols of the standard library
// Author:           Danaco Official
// Version:          0.1.6, 2026-12-03
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Calls of the Windows API and of the signal functions of Unix behind safe
//! functions.
//!
//! This is the only module of the crate that contains `unsafe` code. On
//! systems other than Windows the functions that need the Windows API
//! report that the system has no answer, and the callers use the textual
//! implementation of the same rule.
//!
//! # Ctrl+C
//!
//! [`install_interrupt_handler`] makes the process survive Ctrl+C: the
//! handler only records the event, and [`take_interrupt`] reads and clears
//! the record. A program that the interpreter starts keeps the default
//! reaction to Ctrl+C, so the terminal ends it, and the interpreter asks
//! `Terminate batch job (Y/N)?` afterwards. [`prepare_child`] chooses the
//! reaction of a program that runs beside the interpreter, and
//! [`interrupt_group`] sends the event to a program in a process group of its
//! own.

#![allow(
    unsafe_code,
    reason = "Win32 path functions take raw buffers; every block documents its conditions"
)]
#![deny(clippy::undocumented_unsafe_blocks)]

use std::process::{Command, ExitStatus};
use std::sync::atomic::{AtomicBool, Ordering};

pub(crate) mod clipboard;
#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod win32;
#[cfg(windows)]
mod win32_process;

#[cfg(windows)]
pub(crate) use win32::{full_path, short_path};
#[cfg(windows)]
pub(crate) use win32_process::{StartRequest, start_in_console};

/// Set by the Ctrl+C handler, cleared by [`take_interrupt`].
static INTERRUPTED: AtomicBool = AtomicBool::new(false);

/// The exit code that Windows reports for a program that Ctrl+C ended
/// (`STATUS_CONTROL_C_EXIT`, `0xC000013A`).
pub(crate) const STATUS_CONTROL_C_EXIT: i32 = -1_073_741_510;

/// How a program that the interpreter starts relates to the console and to
/// Ctrl+C.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ChildKind {
    /// The program shares the console and receives Ctrl+C with the
    /// interpreter.
    Foreground,
    /// The program shares the console and ignores Ctrl+C (`start /b`).
    Background,
    /// The program is in a process group of its own and does not receive the
    /// Ctrl+C of the console.
    Detached,
}

/// Makes the process survive Ctrl+C and record it. Calling it again has no
/// further effect.
pub(crate) fn install_interrupt_handler() {
    #[cfg(unix)]
    unix::install_interrupt_handler();
    #[cfg(windows)]
    win32_process::install_interrupt_handler();
}

/// Whether Ctrl+C was pressed since the last call; clears the record.
pub(crate) fn take_interrupt() -> bool {
    INTERRUPTED.swap(false, Ordering::SeqCst)
}

/// Records a Ctrl+C that ended a program.
pub(crate) fn note_interrupt() {
    INTERRUPTED.store(true, Ordering::SeqCst);
}

/// Whether a Ctrl+C is recorded and not yet taken.
pub(crate) fn interrupt_pending() -> bool {
    INTERRUPTED.load(Ordering::SeqCst)
}

/// Sets up `command` for `kind` before it starts. `flags` are process
/// creation flags (the priority class); systems other than Windows ignore
/// them.
pub(crate) fn prepare_child(command: &mut Command, kind: ChildKind, flags: u32) {
    #[cfg(unix)]
    {
        let _ = flags;
        unix::prepare_child(command, kind);
    }
    #[cfg(windows)]
    win32_process::prepare_child(command, kind, flags);
    #[cfg(not(any(unix, windows)))]
    let _ = (command, kind, flags);
}

/// Sends the interrupt event to the process group that process `id` leads.
pub(crate) fn interrupt_group(id: u32) {
    #[cfg(unix)]
    unix::interrupt_group(id);
    #[cfg(windows)]
    win32_process::interrupt_group(id);
    #[cfg(not(any(unix, windows)))]
    let _ = id;
}

/// The exit code of a program that ended with `status`. A program that a
/// signal ended has the code of Ctrl+C for SIGINT and `128 + signal` for the
/// others.
pub(crate) fn exit_code(status: ExitStatus) -> i32 {
    #[cfg(unix)]
    {
        unix::exit_code(status)
    }
    #[cfg(not(unix))]
    {
        status.code().unwrap_or(1)
    }
}

/// The code page of the console that decodes batch files: the input code
/// page of the console on Windows (the OEM code page without a console) and
/// UTF-8 elsewhere.
pub(crate) fn console_code_page() -> u16 {
    #[cfg(windows)]
    {
        win32_process::console_code_page()
    }
    #[cfg(not(windows))]
    {
        crate::encoding::CODE_PAGE_UTF8
    }
}

/// Opens `target` (a document, a directory or an address) with the program
/// that the system associates with it, in `directory` when given. Returns
/// whether the system accepted the request.
pub(crate) fn shell_open(target: &str, directory: Option<&str>) -> bool {
    #[cfg(windows)]
    {
        win32_process::shell_open(target, directory)
    }
    #[cfg(not(windows))]
    {
        let opener = if cfg!(target_os = "macos") {
            "open"
        } else {
            "xdg-open"
        };
        let mut command = Command::new(opener);
        command
            .arg(target)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        if let Some(directory) = directory {
            command.current_dir(directory);
        }
        command.status().is_ok_and(|status| status.success())
    }
}

/// Fully qualified form of `path` from the system, `None` without an answer.
#[cfg(not(windows))]
pub(crate) fn full_path(_path: &str) -> Option<String> {
    None
}

/// Short (8.3) form of `path` from the system, `None` without an answer.
#[cfg(not(windows))]
pub(crate) fn short_path(_path: &str) -> Option<String> {
    None
}

/// Attribute bits of the file described by `metadata`, in the encoding of
/// `GetFileAttributesW`.
#[cfg(windows)]
pub(crate) fn attributes_of(metadata: &std::fs::Metadata) -> u32 {
    std::os::windows::fs::MetadataExt::file_attributes(metadata)
}

/// Attribute bits of the file described by `metadata`, derived from its
/// type and permissions.
#[cfg(not(windows))]
pub(crate) fn attributes_of(metadata: &std::fs::Metadata) -> u32 {
    let mut attributes = if metadata.is_dir() { 0x10 } else { 0x20 };
    if metadata.permissions().readonly() {
        attributes |= 0x01;
    }
    attributes
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
