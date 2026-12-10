// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-proc::os::kqueue
// Responsibility:   Waits for the end of a child process of macOS with a kernel event instead of a poll.
// Dependencies:     libc
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Waits for the end of a child process of macOS with a kernel event instead
//! of a poll.
//!
//! `waitid` of macOS returns a report of a stop or a continue although only
//! `WEXITED` is requested, and with `WNOWAIT` the report stays until the
//! process changes again, so a loop on `waitid` either ends too early or has
//! to sleep between two looks. A `kqueue` with `EVFILT_PROC` and `NOTE_EXIT`
//! reports the end of the process and nothing else: the caller blocks in
//! [`wait_for_exit`] until the kernel says the process has exited.

use std::io;
use std::os::fd::{FromRawFd, OwnedFd};

/// Blocks until the process `pid`, a child of this process, has exited.
///
/// The process is neither collected nor otherwise changed. The event arrives
/// when the process exits, which can be a moment before `waitid` can report
/// it, so the caller confirms the end with `waitid` and `WNOHANG`.
///
/// A process that is already gone is not an error: the kernel answers the
/// registration with `ESRCH`, and the caller finds out what happened to it with
/// `waitid`.
///
/// # Errors
///
/// Fails when the queue cannot be created or the kernel refuses the
/// registration for another reason than `ESRCH`.
pub(super) fn wait_for_exit(pid: libc::pid_t) -> io::Result<()> {
    // SAFETY: `kqueue` only allocates a descriptor.
    let raw = unsafe { libc::kqueue() };
    if raw < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: `raw` is a new descriptor that nothing else owns.
    let _queue = unsafe { OwnedFd::from_raw_fd(raw) };
    // SAFETY: `fcntl` with `F_SETFD` only sets the flags of a descriptor of
    // this process.
    unsafe { libc::fcntl(raw, libc::F_SETFD, libc::FD_CLOEXEC) };
    let change = libc::kevent {
        ident: pid.cast_unsigned() as libc::uintptr_t,
        filter: libc::EVFILT_PROC,
        flags: libc::EV_ADD | libc::EV_ONESHOT,
        fflags: libc::NOTE_EXIT,
        data: 0,
        udata: std::ptr::null_mut(),
    };
    // SAFETY: an all-zero `kevent` is a valid value to be overwritten.
    let mut event: libc::kevent = unsafe { std::mem::zeroed() };
    loop {
        // SAFETY: `change` and `event` are valid for the call, the counts are
        // 1, and a null timeout blocks until an event arrives.
        let count = unsafe {
            libc::kevent(
                raw,
                &raw const change,
                1,
                &raw mut event,
                1,
                std::ptr::null(),
            )
        };
        if count < 0 {
            let error = io::Error::last_os_error();
            match error.raw_os_error() {
                // A signal ended the wait; registering again is harmless.
                Some(libc::EINTR) => continue,
                Some(libc::ESRCH) => return Ok(()),
                _ => return Err(error),
            }
        }
        if count == 0 {
            continue;
        }
        // The fields of the packed structure are copied, not borrowed.
        let flags = event.flags;
        let data = event.data;
        if flags & libc::EV_ERROR == 0 {
            return Ok(());
        }
        // A registration that failed comes back as an event with the error
        // number in `data`; zero is a receipt of success.
        match i32::try_from(data) {
            Ok(0) => {}
            Ok(libc::ESRCH) => return Ok(()),
            Ok(code) => return Err(io::Error::from_raw_os_error(code)),
            Err(_) => return Err(io::Error::other("the kernel reported an unknown error")),
        }
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
