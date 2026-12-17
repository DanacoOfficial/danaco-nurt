// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-core::engine::deadline
// Responsibility:   Stops the execution of a call when its time limit passes, also inside a stage that blocks
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.12, 2026-12-14
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The time limit of a call.
//!
//! A stage checks the deadline of its context at its checkpoints, but a stage
//! that waits, such as `run` waiting for its process, reaches no checkpoint
//! until the wait ends. [`Deadline`] cancels the token of the call with the
//! reason `Timeout` when the limit passes, so the waiting stage stops and the
//! call ends with `E_TIMEOUT`.

use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::thread;
use std::time::Duration;

use nurt_contracts::stage::{CancelReason, CancelToken};

/// Cancels a token when the time limit passes before the guard is dropped.
pub(super) struct Deadline {
    /// Dropping the sender ends the waiting thread without a cancellation.
    _done: Option<Sender<()>>,
}

impl Deadline {
    /// Starts the watch of `limit` over `cancel`. A zero limit starts no
    /// watch; a call never has one, as preparing it refuses `timeout: 0s`.
    pub(super) fn start(cancel: &CancelToken, limit: Duration) -> Self {
        if limit.is_zero() {
            return Self { _done: None };
        }
        let (done, finished) = mpsc::channel::<()>();
        let cancel = cancel.clone();
        let watch = thread::Builder::new()
            .name("nurt-deadline".to_owned())
            .spawn(move || {
                if matches!(finished.recv_timeout(limit), Err(RecvTimeoutError::Timeout)) {
                    cancel.cancel(CancelReason::Timeout);
                }
            });
        Self {
            _done: watch.ok().map(|_| done),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A limit that passes cancels the token with the reason `Timeout`.
    #[test]
    fn a_passed_limit_cancels_the_token() {
        let cancel = CancelToken::new();
        let _deadline = Deadline::start(&cancel, Duration::from_millis(20));
        let start = std::time::Instant::now();
        while !cancel.is_cancelled() && start.elapsed() < Duration::from_secs(5) {
            thread::yield_now();
        }
        assert_eq!(cancel.reason(), Some(CancelReason::Timeout));
    }

    /// A guard dropped before the limit leaves the token alone.
    #[test]
    fn a_finished_call_is_not_cancelled() {
        let cancel = CancelToken::new();
        drop(Deadline::start(&cancel, Duration::from_millis(50)));
        thread::sleep(Duration::from_millis(120));
        assert!(!cancel.is_cancelled());
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
