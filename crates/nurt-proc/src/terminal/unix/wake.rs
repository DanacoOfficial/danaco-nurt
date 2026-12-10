// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-proc::terminal::unix::wake
// Responsibility:   Wakes the pumps of attached programs when a child changes state or a command changes a job.
// Dependencies:     libc
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Wakes the pumps of attached programs when a child changes state or a
//! command changes a job.
//!
//! A pump sleeps in `poll` on the pseudoterminal and the keyboard. A program
//! that stops, continues or ends produces no data on either, and a command of
//! the session (`fg`, `bg`, `kill`) changes the job from another thread, so
//! the pump needs one more descriptor that becomes readable at such an event.
//! A [`Subscription`] is that descriptor: the read end of a private pipe.
//!
//! Two things write to the pipes:
//!
//! * the handler of `SIGCHLD`, which the kernel raises when a child stops,
//!   continues or ends. A signal handler may call little more than `write`, so
//!   it writes one byte to a pipe of the process, and a thread started with
//!   the handler passes the wake-up on to every subscription;
//! * [`wake_all`], which the supervision calls after it has seen the main
//!   process end and the attachment calls after a command changed the job.
//!
//! The handler is installed once, when the first pump starts, and it calls the
//! handler that was installed before it, so a host that handles `SIGCHLD` for
//! its own purposes keeps working. The handler asks for the stop and continue
//! reports (no `SA_NOCLDSTOP`), which a previous `SA_NOCLDSTOP` would have
//! suppressed.

use std::ffi::c_void;
use std::io::{self, PipeReader, PipeWriter, Read, Write};
use std::os::fd::{AsRawFd, RawFd};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use libc::c_int;

/// Descriptor that the handler of `SIGCHLD` writes to; negative until the
/// handler is installed.
static HANDLER_PIPE: AtomicI32 = AtomicI32::new(-1);
/// The `sa_sigaction` of the handler of `SIGCHLD` that was installed before
/// ours: a function address, or `SIG_DFL` or `SIG_IGN`.
static PREVIOUS_HANDLER: AtomicUsize = AtomicUsize::new(libc::SIG_DFL);
/// Whether the previous handler takes the three arguments of `SA_SIGINFO`.
static PREVIOUS_TAKES_INFO: AtomicBool = AtomicBool::new(false);
/// The hub, or `None` when it could not be started; decided once.
static HUB: OnceLock<Option<Hub>> = OnceLock::new();

/// The pipes of the subscriptions that are alive.
#[derive(Default)]
struct Registry {
    next: u64,
    entries: Vec<(u64, PipeWriter)>,
}

/// Writes one byte to every subscription.
fn notify(registry: &Mutex<Registry>) {
    let mut guard = registry.lock().unwrap_or_else(PoisonError::into_inner);
    for (_, writer) in &mut guard.entries {
        // A full pipe already holds a wake-up that the pump has not read yet,
        // so a refused write loses nothing.
        writer.write_all(&[1]).ok();
    }
}

/// What the process shares between the handler and the subscriptions.
struct Hub {
    registry: Arc<Mutex<Registry>>,
    /// The write end that the handler uses; it lives as long as the process.
    _handler_writer: PipeWriter,
}

impl Hub {
    /// Starts the thread that passes the wake-ups on and installs the handler
    /// of `SIGCHLD`.
    fn start() -> io::Result<Self> {
        let (reader, writer) = io::pipe()?;
        set_nonblocking(writer.as_raw_fd())?;
        let registry = Arc::new(Mutex::new(Registry::default()));
        let shared = Arc::clone(&registry);
        std::thread::Builder::new()
            .name("nurt-proc-wake".to_owned())
            .spawn(move || dispatch(reader, &shared))?;
        HANDLER_PIPE.store(writer.as_raw_fd(), Ordering::Release);
        if let Err(error) = install_handler() {
            HANDLER_PIPE.store(-1, Ordering::Release);
            return Err(error);
        }
        Ok(Self {
            registry,
            _handler_writer: writer,
        })
    }
}

/// Passes every byte that the handler writes on to the subscriptions.
fn dispatch(mut reader: PipeReader, registry: &Mutex<Registry>) {
    let mut buffer = [0u8; 64];
    loop {
        match reader.read(&mut buffer) {
            Ok(0) => break,
            Ok(_) => notify(registry),
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(_) => break,
        }
    }
}

/// Switches `fd` to non-blocking reads and writes.
fn set_nonblocking(fd: RawFd) -> io::Result<()> {
    // SAFETY: `fcntl` with `F_GETFL` and `F_SETFL` only reads and sets the
    // status flags of a descriptor of this process.
    unsafe {
        let flags = libc::fcntl(fd, libc::F_GETFL);
        if flags < 0 || libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK) < 0 {
            return Err(io::Error::last_os_error());
        }
    }
    Ok(())
}

/// Location of `errno` of the calling thread.
#[cfg(target_os = "linux")]
fn errno_location() -> *mut c_int {
    // SAFETY: the function only returns the address of the variable.
    unsafe { libc::__errno_location() }
}

/// Location of `errno` of the calling thread.
#[cfg(not(target_os = "linux"))]
fn errno_location() -> *mut c_int {
    // SAFETY: the function only returns the address of the variable.
    unsafe { libc::__error() }
}

/// The handler of `SIGCHLD`: one byte to the pipe of the hub, then the
/// handler that was there before. It keeps `errno`, as a handler must.
extern "C" fn on_child(signal: c_int, info: *mut libc::siginfo_t, context: *mut c_void) {
    let location = errno_location();
    // SAFETY: `location` is the `errno` of this thread.
    let saved = unsafe { *location };
    let pipe = HANDLER_PIPE.load(Ordering::Acquire);
    if pipe >= 0 {
        let byte = 1u8;
        // SAFETY: `write` is async-signal-safe and `byte` is valid for one
        // byte; the descriptor is non-blocking and lives as long as the
        // process, and a failed write is not an error here.
        unsafe { libc::write(pipe, (&raw const byte).cast(), 1) };
    }
    let previous = PREVIOUS_HANDLER.load(Ordering::Acquire);
    if previous != libc::SIG_DFL && previous != libc::SIG_IGN {
        if PREVIOUS_TAKES_INFO.load(Ordering::Acquire) {
            // SAFETY: the address was stored from an `sa_sigaction` that was
            // installed with `SA_SIGINFO`, so it is a function of this type.
            let handler: extern "C" fn(c_int, *mut libc::siginfo_t, *mut c_void) =
                unsafe { std::mem::transmute(previous) };
            handler(signal, info, context);
        } else {
            // SAFETY: the address was stored from an `sa_sigaction` that was
            // installed without `SA_SIGINFO`, so it is a function of this
            // type.
            let handler: extern "C" fn(c_int) = unsafe { std::mem::transmute(previous) };
            handler(signal);
        }
    }
    // SAFETY: `location` is the `errno` of this thread.
    unsafe { *location = saved };
}

/// Installs [`on_child`] for `SIGCHLD` and remembers the handler it replaces.
fn install_handler() -> io::Result<()> {
    // SAFETY: an all-zero `sigaction` is a valid value to be overwritten.
    let mut previous: libc::sigaction = unsafe { std::mem::zeroed() };
    // SAFETY: a null new action only reads the current one into `previous`.
    if unsafe { libc::sigaction(libc::SIGCHLD, std::ptr::null(), &raw mut previous) } != 0 {
        return Err(io::Error::last_os_error());
    }
    PREVIOUS_TAKES_INFO.store(previous.sa_flags & libc::SA_SIGINFO != 0, Ordering::Release);
    PREVIOUS_HANDLER.store(previous.sa_sigaction, Ordering::Release);
    // SAFETY: an all-zero `sigaction` is a valid value to be overwritten.
    let mut action: libc::sigaction = unsafe { std::mem::zeroed() };
    let handler: extern "C" fn(c_int, *mut libc::siginfo_t, *mut c_void) = on_child;
    action.sa_sigaction = handler as libc::sighandler_t;
    // `SA_ONSTACK`: the runtime of Go, which hosts the library in the Go
    // binding, requires it of every handler that other code installs, so that
    // the handler runs on the alternate stack of a Go thread.
    action.sa_flags = libc::SA_SIGINFO | libc::SA_RESTART | libc::SA_ONSTACK;
    // SAFETY: `sa_mask` is a valid, writable signal set.
    unsafe { libc::sigemptyset(&raw mut action.sa_mask) };
    // SAFETY: `action` is a valid `sigaction` whose handler only calls
    // functions that are async-signal-safe.
    if unsafe { libc::sigaction(libc::SIGCHLD, &raw const action, std::ptr::null_mut()) } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// The hub of the process, started on first use.
fn hub() -> io::Result<&'static Hub> {
    HUB.get_or_init(|| Hub::start().ok())
        .as_ref()
        .ok_or_else(|| io::Error::other("the wake-up of the pump could not be started"))
}

/// Wakes every pump now, whatever the reason: the supervision saw the main
/// process end, or a command changed a job. A pump that has nothing to do goes
/// back to sleep.
pub(crate) fn wake_all() {
    if let Some(Some(hub)) = HUB.get() {
        notify(&hub.registry);
    }
}

/// A descriptor that becomes readable when a pump should look at its program
/// again.
pub(crate) struct Subscription {
    reader: PipeReader,
    id: u64,
}

impl Subscription {
    /// Subscribes the calling pump.
    ///
    /// # Errors
    ///
    /// Fails when the pipe or the handler cannot be set up; the pump then
    /// relies on its timer alone.
    pub(crate) fn new() -> io::Result<Self> {
        let hub = hub()?;
        let (reader, writer) = io::pipe()?;
        set_nonblocking(reader.as_raw_fd())?;
        set_nonblocking(writer.as_raw_fd())?;
        let mut registry = hub.registry.lock().unwrap_or_else(PoisonError::into_inner);
        let id = registry.next;
        registry.next += 1;
        registry.entries.push((id, writer));
        drop(registry);
        Ok(Self { reader, id })
    }

    /// Descriptor to give to `poll` with `POLLIN`.
    pub(crate) fn fd(&self) -> RawFd {
        self.reader.as_raw_fd()
    }

    /// Reads the wake-ups that arrived, so that the descriptor is quiet until
    /// the next one.
    pub(crate) fn clear(&mut self) {
        let mut buffer = [0u8; 64];
        loop {
            match self.reader.read(&mut buffer) {
                Ok(count) if count == buffer.len() => {}
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                _ => break,
            }
        }
    }
}

impl Drop for Subscription {
    /// Removes the registration from the hub when the value is dropped.
    fn drop(&mut self) {
        if let Some(Some(hub)) = HUB.get() {
            hub.registry
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .entries
                .retain(|(id, _)| *id != self.id);
        }
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
