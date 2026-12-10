// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-proc::stage::jobs::process::system::windows
// Responsibility:   Processes of Windows.
// Dependencies:     nurt_contracts, windows_sys
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Processes of Windows.
//!
//! A process is opened once and the handle keeps naming it, so a signal never
//! reaches another process that received the identifier later. Every signal
//! that `stop` accepts ends the process at once, as `Stop-Process` does;
//! Windows has no way to ask a process that is not a console program to end.
//! `suspend` and `resume` stop and continue every thread of the process with
//! `NtSuspendProcess` and `NtResumeProcess`.

use std::io;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};

use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::record::Signal;
use windows_sys::Win32::Foundation::{FILETIME, HANDLE, NTSTATUS};
use windows_sys::Win32::System::Console::{
    CTRL_BREAK_EVENT, CTRL_C_EVENT, GenerateConsoleCtrlEvent,
};
use windows_sys::Win32::System::Threading::{
    GetExitCodeProcess, GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    PROCESS_SET_INFORMATION, PROCESS_SUSPEND_RESUME, PROCESS_TERMINATE, SetPriorityClass,
    TerminateProcess,
};

use super::Condition;
use crate::iface::{IoPriority, Priority};
use crate::signals::{Delivery, SignalSpec};

#[link(name = "ntdll", kind = "raw-dylib")]
unsafe extern "system" {
    fn NtSuspendProcess(process: HANDLE) -> NTSTATUS;
    fn NtResumeProcess(process: HANDLE) -> NTSTATUS;
}

/// Error code of `OpenProcess` for an identifier that names no process.
const ERROR_INVALID_PARAMETER: i32 = 87;
/// Error code of `OpenProcess` for a process the account may not open.
const ERROR_ACCESS_DENIED: i32 = 5;
/// Exit code that `GetExitCodeProcess` reports for a process that runs.
const STILL_ACTIVE: u32 = 259;
/// Exit code given to a process that is ended.
const TERMINATED_EXIT_CODE: u32 = 1;
/// Difference between the epoch of file times and the Unix epoch, in units of
/// 100 nanoseconds.
const EPOCH_DIFFERENCE: u64 = 116_444_736_000_000_000;
/// Nanoseconds in one unit of a file time.
const FILETIME_UNIT_NANOSECONDS: u64 = 100;

/// Process that is read and signalled.
pub(crate) struct Handle {
    pid: u32,
    process: OwnedHandle,
    started: Option<i64>,
}

impl Handle {
    /// Opens the process `pid`; `None` when no such process exists.
    ///
    /// # Errors
    ///
    /// Fails with `E_PERMISSION` when the account may not open the process
    /// and with `E_IO` for another failure.
    pub(crate) fn open(pid: u32) -> Result<Option<Self>> {
        // SAFETY: plain call; a null result is checked below.
        let raw = unsafe {
            OpenProcess(
                PROCESS_QUERY_LIMITED_INFORMATION
                    | PROCESS_TERMINATE
                    | PROCESS_SUSPEND_RESUME
                    | PROCESS_SET_INFORMATION,
                0,
                pid,
            )
        };
        if raw.is_null() {
            let error = io::Error::last_os_error();
            return match error.raw_os_error() {
                Some(ERROR_INVALID_PARAMETER) => Ok(None),
                Some(ERROR_ACCESS_DENIED) => Err(Error::new(
                    ErrorCode::Permission,
                    format!(
                        "the account may not open process {pid}; run the command with the privilege of its owner"
                    ),
                )
                .with_found(pid.to_string())),
                _ => Err(Error::new(
                    ErrorCode::Io,
                    format!("cannot open process {pid}: {error}"),
                )),
            };
        }
        // SAFETY: `OpenProcess` returned an open handle that nothing else
        // owns.
        let process = unsafe { OwnedHandle::from_raw_handle(raw) };
        let started = started(&process);
        Ok(Some(Self {
            pid,
            process,
            started,
        }))
    }

    /// Start time in nanoseconds since the Unix epoch, when the system
    /// reports it.
    pub(crate) fn started(&self) -> Option<i64> {
        self.started
    }

    /// Current state.
    pub(crate) fn condition(&self) -> Condition {
        let mut code: u32 = 0;
        // SAFETY: `code` is a writable `u32` and the handle is open.
        let read = unsafe { GetExitCodeProcess(self.process.as_raw_handle(), &mut code) };
        if read == 0 || code == STILL_ACTIVE {
            Condition::Running
        } else {
            Condition::Ended
        }
    }

    /// Ends the process; `terminate`, `interrupt`, `hangup` and `kill` all end
    /// it at once.
    ///
    /// # Errors
    ///
    /// Fails with `E_UNSUPPORTED` for another signal and with `E_IO` when the
    /// process cannot be ended.
    pub(crate) fn signal(&self, signal: Signal) -> Result<()> {
        if !matches!(
            signal,
            Signal::Terminate | Signal::Kill | Signal::Interrupt | Signal::Hangup
        ) {
            return Err(Error::new(
                ErrorCode::Unsupported,
                format!(
                    "the signal {signal} cannot be sent to a process; use terminate, interrupt, hangup or kill"
                ),
            ));
        }
        self.terminate()
    }

    /// Sends the signal `spec` in the form Windows has for it: a console event
    /// to the process group whose identifier is the identifier of the process
    /// (the group exists for a process started by `run`), the end of the
    /// process, or the suspension or continuation of its threads. The number 0
    /// only checks that the process can be opened. The console events always
    /// address a process group, so `group` changes nothing here.
    ///
    /// # Errors
    ///
    /// Fails with `E_UNSUPPORTED` for a signal without an equivalent and with
    /// `E_IO` when the system refuses the request.
    pub(crate) fn send_spec(&self, spec: SignalSpec, _group: bool) -> Result<()> {
        if spec.is_probe() {
            return Ok(());
        }
        match spec.delivery().ok_or_else(|| spec.no_equivalent())? {
            Delivery::Terminate => self.terminate(),
            Delivery::Suspend => self.suspend(),
            Delivery::Resume => self.resume(),
            event @ (Delivery::CtrlC | Delivery::CtrlBreak) => {
                let kind = if event == Delivery::CtrlC {
                    CTRL_C_EVENT
                } else {
                    CTRL_BREAK_EVENT
                };
                // SAFETY: plain call; a group identifier that names no group
                // makes the call fail.
                if unsafe { GenerateConsoleCtrlEvent(kind, self.pid) } != 0 {
                    Ok(())
                } else {
                    Err(Error::new(
                        ErrorCode::Io,
                        format!(
                            "cannot send the console event to process {}: {}",
                            self.pid,
                            io::Error::last_os_error()
                        ),
                    ))
                }
            }
        }
    }

    /// Terminates the process.
    fn terminate(&self) -> Result<()> {
        // SAFETY: the handle is open with the right to end the process.
        let ended = unsafe { TerminateProcess(self.process.as_raw_handle(), TERMINATED_EXIT_CODE) };
        if ended != 0 {
            return Ok(());
        }
        let error = io::Error::last_os_error();
        if self.condition() == Condition::Ended {
            return Ok(());
        }
        Err(Error::new(
            ErrorCode::Io,
            format!("cannot end the process: {error}"),
        ))
    }

    /// Changes the priority class of the process; the input and output
    /// priority has no equivalent on Windows.
    ///
    /// # Errors
    ///
    /// Fails with `E_OS_ONLY` for an input and output priority and with `E_IO`
    /// when the system refuses the class.
    pub(crate) fn set_priority(
        &self,
        priority: Option<Priority>,
        io_priority: Option<IoPriority>,
    ) -> Result<()> {
        if io_priority.is_some() {
            return Err(crate::os::io_priority_unavailable());
        }
        let Some(priority) = priority else {
            return Ok(());
        };
        // SAFETY: the handle is open with `PROCESS_SET_INFORMATION` access.
        let changed = unsafe {
            SetPriorityClass(
                self.process.as_raw_handle(),
                crate::os::priority_class(priority),
            )
        };
        if changed == 0 {
            return Err(Error::new(
                ErrorCode::Io,
                format!(
                    "cannot change the priority class of process {}: {}",
                    self.pid,
                    io::Error::last_os_error()
                ),
            ));
        }
        Ok(())
    }

    /// Stops every thread of the process.
    ///
    /// # Errors
    ///
    /// Fails with `E_IO` when the system refuses to suspend the process.
    pub(crate) fn suspend(&self) -> Result<()> {
        // SAFETY: the handle is open with `PROCESS_SUSPEND_RESUME` access.
        let status = unsafe { NtSuspendProcess(self.process.as_raw_handle()) };
        checked(status, "suspend")
    }

    /// Continues every thread of the process.
    ///
    /// # Errors
    ///
    /// Fails with `E_IO` when the system refuses to resume the process.
    pub(crate) fn resume(&self) -> Result<()> {
        // SAFETY: the handle is open with `PROCESS_SUSPEND_RESUME` access.
        let status = unsafe { NtResumeProcess(self.process.as_raw_handle()) };
        checked(status, "resume")
    }
}

/// Turns the status of a native call into a result.
fn checked(status: NTSTATUS, action: &str) -> Result<()> {
    if status >= 0 {
        return Ok(());
    }
    Err(Error::new(
        ErrorCode::Io,
        format!("cannot {action} the process: status 0x{status:08X}"),
    ))
}

/// Converts the file time to a number of ticks.
fn filetime(time: &FILETIME) -> u64 {
    (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime)
}

/// Start time of a process in nanoseconds since the Unix epoch.
fn started(process: &OwnedHandle) -> Option<i64> {
    let zero = || FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    };
    let (mut created, mut exited, mut kernel, mut user) = (zero(), zero(), zero(), zero());
    // SAFETY: the four pointers refer to writable `FILETIME` values of this
    // frame and the handle is open.
    let read = unsafe {
        GetProcessTimes(
            process.as_raw_handle(),
            &mut created,
            &mut exited,
            &mut kernel,
            &mut user,
        )
    };
    if read == 0 {
        return None;
    }
    let since_epoch = filetime(&created).checked_sub(EPOCH_DIFFERENCE)?;
    i64::try_from(since_epoch.checked_mul(FILETIME_UNIT_NANOSECONDS)?).ok()
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
