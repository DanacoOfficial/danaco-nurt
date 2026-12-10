// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/sys.rs
// Responsibility:   Operating system calls of the process bindings: umask, kill, resource usage, environment.
// Dependencies:     std, libc (unix), windows-sys (windows), crate::uv
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Operating system calls of the process bindings.
//!
//! This module is the foreign function boundary of the crate: every `unsafe`
//! block here calls an operating system function with arguments that the
//! surrounding code has validated.

#![allow(
    unsafe_code,
    reason = "the module wraps operating system calls and the process environment"
)]

/// Sets the file mode creation mask, or reads it when `new_mask` is `None`;
/// returns the previous mask.
#[cfg(unix)]
pub(crate) fn umask(new_mask: Option<u32>) -> u32 {
    // SAFETY: `umask` has no failure mode and no memory arguments.
    unsafe {
        match new_mask {
            Some(mask) => libc::umask(mask as libc::mode_t) as u32,
            None => {
                let old = libc::umask(0);
                libc::umask(old);
                old as u32
            }
        }
    }
}

/// The platform has no file mode creation mask.
#[cfg(not(unix))]
pub(crate) fn umask(_new_mask: Option<u32>) -> u32 {
    0
}

/// Sends `signal` to `pid`; returns 0 or a negative libuv error code.
#[cfg(unix)]
pub(crate) fn kill(pid: i32, signal: i32) -> i32 {
    // SAFETY: `kill` takes two integers.
    let rc = unsafe { libc::kill(pid as libc::pid_t, signal) };
    if rc == 0 {
        0
    } else {
        -std::io::Error::last_os_error()
            .raw_os_error()
            .unwrap_or(libc::EINVAL)
    }
}

/// Sends `signal` to `pid`; signal 0 tests that the process exists, every other
/// signal terminates the process.
#[cfg(windows)]
pub(crate) fn kill(pid: i32, signal: i32) -> i32 {
    use windows_sys::Win32::Foundation::{CloseHandle, GetLastError};
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE, TerminateProcess,
    };
    let access = if signal == 0 {
        PROCESS_QUERY_LIMITED_INFORMATION
    } else {
        PROCESS_TERMINATE
    };
    // SAFETY: the handle is opened, used and closed in this block.
    unsafe {
        let handle = OpenProcess(access, 0, pid as u32);
        if handle.is_null() {
            return crate::uv::from_windows_error(GetLastError());
        }
        let ok = signal == 0 || TerminateProcess(handle, 1) != 0;
        let error = if ok { 0 } else { GetLastError() };
        CloseHandle(handle);
        if ok {
            0
        } else {
            crate::uv::from_windows_error(error)
        }
    }
}

/// Resource usage of the process in the layout of `process.resourceUsage()`.
#[cfg(unix)]
pub(crate) fn resource_usage() -> [f64; 16] {
    // SAFETY: `rusage` is plain data; `getrusage` fills it.
    let usage = unsafe {
        let mut usage: libc::rusage = std::mem::zeroed();
        if libc::getrusage(libc::RUSAGE_SELF, &mut usage) != 0 {
            return [0.0; 16];
        }
        usage
    };
    let micros = |value: libc::timeval| value.tv_sec as f64 * 1_000_000.0 + value.tv_usec as f64;
    let max_rss = if cfg!(target_os = "macos") {
        usage.ru_maxrss as f64 / 1024.0
    } else {
        usage.ru_maxrss as f64
    };
    [
        micros(usage.ru_utime),
        micros(usage.ru_stime),
        max_rss,
        usage.ru_ixrss as f64,
        usage.ru_idrss as f64,
        usage.ru_isrss as f64,
        usage.ru_minflt as f64,
        usage.ru_majflt as f64,
        usage.ru_nswap as f64,
        usage.ru_inblock as f64,
        usage.ru_oublock as f64,
        usage.ru_msgsnd as f64,
        usage.ru_msgrcv as f64,
        usage.ru_nsignals as f64,
        usage.ru_nvcsw as f64,
        usage.ru_nivcsw as f64,
    ]
}

/// Resource usage of the process in the layout of `process.resourceUsage()`;
/// the fields that Windows does not report are zero.
#[cfg(windows)]
pub(crate) fn resource_usage() -> [f64; 16] {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
    let mut result = [0.0; 16];
    let zero = FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    };
    let (mut creation, mut exit, mut kernel, mut user) = (zero, zero, zero, zero);
    // SAFETY: the pseudo handle of the current process is always valid and the
    // structures are plain data.
    let ok = unsafe {
        GetProcessTimes(
            GetCurrentProcess(),
            &mut creation,
            &mut exit,
            &mut kernel,
            &mut user,
        )
    };
    if ok != 0 {
        let micros = |time: FILETIME| {
            ((u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime)) as f64 / 10.0
        };
        result[0] = micros(user);
        result[1] = micros(kernel);
    }
    result[2] = rss_bytes() as f64 / 1024.0;
    result
}

/// Resident set size of the process in bytes.
#[cfg(target_os = "linux")]
pub(crate) fn rss_bytes() -> u64 {
    let Ok(text) = std::fs::read_to_string("/proc/self/statm") else {
        return 0;
    };
    let pages: u64 = text
        .split_whitespace()
        .nth(1)
        .and_then(|field| field.parse().ok())
        .unwrap_or(0);
    // SAFETY: `sysconf` takes an integer and has no memory arguments.
    let page = unsafe { libc::sysconf(libc::_SC_PAGESIZE) };
    pages.saturating_mul(u64::try_from(page).unwrap_or(4096))
}

/// Resident set size of the process in bytes: the peak value that
/// `getrusage` reports.
#[cfg(all(unix, not(target_os = "linux")))]
pub(crate) fn rss_bytes() -> u64 {
    let usage = resource_usage();
    let kib = usage[2];
    (kib * 1024.0) as u64
}

/// Resident set size of the process in bytes.
#[cfg(windows)]
pub(crate) fn rss_bytes() -> u64 {
    use windows_sys::Win32::System::ProcessStatus::{
        K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS,
    };
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    // SAFETY: the structure is plain data and its size is passed.
    unsafe {
        let mut counters: PROCESS_MEMORY_COUNTERS = std::mem::zeroed();
        counters.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
        if K32GetProcessMemoryInfo(GetCurrentProcess(), &mut counters, counters.cb) == 0 {
            return 0;
        }
        counters.WorkingSetSize as u64
    }
}

/// Process identifier of the parent process; 0 when unknown.
#[cfg(unix)]
pub(crate) fn parent_pid() -> u32 {
    // SAFETY: `getppid` has no arguments and no failure mode.
    u32::try_from(unsafe { libc::getppid() }).unwrap_or(0)
}

/// Process identifier of the parent process; 0 when the system cannot tell.
#[cfg(windows)]
pub(crate) fn parent_pid() -> u32 {
    0
}

/// Memory that the system reports as available, in bytes; 0 when unknown.
pub(crate) fn available_memory() -> u64 {
    #[cfg(target_os = "linux")]
    {
        if let Ok(text) = std::fs::read_to_string("/proc/meminfo") {
            for line in text.lines() {
                if let Some(rest) = line.strip_prefix("MemAvailable:") {
                    let kib: u64 = rest
                        .split_whitespace()
                        .next()
                        .and_then(|field| field.parse().ok())
                        .unwrap_or(0);
                    return kib.saturating_mul(1024);
                }
            }
        }
    }
    0
}

/// Sets an environment variable of the process.
pub(crate) fn set_env(key: &std::ffi::OsStr, value: &std::ffi::OsStr) {
    // SAFETY: the bindings run on threads that own their runtime; the
    // environment is shared with other threads of the process, as in Node, and
    // the caller has checked that the key is not empty and has no `=` or NUL.
    unsafe { std::env::set_var(key, value) }
}

/// Removes an environment variable of the process.
pub(crate) fn remove_env(key: &std::ffi::OsStr) {
    // SAFETY: as for `set_env`.
    unsafe { std::env::remove_var(key) }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
