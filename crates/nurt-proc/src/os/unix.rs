// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-proc::os::unix
// Responsibility:   Process trees of Unix systems: a new session and process group per run.
// Dependencies:     libc, nurt_contracts
// Author:           Danaco Official
// Version:          0.1.12, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Process trees of Unix systems: a new session and process group per run.
//!
//! The main process becomes the leader of a new session before `exec`, so
//! it has no controlling terminal and every process it starts belongs to
//! the process group with its identifier. The leader is observed with
//! `waitid(WNOWAIT)` and collected only after the rest of the group was
//! ended, so the group identifier cannot be reused while signals are sent
//! to it.

use std::fs::{File, OpenOptions};
use std::io::{self, PipeReader};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use libc::{c_int, rlim_t};
use nurt_contracts::error::Result;
use nurt_contracts::record::{LimitHit, Signal};

use super::{Exit, Finished, Streams, ceil_seconds, io_error, spawn_error, unsupported_signal};
use crate::iface::{
    DescriptorAccess, ExtraDescriptor, IoPriority, Priority, ProcessLimits, ResourceUsage,
    SpawnRequest, StdinSource, TerminalUse,
};
use crate::signals::SignalSpec;
use crate::terminal::unix::{Pty, UserTerminal};
use crate::terminal::{CAPTURE_TERM, DEFAULT_TERM, TerminalSize};

#[cfg(target_os = "linux")]
use super::linux::Membership;
#[cfg(target_os = "macos")]
use super::macos::Membership;

/// Niceness of [`Priority::Low`].
const LOW_NICENESS: c_int = 10;
/// Niceness of [`Priority::High`]; applied only with the privilege.
const HIGH_NICENESS: c_int = -5;
/// Highest niceness accepted by [`Priority::Nice`].
const MAX_NICENESS: i8 = 19;
/// Lowest niceness accepted by [`Priority::Nice`].
const MIN_NICENESS: i8 = -20;
/// Signals 1 to 31 have dispositions that survive `exec` when ignored.
const STANDARD_SIGNALS: c_int = 32;
/// First descriptor that is not standard input, output or error.
const FIRST_EXTRA_DESCRIPTOR: c_int = 3;
/// Upper bound of the descriptor scan when `close_range` is not available.
const DESCRIPTOR_SCAN_LIMIT: c_int = 65_536;
/// The address space limit is this multiple of the memory limit. Programs
/// reserve more address space than they use; the measured resident memory
/// of the tree is the limit, the address space limit only bounds a sudden
/// allocation between two measurements.
const ADDRESS_SPACE_FACTOR: u64 = 4;

/// Bytes in one kibibyte.
const KIBIBYTE: u64 = 1024;
/// Time between two looks at a main process that has exited but that `waitid`
/// does not report yet: the kernel event of macOS arrives a moment before the
/// process can be waited for.
#[cfg(target_os = "macos")]
const EXIT_REPORT_POLL: Duration = Duration::from_millis(1);

#[cfg(all(target_os = "linux", target_env = "gnu"))]
type Resource = libc::__rlimit_resource_t;
#[cfg(not(all(target_os = "linux", target_env = "gnu")))]
type Resource = c_int;

/// Signals with names common to all systems.
const SIGNALS: [(Signal, c_int); 11] = [
    (Signal::Terminate, libc::SIGTERM),
    (Signal::Kill, libc::SIGKILL),
    (Signal::Interrupt, libc::SIGINT),
    (Signal::Hangup, libc::SIGHUP),
    (Signal::Quit, libc::SIGQUIT),
    (Signal::Abort, libc::SIGABRT),
    (Signal::Segv, libc::SIGSEGV),
    (Signal::Bus, libc::SIGBUS),
    (Signal::Fpe, libc::SIGFPE),
    (Signal::Ill, libc::SIGILL),
    (Signal::Pipe, libc::SIGPIPE),
];

/// Name of a signal number; [`Signal::Other`] for signals without a common
/// name.
pub(crate) fn signal_name(number: c_int) -> Signal {
    SIGNALS
        .iter()
        .find(|(_, value)| *value == number)
        .map_or(Signal::Other, |(signal, _)| *signal)
}

/// Number of a named signal.
pub(super) fn signal_number(signal: Signal) -> Result<c_int> {
    SIGNALS
        .iter()
        .find(|(name, _)| *name == signal)
        .map(|(_, number)| *number)
        .ok_or_else(|| unsupported_signal(signal))
}

/// Settings applied in the child between `fork` and `exec`. Holds only
/// plain values, so applying it does not allocate.
#[derive(Debug, Clone, Copy)]
struct ChildSetup {
    niceness: Option<c_int>,
    cpu_seconds: Option<(rlim_t, rlim_t)>,
    address_space: Option<rlim_t>,
    cgroup_procs: Option<RawFd>,
    umask: Option<libc::mode_t>,
    open_files: Option<rlim_t>,
    processes: Option<rlim_t>,
    file_size: Option<rlim_t>,
    stack: Option<rlim_t>,
    no_core_dump: bool,
    io_priority: Option<IoPriority>,
    /// The standard input is a pseudoterminal that becomes the controlling
    /// terminal of the new session.
    controlling_terminal: bool,
}

impl ChildSetup {
    /// Creates the launch settings from the limits and the membership.
    fn new(limits: &ProcessLimits, membership: &Membership, controlling_terminal: bool) -> Self {
        let niceness = niceness_of(limits.priority);
        let rlimits = &limits.rlimits;
        let cpu_seconds = limits.max_cpu.map(|limit| {
            let soft = ceil_seconds(limit).max(1);
            let hard = soft.saturating_add(ceil_seconds(limits.kill_grace).max(1));
            (to_rlim(soft), to_rlim(hard))
        });
        // macOS rejects `RLIMIT_AS` with `EINVAL`, so the bound exists only on
        // Linux; elsewhere the supervisor measures the resident memory.
        let address_space = match (limits.max_memory, membership.enforces_memory()) {
            (Some(bytes), false) if cfg!(target_os = "linux") => {
                Some(to_rlim(bytes.saturating_mul(ADDRESS_SPACE_FACTOR)))
            }
            _ => None,
        };
        Self {
            niceness,
            cpu_seconds,
            address_space,
            cgroup_procs: membership.join_descriptor(),
            umask: rlimits
                .umask
                .map(|mask| libc::mode_t::try_from(mask & 0o777).unwrap_or(0)),
            open_files: rlimits.max_open_files.map(to_rlim),
            processes: rlimits.max_processes.map(to_rlim),
            file_size: rlimits.max_file_size.map(to_rlim),
            stack: rlimits.max_stack.map(to_rlim),
            no_core_dump: rlimits.no_core_dump,
            io_priority: rlimits.io_priority,
            controlling_terminal,
        }
    }

    /// Runs in the child after `fork`. Only async-signal-safe calls.
    fn apply(self) -> io::Result<()> {
        // SAFETY: `setsid` takes no arguments and only changes the session of
        // the calling process.
        if unsafe { libc::setsid() } == -1 {
            return Err(io::Error::last_os_error());
        }
        if self.controlling_terminal {
            // SAFETY: `TIOCSCTTY` on the standard input, which the start of
            // the program made the slave side of a pseudoterminal; the call
            // reads no memory and the session has no controlling terminal yet.
            if unsafe { libc::ioctl(libc::STDIN_FILENO, libc::TIOCSCTTY as _, 0) } == -1 {
                return Err(io::Error::last_os_error());
            }
        }
        reset_signals();
        if let Some(descriptor) = self.cgroup_procs {
            let request = b"0";
            // SAFETY: the descriptor is open in the child (inherited through
            // `fork`) and the buffer outlives the call.
            let written =
                unsafe { libc::write(descriptor, request.as_ptr().cast(), request.len()) };
            if written < 0 {
                return Err(io::Error::last_os_error());
            }
        }
        self.apply_limits()?;
        mark_descriptors_close_on_exec();
        Ok(())
    }

    /// Setup of a process that is replaced by a program: the priority, the
    /// limits and the file mode creation mask of `limits`, and no new session,
    /// signal disposition or process group.
    fn for_replacement(limits: &ProcessLimits) -> Self {
        let rlimits = &limits.rlimits;
        Self {
            niceness: niceness_of(limits.priority),
            cpu_seconds: limits.max_cpu.map(|limit| {
                let seconds = to_rlim(ceil_seconds(limit).max(1));
                (seconds, seconds)
            }),
            // macOS rejects `RLIMIT_AS` with `EINVAL`.
            address_space: limits
                .max_memory
                .filter(|_| cfg!(target_os = "linux"))
                .map(to_rlim),
            cgroup_procs: None,
            umask: rlimits
                .umask
                .map(|mask| libc::mode_t::try_from(mask & 0o777).unwrap_or(0)),
            open_files: rlimits.max_open_files.map(to_rlim),
            processes: rlimits.max_processes.map(to_rlim),
            file_size: rlimits.max_file_size.map(to_rlim),
            stack: rlimits.max_stack.map(to_rlim),
            no_core_dump: rlimits.no_core_dump,
            io_priority: rlimits.io_priority,
            controlling_terminal: false,
        }
    }

    /// Applies the priority, the limits and the mask. Only async-signal-safe
    /// calls.
    fn apply_limits(self) -> io::Result<()> {
        if let Some(niceness) = self.niceness {
            // SAFETY: plain system call on the calling process. Without the
            // privilege for a negative value the call fails and the program
            // keeps the inherited priority.
            unsafe { libc::setpriority(libc::PRIO_PROCESS, 0, niceness) };
        }
        if let Some((soft, hard)) = self.cpu_seconds {
            lower_limit(libc::RLIMIT_CPU, soft, hard)?;
        }
        if let Some(bytes) = self.address_space {
            lower_limit(libc::RLIMIT_AS, bytes, bytes)?;
        }
        for (resource, value) in [
            (libc::RLIMIT_NOFILE, self.open_files),
            (libc::RLIMIT_NPROC, self.processes),
            (libc::RLIMIT_FSIZE, self.file_size),
            (libc::RLIMIT_STACK, self.stack),
        ] {
            if let Some(value) = value {
                lower_limit(resource, value, value)?;
            }
        }
        if self.no_core_dump {
            lower_limit(libc::RLIMIT_CORE, 0, 0)?;
        }
        if let Some(priority) = self.io_priority {
            // A refused call keeps the inherited priority.
            set_io_priority(IoTarget::Process, 0, priority).ok();
        }
        if let Some(mask) = self.umask {
            // SAFETY: `umask` takes a mode and only changes the mask of the
            // calling process.
            unsafe { libc::umask(mask) };
        }
        Ok(())
    }
}

/// Replaces the calling process by `program`: the file mode
/// creation mask, priority and limits of `limits` apply, the working directory
/// is `cwd` and the environment is exactly `env`. Returns only when the
/// replacement failed.
pub(crate) fn replace_process(
    program: &std::path::Path,
    args: &[std::ffi::OsString],
    cwd: &std::path::Path,
    env: &[(std::ffi::OsString, std::ffi::OsString)],
    limits: &ProcessLimits,
) -> nurt_contracts::error::Error {
    let setup = ChildSetup::for_replacement(limits);
    let mut command = Command::new(program);
    command.args(args).current_dir(cwd).env_clear().envs(
        env.iter()
            .map(|(name, value)| (name.as_os_str(), value.as_os_str())),
    );
    // SAFETY: `ChildSetup::apply_limits` makes only async-signal-safe calls
    // and does not allocate.
    unsafe {
        command.pre_exec(move || setup.apply_limits());
    }
    spawn_error(program, &command.exec())
}

/// Target of the input and output priority call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum IoTarget {
    /// One process; 0 is the calling process.
    Process,
    /// Every process of a process group.
    Group,
}

/// Sets the input and output priority of `target` with identifier `id`. Only
/// Linux has the call; elsewhere the request was refused before the start.
/// A refused call keeps the inherited priority, as a refused niceness does.
///
/// # Errors
///
/// The error of the system call.
#[cfg(target_os = "linux")]
pub(crate) fn set_io_priority(
    target: IoTarget,
    id: libc::pid_t,
    priority: IoPriority,
) -> io::Result<()> {
    const WHO_PROCESS: libc::c_long = 1;
    const WHO_GROUP: libc::c_long = 2;
    const CLASS_SHIFT: libc::c_long = 13;
    const BEST_EFFORT: libc::c_long = 2;
    const IDLE: libc::c_long = 3;
    let value = match priority {
        IoPriority::Idle => IDLE << CLASS_SHIFT,
        IoPriority::Low => (BEST_EFFORT << CLASS_SHIFT) | 7,
        IoPriority::Normal => (BEST_EFFORT << CLASS_SHIFT) | 4,
        IoPriority::High => BEST_EFFORT << CLASS_SHIFT,
    };
    let who = match target {
        IoTarget::Process => WHO_PROCESS,
        IoTarget::Group => WHO_GROUP,
    };
    // SAFETY: `ioprio_set` takes plain integers and only changes the priority
    // of the addressed processes.
    let status = unsafe { libc::syscall(libc::SYS_ioprio_set, who, libc::c_long::from(id), value) };
    if status == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

/// Systems other than Linux have no input and output priority of a process.
#[cfg(not(target_os = "linux"))]
pub(crate) fn set_io_priority(
    _target: IoTarget,
    _id: libc::pid_t,
    _priority: IoPriority,
) -> io::Result<()> {
    Err(io::Error::from(io::ErrorKind::Unsupported))
}

/// Niceness of a priority; `None` keeps the inherited one.
pub(crate) fn niceness_of(priority: Priority) -> Option<c_int> {
    match priority {
        Priority::Low => Some(LOW_NICENESS),
        Priority::Normal => None,
        Priority::High => Some(HIGH_NICENESS),
        Priority::Nice(value) => Some(c_int::from(value.clamp(MIN_NICENESS, MAX_NICENESS))),
    }
}

/// Converts the limit to the resource limit type.
fn to_rlim(value: u64) -> rlim_t {
    rlim_t::try_from(value).unwrap_or(libc::RLIM_INFINITY)
}

/// Restores the default disposition of the standard signals and an empty
/// signal mask; ignored signals and the mask would otherwise survive `exec`.
fn reset_signals() {
    for number in 1..STANDARD_SIGNALS {
        if number == libc::SIGKILL || number == libc::SIGSTOP {
            continue;
        }
        // SAFETY: `SIG_DFL` is a valid disposition for every catchable
        // signal; invalid numbers make the call fail without effect.
        unsafe { libc::signal(number, libc::SIG_DFL) };
    }
    let mut empty = std::mem::MaybeUninit::<libc::sigset_t>::uninit();
    // SAFETY: `sigemptyset` initializes the set before `sigprocmask` reads it.
    unsafe {
        libc::sigemptyset(empty.as_mut_ptr());
        libc::sigprocmask(libc::SIG_SETMASK, empty.as_ptr(), std::ptr::null_mut());
    }
}

/// Lowers a resource limit; never raises the inherited hard limit.
fn lower_limit(resource: Resource, soft: rlim_t, hard: rlim_t) -> io::Result<()> {
    let mut current = libc::rlimit {
        rlim_cur: 0,
        rlim_max: 0,
    };
    // SAFETY: `current` is a valid, writable `rlimit`.
    if unsafe { libc::getrlimit(resource, &raw mut current) } != 0 {
        return Err(io::Error::last_os_error());
    }
    let hard = hard.min(current.rlim_max);
    let requested = libc::rlimit {
        rlim_cur: soft.min(hard),
        rlim_max: hard,
    };
    // SAFETY: `requested` is a valid `rlimit` that lives for the call.
    if unsafe { libc::setrlimit(resource, &raw const requested) } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// Keeps descriptors other than 0, 1 and 2 from reaching the program. The
/// descriptors are marked close-on-exec instead of closed, so the pipe that
/// reports a failed `exec` to the parent keeps working.
fn mark_descriptors_close_on_exec() {
    #[cfg(target_os = "linux")]
    {
        // SAFETY: `close_range` with `CLOSE_RANGE_CLOEXEC` only changes
        // descriptor flags of the calling process.
        let marked = unsafe {
            libc::syscall(
                libc::SYS_close_range,
                FIRST_EXTRA_DESCRIPTOR.cast_unsigned(),
                c_int::MAX.cast_unsigned(),
                libc::CLOSE_RANGE_CLOEXEC,
            )
        };
        if marked == 0 {
            return;
        }
    }
    // SAFETY: `sysconf` has no preconditions.
    let open_max = unsafe { libc::sysconf(libc::_SC_OPEN_MAX) };
    let last = c_int::try_from(open_max)
        .unwrap_or(DESCRIPTOR_SCAN_LIMIT)
        .clamp(FIRST_EXTRA_DESCRIPTOR, DESCRIPTOR_SCAN_LIMIT);
    for descriptor in FIRST_EXTRA_DESCRIPTOR..last {
        // SAFETY: `fcntl` with `F_GETFD` and `F_SETFD` only reads and sets
        // descriptor flags; closed descriptors make the call fail.
        unsafe {
            let flags = libc::fcntl(descriptor, libc::F_GETFD);
            if flags >= 0 && flags & libc::FD_CLOEXEC == 0 {
                libc::fcntl(descriptor, libc::F_SETFD, flags | libc::FD_CLOEXEC);
            }
        }
    }
}

/// A file of a descriptor above 2, held by this process until the program
/// started.
struct Placed {
    /// Number of the descriptor in the program.
    target: c_int,
    /// Descriptor of the open file in this process: the number `target`, when
    /// this process could take it, otherwise a number above every `target`.
    source: OwnedFd,
}

/// Opens the files of `list` and holds each at its own number, or above all
/// numbers of the list.
///
/// A source that is above every target cannot be overwritten by a copy to
/// another target, whatever the order of the copies.
fn place_descriptors(list: &[ExtraDescriptor], program: &Path) -> Result<Vec<Placed>> {
    let highest = list.iter().map(|descriptor| descriptor.number).max();
    let above = highest
        .and_then(|number| c_int::try_from(number).ok())
        .map_or(FIRST_EXTRA_DESCRIPTOR, |number| number.saturating_add(1));
    let mut placed = Vec::with_capacity(list.len());
    for descriptor in list {
        let failed = |error: &io::Error| {
            spawn_error(
                program,
                &io::Error::new(
                    error.kind(),
                    format!(
                        "descriptor {} cannot be opened on {}: {error}",
                        descriptor.number,
                        descriptor.path.display()
                    ),
                ),
            )
        };
        let target = c_int::try_from(descriptor.number).map_err(|_| {
            failed(&io::Error::new(
                io::ErrorKind::InvalidInput,
                "the number is too large",
            ))
        })?;
        let file = open_descriptor_file(descriptor).map_err(|error| failed(&error))?;
        let mut source =
            duplicate_from(file.as_raw_fd(), target).map_err(|error| failed(&error))?;
        if source.as_raw_fd() != target {
            source = duplicate_from(file.as_raw_fd(), above).map_err(|error| failed(&error))?;
        }
        placed.push(Placed { target, source });
    }
    Ok(placed)
}

/// Opens the file of the extra descriptor.
fn open_descriptor_file(descriptor: &ExtraDescriptor) -> io::Result<File> {
    let mut options = OpenOptions::new();
    match descriptor.access {
        DescriptorAccess::Read => options.read(true),
        DescriptorAccess::Write => options.write(true).create(true).truncate(true),
        DescriptorAccess::Append => options.append(true).create(true),
        DescriptorAccess::ReadWrite => options.read(true).write(true).create(true),
    };
    options.open(&descriptor.path)
}

/// Copy of `descriptor` at the lowest free number that is not below
/// `minimum`, close-on-exec.
fn duplicate_from(descriptor: RawFd, minimum: c_int) -> io::Result<OwnedFd> {
    // SAFETY: `fcntl` with `F_DUPFD_CLOEXEC` only creates a new descriptor for
    // the open file of `descriptor`.
    let copy = unsafe { libc::fcntl(descriptor, libc::F_DUPFD_CLOEXEC, minimum) };
    if copy < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: `copy` is a new descriptor that nothing else owns.
    Ok(unsafe { OwnedFd::from_raw_fd(copy) })
}

/// Gives the program its descriptors above 2. Runs in the child after
/// `fork`; only async-signal-safe calls and no allocation.
fn install_descriptors(moves: &[(c_int, RawFd)]) -> io::Result<()> {
    for &(target, source) in moves {
        let done = if source == target {
            // The file is already at its number; only the close-on-exec flag
            // is removed, so that it survives `exec`.
            // SAFETY: `fcntl` on an open descriptor of this process.
            unsafe {
                let flags = libc::fcntl(target, libc::F_GETFD);
                if flags < 0 {
                    flags
                } else {
                    libc::fcntl(target, libc::F_SETFD, flags & !libc::FD_CLOEXEC)
                }
            }
        } else {
            // SAFETY: `dup2` copies one open descriptor to a number; the copy
            // has no close-on-exec flag.
            unsafe { libc::dup2(source, target) }
        };
        if done < 0 {
            return Err(io::Error::last_os_error());
        }
    }
    Ok(())
}

/// Started program in its own session and process group.
pub(crate) struct Tree {
    pid: libc::pid_t,
    cpu_limit: Option<Duration>,
    membership: Membership,
    /// The leader was collected or its collection failed: the group
    /// identifier may name an unrelated group and is never signalled again.
    collected: AtomicBool,
    /// Largest resident size of this process when it started the program,
    /// which the program inherits in `ru_maxrss`.
    inherited_rss: u64,
}

impl Tree {
    /// Starts the program of `request` in a new session.
    pub(crate) fn spawn(request: &SpawnRequest) -> Result<(Self, Streams)> {
        if !request.cwd.is_dir() {
            return Err(spawn_error(
                &request.program,
                &io::Error::new(
                    io::ErrorKind::NotFound,
                    format!(
                        "the working directory of the program (`cwd`) {} does not exist; the console has no current directory",
                        request.cwd.display()
                    ),
                ),
            ));
        }
        let membership = Membership::prepare(&request.limits);
        let on_terminal = request.terminal != TerminalUse::None;
        let setup = ChildSetup::new(&request.limits, &membership, on_terminal);
        let mut command = Command::new(&request.program);
        command
            .args(&request.args)
            .current_dir(&request.cwd)
            .env_clear()
            .envs(request.env.iter().map(|(name, value)| (name, value)));
        let piped_stdin =
            !on_terminal && matches!(request.stdin, StdinSource::Bytes(_) | StdinSource::Feed(_));
        let wiring = if on_terminal {
            let pty = open_pty(request).map_err(|error| spawn_error(&request.program, &error))?;
            let (input, output, errors) = pty
                .slave_stdio()
                .map_err(|error| spawn_error(&request.program, &error))?;
            command.stdin(input).stdout(output).stderr(errors);
            if let Some(name) = terminal_type(request) {
                command.env("TERM", name);
            }
            Wiring::Terminal(pty)
        } else {
            command.stdin(stdin(&request.stdin, &request.program)?);
            let (stdout, stderr) = output_pipes(&mut command, request.merge_stderr)
                .map_err(|error| spawn_error(&request.program, &error))?;
            Wiring::Pipes(stdout, stderr)
        };
        // SAFETY: `ChildSetup::apply` makes only async-signal-safe calls and
        // does not allocate, as required between `fork` and `exec`.
        unsafe {
            command.pre_exec(move || setup.apply());
        }
        // The files of the descriptors above 2 are opened here, so that a file
        // that cannot be opened is an error of the start and not of the child.
        // Their numbers are taken in this process before the start, so that the
        // pipes of the start itself cannot take them.
        let placed = place_descriptors(&request.descriptors, &request.program)?;
        let moves: Vec<(c_int, RawFd)> = placed
            .iter()
            .map(|descriptor| (descriptor.target, descriptor.source.as_raw_fd()))
            .collect();
        if !moves.is_empty() {
            // SAFETY: `install_descriptors` makes only async-signal-safe calls
            // and does not allocate. It runs after `ChildSetup::apply`, which
            // marks every descriptor above 2 close-on-exec.
            unsafe {
                command.pre_exec(move || install_descriptors(&moves));
            }
        }
        let inherited_rss = own_max_rss();
        let mut child = command
            .spawn()
            .map_err(|error| spawn_error(&request.program, &error))?;
        drop(placed);
        // The command holds the write ends of the output pipes and the slave
        // side of the terminal; the program must be their only holder for the
        // end of output to be seen.
        drop(command);
        let stdin = if piped_stdin {
            child
                .stdin
                .take()
                .map(|pipe| Box::new(pipe) as Box<dyn io::Write + Send>)
        } else {
            None
        };
        let pid = libc::pid_t::try_from(child.id()).unwrap_or(libc::pid_t::MAX);
        let tree = Self {
            pid,
            cpu_limit: request.limits.max_cpu,
            membership,
            collected: AtomicBool::new(false),
            inherited_rss,
        };
        let streams = match wiring {
            Wiring::Terminal(mut pty) => {
                pty.close_slave();
                terminal_streams(pty, request.terminal)
                    .map_err(|error| spawn_error(&request.program, &error))?
            }
            Wiring::Pipes(stdout, stderr) => Streams {
                stdin,
                stdout: Box::new(stdout),
                stderr: stderr.map(|reader| Box::new(reader) as Box<dyn io::Read + Send>),
                device: None,
            },
        };
        Ok((tree, streams))
    }

    /// Whether the main process is stopped by a signal such as `SIGTSTP`
    /// (Ctrl-Z on a terminal) or `SIGSTOP`.
    ///
    /// On macOS the state of the process table is read first: there `waitid`
    /// with `WNOWAIT` did not report the stop of a program on a terminal on
    /// the CI runners, so the tests of job control never saw it.
    pub(crate) fn has_stopped(&self) -> bool {
        if self.collected.load(Ordering::Acquire) {
            return false;
        }
        #[cfg(target_os = "macos")]
        if stopped_in_process_table(self.pid) {
            return true;
        }
        let mut info = std::mem::MaybeUninit::<libc::siginfo_t>::zeroed();
        // SAFETY: `info` is a valid, writable `siginfo_t`; `WNOHANG` returns
        // at once and `WNOWAIT` leaves the state of the process unchanged.
        let status = unsafe {
            libc::waitid(
                libc::P_PID,
                self.pid.cast_unsigned(),
                info.as_mut_ptr(),
                libc::WSTOPPED | libc::WNOHANG | libc::WNOWAIT,
            )
        };
        if status != 0 {
            return false;
        }
        // SAFETY: `waitid` succeeded; the structure was zeroed first, so it
        // reads as no change when nothing was reported.
        let info = unsafe { info.assume_init() };
        #[cfg(target_os = "linux")]
        // SAFETY: `si_pid` is valid for every successful `waitid`.
        let reported = unsafe { info.si_pid() };
        #[cfg(not(target_os = "linux"))]
        let reported = info.si_pid;
        reported == self.pid && info.si_code == libc::CLD_STOPPED
    }

    /// Process identifier of the main process.
    pub(crate) fn pid(&self) -> u32 {
        self.pid.cast_unsigned()
    }

    /// Whether the group identifier is no longer signalled.
    #[cfg(test)]
    pub(crate) fn is_collected(&self) -> bool {
        self.collected.load(Ordering::Acquire)
    }

    /// Blocks until the main process ends, without collecting it.
    ///
    /// `waitid` with `WEXITED` and `WNOWAIT` blocks until the process ends and
    /// leaves it waitable for `finish`; on Linux it reports nothing else.
    #[cfg(not(target_os = "macos"))]
    pub(crate) fn wait_exit(&self) -> Result<()> {
        loop {
            let mut info = std::mem::MaybeUninit::<libc::siginfo_t>::zeroed();
            // SAFETY: `info` is a valid, writable `siginfo_t`; `WNOWAIT`
            // leaves the process waitable for `finish`.
            let status = unsafe {
                libc::waitid(
                    libc::P_PID,
                    self.pid.cast_unsigned(),
                    info.as_mut_ptr(),
                    libc::WEXITED | libc::WNOWAIT,
                )
            };
            if status == 0 {
                return Ok(());
            }
            let error = io::Error::last_os_error();
            if error.kind() != io::ErrorKind::Interrupted {
                return Err(io_error("wait for the program", &error));
            }
        }
    }

    /// Blocks until the main process ends, without collecting it.
    ///
    /// `waitid` of macOS cannot be the wait: it returns a report of a stop or a
    /// continue although only `WEXITED` is requested, the program then passed
    /// for ended while it was stopped, so its terminal was closed and the
    /// hangup ended it, and with `WNOWAIT` the report stays until the process
    /// changes again. The wait is a `kqueue` event for the exit of the process
    /// instead, which the kernel raises for nothing else. `waitid` only
    /// confirms the end afterwards.
    #[cfg(target_os = "macos")]
    pub(crate) fn wait_exit(&self) -> Result<()> {
        super::kqueue::wait_for_exit(self.pid)
            .map_err(|error| io_error("wait for the program", &error))?;
        self.confirm_exit()
    }

    /// Returns when `waitid` reports the main process as ended, without
    /// collecting it. The kernel event of the exit can come before the process
    /// is a zombie that `waitid` reports, and a stale report of a stop can come
    /// instead, so the look is repeated for the moment that gap lasts.
    #[cfg(target_os = "macos")]
    fn confirm_exit(&self) -> Result<()> {
        loop {
            let mut info = std::mem::MaybeUninit::<libc::siginfo_t>::zeroed();
            // SAFETY: `info` is a valid, writable `siginfo_t`; `WNOHANG`
            // returns at once and `WNOWAIT` leaves the process waitable for
            // `finish`.
            let status = unsafe {
                libc::waitid(
                    libc::P_PID,
                    self.pid.cast_unsigned(),
                    info.as_mut_ptr(),
                    libc::WEXITED | libc::WNOHANG | libc::WNOWAIT,
                )
            };
            if status == 0 {
                // SAFETY: `waitid` succeeded; the structure was zeroed first,
                // so it reads as no change when nothing was reported.
                let info = unsafe { info.assume_init() };
                let ended = info.si_pid == self.pid
                    && !matches!(info.si_code, libc::CLD_STOPPED | libc::CLD_CONTINUED);
                if ended {
                    return Ok(());
                }
                std::thread::sleep(EXIT_REPORT_POLL);
                continue;
            }
            let error = io::Error::last_os_error();
            if error.kind() != io::ErrorKind::Interrupted {
                return Err(io_error("wait for the program", &error));
            }
        }
    }

    /// Sends `signal` to every process of the group.
    pub(crate) fn signal(&self, signal: Signal) -> Result<()> {
        self.send(signal_number(signal)?)
    }

    /// Sends the signal `spec` to every process of the group; the number 0
    /// only checks that the group can be signalled.
    pub(crate) fn send_spec(&self, spec: SignalSpec) -> Result<()> {
        self.send(spec.number())
    }

    /// Changes the scheduling priority and the input and output priority of
    /// every process of the group.
    ///
    /// # Errors
    ///
    /// Fails with `E_PERMISSION` when the account may not give the priority
    /// (a lower niceness needs the privilege) and with `E_IO` otherwise.
    pub(crate) fn set_priority(
        &self,
        priority: Option<Priority>,
        io_priority: Option<IoPriority>,
    ) -> Result<()> {
        if self.collected.load(Ordering::Acquire) {
            return Ok(());
        }
        if let Some(niceness) = priority.map(|priority| niceness_of(priority).unwrap_or(0)) {
            // SAFETY: `setpriority` takes the group of this tree, which the
            // leader keeps until it is collected, and a niceness.
            let status =
                unsafe { libc::setpriority(libc::PRIO_PGRP, self.pid.cast_unsigned(), niceness) };
            if status != 0 {
                return Err(priority_error(&io::Error::last_os_error()));
            }
        }
        if let Some(io_priority) = io_priority {
            set_io_priority(IoTarget::Group, self.pid, io_priority)
                .map_err(|error| priority_error(&error))?;
        }
        Ok(())
    }

    /// Ends every process of the group at once.
    pub(crate) fn kill(&self) -> Result<()> {
        // After the leader is collected its identifier may name another
        // process, so no tree is walked from it.
        let root = (!self.collected.load(Ordering::Acquire)).then_some(self.pid);
        self.membership.kill(root);
        self.send(libc::SIGKILL)
    }

    /// Stops every process of the group.
    pub(crate) fn suspend(&self) -> Result<()> {
        self.send(libc::SIGSTOP)
    }

    /// Continues every process of the group.
    pub(crate) fn resume(&self) -> Result<()> {
        self.send(libc::SIGCONT)
    }

    /// Current processor time and resident memory of the group.
    pub(crate) fn sample(&self) -> Result<ResourceUsage> {
        self.membership.sample(self.pid)
    }

    /// A process of the group waited, at the last measurement, for a file
    /// lock or for the disk, so the group is not stalled.
    pub(crate) fn waiting(&self) -> bool {
        self.membership.waiting()
    }

    /// Limit enforced by the kernel since the start.
    pub(crate) fn limit_hit(&self) -> Option<LimitHit> {
        self.membership.limit_hit()
    }

    /// Ends the remaining members of the group, collects the main process
    /// and reports how it ended. Call once, after [`Tree::wait_exit`].
    pub(crate) fn finish(&self) -> Result<Finished> {
        // The leader is not collected yet, so the group identifier still
        // names this group and cannot reach an unrelated process. Members
        // that changed their credentials cannot be signalled; the leader is
        // collected regardless.
        self.membership.kill(Some(self.pid));
        self.send(libc::SIGKILL).ok();
        self.collected.store(true, Ordering::Release);
        let mut status: c_int = 0;
        let mut usage = std::mem::MaybeUninit::<libc::rusage>::zeroed();
        loop {
            // SAFETY: `status` and `usage` are valid, writable locations.
            let collected =
                unsafe { libc::wait4(self.pid, &raw mut status, 0, usage.as_mut_ptr()) };
            if collected == self.pid {
                break;
            }
            let error = io::Error::last_os_error();
            if error.kind() != io::ErrorKind::Interrupted {
                return Err(io_error("collect the program", &error));
            }
        }
        // SAFETY: `wait4` returned the process, so it filled `usage`.
        let usage = unsafe { usage.assume_init() };
        let exit = decode_status(status);
        let mut measured = ResourceUsage {
            cpu_time: timeval(usage.ru_utime).saturating_add(timeval(usage.ru_stime)),
            max_rss: measured_max_rss(max_rss_bytes(usage.ru_maxrss), self.inherited_rss),
        };
        if let Some(cpu_time) = self.membership.cpu_time() {
            measured.cpu_time = measured.cpu_time.max(cpu_time);
        }
        let limit_hit = self
            .membership
            .limit_hit()
            .or_else(|| self.cpu_limit_signal(exit, measured.cpu_time));
        self.membership.release();
        Ok(Finished {
            exit,
            usage: measured,
            limit_hit,
        })
    }

    /// The processor time limit of the main process ends it with `SIGXCPU`,
    /// or with `SIGKILL` at the hard limit when `SIGXCPU` is handled.
    fn cpu_limit_signal(&self, exit: Exit, cpu_time: Duration) -> Option<LimitHit> {
        let limit = self.cpu_limit?;
        match exit {
            Exit::Signal {
                number: Some(libc::SIGXCPU),
                ..
            } => Some(LimitHit::Cpu),
            Exit::Signal {
                number: Some(libc::SIGKILL),
                ..
            } if cpu_time >= limit => Some(LimitHit::Cpu),
            _ => None,
        }
    }

    /// Sends the signal to the process unless it was already collected.
    fn send(&self, number: c_int) -> Result<()> {
        if self.collected.load(Ordering::Acquire) {
            return Ok(());
        }
        // SAFETY: a negative identifier addresses the process group created
        // for this tree; the leader is not collected before `finish`.
        if unsafe { libc::kill(-self.pid, number) } == 0 {
            return Ok(());
        }
        let error = io::Error::last_os_error();
        if error.raw_os_error() == Some(libc::ESRCH) {
            return Ok(());
        }
        // macOS answers `EPERM` instead of `ESRCH` for a group whose members
        // have ended and wait to be collected; the group belongs to the account
        // that created it, so the answer means that nothing is left to signal.
        if cfg!(target_os = "macos") && error.raw_os_error() == Some(libc::EPERM) {
            return Ok(());
        }
        Err(io_error("signal the program", &error))
    }
}

/// How the standard streams of a program are connected.
enum Wiring {
    /// The slave side of a pseudoterminal.
    Terminal(Pty),
    /// Pipes: standard output and, unless merged, standard error.
    Pipes(PipeReader, Option<PipeReader>),
}

/// Value of `TERM` the program needs on its terminal, `None` when the
/// environment of the call already has a usable one. A program on the
/// terminal of the user gets the type of that terminal in place of `dumb`,
/// which the defaults of `run` set for programs without one.
fn terminal_type(request: &SpawnRequest) -> Option<std::ffi::OsString> {
    let given = request
        .env
        .iter()
        .find(|(name, _)| name == "TERM")
        .map(|(_, value)| value);
    match (request.terminal, given) {
        (TerminalUse::Attach, Some(value)) if value != "dumb" => None,
        (TerminalUse::Attach, _) => Some(
            std::env::var_os("TERM")
                .filter(|value| !value.is_empty() && value != "dumb")
                .unwrap_or_else(|| DEFAULT_TERM.into()),
        ),
        (_, Some(_)) => None,
        (_, None) => Some(CAPTURE_TERM.into()),
    }
}

/// Opens the pseudoterminal of a program. An attached program starts with the
/// size of the window of the user, a captured one with a fixed size.
fn open_pty(request: &SpawnRequest) -> io::Result<Pty> {
    let size = match request.terminal {
        TerminalUse::Attach => UserTerminal::current()
            .size()
            .unwrap_or_else(TerminalSize::fallback),
        TerminalUse::Capture | TerminalUse::None => TerminalSize::capture(),
    };
    let pty = Pty::open(size)?;
    if request.terminal == TerminalUse::Capture {
        pty.configure_capture()?;
    }
    Ok(pty)
}

/// Streams of a program on the pseudoterminal `pty`: for a captured run its
/// output and its input, for an attached run the device itself, which the
/// pump of the supervision reads and writes.
fn terminal_streams(pty: Pty, mode: TerminalUse) -> io::Result<Streams> {
    if mode == TerminalUse::Capture {
        return Ok(Streams {
            stdin: Some(Box::new(pty.input()?)),
            stdout: Box::new(pty.reader()?),
            stderr: None,
            device: None,
        });
    }
    Ok(Streams {
        stdin: None,
        stdout: Box::new(io::empty()),
        stderr: None,
        device: Some(pty),
    })
}

/// Error of a refused change of priority.
pub(crate) fn priority_error(error: &io::Error) -> nurt_contracts::error::Error {
    use nurt_contracts::error::{Error, ErrorCode};
    match error.raw_os_error() {
        Some(libc::EPERM | libc::EACCES) => Error::new(
            ErrorCode::Permission,
            "the account may not give this priority; a niceness lower than the current one needs the privilege",
        ),
        _ if error.kind() == io::ErrorKind::Unsupported => Error::new(
            ErrorCode::OsOnly,
            "the input and output priority is available on Linux only",
        ),
        _ => io_error("change the priority", error),
    }
}

/// Builds the standard input of the child from the source.
fn stdin(source: &StdinSource, program: &std::path::Path) -> Result<Stdio> {
    match source {
        StdinSource::Null => Ok(Stdio::null()),
        StdinSource::Bytes(_) | StdinSource::Feed(_) => Ok(Stdio::piped()),
        StdinSource::File(path) => File::open(path).map(Stdio::from).map_err(|error| {
            spawn_error(
                program,
                &io::Error::new(
                    error.kind(),
                    format!("cannot open the input file {}: {error}", path.display()),
                ),
            )
        }),
    }
}

/// Creates the output pipes of the command and optionally merges the standard error.
fn output_pipes(
    command: &mut Command,
    merge_stderr: bool,
) -> io::Result<(PipeReader, Option<PipeReader>)> {
    let (stdout, stdout_writer) = io::pipe()?;
    let stderr = if merge_stderr {
        command.stderr(stdout_writer.try_clone()?);
        None
    } else {
        let (reader, writer) = io::pipe()?;
        command.stderr(writer);
        Some(reader)
    };
    command.stdout(stdout_writer);
    Ok((stdout, stderr))
}

/// Decodes the wait status into the exit of the process.
fn decode_status(status: c_int) -> Exit {
    if libc::WIFSIGNALED(status) {
        let number = libc::WTERMSIG(status);
        Exit::Signal {
            signal: signal_name(number),
            number: Some(number),
        }
    } else {
        Exit::Code(libc::WEXITSTATUS(status))
    }
}

/// Converts the time value to a duration.
fn timeval(value: libc::timeval) -> Duration {
    let seconds = u64::try_from(value.tv_sec).unwrap_or(0);
    let micros = u64::try_from(value.tv_usec).unwrap_or(0);
    Duration::from_secs(seconds).saturating_add(Duration::from_micros(micros))
}

/// Largest resident size of this process so far, in bytes; 0 when it cannot
/// be read.
fn own_max_rss() -> u64 {
    let mut usage = std::mem::MaybeUninit::<libc::rusage>::zeroed();
    // SAFETY: `usage` is a valid, writable location that `getrusage` fills.
    if unsafe { libc::getrusage(libc::RUSAGE_SELF, usage.as_mut_ptr()) } != 0 {
        return 0;
    }
    // SAFETY: `getrusage` succeeded, so it filled `usage`.
    let usage = unsafe { usage.assume_init() };
    max_rss_bytes(usage.ru_maxrss)
}

/// `ru_maxrss` of a collected program, or 0 (not measured) when it does not
/// exceed the largest resident size of the process that started it: the
/// program inherits that size through `fork` and keeps it through `exec`, so
/// such a value is the size of the starting process, not of the program.
fn measured_max_rss(reported: u64, inherited: u64) -> u64 {
    if reported > inherited { reported } else { 0 }
}

/// `ru_maxrss` is in kibibytes on Linux and in bytes on macOS.
fn max_rss_bytes(value: libc::c_long) -> u64 {
    let value = u64::try_from(value).unwrap_or(0);
    if cfg!(target_os = "macos") {
        value
    } else {
        value.saturating_mul(KIBIBYTE)
    }
}

/// Whether the process `pid` is stopped, by the state that the process table
/// of macOS gives for it (`SSTOP`). `false` when the process cannot be read.
#[cfg(target_os = "macos")]
fn stopped_in_process_table(pid: libc::pid_t) -> bool {
    let mut info = std::mem::MaybeUninit::<libc::proc_bsdinfo>::zeroed();
    let Ok(size) = libc::c_int::try_from(std::mem::size_of::<libc::proc_bsdinfo>()) else {
        return false;
    };
    // SAFETY: `info` is writable for `size` bytes, the size of the structure
    // that `PROC_PIDTBSDINFO` fills.
    let written = unsafe {
        libc::proc_pidinfo(
            pid,
            libc::PROC_PIDTBSDINFO,
            0,
            info.as_mut_ptr().cast(),
            size,
        )
    };
    if written != size {
        return false;
    }
    // SAFETY: the call filled the whole structure.
    let info = unsafe { info.assume_init() };
    info.pbi_status == libc::SSTOP
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Covers the case: signal names round trip through numbers.
    #[test]
    fn signal_names_round_trip_through_numbers() {
        for (signal, number) in SIGNALS {
            assert_eq!(signal_name(number), signal);
            assert_eq!(signal_number(signal).ok(), Some(number));
        }
    }

    /// Covers the case: signals without common name are other.
    #[test]
    fn signals_without_common_name_are_other() {
        assert_eq!(signal_name(libc::SIGUSR1), Signal::Other);
        assert_eq!(signal_name(libc::SIGXCPU), Signal::Other);
    }

    /// Covers the case: signal other cannot be sent.
    #[test]
    fn signal_other_cannot_be_sent() {
        let error = signal_number(Signal::Other).err();
        assert_eq!(
            error.map(|error| error.code()),
            Some(nurt_contracts::error::ErrorCode::Unsupported)
        );
    }

    /// Covers the case: exit status decodes code and signal.
    #[test]
    fn exit_status_decodes_code_and_signal() {
        assert_eq!(decode_status(3 << 8), Exit::Code(3));
        assert_eq!(
            decode_status(libc::SIGSEGV),
            Exit::Signal {
                signal: Signal::Segv,
                number: Some(libc::SIGSEGV)
            }
        );
    }

    /// Covers the case: priority maps to niceness.
    #[test]
    fn priority_maps_to_niceness() {
        let limits = |priority| ProcessLimits {
            timeout: None,
            idle_timeout: None,
            kill_grace: Duration::from_secs(1),
            max_cpu: None,
            max_memory: None,
            priority,
            rlimits: Default::default(),
        };
        let membership = Membership::prepare(&limits(Priority::Normal));
        let niceness = |priority| ChildSetup::new(&limits(priority), &membership, false).niceness;
        assert_eq!(niceness(Priority::Low), Some(LOW_NICENESS));
        assert_eq!(niceness(Priority::Normal), None);
        assert_eq!(niceness(Priority::High), Some(HIGH_NICENESS));
        assert_eq!(niceness(Priority::Nice(40)), Some(19));
        assert_eq!(niceness(Priority::Nice(-40)), Some(-20));
        assert_eq!(niceness(Priority::Nice(7)), Some(7));
    }

    /// Covers the case: processor limit rounds up and adds grace.
    #[test]
    fn processor_limit_rounds_up_and_adds_grace() {
        let limits = ProcessLimits {
            timeout: None,
            idle_timeout: None,
            kill_grace: Duration::from_millis(1500),
            max_cpu: Some(Duration::from_millis(200)),
            max_memory: None,
            priority: Priority::Normal,
            rlimits: Default::default(),
        };
        let membership = Membership::prepare(&limits);
        let setup = ChildSetup::new(&limits, &membership, false);
        assert_eq!(setup.cpu_seconds, Some((1, 3)));
    }

    /// Covers the case: processor limit of zero still allows one second and the grace time.
    #[test]
    fn processor_limit_of_zero_still_allows_one_second_and_the_grace_time() {
        let limits = ProcessLimits {
            timeout: None,
            idle_timeout: None,
            kill_grace: Duration::ZERO,
            max_cpu: Some(Duration::ZERO),
            max_memory: None,
            priority: Priority::Normal,
            rlimits: Default::default(),
        };
        let membership = Membership::prepare(&limits);
        let setup = ChildSetup::new(&limits, &membership, false);
        assert_eq!(setup.cpu_seconds, Some((1, 2)));
    }

    /// Covers the case: the address space limit saturates.
    #[test]
    fn the_address_space_limit_saturates() {
        let limits = ProcessLimits {
            timeout: None,
            idle_timeout: None,
            kill_grace: Duration::from_secs(1),
            max_cpu: None,
            max_memory: Some(u64::MAX),
            priority: Priority::Normal,
            rlimits: Default::default(),
        };
        let membership = Membership::prepare(&limits);
        let setup = ChildSetup::new(&limits, &membership, false);
        if membership.enforces_memory() || !cfg!(target_os = "linux") {
            assert_eq!(setup.address_space, None);
        } else {
            assert_eq!(setup.address_space, Some(to_rlim(u64::MAX)));
        }
    }

    /// Covers the case: resource values of the system are converted without overflow.
    #[test]
    fn resource_values_of_the_system_are_converted_without_overflow() {
        let time = |tv_sec, tv_usec| timeval(libc::timeval { tv_sec, tv_usec });
        assert_eq!(time(3, 500_000), Duration::from_millis(3500));
        assert_eq!(time(0, 0), Duration::ZERO);
        assert_eq!(time(-1, -1), Duration::ZERO);
        assert_eq!(max_rss_bytes(-1), 0);
        assert_eq!(measured_max_rss(230 << 20, 230 << 20), 0);
        assert_eq!(measured_max_rss(4 << 20, 230 << 20), 0);
        assert_eq!(measured_max_rss(300 << 20, 230 << 20), 300 << 20);
        assert_eq!(max_rss_bytes(0), 0);
        if cfg!(target_os = "macos") {
            assert_eq!(max_rss_bytes(4096), 4096);
        } else {
            assert_eq!(max_rss_bytes(4), 4096);
            assert_eq!(max_rss_bytes(libc::c_long::MAX), u64::MAX);
        }
    }

    /// Covers the case: exit status decodes largest codes and signals without a common name.
    #[test]
    fn exit_status_decodes_largest_codes_and_signals_without_a_common_name() {
        assert_eq!(decode_status(0), Exit::Code(0));
        assert_eq!(decode_status(255 << 8), Exit::Code(255));
        assert_eq!(
            decode_status(libc::SIGKILL),
            Exit::Signal {
                signal: Signal::Kill,
                number: Some(libc::SIGKILL)
            }
        );
        assert_eq!(
            decode_status(libc::SIGUSR1),
            Exit::Signal {
                signal: Signal::Other,
                number: Some(libc::SIGUSR1)
            }
        );
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
