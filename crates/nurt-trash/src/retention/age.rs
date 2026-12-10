// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-trash::retention::age
// Responsibility:   Entry age evaluation.
// Dependencies:     nurt_contracts, serde
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Entry age evaluation.
//!
//! The age of an entry is measured by the clock selected by
//! `nurt-trash.age_clock`:
//!
//! * `wall`: real elapsed time, including suspend, hibernation and
//!   power-off. The effective wall time never moves backwards: it is the
//!   larger of the current wall time and the effective wall time of the last
//!   observation advanced, within the same boot, by the suspend-inclusive
//!   monotonic clock. Within the boot of the commit the age is also at least
//!   the suspend-inclusive monotonic delta. A wall clock moved backwards
//!   therefore never extends the life of an entry; a wall clock moved
//!   forwards shortens it.
//! * `active`: running time only. The persisted [`AgeState`] accumulates the
//!   running time of every boot; suspend and power-off do not count.
//!
//! The age of an entry never decreases between evaluations as long as every
//! evaluation is followed by [`AgeState::observe`] and the state is persisted
//! in the state directory as [`AGE_STATE_FILE`].

use std::sync::Arc;
use std::time::Duration;

use nurt_contracts::config::AgeClock;
use nurt_contracts::env::{BootId, Clock, ClockStamp, WallTime};
use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::fs::{AbsPath, FsWrite};
use nurt_contracts::stage::{CancelReason, CancelToken};
use serde::{Deserialize, Serialize};

use crate::manifest;

/// Name of the file that keeps [`AgeState`] in the state directory of the
/// account.
pub(crate) const AGE_STATE_FILE: &str = "age-state.json";

/// Persisted clock observations needed to evaluate entry age across clock
/// changes, suspend and reboots.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct AgeState {
    /// Effective wall time of the last observation.
    pub(crate) last_seen_wall: Option<WallTime>,
    /// Boot of the last observation.
    pub(crate) last_boot: Option<BootId>,
    /// Suspend-inclusive monotonic reading of the last observation.
    pub(crate) last_suspend_reading: Duration,
    /// Running-time monotonic reading of the last observation.
    pub(crate) last_active_reading: Duration,
    /// Running time accumulated over all boots up to the last observation.
    pub(crate) active_accumulated: Duration,
}

/// Clock readings recorded in an entry when it is committed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct EntryTimeBasis {
    /// Readings at commit.
    pub(crate) committed: ClockStamp,
    /// Effective wall time at commit (see [`AgeState::effective_wall`]).
    pub(crate) effective_wall: WallTime,
    /// Accumulated running time at commit (see [`AgeState::active_total`]).
    pub(crate) active_at_commit: Duration,
}

impl AgeState {
    /// Effective wall time at `now`.
    pub(crate) fn effective_wall(&self, now: &ClockStamp) -> WallTime {
        let Some(last) = self.last_seen_wall else {
            return now.wall;
        };
        let advanced = if self.same_boot(now) {
            last.saturating_add(
                now.since_boot_with_suspend
                    .saturating_sub(self.last_suspend_reading),
            )
        } else {
            last
        };
        now.wall.max(advanced)
    }

    /// Running time accumulated over all boots up to `now`.
    ///
    /// After a reboot the running time of the previous boot after its last
    /// observation is unknown and not counted, so entries measured by
    /// running time may live slightly longer, never shorter.
    pub(crate) fn active_total(&self, now: &ClockStamp) -> Duration {
        let current_boot = if self.same_boot(now) {
            now.since_boot_active
                .saturating_sub(self.last_active_reading)
        } else {
            now.since_boot_active
        };
        self.active_accumulated.saturating_add(current_boot)
    }

    /// Records the readings of `now`; a new boot closes the accumulation of
    /// the previous one.
    pub(crate) fn observe(&mut self, now: &ClockStamp) {
        let wall = self.effective_wall(now);
        let active = self.active_total(now);
        self.last_seen_wall = Some(wall);
        self.active_accumulated = active;
        self.last_boot = Some(now.boot.clone());
        self.last_suspend_reading = now.since_boot_with_suspend;
        self.last_active_reading = now.since_boot_active;
    }

    /// Content of [`AGE_STATE_FILE`].
    ///
    /// # Errors
    ///
    /// Returns `E_INTERNAL` when the state cannot be serialized, which does
    /// not happen for valid readings.
    pub(crate) fn encode(&self) -> Result<Vec<u8>> {
        serde_json::to_vec(self).map_err(|error| {
            Error::new(
                ErrorCode::Internal,
                format!("cannot serialize the trash age state: {error}"),
            )
        })
    }

    /// State read from the content of [`AGE_STATE_FILE`].
    ///
    /// # Errors
    ///
    /// Returns `E_IO` when the content is not a valid age state; the caller
    /// starts from an empty state.
    pub(crate) fn decode(bytes: &[u8]) -> Result<Self> {
        serde_json::from_slice(bytes).map_err(|error| {
            Error::new(
                ErrorCode::Io,
                format!("log age state is not valid and is reset: {error}"),
            )
        })
    }

    /// Returns whether the clock stamp belongs to the same boot as the stored state.
    fn same_boot(&self, now: &ClockStamp) -> bool {
        self.last_boot.as_ref() == Some(&now.boot)
    }
}

/// Evaluator of entry ages at one moment.
#[derive(Debug, Clone, Copy)]
pub(crate) struct AgeEvaluator<'a> {
    state: &'a AgeState,
    now: &'a ClockStamp,
}

impl<'a> AgeEvaluator<'a> {
    /// Evaluator at `now` with the persisted `state`.
    pub(crate) fn new(state: &'a AgeState, now: &'a ClockStamp) -> Self {
        Self { state, now }
    }

    /// Age of an entry committed with `basis`, measured by `clock`.
    pub(crate) fn age(&self, clock: AgeClock, basis: &EntryTimeBasis) -> Duration {
        match clock {
            AgeClock::Wall => {
                let wall = self
                    .state
                    .effective_wall(self.now)
                    .saturating_since(basis.effective_wall);
                let monotonic = if basis.committed.boot == self.now.boot {
                    self.now
                        .since_boot_with_suspend
                        .saturating_sub(basis.committed.since_boot_with_suspend)
                } else {
                    Duration::ZERO
                };
                wall.max(monotonic)
            }
            AgeClock::Active => self
                .state
                .active_total(self.now)
                .saturating_sub(basis.active_at_commit),
        }
    }
}

/// Clock whose stamps carry the effective wall time of the persisted
/// [`AgeState`].
///
/// An entry records the stamp of its commit as the basis of its age. With the
/// raw wall time, an entry committed after the wall clock was moved backwards
/// would start from a basis earlier than the effective wall time of the
/// log and appear older than it is. Stamps of this clock never fall below
/// the effective wall time, so the basis of every entry is monotonic.
pub(crate) struct EffectiveClock {
    inner: Arc<dyn Clock>,
    fs: Arc<dyn FsWrite>,
    state_file: Option<AbsPath>,
}

impl EffectiveClock {
    /// Clock over `inner` that reads the age state of `state_dir`.
    pub(crate) fn new(inner: Arc<dyn Clock>, fs: Arc<dyn FsWrite>, state_dir: &AbsPath) -> Self {
        Self {
            inner,
            fs,
            state_file: state_dir.join_name(AGE_STATE_FILE).ok(),
        }
    }

    /// Reads the age state from the state file when it exists.
    fn state(&self) -> Option<AgeState> {
        let file = self.state_file.as_ref()?;
        let content = manifest::read_bytes(self.fs.as_ref(), file).ok()?;
        AgeState::decode(&content).ok()
    }
}

impl Clock for EffectiveClock {
    /// Returns the current time of the inner clock.
    fn now(&self) -> WallTime {
        self.inner.now()
    }

    /// Returns the monotonic time of the inner clock.
    fn monotonic(&self) -> Duration {
        self.inner.monotonic()
    }

    /// Returns the stamp of the inner clock adjusted by the stored age state.
    fn stamp(&self) -> ClockStamp {
        let mut stamp = self.inner.stamp();
        if let Some(state) = self.state() {
            stamp.wall = state.effective_wall(&stamp);
        }
        stamp
    }

    /// Waits for the duration, honouring the cancellation token.
    fn sleep(
        &self,
        duration: Duration,
        cancel: &CancelToken,
    ) -> std::result::Result<(), CancelReason> {
        self.inner.sleep(duration, cancel)
    }
}

#[cfg(test)]
#[path = "tests/age.rs"]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
