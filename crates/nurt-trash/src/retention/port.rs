// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-trash::retention::port
// Responsibility:   Access of retention to the log store.
// Dependencies:     nurt_contracts, nurt_fs
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-18
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Access of retention to the log store.
//!
//! Retention decides which entries expire and records tombstones; the store
//! owns the directory layout, the entry state files and the operation index.
//! [`RetentionStore`] is the boundary between the two.

use nurt_contracts::config::ConfigLayer;
use nurt_contracts::env::{ClockStamp, WallTime};
use nurt_contracts::error::Result;
use nurt_contracts::fs::{AbsPath, FileLock};
use nurt_contracts::log::{EntryState, ExpiryReason, InactiveReason, OpId, OpKind};
use nurt_contracts::report::Irreversible;
use nurt_fs::failpoint::FailPoint;

use super::age::EntryTimeBasis;
use crate::layout::INDEX_FILE;

/// A volume that has, or could have, a log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct VolumeFacts {
    /// Mount point.
    pub(crate) mount: AbsPath,
    /// Capacity in bytes (the account quota when smaller).
    pub(crate) capacity: u64,
    /// Free bytes available to the account (`F`), without the bytes held by
    /// the log.
    pub(crate) free: u64,
    /// Why the log is off on the volume; `None` when it is on.
    pub(crate) inactive: Option<InactiveReason>,
}

/// One part of an entry: the directory of the entry on one volume, under
/// `ops/` or, while it is reclaimed, under `reap/`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct EntryFacts {
    /// Operation number.
    pub(crate) op: OpId,
    /// Mount point of the volume.
    pub(crate) volume: AbsPath,
    /// Persistent state.
    pub(crate) state: EntryState,
    /// Reason recorded when the entry was moved to `reap/`.
    pub(crate) reason: Option<ExpiryReason>,
    /// Account that made the operation; `None` for entries written before
    /// the account was recorded.
    pub(crate) account: Option<String>,
    /// Kind of the operation.
    pub(crate) kind: OpKind,
    /// Session of the request that made the operation; `None` for a request
    /// without a session and for a reclaimed entry.
    pub(crate) session: Option<String>,
    /// Commit time as recorded in the manifest.
    pub(crate) time: WallTime,
    /// Clock readings at commit.
    pub(crate) basis: EntryTimeBasis,
    /// Number of items of the entry.
    pub(crate) files: u64,
    /// Logical bytes held.
    pub(crate) bytes_held: u64,
    /// Estimated physical bytes held, block sharing taken into account.
    pub(crate) bytes_physical: u64,
    /// Irreversible reasons recorded for the operation.
    pub(crate) irreversible: Vec<Irreversible>,
    /// The entry is pinned by `trash.pin`.
    pub(crate) pinned: bool,
    /// The operation was rolled back before it committed; reclaiming the
    /// entry leaves no tombstone.
    pub(crate) rolled_back: bool,
}

/// How an entry counts towards the step limit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StepKind {
    /// A changing operation, including operations with only external effects
    /// and the undo entry created after a failed verification; one step.
    Operation,
    /// An undo or redo requested by the user; one step unless
    /// `nurt-log.count_undo_as_op` is false.
    Undo,
    /// Log maintenance that does not count (`trash.limits` with user
    /// scope).
    NotCounted,
}

/// A committed entry of the account, from the operation index.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct StepMark {
    /// Operation number.
    pub(crate) op: OpId,
    /// Step class.
    pub(crate) kind: StepKind,
}

/// Directory a retention file belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Area<'a> {
    /// Trash directory of the volume with this mount point.
    Log(&'a AbsPath),
    /// State directory of the account.
    State,
}

/// Log store as seen by retention.
///
/// File names are relative to the area and use `/` as the separator.
pub(crate) trait RetentionStore {
    /// Configuration layers of the instance, including the project file.
    fn config_layers(&self) -> Vec<ConfigLayer>;

    /// Whether the project file is trusted.
    fn project_trusted(&self) -> bool;

    /// Current clock readings.
    fn clock(&self) -> ClockStamp;

    /// Volumes known to the log, ordered by mount point.
    ///
    /// # Errors
    ///
    /// Returns `E_IO` when the volume registry cannot be read.
    fn volumes(&self) -> Result<Vec<VolumeFacts>>;

    /// Volume containing `path`, including a volume whose log does not
    /// exist yet; `None` when the path is on no known volume. The default
    /// implementation knows no such volume.
    ///
    /// # Errors
    ///
    /// Returns `E_IO` when the volume cannot be inspected.
    fn volume_at(&self, _path: &AbsPath) -> Result<Option<VolumeFacts>> {
        Ok(None)
    }

    /// Entry parts of a volume in every state except `expired`.
    ///
    /// # Errors
    ///
    /// Returns `E_IO` when the trash directory cannot be read.
    fn entries(&self, volume: &AbsPath) -> Result<Vec<EntryFacts>>;

    /// Entry parts of a volume as an expiry review needs them. A review
    /// expires only the entries of the account, so the state of an entry made
    /// by another account need not be read: it counts as committed, which is
    /// enough for the bytes it holds. The default implementation returns
    /// [`RetentionStore::entries`].
    ///
    /// # Errors
    ///
    /// Returns `E_IO` when the trash directory cannot be read.
    fn review_entries(&self, volume: &AbsPath) -> Result<Vec<EntryFacts>> {
        self.entries(volume)
    }

    /// Parts of the entry `op` on a volume, in every state except `expired`;
    /// empty when the volume holds no part of it. The expiry of one entry
    /// reads only that entry, so its cost does not grow with the log. The
    /// default implementation filters [`RetentionStore::entries`].
    ///
    /// # Errors
    ///
    /// Returns `E_IO` when the entry cannot be read.
    fn entry_parts(&self, volume: &AbsPath, op: OpId) -> Result<Vec<EntryFacts>> {
        Ok(self
            .entries(volume)?
            .into_iter()
            .filter(|part| part.op == op)
            .collect())
    }

    /// Identifier of the account that runs the retention call, compared with
    /// `EntryFacts::account`; `None` when the store does not tell, and then
    /// every entry counts as the account's own.
    fn account_id(&self) -> Option<String> {
        None
    }

    /// Committed entries of the account with their step class, including
    /// entries that expired later.
    ///
    /// # Errors
    ///
    /// Returns `E_IO` when the operation index cannot be read.
    fn steps(&self) -> Result<Vec<StepMark>>;

    /// Takes the lock of entry `op` in the log of `volume`
    /// (`lock/<N>.lock`); released on drop.
    ///
    /// # Errors
    ///
    /// Returns `E_IO` when the lock cannot be taken in time.
    fn lock_entry(&self, volume: &AbsPath, op: OpId) -> Result<Box<dyn FileLock>>;

    /// Removes the lock files of the log of `volume` that belong to no
    /// entry and that no process holds, examining at most `limit` of them.
    /// Returns the number of files removed. The default implementation keeps
    /// no lock files and removes none.
    ///
    /// # Errors
    ///
    /// Returns `E_NOT_FOUND` for a volume without an active log and
    /// `E_IO` when a trash directory cannot be listed.
    fn discard_orphan_locks(&self, _volume: &AbsPath, _limit: usize) -> Result<usize> {
        Ok(0)
    }

    /// Removes the temporary files of atomic writes that a stopped process
    /// left in `area` and that are older than ten minutes, examining at most
    /// `limit` of them. Returns the number of files removed. The default
    /// implementation writes no such files and removes none.
    ///
    /// # Errors
    ///
    /// Returns `E_NOT_FOUND` for a volume without an active log and `E_IO`
    /// when the directory cannot be listed.
    fn discard_stale_temporaries(&self, _area: Area<'_>, _limit: usize) -> Result<usize> {
        Ok(0)
    }

    /// Renames `ops/<N>` to `reap/<N>` in one operation and records the
    /// state `expiring` with `reason`.
    ///
    /// # Errors
    ///
    /// Returns `E_IO` when the entry cannot be moved.
    fn begin_reap(&self, volume: &AbsPath, op: OpId, reason: ExpiryReason) -> Result<()>;

    /// Removes `reap/<N>` with its data; succeeds when it does not exist.
    ///
    /// # Errors
    ///
    /// Returns `E_IO` when the data cannot be removed.
    fn remove_reaped(&self, volume: &AbsPath, op: OpId) -> Result<()>;

    /// Reports a fault injection point.
    ///
    /// # Errors
    ///
    /// Returns the injected error, or an error that stops the caller at a
    /// simulated crash.
    fn hit(&self, point: FailPoint) -> Result<()>;

    /// Content of a file; `None` when it does not exist.
    ///
    /// # Errors
    ///
    /// Returns `E_IO` when the file exists and cannot be read.
    fn read_file(&self, area: Area<'_>, name: &str) -> Result<Option<Vec<u8>>>;

    /// Length in bytes of a file; `None` when it does not exist. The default
    /// implementation reads the file.
    ///
    /// # Errors
    ///
    /// Returns `E_IO` when the file exists and cannot be inspected.
    fn file_len(&self, area: Area<'_>, name: &str) -> Result<Option<u64>> {
        Ok(self
            .read_file(area, name)?
            .map(|content| u64::try_from(content.len()).unwrap_or(u64::MAX)))
    }

    /// Length in bytes of the operation index of the account, which every
    /// commit extends; zero when the index does not exist yet. The index is
    /// kept in the command log of the account, which need not be the state
    /// directory; the default implementation reads the file of that name in
    /// the state directory.
    ///
    /// # Errors
    ///
    /// Returns `E_IO` when the index exists and cannot be inspected.
    fn index_len(&self) -> Result<u64> {
        Ok(self.file_len(Area::State, INDEX_FILE)?.unwrap_or(0))
    }

    /// Replaces a file atomically and durably, creating its directory.
    ///
    /// # Errors
    ///
    /// Returns `E_IO` when the file cannot be written.
    fn write_file(&self, area: Area<'_>, name: &str, content: &[u8]) -> Result<()>;

    /// Removes a file; succeeds when it does not exist.
    ///
    /// # Errors
    ///
    /// Returns `E_IO` when the file cannot be removed.
    fn remove_file(&self, area: Area<'_>, name: &str) -> Result<()>;

    /// Names of the files in a directory; empty when it does not exist.
    ///
    /// # Errors
    ///
    /// Returns `E_IO` when the directory cannot be read.
    fn list_dir(&self, area: Area<'_>, dir: &str) -> Result<Vec<String>>;

    /// Appends one audit record to the retention audit log of the account.
    ///
    /// # Errors
    ///
    /// Returns `E_IO` when the log cannot be written.
    fn audit(&self, record: &serde_json::Value) -> Result<()>;

    /// Content of the user configuration file; `None` when it does not
    /// exist.
    ///
    /// # Errors
    ///
    /// Returns `E_IO` when the file exists and cannot be read.
    fn read_user_config(&self) -> Result<Option<String>>;

    /// Writes the user configuration file through a mutation transaction of
    /// kind `trash.limits` that does not count as a step.
    ///
    /// # Errors
    ///
    /// Returns `E_IO` when the file cannot be written.
    fn write_user_config(&self, content: &str) -> Result<OpId>;
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
