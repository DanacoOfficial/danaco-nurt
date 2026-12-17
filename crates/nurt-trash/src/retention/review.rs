// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-trash::retention::review
// Responsibility:   Stamp of the last expiry review of an account.
// Dependencies:     nurt_contracts, serde, serde_json
// Author:           Danaco Official
// Version:          0.1.12, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Stamp of the last expiry review of an account.
//!
//! The expiry review reads every entry of every log volume, so its cost
//! grows with the number of entries, including those of other accounts that
//! share the volume. A program that starts often must not pay it every time.
//! After a review the file [`REVIEW_FILE`] in the state directory records the
//! moment of the review and what the review depended on; the review of the
//! next start is skipped while the record still describes the present:
//!
//! * the boot is the same and less than the review interval has passed by the
//!   wall clock, which counts suspension; a wall clock that was set back, or
//!   forward by more than the interval, makes the review due. The monotonic
//!   readings of a clock stamp are not compared: a program takes them from its
//!   own start, so two programs cannot be compared by them;
//! * the operation index of the account has the length it had, so that the
//!   account made no operation since, and the step and size limits are not
//!   exceeded by any operation of its own;
//! * the retention settings are the ones that were in force.
//!
//! Any other case, including a missing or unreadable record, makes the review
//! due. Entries that other accounts add, and the age of the entries, can
//! exceed a limit during the interval; the next review expires them. The space
//! service runs the review in its own period and `trash.purge` and
//! `trash.limits` never consult the stamp.

use std::time::Duration;

use nurt_contracts::env::ClockStamp;
use nurt_contracts::error::{Error, ErrorCode, Result};
use serde::{Deserialize, Serialize};

use super::expiry::resolve_config;
use super::port::{Area, RetentionStore};

/// Name of the file in the state directory of the account that holds the
/// [`ReviewStamp`].
pub(crate) const REVIEW_FILE: &str = "review-stamp.json";

/// Basis of the 64-bit FNV-1a hash.
const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;

/// Prime of the 64-bit FNV-1a hash.
const FNV_PRIME: u64 = 0x0100_0000_01b3;

/// What the last review of an account depended on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ReviewStamp {
    /// Clock readings at the end of the review.
    pub(crate) at: ClockStamp,
    /// Length in bytes of the operation index of the account.
    pub(crate) index_len: u64,
    /// Hash of the retention settings in force.
    pub(crate) settings: u64,
}

/// Hash of `bytes`; stable across processes, unlike the hashers of the
/// standard library.
fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(FNV_OFFSET, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(FNV_PRIME)
    })
}

/// Converts the serialization error into an internal error.
fn internal(error: &serde_json::Error) -> Error {
    Error::new(
        ErrorCode::Internal,
        format!("cannot serialize the review stamp: {error}"),
    )
}

impl ReviewStamp {
    /// The present state of the store.
    ///
    /// # Errors
    ///
    /// Returns `E_CONFIG` for an invalid configuration and `E_IO` when the
    /// operation index cannot be inspected.
    pub(crate) fn observe(store: &dyn RetentionStore) -> Result<Self> {
        let resolved = resolve_config(store)?;
        let settings =
            serde_json::to_vec(&(&resolved.config.nurt_trash, &resolved.config.nurt_log))
                .map_err(|e| internal(&e))?;
        Ok(Self {
            at: store.clock(),
            index_len: store.index_len()?,
            settings: fnv1a(&settings),
        })
    }

    /// Whether a review that ended at `self` still covers the present state
    /// `now`, taken less than `interval` later.
    pub(crate) fn covers(&self, now: &Self, interval: Duration) -> bool {
        let elapsed_ns = now.at.wall.unix_nanos() - self.at.wall.unix_nanos();
        self.at.boot == now.at.boot
            && (0..i128::try_from(interval.as_nanos()).unwrap_or(i128::MAX)).contains(&elapsed_ns)
            && self.index_len == now.index_len
            && self.settings == now.settings
    }
}

/// Whether the recorded review still covers the present state; `false` for a
/// zero interval, a missing or unreadable record and a store that cannot be
/// inspected, so that the review runs.
pub(crate) fn is_fresh(store: &dyn RetentionStore, interval: Duration) -> bool {
    if interval.is_zero() {
        return false;
    }
    let Ok(Some(content)) = store.read_file(Area::State, REVIEW_FILE) else {
        return false;
    };
    let Ok(recorded) = serde_json::from_slice::<ReviewStamp>(&content) else {
        return false;
    };
    ReviewStamp::observe(store).is_ok_and(|now| recorded.covers(&now, interval))
}

/// Whether a review ended less than `interval` ago in the same boot, whatever
/// changed since; `false` for a zero interval and a missing or unreadable
/// record. A commit consults only the time, because every commit changes the
/// operation index that [`is_fresh`] compares.
pub(crate) fn is_recent(store: &dyn RetentionStore, interval: Duration) -> bool {
    if interval.is_zero() {
        return false;
    }
    let Ok(Some(content)) = store.read_file(Area::State, REVIEW_FILE) else {
        return false;
    };
    let Ok(recorded) = serde_json::from_slice::<ReviewStamp>(&content) else {
        return false;
    };
    let now = store.clock();
    let elapsed_ns = now.wall.unix_nanos() - recorded.at.wall.unix_nanos();
    recorded.at.boot == now.boot
        && (0..i128::try_from(interval.as_nanos()).unwrap_or(i128::MAX)).contains(&elapsed_ns)
}

/// Records a review that started at `started`, the state observed before the
/// review read the first entry. A commit made while the review ran changes
/// the operation index after that observation, so the record does not cover
/// it and the next review sees its entry; a state observed at the end would
/// claim entries that the review never read.
///
/// # Errors
///
/// Returns `E_IO` when the record cannot be written.
pub(crate) fn record(store: &dyn RetentionStore, started: &ReviewStamp) -> Result<()> {
    let content = serde_json::to_vec(started).map_err(|e| internal(&e))?;
    store.write_file(Area::State, REVIEW_FILE, &content)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use nurt_contracts::env::BootId;

    use super::{ReviewStamp, fnv1a};
    use crate::retention::testing::stamp_at;

    const INTERVAL: Duration = Duration::from_secs(60);

    /// Builds the review stamp from the time, the index length and the settings.
    fn stamp(secs: u64, index_len: u64, settings: u64) -> ReviewStamp {
        ReviewStamp {
            at: stamp_at(secs),
            index_len,
            settings,
        }
    }

    /// Covers the case: a review covers the interval that follows it.
    #[test]
    fn a_review_covers_the_interval_that_follows_it() {
        let last = stamp(100, 40, 7);
        assert!(last.covers(&stamp(100, 40, 7), INTERVAL));
        assert!(last.covers(&stamp(159, 40, 7), INTERVAL));
        assert!(!last.covers(&stamp(160, 40, 7), INTERVAL));
        assert!(!last.covers(&stamp(100, 40, 7), Duration::ZERO));
    }

    /// Covers the case: a review does not cover a clock that went back.
    #[test]
    fn a_review_does_not_cover_a_clock_that_went_back() {
        assert!(!stamp(100, 40, 7).covers(&stamp(99, 40, 7), INTERVAL));
    }

    /// Covers the case: an operation or a changed setting makes the review due.
    #[test]
    fn an_operation_or_a_changed_setting_makes_the_review_due() {
        let last = stamp(100, 40, 7);
        assert!(!last.covers(&stamp(110, 41, 7), INTERVAL));
        assert!(!last.covers(&stamp(110, 40, 8), INTERVAL));
    }

    /// Covers the case: a reboot makes the review due.
    #[test]
    fn a_reboot_makes_the_review_due() {
        let mut after = stamp(110, 40, 7);
        after.at.boot = BootId("boot-b".to_owned());
        assert!(!stamp(100, 40, 7).covers(&after, INTERVAL));
    }

    /// Covers the case: the hash of the settings is stable.
    #[test]
    fn the_hash_of_the_settings_is_stable() {
        assert_eq!(fnv1a(b""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(fnv1a(b"a"), 0xaf63_dc4c_8601_ec8c);
        assert_ne!(fnv1a(br#"{"max_ops":30}"#), fnv1a(br#"{"max_ops":31}"#));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
