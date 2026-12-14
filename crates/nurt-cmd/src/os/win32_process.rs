// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cmd::os::win32_process
// Responsibility:   Process, console and shell calls of the Windows API behind safe functions.
// Dependencies:     windows_sys
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-07
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Process creation in a console of its own, the Ctrl+C handler, the code
//! page of the console and `ShellExecuteW` behind safe functions.

use std::ffi::OsStr;
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::process::CommandExt;
use std::process::Command;
use std::sync::atomic::Ordering;

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
use windows_sys::Win32::Globalization::GetOEMCP;
use windows_sys::Win32::System::Console::{
    GenerateConsoleCtrlEvent, GetConsoleCP, SetConsoleCtrlHandler,
};
use windows_sys::Win32::System::Threading::{
    CreateProcessW, GetExitCodeProcess, INFINITE, PROCESS_INFORMATION, STARTUPINFOW,
    WaitForSingleObject,
};
use windows_sys::Win32::UI::Shell::ShellExecuteW;

use super::{ChildKind, INTERRUPTED};

/// The event `CTRL_C_EVENT`.
const CTRL_C_EVENT: u32 = 0;

/// The event `CTRL_BREAK_EVENT`, which reaches a process group that ignores
/// `CTRL_C_EVENT`.
const CTRL_BREAK_EVENT: u32 = 1;

/// The process creation flag `CREATE_NEW_PROCESS_GROUP`: the group does not
/// receive `CTRL_C_EVENT`.
const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;

/// The process creation flag `CREATE_UNICODE_ENVIRONMENT`.
const CREATE_UNICODE_ENVIRONMENT: u32 = 0x0000_0400;

/// The startup flag `STARTF_USESHOWWINDOW`.
const STARTF_USESHOWWINDOW: u32 = 0x0000_0001;

/// The show command `SW_SHOWNORMAL`.
const SW_SHOWNORMAL: i32 = 1;

/// Results of `ShellExecuteW` above this value mean success.
const SHELL_EXECUTE_SUCCESS_ABOVE: usize = 32;

/// `text` as a NUL-terminated UTF-16 string.
fn wide(text: &str) -> Vec<u16> {
    OsStr::new(text)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

/// The handler of console events: it records Ctrl+C and reports it handled, so
/// the interpreter survives it. Other events keep their default handling.
unsafe extern "system" fn on_console_event(event: u32) -> i32 {
    if event == CTRL_C_EVENT {
        INTERRUPTED.store(true, Ordering::SeqCst);
        1
    } else {
        0
    }
}

/// Registers [`on_console_event`].
pub(super) fn install_interrupt_handler() {
    // SAFETY: `on_console_event` is an `extern "system"` function with the
    // signature that `SetConsoleCtrlHandler` expects and it only stores into
    // an atomic.
    let _ = unsafe { SetConsoleCtrlHandler(Some(on_console_event), 1) };
}

/// Sets up `command` for `kind`: a program that runs beside the interpreter or
/// apart from it leads a process group that does not receive Ctrl+C.
pub(super) fn prepare_child(command: &mut Command, kind: ChildKind, flags: u32) {
    match kind {
        ChildKind::Foreground => {
            command.creation_flags(flags);
        }
        ChildKind::Background | ChildKind::Detached => {
            command.creation_flags(flags | CREATE_NEW_PROCESS_GROUP);
        }
    }
}

/// Sends `CTRL_BREAK_EVENT` to the process group that process `id` leads.
pub(super) fn interrupt_group(id: u32) {
    // SAFETY: `GenerateConsoleCtrlEvent` takes plain integers; a group that
    // does not exist is reported by the return value, which is not needed.
    let _ = unsafe { GenerateConsoleCtrlEvent(CTRL_BREAK_EVENT, id) };
}

/// The input code page of the console, or the OEM code page when the process
/// has no console.
pub(super) fn console_code_page() -> u16 {
    // SAFETY: both functions take no arguments and only read system state.
    let page = unsafe { GetConsoleCP() };
    let page = if page == 0 {
        // SAFETY: as above.
        unsafe { GetOEMCP() }
    } else {
        page
    };
    u16::try_from(page).unwrap_or(437)
}

/// Opens `target` with `ShellExecuteW` and the verb `open`.
pub(super) fn shell_open(target: &str, directory: Option<&str>) -> bool {
    let verb = wide("open");
    let file = wide(target);
    let folder = directory.map(wide);
    let folder_pointer = folder
        .as_ref()
        .map_or(std::ptr::null(), |text| text.as_ptr());
    // SAFETY: every string is NUL-terminated and outlives the call; the
    // window handle and the parameters are allowed to be null.
    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            file.as_ptr(),
            std::ptr::null(),
            folder_pointer,
            SW_SHOWNORMAL,
        )
    };
    (result as usize) > SHELL_EXECUTE_SUCCESS_ABOVE
}

/// What [`start_in_console`] creates.
pub(crate) struct StartRequest<'a> {
    /// The program, a full path.
    pub(crate) program: &'a str,
    /// The command line: the program as the first word, then the arguments,
    /// written as the program reads them.
    pub(crate) command_line: &'a str,
    /// The directory the program starts in; the current one when `None`.
    pub(crate) directory: Option<&'a str>,
    /// The environment of the program.
    pub(crate) environment: &'a [(String, String)],
    /// The title of the console window, when given.
    pub(crate) title: Option<&'a str>,
    /// The `wShowWindow` value of the start-up information, when given.
    pub(crate) show: Option<u16>,
    /// Process creation flags: the priority class and `CREATE_NEW_CONSOLE`.
    pub(crate) flags: u32,
}

/// A process that [`start_in_console`] created.
pub(crate) struct OwnedProcess {
    handle: HANDLE,
}

impl OwnedProcess {
    /// Waits for the process to end and returns its exit code.
    pub(crate) fn wait(self) -> i32 {
        let mut code: u32 = 1;
        // SAFETY: `handle` is a process handle that this value owns and that
        // stays open until `drop`; `code` is writable for the call.
        unsafe {
            WaitForSingleObject(self.handle, INFINITE);
            GetExitCodeProcess(self.handle, &raw mut code);
        }
        i32::from_ne_bytes(code.to_ne_bytes())
    }
}

impl Drop for OwnedProcess {
    /// Closes the handle when the guard is dropped.
    fn drop(&mut self) {
        // SAFETY: `handle` was returned by `CreateProcessW`, is owned by this
        // value and is closed exactly once.
        unsafe { CloseHandle(self.handle) };
    }
}

/// The environment block of `environment`: `name=value` strings, each ended
/// by NUL, and a final NUL.
fn environment_block(environment: &[(String, String)]) -> Vec<u16> {
    let mut block: Vec<u16> = Vec::new();
    for (name, value) in environment {
        block.extend(OsStr::new(name).encode_wide());
        block.push(u16::from(b'='));
        block.extend(OsStr::new(value).encode_wide());
        block.push(0);
    }
    if block.is_empty() {
        block.push(0);
    }
    block.push(0);
    block
}

/// Creates a process with `CreateProcessW`, which inherits the standard
/// handles of the interpreter, and returns it without waiting.
///
/// # Errors
///
/// Returns the error of the system when the process cannot be created.
pub(crate) fn start_in_console(request: &StartRequest<'_>) -> io::Result<OwnedProcess> {
    let application = wide(request.program);
    let mut command_line = wide(request.command_line);
    let directory = request.directory.map(wide);
    let mut title = request.title.map(wide);
    let block = environment_block(request.environment);
    // SAFETY: `STARTUPINFOW` is a plain structure for which all-zero bytes
    // are a valid value; the fields that matter are set below.
    let mut startup: STARTUPINFOW = unsafe { std::mem::zeroed() };
    startup.cb = u32::try_from(std::mem::size_of::<STARTUPINFOW>()).unwrap_or(0);
    if let Some(title) = title.as_mut() {
        startup.lpTitle = title.as_mut_ptr();
    }
    if let Some(show) = request.show {
        startup.dwFlags |= STARTF_USESHOWWINDOW;
        startup.wShowWindow = show;
    }
    // SAFETY: `PROCESS_INFORMATION` is a plain structure for which all-zero
    // bytes are a valid value; `CreateProcessW` fills it.
    let mut information: PROCESS_INFORMATION = unsafe { std::mem::zeroed() };
    let directory_pointer = directory
        .as_ref()
        .map_or(std::ptr::null(), |text| text.as_ptr());
    // SAFETY: the application name, directory and environment block are NUL-terminated
    // and outlive the call; the command line is a writable NUL-terminated buffer, as
    // the function requires; the structures are initialised; the attributes may be null.
    let created = unsafe {
        CreateProcessW(
            application.as_ptr(),
            command_line.as_mut_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            1,
            request.flags | CREATE_UNICODE_ENVIRONMENT,
            block.as_ptr().cast(),
            directory_pointer,
            &raw const startup,
            &raw mut information,
        )
    };
    if created == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: the thread handle was returned by `CreateProcessW`, is not
    // used, and is closed once.
    unsafe { CloseHandle(information.hThread) };
    Ok(OwnedProcess {
        handle: information.hProcess,
    })
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
