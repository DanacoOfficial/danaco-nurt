// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-trash::retention::ctx::orphans
// Responsibility:   Removal of lock files that belong to no entry.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Removal of lock files that belong to no entry.
//!
//! The transaction of an entry holds `lock/<N>.lock`. A reclaim removes the
//! file together with the entry, but a log written before that removal
//! was added keeps one file for every entry ever reclaimed. [`discard`]
//! removes such files: a lock file is an orphan when no entry directory,
//! temporary entry directory, reclaim directory or pending marker carries its
//! number.
//!
//! A file is removed only when
//!
//! 1. it is older than [`GRACE`], so that the lock file of a transaction that
//!    has started a moment before is never examined;
//! 2. a non-blocking attempt to take its lock succeeds, so that a file in use
//!    is never removed;
//! 3. no entry carries its number once the lock is held.
//!
//! One pass examines at most the number of files it is given, so that the
//! start of a program does not grow with the number of orphans.

use std::collections::BTreeSet;
use std::time::Duration;

use nurt_contracts::error::Result;
use nurt_contracts::fs::{AbsPath, Follow, FsWrite, ScopePurpose, TxScope};
use nurt_contracts::log::OpId;

use super::{CtxStore, MAINTENANCE_OP, exists, list_names};
use crate::layout::{self, TrashLayout};
use crate::store::scope;

/// Age under which a lock file is never examined.
const GRACE: Duration = Duration::from_secs(600);

/// Nanoseconds in a second.
const NANOS_PER_SECOND: i128 = 1_000_000_000;

/// Operation number of a lock file name; `None` for any other name, including
/// the lock file of the log.
fn lock_number(name: &str) -> Option<OpId> {
    name.strip_suffix(layout::LOCK_SUFFIX)
        .and_then(layout::parse_entry_name)
}

/// Operation number of the name of an entry directory or of a temporary entry
/// directory.
fn entry_number(name: &str) -> Option<OpId> {
    layout::parse_entry_name(name.strip_suffix(layout::TMP_SUFFIX).unwrap_or(name))
}

/// Numbers carried by the directories of `dir`.
fn numbers_in(store: &CtxStore<'_>, dir: &AbsPath) -> Result<BTreeSet<OpId>> {
    Ok(list_names(store.fs(), dir)?
        .iter()
        .filter_map(|name| entry_number(name))
        .collect())
}

/// Numbers of every entry of the log: prepared, committed, being
/// reclaimed or marked as pending.
fn live_numbers(store: &CtxStore<'_>, log: &TrashLayout) -> Result<BTreeSet<OpId>> {
    let mut live = numbers_in(store, &log.ops_dir()?)?;
    live.append(&mut numbers_in(store, &log.reap_dir()?)?);
    live.append(&mut numbers_in(store, &log.pending_dir()?)?);
    Ok(live)
}

/// Whether some part of the log carries the number `op`.
fn has_entry(fs: &dyn FsWrite, log: &TrashLayout, op: OpId) -> bool {
    let paths = [
        log.entry(op).map(|entry| entry.dir().clone()),
        log.entry_tmp(op).map(|entry| entry.dir().clone()),
        log.reaped(op).map(|entry| entry.dir().clone()),
        log.pending(op),
    ];
    // A path that cannot be formed or inspected counts as taken, so that a
    // doubtful file is kept.
    paths.iter().any(|path| match path {
        Ok(path) => exists(fs, path).unwrap_or(true),
        Err(_) => true,
    })
}

/// Whether the file at `path` is older than [`GRACE`] by the wall clock.
fn aged(fs: &dyn FsWrite, path: &AbsPath, now_ns: i128) -> bool {
    let Ok(meta) = fs.metadata(path, Follow::NoFollow) else {
        return false;
    };
    let grace = i128::from(GRACE.as_secs()) * NANOS_PER_SECOND;
    now_ns.saturating_sub(i128::from(meta.modified_ns)) >= grace
}

/// Removes the lock file of `op` when nothing uses it. Returns whether the
/// file was removed.
fn discard_one(
    fs: &dyn FsWrite,
    log: &TrashLayout,
    scope: &TxScope,
    op: OpId,
    now_ns: i128,
) -> bool {
    let Ok(path) = log.entry_lock(op) else {
        return false;
    };
    if !aged(fs, &path, now_ns) {
        return false;
    }
    let Ok(lock) = fs.lock_exclusive_without_holders(&path, Duration::ZERO) else {
        return false;
    };
    let removed = !has_entry(fs, log, op) && fs.remove_file(scope, &path).is_ok();
    drop(lock);
    removed
}

/// Removes the orphaned lock files of the log of `volume`, examining at
/// most `limit` of them in ascending order of number. Returns the number of
/// files removed.
///
/// # Errors
///
/// Returns `E_NOT_FOUND` for a volume without an active log and `E_IO`
/// when a trash directory cannot be listed. A file that cannot be removed is
/// left for a later pass.
pub(super) fn discard(store: &CtxStore<'_>, volume: &AbsPath, limit: usize) -> Result<usize> {
    let log = store.log(volume)?;
    let fs = store.fs();
    let mut candidates: Vec<OpId> = list_names(fs, &log.lock_dir()?)?
        .iter()
        .filter_map(|name| lock_number(name))
        .collect();
    if limit == 0 || candidates.is_empty() {
        return Ok(0);
    }
    let live = live_numbers(store, &log)?;
    candidates.retain(|op| !live.contains(op));
    candidates.sort_unstable();
    let now_ns = store.0.clock.stamp().wall.unix_nanos();
    let scope = scope(MAINTENANCE_OP, ScopePurpose::Maintenance);
    Ok(candidates
        .into_iter()
        .take(limit)
        .filter(|op| discard_one(fs, &log, &scope, *op, now_ns))
        .count())
}

#[cfg(test)]
mod tests {
    use super::{entry_number, lock_number};
    use nurt_contracts::log::OpId;

    /// Covers the case: lock names carry the number of the entry.
    #[test]
    fn lock_names_carry_the_number_of_the_entry() {
        assert_eq!(lock_number("000000000018.lock"), Some(OpId(18)));
        assert_eq!(lock_number("journal.lock"), None);
        assert_eq!(lock_number("000000000018"), None);
        assert_eq!(lock_number("18.lock"), None);
        assert_eq!(lock_number("0000000000018.lock"), None);
    }

    /// Covers the case: entry names include the temporary directory.
    #[test]
    fn entry_names_include_the_temporary_directory() {
        assert_eq!(entry_number("000000000018"), Some(OpId(18)));
        assert_eq!(entry_number("000000000018.tmp"), Some(OpId(18)));
        assert_eq!(entry_number("000000000018.lock"), None);
        assert_eq!(entry_number("calibration"), None);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
