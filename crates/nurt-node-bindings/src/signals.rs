// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/signals.rs
// Responsibility:   Signal subscriptions that post to the event loop.
// Dependencies:     std, signal-hook (unix), ctrlc (windows), crate::event_loop
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Signal subscriptions.
//!
//! A [`SignalWatch`] delivers one signal number to the loop. On Unix a thread
//! of the `signal-hook` iterator reads the signal and posts it to the loop,
//! which runs the callback of the handle in its poll phase. On Windows the
//! console control handler of the `ctrlc` crate delivers `SIGINT`; other
//! signals are not available there and the subscription fails with
//! [`io::ErrorKind::Unsupported`].

use std::io;
use std::sync::Arc;

use crate::event_loop::RemoteShared;

/// A running subscription to one signal.
pub(crate) struct SignalWatch {
    #[cfg(unix)]
    handle: signal_hook::iterator::backend::Handle,
    #[cfg(unix)]
    thread: Option<std::thread::JoinHandle<()>>,
    #[cfg(windows)]
    id: u64,
}

#[cfg(unix)]
impl SignalWatch {
    /// Starts a subscription to `signum` for the loop handle `handle_id`.
    pub(crate) fn start(
        signum: i32,
        handle_id: u64,
        shared: Arc<RemoteShared>,
    ) -> io::Result<SignalWatch> {
        let mut signals = signal_hook::iterator::Signals::new([signum])?;
        let handle = signals.handle();
        let thread = std::thread::Builder::new()
            .name("nurt-node-signal".to_owned())
            .spawn(move || {
                for received in signals.forever() {
                    shared.push_signal(handle_id, received);
                }
            })?;
        Ok(SignalWatch {
            handle,
            thread: Some(thread),
        })
    }

    /// Ends the subscription and joins the thread.
    pub(crate) fn stop(mut self) {
        self.handle.close();
        if let Some(thread) = self.thread.take() {
            thread.join().ok();
        }
    }
}

#[cfg(windows)]
mod console {
    use std::sync::{Mutex, OnceLock};

    use super::RemoteShared;
    use std::sync::Arc;

    type Subscriber = (u64, u64, Arc<RemoteShared>);

    static SUBSCRIBERS: OnceLock<Mutex<Vec<Subscriber>>> = OnceLock::new();
    static NEXT: Mutex<u64> = Mutex::new(1);

    /// Returns the list of the signal subscribers.
    pub(super) fn subscribers() -> &'static Mutex<Vec<Subscriber>> {
        SUBSCRIBERS.get_or_init(|| Mutex::new(Vec::new()))
    }

    /// Returns the next subscriber identifier.
    pub(super) fn next_id() -> u64 {
        let mut next = NEXT.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let id = *next;
        *next += 1;
        id
    }
}

#[cfg(windows)]
impl SignalWatch {
    /// Starts a subscription to `signum` for the loop handle `handle_id`.
    pub(crate) fn start(
        signum: i32,
        handle_id: u64,
        shared: Arc<RemoteShared>,
    ) -> io::Result<SignalWatch> {
        const SIGINT: i32 = 2;
        if signum != SIGINT {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "only SIGINT is available on Windows",
            ));
        }
        static INSTALLED: std::sync::Once = std::sync::Once::new();
        INSTALLED.call_once(|| {
            let _ = ctrlc::set_handler(|| {
                let subscribers = console::subscribers()
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                for (_, handle, shared) in subscribers.iter() {
                    shared.push_signal(*handle, SIGINT);
                }
            });
        });
        let id = console::next_id();
        console::subscribers()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .push((id, handle_id, shared));
        Ok(SignalWatch { id })
    }

    /// Ends the subscription.
    pub(crate) fn stop(self) {
        console::subscribers()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .retain(|(id, _, _)| *id != self.id);
    }
}

#[cfg(not(any(unix, windows)))]
impl SignalWatch {
    /// Starts a subscription; the platform has no signals.
    pub(crate) fn start(
        _signum: i32,
        _handle_id: u64,
        _shared: Arc<RemoteShared>,
    ) -> io::Result<SignalWatch> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "signals are not available on this platform",
        ))
    }

    /// Ends the subscription.
    pub(crate) fn stop(self) {}
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
