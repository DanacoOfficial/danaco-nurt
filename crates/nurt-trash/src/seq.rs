// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-trash::seq
// Responsibility:   Account-wide operation sequence.
// Dependencies:     nurt_contracts, nurt_fs
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Account-wide operation sequence.
//!
//! The file `seq` in the account state directory holds the last assigned
//! number as eight little-endian bytes followed by the CRC-32 of those bytes
//! in little-endian order. It is replaced atomically under the account lock.
//! When the file is missing or damaged, the sequence is rebuilt as the
//! largest number named by the account index or by any entry, temporary
//! entry, reclaimed entry, tombstone or marker of the known logs; a
//! number is never assigned twice. A recorded number below the largest number
//! named by a known log is raised to it, because the trash directory of
//! a volume can be shared by several state directories of one account.

use nurt_contracts::fs::{Durability, FsErrorKind, RenameMode, ScopePurpose};
use nurt_contracts::log::OpId;
use nurt_fs::failpoint::FailPoint;
pub(crate) use nurt_log::sequence::{decode, encode};

use crate::layout;
use crate::manifest::{self, ReadError};
use crate::store::{self, Fault, LogCtx};

/// Hint of the temporary file name of a sequence update.
const TEMP_HINT: &str = ".seq";

/// Assigns the next operation number. The caller holds the account lock.
///
/// Fails when the sequence file cannot be read, rebuilt or replaced; the
/// caller then records the operation without a log.
pub(crate) fn allocate(ctx: &LogCtx) -> Result<OpId, Fault> {
    let path = ctx.state.seq()?;
    let current = match manifest::read_bytes(ctx.fs.as_ref(), &path) {
        // A trash directory is named by the volume, not by the state
        // directory, so entries of another state directory of the account
        // can hold numbers above the recorded one.
        Ok(bytes) => match decode(&bytes) {
            Some(op) => op.max(log_highest(ctx)?),
            None => rebuild(ctx)?,
        },
        Err(error) if error.kind == FsErrorKind::NotFound => rebuild(ctx)?,
        Err(error) => return Err(error.into()),
    };
    ctx.hit(FailPoint::SeqBefore, None)?;
    let next = OpId(current.0.saturating_add(1));
    let scope = store::scope(next, ScopePurpose::Maintenance);
    // The temporary file lies next to the sequence file: the command log may
    // be on another volume than the state directory, and a rename does not
    // cross volumes.
    let root = ctx.state.log();
    let mut handle = ctx.fs.create_temp_in(&scope, root, TEMP_HINT)?;
    let temp = handle.path().clone();
    let replaced = manifest::write_all(handle.as_mut(), &encode(next))
        .map_err(Fault::from)
        .and_then(|()| ctx.hit(FailPoint::SeqWritten, None))
        .and_then(|()| Ok(handle.sync(Durability::Full)?))
        .and_then(|()| {
            drop(handle);
            Ok(ctx.fs.rename(&scope, &temp, &path, RenameMode::Replace)?)
        });
    match replaced {
        Ok(()) => {}
        Err(Fault::Halt) => return Err(Fault::Halt),
        Err(fault) => {
            ctx.fs.remove_file(&scope, &temp).ok();
            return Err(fault);
        }
    }
    ctx.fs.sync_dir(&scope, root)?;
    Ok(next)
}

/// Largest number named by the account index or by any known log.
fn rebuild(ctx: &LogCtx) -> Result<OpId, Fault> {
    let index = ctx.state.index()?;
    let rows = manifest::read_index(ctx.fs.as_ref(), &index).map_err(|error| match error {
        ReadError::Fs(error) => Fault::Fs(error),
        ReadError::Format(_) => Fault::Fs(nurt_contracts::fs::FsError::new(
            FsErrorKind::Io,
            "read_index",
            Some(index.as_path()),
        )),
    })?;
    let highest = rows.iter().map(|row| row.op).max().unwrap_or(OpId(0));
    Ok(highest.max(log_highest(ctx)?))
}

/// Largest number named by any known trash directory; zero when they name
/// none.
fn log_highest(ctx: &LogCtx) -> Result<OpId, Fault> {
    let mut highest = OpId(0);
    for log in ctx.active_logs() {
        if let Some(op) = layout::highest_number(ctx.fs.as_ref(), &log)? {
            highest = highest.max(op);
        }
    }
    Ok(highest)
}

#[cfg(test)]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
