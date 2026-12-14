// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-proc::interrupts
// Responsibility:   Receiving the signals and console events that end a program of the console.
// Dependencies:     libc, windows_sys, nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Receiving the signals and console events that end a program of the console.
//!
//! The handlers `on_signal interrupt`, `on_signal terminate` and
//! `on_signal hangup` of the language run when the program ends because the
//! process received the matching signal. This module is the mechanism: it
//! turns what the system delivers into the cancellation of the execution, and
//! the executor runs the handlers, the cleanups of `on_exit` and the rollback
//! of the entry that was running, as it does for any cancellation.
//!
//! | Unix signal | Windows event | Cancellation | Handler |
//! |---|---|---|---|
//! | `SIGINT` | `CTRL_C_EVENT`, `CTRL_BREAK_EVENT` | `Requested` | `interrupt` |
//! | `SIGTERM` | `CTRL_LOGOFF_EVENT`, `CTRL_SHUTDOWN_EVENT` | `Shutdown` | `terminate` |
//! | `SIGHUP` | `CTRL_CLOSE_EVENT` | `Hangup` | `hangup` |
//!
//! On Unix systems the three signals are blocked in the thread that calls
//! [`listen`] and in every thread that thread starts afterwards, and one
//! thread receives them with `sigwait`; no asynchronous handler is installed.
//! The programs the console starts reset the mask before they run. On Windows
//! a console control handler is registered. For the events of closing, logoff
//! and shutdown the system ends the process a few seconds after the handler
//! was called, so the handler waits until the program finished its handlers,
//! at most 4.5 seconds. A second `SIGINT`, `SIGTERM`, `SIGHUP`, Ctrl-C or
//! Ctrl-Break ends the process at once, for a program that does not react to
//! the cancellation.

use nurt_contracts::stage::{CancelReason, CancelToken};

/// How long the handler of a closing console waits for the program to finish
/// its handlers; the system ends the process after about five seconds.
#[cfg(windows)]
const CLOSE_GRACE: std::time::Duration = std::time::Duration::from_millis(4500);

/// Cancellation that the receipt of the Unix signal `number` causes.
#[cfg(any(unix, test))]
fn reason_of_signal(number: i32) -> Option<CancelReason> {
    match number {
        2 => Some(CancelReason::Requested),
        15 => Some(CancelReason::Shutdown),
        1 => Some(CancelReason::Hangup),
        _ => None,
    }
}

/// Registration of the reception of signals; dropping it restores the state
/// before [`listen`].
pub struct Listener {
    inner: imp::Registration,
}

impl std::fmt::Debug for Listener {
    /// Writes the debug form of the registration to the formatter.
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Listener").finish_non_exhaustive()
    }
}

/// Starts receiving the signals and console events that end the program and
/// cancels `cancel` with the matching reason when one arrives. The call
/// belongs before the threads of the engine start, so that they inherit the
/// mask of the signals.
///
/// # Errors
///
/// Fails when the system refuses to block the signals, start the thread that
/// receives them or register the console handler.
pub fn listen(cancel: CancelToken) -> std::io::Result<Listener> {
    imp::register(cancel).map(|inner| Listener { inner })
}

impl Listener {
    /// Tells the handler of a closing console that the program finished its
    /// handlers, so that the system may end the process. Without a closing
    /// console it has no effect.
    pub fn finished(&self) {
        self.inner.finished();
    }
}

/// Reason a cancelled token reports as the name of the signal that the
/// handlers of the language use, or `None` for a cancellation that is not a
/// signal.
#[must_use]
pub fn signal_name(reason: CancelReason) -> Option<&'static str> {
    match reason {
        CancelReason::Requested => Some("interrupt"),
        CancelReason::Shutdown => Some("terminate"),
        CancelReason::Hangup => Some("hangup"),
        _ => None,
    }
}

#[cfg(unix)]
mod imp {
    use std::io;
    use std::os::unix::thread::JoinHandleExt;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::thread::{self, JoinHandle};

    use nurt_contracts::stage::CancelToken;

    use super::reason_of_signal;

    /// Signals the console receives.
    const RECEIVED: [libc::c_int; 3] = [libc::SIGINT, libc::SIGTERM, libc::SIGHUP];

    /// The thread that waits for the signals and the mask it replaced.
    pub(super) struct Registration {
        thread: Option<JoinHandle<()>>,
        stop: Arc<AtomicBool>,
        previous: libc::sigset_t,
    }

    /// Builds the set of the signals that are handled.
    fn mask() -> libc::sigset_t {
        let mut set = std::mem::MaybeUninit::<libc::sigset_t>::uninit();
        // SAFETY: `sigemptyset` initializes the set; `sigaddset` adds valid
        // signal numbers to the initialized set.
        unsafe {
            libc::sigemptyset(set.as_mut_ptr());
            for signal in RECEIVED {
                libc::sigaddset(set.as_mut_ptr(), signal);
            }
            set.assume_init()
        }
    }

    /// Registers the cancellation token for the interrupt signals.
    pub(super) fn register(cancel: CancelToken) -> io::Result<Registration> {
        let set = mask();
        // SAFETY: an all-zero `sigset_t` is a valid value to be overwritten.
        let mut previous: libc::sigset_t = unsafe { std::mem::zeroed() };
        // SAFETY: both sets are valid and live for the call.
        let status =
            unsafe { libc::pthread_sigmask(libc::SIG_BLOCK, &raw const set, &raw mut previous) };
        if status != 0 {
            return Err(io::Error::from_raw_os_error(status));
        }
        let stop = Arc::new(AtomicBool::new(false));
        let ended = Arc::clone(&stop);
        let spawned = thread::Builder::new()
            .name("nurt-signals".to_owned())
            .spawn(move || {
                let mut seen = false;
                loop {
                    let mut received: libc::c_int = 0;
                    // SAFETY: `set` and `received` are valid for the call.
                    let status = unsafe { libc::sigwait(&raw const set, &raw mut received) };
                    if status != 0 || ended.load(Ordering::Acquire) {
                        break;
                    }
                    if let Some(reason) = reason_of_signal(received) {
                        if seen {
                            // The second signal ends the process at once, as
                            // the shells do, for a program that does not
                            // react to the cancellation.
                            // SAFETY: `_exit` takes a code and does not return.
                            unsafe { libc::_exit(128 + received) };
                        }
                        seen = true;
                        cancel.cancel(reason);
                    }
                }
            });
        match spawned {
            Ok(thread) => Ok(Registration {
                thread: Some(thread),
                stop,
                previous,
            }),
            Err(error) => {
                // SAFETY: `previous` is the mask the call above returned.
                unsafe {
                    libc::pthread_sigmask(
                        libc::SIG_SETMASK,
                        &raw const previous,
                        std::ptr::null_mut(),
                    );
                }
                Err(error)
            }
        }
    }

    impl Registration {
        pub(super) fn finished(&self) {}
    }

    impl Drop for Registration {
        /// Stops the signal thread when the registration is dropped.
        fn drop(&mut self) {
            self.stop.store(true, Ordering::Release);
            if let Some(thread) = self.thread.take() {
                // The thread is blocked in `sigwait`, and `SIGHUP` is in its
                // set; the cast infers the type of the handle, which differs
                // between targets.
                // SAFETY: the thread was not joined, so the handle is valid.
                let sent = unsafe { libc::pthread_kill(thread.as_pthread_t() as _, libc::SIGHUP) };
                if sent == 0 {
                    drop(thread.join());
                }
            }
            // SAFETY: `previous` is the mask `register` saved.
            unsafe {
                libc::pthread_sigmask(
                    libc::SIG_SETMASK,
                    &raw const self.previous,
                    std::ptr::null_mut(),
                );
            }
        }
    }
}

#[cfg(windows)]
mod imp {
    use std::io;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Mutex, PoisonError};
    use std::time::{Duration, Instant};

    use windows_sys::Win32::System::Console::{
        CTRL_BREAK_EVENT, CTRL_C_EVENT, CTRL_CLOSE_EVENT, CTRL_LOGOFF_EVENT, CTRL_SHUTDOWN_EVENT,
        SetConsoleCtrlHandler,
    };

    use nurt_contracts::stage::{CancelReason, CancelToken};

    /// Token cancelled by the handler.
    static TOKEN: Mutex<Option<CancelToken>> = Mutex::new(None);

    /// Set when the program finished its handlers.
    static FINISHED: AtomicBool = AtomicBool::new(false);

    /// Set after the first Ctrl-C or Ctrl-Break.
    static SEEN: AtomicBool = AtomicBool::new(false);

    /// Pause between two looks at [`FINISHED`].
    const POLL: Duration = Duration::from_millis(20);

    /// Registration of the console control handler.
    pub(super) struct Registration;

    /// Cancellation that a console event causes.
    fn reason_of_event(event: u32) -> Option<CancelReason> {
        match event {
            CTRL_C_EVENT | CTRL_BREAK_EVENT => Some(CancelReason::Requested),
            CTRL_CLOSE_EVENT => Some(CancelReason::Hangup),
            CTRL_LOGOFF_EVENT | CTRL_SHUTDOWN_EVENT => Some(CancelReason::Shutdown),
            _ => None,
        }
    }

    /// Console control handler; runs on a thread the system starts.
    unsafe extern "system" fn handler(event: u32) -> i32 {
        let Some(reason) = reason_of_event(event) else {
            return 0;
        };
        let token = TOKEN.lock().unwrap_or_else(PoisonError::into_inner).clone();
        let Some(token) = token else {
            return 0;
        };
        if matches!(event, CTRL_C_EVENT | CTRL_BREAK_EVENT) && SEEN.swap(true, Ordering::AcqRel) {
            // The second Ctrl-C ends the process at once, for a program that
            // does not react to the cancellation.
            return 0;
        }
        token.cancel(reason);
        if matches!(
            event,
            CTRL_CLOSE_EVENT | CTRL_LOGOFF_EVENT | CTRL_SHUTDOWN_EVENT
        ) {
            let started = Instant::now();
            while !FINISHED.load(Ordering::Acquire) && started.elapsed() < super::CLOSE_GRACE {
                std::thread::sleep(POLL);
            }
        }
        1
    }

    /// Registers the cancellation token for the console control events.
    pub(super) fn register(cancel: CancelToken) -> io::Result<Registration> {
        *TOKEN.lock().unwrap_or_else(PoisonError::into_inner) = Some(cancel);
        FINISHED.store(false, Ordering::Release);
        SEEN.store(false, Ordering::Release);
        // SAFETY: `handler` has the signature the system calls it with and
        // lives for the whole process.
        if unsafe { SetConsoleCtrlHandler(Some(handler), 1) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(Registration)
    }

    impl Registration {
        /// Marks the registration as finished.
        pub(super) fn finished(&self) {
            FINISHED.store(true, Ordering::Release);
        }
    }

    impl Drop for Registration {
        /// Removes the console handler when the registration is dropped.
        fn drop(&mut self) {
            FINISHED.store(true, Ordering::Release);
            // SAFETY: removes the handler `register` added.
            unsafe { SetConsoleCtrlHandler(Some(handler), 0) };
            *TOKEN.lock().unwrap_or_else(PoisonError::into_inner) = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Covers the case: the signals map to the reasons the handlers match.
    #[test]
    fn the_signals_map_to_the_reasons_the_handlers_match() {
        assert_eq!(reason_of_signal(2), Some(CancelReason::Requested));
        assert_eq!(reason_of_signal(15), Some(CancelReason::Shutdown));
        assert_eq!(reason_of_signal(1), Some(CancelReason::Hangup));
        assert_eq!(reason_of_signal(10), None);
    }

    /// Covers the case: the reasons have the names of the handlers.
    #[test]
    fn the_reasons_have_the_names_of_the_handlers() {
        assert_eq!(signal_name(CancelReason::Requested), Some("interrupt"));
        assert_eq!(signal_name(CancelReason::Shutdown), Some("terminate"));
        assert_eq!(signal_name(CancelReason::Hangup), Some("hangup"));
        assert_eq!(signal_name(CancelReason::Timeout), None);
    }

    /// Covers the case: listening blocks the signals and dropping restores the mask.
    #[cfg(unix)]
    #[test]
    fn listening_blocks_the_signals_and_dropping_restores_the_mask() {
        /// Returns whether the signal is currently blocked for the thread.
        fn blocked(signal: libc::c_int) -> bool {
            let mut current = std::mem::MaybeUninit::<libc::sigset_t>::uninit();
            // SAFETY: with a null new set the call only stores the current
            // mask into the initialized buffer.
            unsafe {
                libc::pthread_sigmask(libc::SIG_BLOCK, std::ptr::null(), current.as_mut_ptr());
                libc::sigismember(current.as_ptr(), signal) == 1
            }
        }
        assert!(!blocked(libc::SIGTERM));
        let listener = listen(CancelToken::new()).unwrap();
        assert!(blocked(libc::SIGINT) && blocked(libc::SIGTERM) && blocked(libc::SIGHUP));
        listener.finished();
        drop(listener);
        assert!(!blocked(libc::SIGINT) && !blocked(libc::SIGTERM) && !blocked(libc::SIGHUP));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
