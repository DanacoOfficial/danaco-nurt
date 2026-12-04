// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cmd::os
// Responsibility:   Calls of the Windows API and of the signal functions of Unix behind safe functions.
// Dependencies:     windows_sys, libc symbols of the standard library
// Author:           Danaco Official
// Version:          0.1.7, 2026-12-04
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
mod win32_system;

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

/// The label and the serial number of a volume.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct VolumeInfo {
    /// The label of the volume; empty when the volume has none.
    pub(crate) label: String,
    /// The serial number of the volume.
    pub(crate) serial: u32,
}

/// The version that a system without Windows reports: Windows 11 24H2.
#[cfg(not(windows))]
const EMULATED_VERSION: (u32, u32, u32) = (10, 0, 26100);

/// Writes `bytes` to the standard output when it is a terminal; returns
/// whether the terminal received them.
#[cfg(not(windows))]
fn write_to_terminal(bytes: &[u8]) -> bool {
    use std::io::{IsTerminal, Write};
    let mut stdout = std::io::stdout();
    stdout.is_terminal() && stdout.write_all(bytes).is_ok() && stdout.flush().is_ok()
}

/// Sets the title of the console window.
pub(crate) fn set_console_title(title: &str) -> bool {
    #[cfg(windows)]
    {
        win32_system::set_console_title(title)
    }
    #[cfg(not(windows))]
    {
        let clean: String = title.chars().filter(|c| !c.is_control()).collect();
        write_to_terminal(format!("\u{1b}]0;{clean}\u{7}").as_bytes())
    }
}

/// Sets the colours of the console: the low four bits of `attributes` are
/// the foreground and the next four the background, in the encoding of the
/// `color` command.
pub(crate) fn set_console_colors(attributes: u8) -> bool {
    #[cfg(windows)]
    {
        win32_system::set_console_colors(attributes)
    }
    #[cfg(not(windows))]
    {
        let ansi = |bits: u8, base: u8, bright: u8| {
            let index = ((bits & 1) << 2) | (bits & 2) | ((bits & 4) >> 2);
            if bits & 8 == 0 {
                base + index
            } else {
                bright + index
            }
        };
        let foreground = ansi(attributes & 0x0F, 30, 90);
        let background = ansi(attributes >> 4, 40, 100);
        write_to_terminal(format!("\u{1b}[{foreground};{background}m").as_bytes())
    }
}

/// Restores the colours that the console had before the first change.
pub(crate) fn reset_console_colors() -> bool {
    #[cfg(windows)]
    {
        win32_system::reset_console_colors()
    }
    #[cfg(not(windows))]
    {
        write_to_terminal(b"\x1b[0m")
    }
}

/// Clears the console and puts the cursor in the upper left corner.
pub(crate) fn clear_console() -> bool {
    #[cfg(windows)]
    {
        win32_system::clear_console()
    }
    #[cfg(not(windows))]
    {
        write_to_terminal(b"\x1b[2J\x1b[3J\x1b[H")
    }
}

/// Sets the code page of the console input and output. Systems other than
/// Windows have no code page to set and accept every value.
pub(crate) fn set_console_code_page(code_page: u16) -> bool {
    #[cfg(windows)]
    {
        win32_system::set_console_code_page(code_page)
    }
    #[cfg(not(windows))]
    {
        let _ = code_page;
        true
    }
}

/// The label and the serial number of the volume whose root is `root`, for
/// example `C:\`. Systems other than Windows have no answer.
pub(crate) fn volume_info(root: &str) -> Option<VolumeInfo> {
    #[cfg(windows)]
    {
        win32_system::volume_info(root)
    }
    #[cfg(not(windows))]
    {
        let _ = root;
        None
    }
}

/// The version of the system as major, minor and build number. Systems other
/// than Windows report the version of Windows 11 24H2.
pub(crate) fn windows_version() -> (u32, u32, u32) {
    #[cfg(windows)]
    {
        win32_system::windows_version()
    }
    #[cfg(not(windows))]
    {
        EMULATED_VERSION
    }
}

/// The default value of the registry key `HKEY_CLASSES_ROOT\<subkey>`.
/// Systems other than Windows have no registry.
pub(crate) fn registry_default(subkey: &str) -> Option<String> {
    #[cfg(windows)]
    {
        win32_system::registry_default(subkey)
    }
    #[cfg(not(windows))]
    {
        let _ = subkey;
        None
    }
}

/// The names of the keys directly under `HKEY_CLASSES_ROOT`, sorted without
/// regard to case. Systems other than Windows have no registry.
pub(crate) fn registry_class_names() -> Vec<String> {
    #[cfg(windows)]
    {
        win32_system::registry_class_names()
    }
    #[cfg(not(windows))]
    {
        Vec::new()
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
