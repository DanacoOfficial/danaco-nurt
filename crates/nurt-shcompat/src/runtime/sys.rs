// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-shcompat::runtime::sys
// Responsibility:   Calls of the operating system for processes, descriptors and signals.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Calls of the operating system for processes, descriptors and signals.
//!
//! This is the only module of the crate that contains `unsafe` code. Each
//! function wraps one call and states why the call is sound.

#![allow(unsafe_code, reason = "calls of the operating system")]

use std::io;
use std::os::fd::RawFd;
use std::sync::atomic::{AtomicBool, Ordering};

/// A process identifier.
pub(crate) type Pid = i32;

/// Number of signal numbers that can be recorded as pending.
const SIGNAL_SLOTS: usize = 65;

static PENDING: [AtomicBool; SIGNAL_SLOTS] = [const { AtomicBool::new(false) }; SIGNAL_SLOTS];

/// Signal names and numbers in the order of `kill -l`.
pub(crate) const SIGNALS: &[(&str, i32)] = &[
    ("HUP", libc::SIGHUP),
    ("INT", libc::SIGINT),
    ("QUIT", libc::SIGQUIT),
    ("ILL", libc::SIGILL),
    ("TRAP", libc::SIGTRAP),
    ("ABRT", libc::SIGABRT),
    ("BUS", libc::SIGBUS),
    ("FPE", libc::SIGFPE),
    ("KILL", libc::SIGKILL),
    ("USR1", libc::SIGUSR1),
    ("SEGV", libc::SIGSEGV),
    ("USR2", libc::SIGUSR2),
    ("PIPE", libc::SIGPIPE),
    ("ALRM", libc::SIGALRM),
    ("TERM", libc::SIGTERM),
    ("CHLD", libc::SIGCHLD),
    ("CONT", libc::SIGCONT),
    ("STOP", libc::SIGSTOP),
    ("TSTP", libc::SIGTSTP),
    ("TTIN", libc::SIGTTIN),
    ("TTOU", libc::SIGTTOU),
    ("URG", libc::SIGURG),
    ("XCPU", libc::SIGXCPU),
    ("XFSZ", libc::SIGXFSZ),
    ("VTALRM", libc::SIGVTALRM),
    ("PROF", libc::SIGPROF),
    ("WINCH", libc::SIGWINCH),
    ("IO", libc::SIGIO),
    ("SYS", libc::SIGSYS),
];

/// How a signal is handled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Disposition {
    /// The default action of the system.
    Default,
    /// The signal is ignored.
    Ignore,
    /// The signal is recorded and read with [`take_pending`].
    Catch,
}

/// The result of [`fork`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Fork {
    /// The caller is the new process.
    Child,
    /// The caller is the original process; the number is the child.
    Parent(Pid),
}

/// Whether the child that [`wait_pid`] reported last as killed by a signal
/// dumped core.
static LAST_CORE_DUMPED: AtomicBool = AtomicBool::new(false);

/// Returns whether the child that [`wait_pid`] reported last as killed by a
/// signal dumped core.
pub(crate) fn last_core_dumped() -> bool {
    LAST_CORE_DUMPED.load(Ordering::Relaxed)
}

/// The state of a child that [`wait_pid`] reports.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ChildState {
    /// The child ended with this status.
    Exited(i32),
    /// The child was killed by this signal.
    Signaled(i32),
    /// The child was stopped by this signal.
    Stopped(i32),
    /// The child continued after it was stopped.
    Continued,
}

/// Converts the negative result of the call to the input and output error.
fn check(result: libc::c_int) -> io::Result<libc::c_int> {
    if result < 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(result)
    }
}

/// Creates a new process.
///
/// The caller must be single-threaded: the child may run only the code of
/// the interpreter and ends with [`exit_now`] or with an exec.
pub(crate) fn fork() -> io::Result<Fork> {
    // SAFETY: the interpreter is single-threaded when it forks, so the child
    // starts with consistent allocator and lock state.
    let pid = unsafe { libc::fork() };
    match pid {
        -1 => Err(io::Error::last_os_error()),
        0 => Ok(Fork::Child),
        child => Ok(Fork::Parent(child)),
    }
}

/// Ends the process at once, without running destructors or exit handlers.
pub(crate) fn exit_now(status: i32) -> ! {
    // SAFETY: `_exit` has no preconditions; it skips handlers that could flush
    // buffers that a fork duplicated.
    unsafe { libc::_exit(status) }
}

/// Waits for a child. `pid` is a process, `-1` for any child, or `0` for any
/// child of the process group. With `nohang` the call returns `None` when no
/// child has changed state; with `untraced` stopped and continued children
/// are reported too.
pub(crate) fn wait_pid(
    pid: Pid,
    nohang: bool,
    untraced: bool,
) -> io::Result<Option<(Pid, ChildState)>> {
    let mut status: libc::c_int = 0;
    let mut flags = 0;
    if nohang {
        flags |= libc::WNOHANG;
    }
    if untraced {
        flags |= libc::WUNTRACED | libc::WCONTINUED;
    }
    // SAFETY: `status` is a valid pointer to an integer for the whole call.
    let result = unsafe { libc::waitpid(pid, &mut status, flags) };
    if result < 0 {
        return Err(io::Error::last_os_error());
    }
    if result == 0 {
        return Ok(None);
    }
    let state = if libc::WIFEXITED(status) {
        ChildState::Exited(libc::WEXITSTATUS(status))
    } else if libc::WIFSIGNALED(status) {
        LAST_CORE_DUMPED.store(libc::WCOREDUMP(status), Ordering::Relaxed);
        ChildState::Signaled(libc::WTERMSIG(status))
    } else if libc::WIFSTOPPED(status) {
        ChildState::Stopped(libc::WSTOPSIG(status))
    } else {
        ChildState::Continued
    };
    Ok(Some((result, state)))
}

/// Returns the exit status that a shell reports for a child state.
pub(crate) const fn status_of(state: ChildState) -> i32 {
    match state {
        ChildState::Exited(code) => code,
        ChildState::Signaled(signal) | ChildState::Stopped(signal) => 128 + signal,
        ChildState::Continued => 0,
    }
}

/// Duplicates `old` onto `new`.
pub(crate) fn dup2(old: RawFd, new: RawFd) -> io::Result<()> {
    if old == new {
        return Ok(());
    }
    loop {
        // SAFETY: `dup2` takes plain descriptor numbers and has no memory
        // preconditions.
        let result = unsafe { libc::dup2(old, new) };
        match check(result) {
            Ok(_) => return Ok(()),
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
    }
}

/// Duplicates `fd` to the lowest free descriptor that is at least `minimum`,
/// with the close-on-exec flag.
pub(crate) fn dup_cloexec(fd: RawFd, minimum: RawFd) -> io::Result<RawFd> {
    // SAFETY: `fcntl` with `F_DUPFD_CLOEXEC` takes plain numbers.
    let result = unsafe { libc::fcntl(fd, libc::F_DUPFD_CLOEXEC, minimum) };
    check(result)
}

/// Closes a descriptor; an error is ignored.
pub(crate) fn close(fd: RawFd) {
    // SAFETY: `close` takes a plain descriptor number; closing a number that
    // is not open only fails.
    let _ = unsafe { libc::close(fd) };
}

/// Sets or clears the close-on-exec flag.
pub(crate) fn set_cloexec(fd: RawFd, on: bool) -> io::Result<()> {
    // SAFETY: `fcntl` with `F_GETFD` takes plain numbers.
    let flags = check(unsafe { libc::fcntl(fd, libc::F_GETFD) })?;
    let wanted = if on {
        flags | libc::FD_CLOEXEC
    } else {
        flags & !libc::FD_CLOEXEC
    };
    // SAFETY: `fcntl` with `F_SETFD` takes plain numbers.
    check(unsafe { libc::fcntl(fd, libc::F_SETFD, wanted) }).map(|_| ())
}

/// Returns whether `fd` is an open descriptor.
pub(crate) fn is_open(fd: RawFd) -> bool {
    // SAFETY: `fcntl` with `F_GETFD` takes plain numbers.
    unsafe { libc::fcntl(fd, libc::F_GETFD) >= 0 }
}

/// Creates a pipe whose ends have the close-on-exec flag.
pub(crate) fn pipe() -> io::Result<(RawFd, RawFd)> {
    let mut fds = [0 as libc::c_int; 2];
    // SAFETY: `fds` is a valid array of two integers for the whole call.
    check(unsafe { libc::pipe(fds.as_mut_ptr()) })?;
    set_cloexec(fds[0], true)?;
    set_cloexec(fds[1], true)?;
    Ok((fds[0], fds[1]))
}

/// Reads from a descriptor, retrying after an interruption that no handler
/// asked to act on.
pub(crate) fn read_fd(fd: RawFd, buffer: &mut [u8]) -> io::Result<usize> {
    loop {
        // SAFETY: `buffer` is a valid writable region of `buffer.len()` bytes.
        let count = unsafe { libc::read(fd, buffer.as_mut_ptr().cast(), buffer.len()) };
        if count >= 0 {
            return Ok(usize::try_from(count).unwrap_or(0));
        }
        let error = io::Error::last_os_error();
        if error.kind() != io::ErrorKind::Interrupted {
            return Err(error);
        }
    }
}

/// Reads one byte; `None` at the end of the file.
pub(crate) fn read_byte(fd: RawFd) -> io::Result<Option<u8>> {
    let mut byte = [0_u8; 1];
    match read_fd(fd, &mut byte)? {
        0 => Ok(None),
        _ => Ok(Some(byte[0])),
    }
}

/// Reads until the end of the file.
pub(crate) fn read_all(fd: RawFd) -> io::Result<Vec<u8>> {
    let mut data = Vec::new();
    let mut buffer = [0_u8; 8192];
    loop {
        let count = read_fd(fd, &mut buffer)?;
        if count == 0 {
            return Ok(data);
        }
        data.extend_from_slice(buffer.get(..count).unwrap_or_default());
    }
}

/// Writes all of `data`.
pub(crate) fn write_all_fd(fd: RawFd, data: &[u8]) -> io::Result<()> {
    let mut written = 0;
    while written < data.len() {
        // SAFETY: the pointer and the length describe the unwritten tail of `data`.
        let count = unsafe {
            libc::write(
                fd,
                data.get(written..).unwrap_or_default().as_ptr().cast(),
                data.len() - written,
            )
        };
        if count < 0 {
            let error = io::Error::last_os_error();
            if error.kind() == io::ErrorKind::Interrupted {
                continue;
            }
            return Err(error);
        }
        written += usize::try_from(count).unwrap_or(0);
    }
    Ok(())
}

/// Moves the offset of a descriptor.
pub(crate) fn seek(fd: RawFd, offset: i64, whence: i32) -> io::Result<i64> {
    // SAFETY: `lseek` takes plain numbers.
    let result = unsafe { libc::lseek(fd, offset, whence) };
    if result < 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(result)
    }
}

/// Sends `signal` to a process, or to a process group when `pid` is negative.
pub(crate) fn kill(pid: Pid, signal: i32) -> io::Result<()> {
    // SAFETY: `kill` takes plain numbers.
    check(unsafe { libc::kill(pid, signal) }).map(|_| ())
}

/// Returns the process group of the calling process.
pub(crate) fn getpgrp() -> Pid {
    // SAFETY: `getpgrp` has no preconditions.
    unsafe { libc::getpgrp() }
}

/// Sets the process group of `pid`.
pub(crate) fn setpgid(pid: Pid, group: Pid) -> io::Result<()> {
    // SAFETY: `setpgid` takes plain numbers.
    check(unsafe { libc::setpgid(pid, group) }).map(|_| ())
}

/// Makes `group` the foreground process group of the terminal `fd`.
pub(crate) fn tcsetpgrp(fd: RawFd, group: Pid) -> io::Result<()> {
    // SAFETY: `tcsetpgrp` takes plain numbers.
    check(unsafe { libc::tcsetpgrp(fd, group) }).map(|_| ())
}

/// Returns the foreground process group of the terminal `fd`.
pub(crate) fn tcgetpgrp(fd: RawFd) -> io::Result<Pid> {
    // SAFETY: `tcgetpgrp` takes a plain number.
    check(unsafe { libc::tcgetpgrp(fd) })
}

/// Returns the effective group number of the process.
pub(crate) fn effective_gid() -> u32 {
    // SAFETY: `getegid` has no preconditions and cannot fail.
    unsafe { libc::getegid() }
}

/// Returns whether `fd` is a terminal.
pub(crate) fn isatty(fd: RawFd) -> bool {
    // SAFETY: `isatty` takes a plain number.
    unsafe { libc::isatty(fd) == 1 }
}

/// Returns the number of rows and of columns of the terminal on `fd`.
pub(crate) fn window_size(fd: RawFd) -> Option<(u16, u16)> {
    // SAFETY: `winsize` is a plain structure of integers, for which all zero
    // bytes are a valid value.
    let mut size: libc::winsize = unsafe { std::mem::zeroed() };
    // SAFETY: the request `TIOCGWINSZ` writes one `winsize` at the address,
    // and `size` lives for the whole call.
    let result = unsafe { libc::ioctl(fd, libc::TIOCGWINSZ, &raw mut size) };
    (result == 0 && size.ws_row > 0 && size.ws_col > 0).then_some((size.ws_row, size.ws_col))
}

/// Records the received signal in the table of pending signals.
extern "C" fn record_signal(signal: libc::c_int) {
    if let Ok(index) = usize::try_from(signal)
        && let Some(slot) = PENDING.get(index)
    {
        slot.store(true, Ordering::SeqCst);
    }
}

/// Sets the handling of `signal`.
pub(crate) fn set_signal(signal: i32, disposition: Disposition) -> io::Result<()> {
    if matches!(disposition, Disposition::Catch) {
        // The handler is set without `SA_RESTART`, so that a signal with a trap
        // ends a blocking `waitpid` and `wait` can return at once.
        // SAFETY: the structure is zeroed, which is a valid empty `sigaction`;
        // the handler only stores to an atomic, which is allowed in a handler.
        let mut action: libc::sigaction = unsafe { std::mem::zeroed() };
        action.sa_sigaction = record_signal as extern "C" fn(libc::c_int) as libc::sighandler_t;
        action.sa_flags = 0;
        // SAFETY: `action.sa_mask` is a valid signal set for the whole call.
        unsafe { libc::sigemptyset(&mut action.sa_mask) };
        // SAFETY: `action` is a valid structure; the old action is not wanted.
        let result = unsafe { libc::sigaction(signal, &action, std::ptr::null_mut()) };
        return check(result).map(|_| ());
    }
    let handler = match disposition {
        Disposition::Default => libc::SIG_DFL,
        Disposition::Ignore => libc::SIG_IGN,
        Disposition::Catch => record_signal as extern "C" fn(libc::c_int) as libc::sighandler_t,
    };
    // SAFETY: `handler` is `SIG_DFL`, `SIG_IGN` or a function that only stores
    // to an atomic, which is allowed in a signal handler.
    let previous = unsafe { libc::signal(signal, handler) };
    if previous == libc::SIG_ERR {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

/// Returns the signals that arrived since the last call, in order of number.
pub(crate) fn take_pending() -> Vec<i32> {
    let mut signals = Vec::new();
    for (index, slot) in PENDING.iter().enumerate() {
        if slot.swap(false, Ordering::SeqCst)
            && let Ok(number) = i32::try_from(index)
        {
            signals.push(number);
        }
    }
    signals
}

/// Returns whether any signal is pending.
pub(crate) fn has_pending() -> bool {
    PENDING.iter().any(|slot| slot.load(Ordering::SeqCst))
}

/// Looks up a signal number by name with or without the prefix `SIG`, or by
/// number.
pub(crate) fn signal_number(name: &str) -> Option<i32> {
    if let Ok(number) = name.parse::<i32>() {
        return (0..i32::try_from(SIGNAL_SLOTS).unwrap_or(0))
            .contains(&number)
            .then_some(number);
    }
    let upper = name.to_ascii_uppercase();
    let short = upper.strip_prefix("SIG").unwrap_or(&upper);
    SIGNALS
        .iter()
        .find(|(candidate, _)| *candidate == short)
        .map(|(_, number)| *number)
}

/// Returns the name of a signal without the prefix `SIG`.
pub(crate) fn signal_name(number: i32) -> Option<&'static str> {
    SIGNALS
        .iter()
        .find(|(_, candidate)| *candidate == number)
        .map(|(name, _)| *name)
}

/// Returns the user and the system time in seconds that the finished children
/// of the process used.
pub(crate) fn children_times() -> (f64, f64) {
    // SAFETY: `rusage` is a plain structure of integers, for which all zero
    // bytes are a valid value.
    let mut usage: libc::rusage = unsafe { std::mem::zeroed() };
    // SAFETY: `usage` is a valid structure for the whole call.
    let result = unsafe { libc::getrusage(libc::RUSAGE_CHILDREN, &mut usage) };
    if result != 0 {
        return (0.0, 0.0);
    }
    let seconds = |time: libc::timeval| time.tv_sec as f64 + time.tv_usec as f64 / 1_000_000.0;
    (seconds(usage.ru_utime), seconds(usage.ru_stime))
}

/// Returns the user and the system time in seconds that the process itself used.
pub(crate) fn self_times() -> (f64, f64) {
    // SAFETY: `rusage` is a plain structure of integers, for which all zero
    // bytes are a valid value.
    let mut usage: libc::rusage = unsafe { std::mem::zeroed() };
    // SAFETY: `usage` is a valid structure for the whole call.
    let result = unsafe { libc::getrusage(libc::RUSAGE_SELF, &mut usage) };
    if result != 0 {
        return (0.0, 0.0);
    }
    let seconds = |time: libc::timeval| time.tv_sec as f64 + time.tv_usec as f64 / 1_000_000.0;
    (seconds(usage.ru_utime), seconds(usage.ru_stime))
}

/// Waits until `fd` can be read or the time ends. A negative `milliseconds`
/// waits without limit. Returns whether the descriptor is readable or at the
/// end of the file.
pub(crate) fn wait_readable(fd: RawFd, milliseconds: i32) -> bool {
    let mut poll = libc::pollfd {
        fd,
        events: libc::POLLIN,
        revents: 0,
    };
    loop {
        // SAFETY: `poll` is a valid structure and the count is 1.
        let result = unsafe { libc::poll(&mut poll, 1, milliseconds) };
        if result > 0 {
            return true;
        }
        if result == 0 {
            return false;
        }
        if io::Error::last_os_error().kind() != io::ErrorKind::Interrupted {
            return false;
        }
    }
}

/// Raises the soft limit of the stack size to `bytes` when it is lower and the
/// hard limit allows it, so that deep recursion of functions does not
/// overflow the stack.
pub(crate) fn raise_stack_limit(bytes: u64) {
    let mut raw = libc::rlimit {
        rlim_cur: 0,
        rlim_max: 0,
    };
    // SAFETY: `raw` is a valid `rlimit` structure for the whole call.
    if unsafe { libc::getrlimit(libc::RLIMIT_STACK, &mut raw) } != 0 {
        return;
    }
    let wanted = bytes as libc::rlim_t;
    if raw.rlim_cur != libc::RLIM_INFINITY && raw.rlim_cur < wanted {
        raw.rlim_cur = if raw.rlim_max == libc::RLIM_INFINITY || raw.rlim_max >= wanted {
            wanted
        } else {
            raw.rlim_max
        };
        // SAFETY: `raw` is a valid `rlimit` structure for the whole call.
        let _ = unsafe { libc::setrlimit(libc::RLIMIT_STACK, &raw) };
    }
}

/// Returns whether the current user may access `path` with `mode`: a
/// combination of `4` (read), `2` (write) and `1` (execute); `0` tests that
/// the path exists.
pub(crate) fn access(path: &str, mode: i32) -> bool {
    let Ok(c_path) = std::ffi::CString::new(path) else {
        return false;
    };
    // SAFETY: `c_path` is a valid NUL-terminated string for the whole call.
    unsafe { libc::access(c_path.as_ptr(), mode) == 0 }
}

/// Sets the file mode creation mask and returns the previous one.
#[allow(
    clippy::useless_conversion,
    reason = "`mode_t` is `u32` on Linux and `u16` on macOS"
)]
/// Sets the file creation mask and returns the previous one.
pub(crate) fn umask(mask: u32) -> u32 {
    // SAFETY: `umask` takes a plain number and cannot fail.
    u32::from(unsafe { libc::umask(mask as libc::mode_t) })
}

/// Returns the file mode creation mask.
pub(crate) fn current_umask() -> u32 {
    let mask = umask(0o077);
    umask(mask);
    mask
}

/// A resource limit of the process.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Limit {
    /// The soft limit; `None` when unlimited.
    pub(crate) soft: Option<u64>,
    /// The hard limit; `None` when unlimited.
    pub(crate) hard: Option<u64>,
}

/// Converts the limit of the system to the optional value.
fn limit_value(value: libc::rlim_t) -> Option<u64> {
    if value == libc::RLIM_INFINITY {
        None
    } else {
        Some(value)
    }
}

/// Converts the optional value to the limit of the system.
fn raw_limit(value: Option<u64>) -> libc::rlim_t {
    value.map_or(libc::RLIM_INFINITY, |v| v as libc::rlim_t)
}

macro_rules! resource_table {
    ($($letter:literal => $resource:expr, $scale:expr, $label:literal;)*) => {
        /// Returns the scale and the description of the option of `ulimit`.
        pub(crate) fn limit_info(letter: char) -> Option<(u64, &'static str)> {
            match letter {
                $($letter => Some(($scale, $label)),)*
                _ => None,
            }
        }

        /// Reads the limit that `ulimit -LETTER` names.
        pub(crate) fn get_limit(letter: char) -> Option<io::Result<Limit>> {
            match letter {
                $($letter => Some(read_limit($resource)),)*
                _ => None,
            }
        }

        /// Sets the limit that `ulimit -LETTER` names.
        pub(crate) fn set_limit(letter: char, limit: Limit) -> Option<io::Result<()>> {
            match letter {
                $($letter => Some(write_limit($resource, limit)),)*
                _ => None,
            }
        }

        /// Returns the options of `ulimit` in the order of `ulimit -a`.
        pub(crate) const LIMIT_LETTERS: &[char] = &[$($letter),*];
    };
}

/// The type that `getrlimit` takes for the resource, which differs between systems.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
type RawResource = libc::__rlimit_resource_t;
/// The type that `getrlimit` takes for the resource, which differs between systems.
#[cfg(not(all(target_os = "linux", target_env = "gnu")))]
type RawResource = libc::c_int;

/// Reads the limit of the resource.
fn read_limit(resource: RawResource) -> io::Result<Limit> {
    let mut raw = libc::rlimit {
        rlim_cur: 0,
        rlim_max: 0,
    };
    // SAFETY: `raw` is a valid `rlimit` structure for the whole call.
    check(unsafe { libc::getrlimit(resource, &mut raw) })?;
    Ok(Limit {
        soft: limit_value(raw.rlim_cur),
        hard: limit_value(raw.rlim_max),
    })
}

/// Writes the limit of the resource.
fn write_limit(resource: RawResource, limit: Limit) -> io::Result<()> {
    let raw = libc::rlimit {
        rlim_cur: raw_limit(limit.soft),
        rlim_max: raw_limit(limit.hard),
    };
    // SAFETY: `raw` is a valid `rlimit` structure for the whole call.
    check(unsafe { libc::setrlimit(resource, &raw) }).map(|_| ())
}

#[cfg(target_os = "linux")]
resource_table! {
    'R' => libc::RLIMIT_RTTIME, 1, "real-time non-blocking time (microseconds, -R)";
    'c' => libc::RLIMIT_CORE, 512, "core file size (blocks, -c)";
    'd' => libc::RLIMIT_DATA, 1024, "data seg size (kbytes, -d)";
    'e' => libc::RLIMIT_NICE, 1, "scheduling priority (-e)";
    'f' => libc::RLIMIT_FSIZE, 512, "file size (blocks, -f)";
    'i' => libc::RLIMIT_SIGPENDING, 1, "pending signals (-i)";
    'l' => libc::RLIMIT_MEMLOCK, 1024, "max locked memory (kbytes, -l)";
    'm' => libc::RLIMIT_RSS, 1024, "max memory size (kbytes, -m)";
    'n' => libc::RLIMIT_NOFILE, 1, "open files (-n)";
    'q' => libc::RLIMIT_MSGQUEUE, 1, "POSIX message queues (bytes, -q)";
    'r' => libc::RLIMIT_RTPRIO, 1, "real-time priority (-r)";
    's' => libc::RLIMIT_STACK, 1024, "stack size (kbytes, -s)";
    't' => libc::RLIMIT_CPU, 1, "cpu time (seconds, -t)";
    'u' => libc::RLIMIT_NPROC, 1, "max user processes (-u)";
    'v' => libc::RLIMIT_AS, 1024, "virtual memory (kbytes, -v)";
    'x' => libc::RLIMIT_LOCKS, 1, "file locks (-x)";
}

#[cfg(not(target_os = "linux"))]
resource_table! {
    'c' => libc::RLIMIT_CORE, 512, "core file size (blocks, -c)";
    'd' => libc::RLIMIT_DATA, 1024, "data seg size (kbytes, -d)";
    'f' => libc::RLIMIT_FSIZE, 512, "file size (blocks, -f)";
    'n' => libc::RLIMIT_NOFILE, 1, "open files (-n)";
    's' => libc::RLIMIT_STACK, 1024, "stack size (kbytes, -s)";
    't' => libc::RLIMIT_CPU, 1, "cpu time (seconds, -t)";
    'v' => libc::RLIMIT_AS, 1024, "virtual memory (kbytes, -v)";
}

#[cfg(test)]
mod tests {
    use super::{ChildState, signal_name, signal_number, status_of};

    /// Covers the case: maps signal names and numbers.
    #[test]
    fn maps_signal_names_and_numbers() {
        assert_eq!(signal_number("INT"), Some(libc::SIGINT));
        assert_eq!(signal_number("sigterm"), Some(libc::SIGTERM));
        assert_eq!(signal_number("9"), Some(9));
        assert_eq!(signal_number("NOPE"), None);
        assert_eq!(signal_number("999"), None);
        assert_eq!(signal_name(libc::SIGHUP), Some("HUP"));
    }

    /// Covers the case: maps child states to statuses.
    #[test]
    fn maps_child_states_to_statuses() {
        assert_eq!(status_of(ChildState::Exited(3)), 3);
        assert_eq!(status_of(ChildState::Signaled(9)), 137);
        assert_eq!(status_of(ChildState::Stopped(19)), 147);
        assert_eq!(status_of(ChildState::Continued), 0);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
