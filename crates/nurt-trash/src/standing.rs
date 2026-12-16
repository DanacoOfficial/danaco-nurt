// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-trash::standing
// Responsibility:   The states of entries that the host decides: undone by inverse programs, expired as irreversible.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.11, 2026-12-15
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The states of entries that the host decides: an entry whose changes
//! outside the file system inverse programs reverted is `undone`, and an
//! entry that holds nothing to restore and carries reasons of
//! irreversibility is `expired` at once.
//!
//! Both are recorded in the entry itself, so `history`, its filters, its
//! limit and the choice of an `undo` without a number read them from the log.
//! Only an entry that is committed and holds no item that the log restores
//! is changed: the state of an entry with kept content stays with the log.

use nurt_contracts::error::{ErrorCode, Result};
use nurt_contracts::fs::FileLock;
use nurt_contracts::log::{EntryState, ExpiredEntry, ExpiryReason, OpId, UndoneCause};

use crate::catalog;
use crate::conflict;
use crate::history::{EntrySource, LogEntry};
use crate::retention::ctx::CtxStore;
use crate::retention::expiry::Snapshot;
use crate::store::LogCtx;
use crate::undo::UndoBackend;

/// The committed entry `op` that holds no item that the log restores.
///
/// # Errors
///
/// `E_LOG_NOOP` for an unknown entry, an entry in another state and an entry
/// with an item that the log restores.
fn settled_entry(ctx: &LogCtx, op: OpId) -> Result<LogEntry> {
    let entry = ctx
        .load(op)?
        .ok_or_else(|| conflict::noop_error(op, None))?;
    if entry.state != EntryState::Committed {
        return Err(conflict::noop_error(op, Some(entry.state)));
    }
    if entry.items.iter().any(|item| item.is_restorable()) {
        return Err(conflict::noop_error(op, Some(entry.state)).with_problem("restorable_items"));
    }
    Ok(entry)
}

/// The locks of every part of `entry`, so that no expiry pass reclaims it
/// while its state is written.
fn lock_parts(ctx: &LogCtx, entry: &LogEntry) -> Result<Vec<Box<dyn FileLock>>> {
    entry
        .volumes
        .iter()
        .map(|volume| catalog::lock_entry(ctx, volume, entry.op))
        .collect()
}

/// The entry `op` that [`mark_undone`] changes, `None` when it is already
/// undone.
///
/// # Errors
///
/// As [`settled_entry`].
fn undone_target(ctx: &LogCtx, op: OpId) -> Result<Option<LogEntry>> {
    match settled_entry(ctx, op) {
        Ok(entry) => Ok(Some(entry)),
        Err(error)
            if error.code() == ErrorCode::LogNoop
                && ctx
                    .load(op)?
                    .is_some_and(|found| found.state == EntryState::Undone) =>
        {
            Ok(None)
        }
        Err(error) => Err(error),
    }
}

/// Records that inverse programs undid the entry `op`; an entry that is
/// already undone is left as it is.
///
/// The entry is read again under the locks of its parts: between the first
/// reading and the locks an expiry pass or another undo may have changed
/// it, and the state is written only over the state read under the locks.
///
/// # Errors
///
/// As [`settled_entry`], and the error of the lock or of the file system.
pub(crate) fn mark_undone(ctx: &LogCtx, op: OpId) -> Result<()> {
    let Some(entry) = undone_target(ctx, op)? else {
        return Ok(());
    };
    let _locks = lock_parts(ctx, &entry)?;
    if undone_target(ctx, op)?.is_none() {
        return Ok(());
    }
    ctx.set_state(op, EntryState::Undone, Some(UndoneCause::Undo))
}

/// Expires at once the entry `op`, which holds nothing to restore, with
/// `reason`; the entry leaves its tombstone as any expired entry. Only the
/// entry itself is read: the call that made it waits for this, and the log of
/// a volume that many processes share may hold tens of thousands of entries.
///
/// The expiry takes the locks of the parts itself and moves each part only
/// when it is still there (`E_LOG_NOOP` of a part that another pass took is
/// skipped); an entry undone meanwhile is expirable as well, so the state
/// read before the locks only selects the entry.
///
/// # Errors
///
/// As [`settled_entry`], and the error of the expiry.
pub(crate) fn mark_expired(ctx: &LogCtx, op: OpId, reason: ExpiryReason) -> Result<()> {
    settled_entry(ctx, op)?;
    let store = CtxStore(ctx);
    let mut snapshot = Snapshot::load_entry(&store, op)?;
    snapshot.execute(&store, &[ExpiredEntry { op, reason }])?;
    Ok(())
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
