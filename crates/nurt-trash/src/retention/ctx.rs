// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-trash::retention::ctx
// Responsibility:   Retention over the shared context of the log store.
// Dependencies:     nurt_contracts, nurt_fs, serde_json
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-18
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Retention over the shared context of the log store.
//!
//! [`CtxStore`] gives retention access to the trash directories and the
//! state directory of the account through the layout and file formats of the
//! store. An entry moved to the reclaim area carries the reason of its expiry
//! in the file [`EXPIRY_FILE`], written into the entry directory before the
//! rename, so that the move and the reason become durable together.

use std::cell::OnceCell;
use std::collections::{BTreeMap, BTreeSet};
use std::io::{Seek, SeekFrom};

use nurt_contracts::bound::{BoundDocument, BoundProgram};
use nurt_contracts::config::ConfigLayer;
use nurt_contracts::env::ClockStamp;
use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::fs::{
    AbsPath, Durability, FileLock, Follow, FsError, FsErrorKind, FsResult, FsWrite, RenameMode,
    ScopePurpose, TxScope,
};
use nurt_contracts::log::{
    BeginRequest, Eligibility, EntryState, ExpiryReason, FileOp, InactiveReason, OpId, OpKind,
    PreserveMode, ServiceLiveness, UndoneCause, apply_ops,
};
use nurt_fs::failpoint::FailPoint;

use super::age::{AGE_STATE_FILE, AgeState, EntryTimeBasis};
use super::port::{Area, EntryFacts, RetentionStore, StepKind, StepMark, VolumeFacts};
use super::tomb;
use crate::layout::{self, EntryLayout, TrashLayout};
use crate::manifest::{self, Manifest, ReadError, StateRecord};
use crate::pin::PinSet;
use crate::store::{Fault, LogCtx, scope};
use crate::{recovery, tx};

mod orphans;
mod temporaries;

/// File in the entry directory that records why the entry expires.
pub(crate) const EXPIRY_FILE: &str = "EXPIRY";

/// Audit records of retention (`trash.purge`) in the state directory.
pub(crate) const AUDIT_FILE: &str = "journal-audit.jsonl";

/// Permission bits of directories created for retention files and for the
/// user configuration file.
const DIR_MODE: u32 = 0o700;

/// Kind of the entry that records a change of the user configuration file.
const LIMITS_KIND: &str = "trash.limits";

/// Catalog and correction revision recorded for the program of a log
/// maintenance entry, which is not bound from a catalog.
const NO_REVISION: &str = "";

/// Workers removing the data of one reclaimed entry; reclaim of large
/// entries in parallel belongs to the space service.
const REMOVE_PARALLELISM: usize = 1;

/// Operation number of scopes that maintain files outside any entry.
const MAINTENANCE_OP: OpId = OpId(0);

/// Kinds of the undo and redo entries, which count as steps only with
/// `nurt-log.count_undo_as_op`.
const UNDO_KINDS: [&str; 2] = ["undo", "redo"];

/// Log store context seen through [`RetentionStore`].
pub(crate) struct CtxStore<'a>(pub(crate) &'a LogCtx);

impl CtxStore<'_> {
    /// Removes the lock file of an entry whose data was removed. The caller
    /// holds the lock; nothing is left for the lock to protect, and without
    /// this every reclaimed entry would leave one file in `lock/` for good.
    /// A failure is ignored: a file left behind is locked again by a later
    /// holder and is harmless.
    fn discard_entry_lock(&self, layout: &TrashLayout, scope: &TxScope, op: OpId) {
        if let Ok(lock) = layout.entry_lock(op) {
            self.fs().remove_file(scope, &lock).ok();
        }
    }

    /// Returns the write access to the file system.
    fn fs(&self) -> &dyn FsWrite {
        self.0.fs.as_ref()
    }

    /// Returns the layout of the active log on the volume `volume`.
    ///
    /// # Errors
    ///
    /// Returns a not-found error when the volume has no active log, or the error of looking up a volume.
    fn log(&self, volume: &AbsPath) -> Result<TrashLayout> {
        for layout in self.0.active_logs() {
            if &self.0.fs.volume(layout.root())?.mount == volume {
                return Ok(layout);
            }
        }
        Err(Error::new(
            ErrorCode::NotFound,
            format!("the volume {volume} has no active log"),
        ))
    }

    /// Returns the path of the file `name` in the given area, which is the trash directory of a volume or the state directory.
    ///
    /// # Errors
    ///
    /// Returns an error when the volume has no active log or when a segment of the name is invalid.
    fn path(&self, area: Area<'_>, name: &str) -> Result<AbsPath> {
        let mut path = match area {
            Area::Log(volume) => self.log(volume)?.root().clone(),
            Area::State => self.0.state.root().clone(),
        };
        for segment in name.split('/') {
            path = path.join_name(segment)?;
        }
        Ok(path)
    }

    /// Ensures that the directory exists.
    fn ensure_dir(&self, dir: &AbsPath) -> Result<()> {
        let scope = scope(MAINTENANCE_OP, ScopePurpose::Maintenance);
        match self.fs().create_dir(&scope, dir, DIR_MODE) {
            Ok(()) => Ok(()),
            Err(error) if error.kind == FsErrorKind::Exists => Ok(()),
            Err(error) => Err(error.into()),
        }
    }

    /// Reads the age state from the state area.
    fn age_state(&self) -> Result<AgeState> {
        Ok(match self.read_file(Area::State, AGE_STATE_FILE)? {
            Some(content) => AgeState::decode(&content).unwrap_or_default(),
            None => AgeState::default(),
        })
    }

    /// Pins of a trash directory and whether its pin file is damaged. The
    /// pins of a damaged file are unknown, so the caller keeps every entry.
    fn pins(&self, layout: &TrashLayout) -> Result<(PinSet, bool)> {
        match manifest::read_bytes(self.fs(), &layout.pins()?) {
            Ok(content) => Ok(match PinSet::parse(&content) {
                Ok(pins) => (pins, false),
                Err(_) => (PinSet::default(), true),
            }),
            Err(error) if error.kind == FsErrorKind::NotFound => Ok((PinSet::default(), false)),
            Err(error) => Err(error.into()),
        }
    }

    /// State of an entry and whether it was rolled back before its commit;
    /// `None` for an entry whose state file is gone.
    fn entry_state(
        &self,
        entry: &EntryLayout,
        op: OpId,
        commits: &Commits<'_>,
    ) -> Result<Option<(EntryState, bool)>> {
        match manifest::read_state(self.fs(), &entry.state()?) {
            Ok(record) => Ok(Some((record.state, commits.rolled_back(op, &record)))),
            Err(ReadError::Format(_)) => Ok(Some((EntryState::Corrupt, false))),
            Err(error) => read_error(error).map_or(Ok(None), Err),
        }
    }

    /// Entry parts of a volume, or with `only` the parts of that entry alone,
    /// read without listing the other entries. With `review` the state file of
    /// an entry made by another account is not read: the review does not
    /// expire such an entry and counts its bytes as held whatever its state
    /// is, so the entry is taken as committed.
    fn collect_entries(
        &self,
        volume: &AbsPath,
        review: bool,
        only: Option<OpId>,
    ) -> Result<Vec<EntryFacts>> {
        let layout = self.log(volume)?;
        let now = self.0.clock.stamp();
        let age = self.age_state()?;
        let (pins, pins_damaged) = self.pins(&layout)?;
        let fs = self.fs();
        let account = self.0.state.account_id();
        let commits = Commits::new(self.0);
        let mut entries = Vec::new();
        let ops_dir = layout.ops_dir()?;
        let listed = match only {
            Some(op) => vec![op],
            None => layout::entries(fs, &layout)?,
        };
        for op in listed {
            let entry = EntryLayout::new(ops_dir.join_name(&layout::entry_name(op))?);
            // The manifest is read first: an entry directory without a usable
            // manifest is skipped, so its state file is never opened.
            let manifest = match manifest::read_manifest(fs, &entry.manifest()?) {
                Ok(manifest) => manifest,
                Err(error) => match read_error(error) {
                    Some(error) => return Err(error),
                    None => continue,
                },
            };
            let foreign = manifest
                .account
                .as_deref()
                .is_some_and(|owner| owner != account);
            let state = if review && foreign {
                Some((EntryState::Committed, false))
            } else {
                self.entry_state(&entry, op, &commits)?
            };
            let Some((state, rolled_back)) = state else {
                continue;
            };
            let part = PartState {
                volume,
                op,
                state,
                reason: None,
                pinned: pins_damaged || pins.is_pinned(op, now.wall),
                rolled_back,
            };
            entries.push(facts_of(
                &part,
                &manifest,
                basis_of(&manifest.time_basis, &age, &now),
            ));
        }
        let reaped = self.reaped_ops(&layout)?;
        for op in reaped
            .into_iter()
            .filter(|op| only.is_none_or(|only| only == *op))
        {
            let entry = layout.reaped(op)?;
            let rolled_back = manifest::read_state(fs, &entry.state()?)
                .is_ok_and(|record| commits.rolled_back(op, &record));
            let part = PartState {
                volume,
                op,
                state: EntryState::Expiring,
                reason: self.reason(&entry)?,
                pinned: false,
                rolled_back,
            };
            match manifest::read_manifest(fs, &entry.manifest()?) {
                Ok(manifest) => {
                    let basis = basis_of(&manifest.time_basis, &age, &now);
                    entries.push(facts_of(&part, &manifest, basis));
                }
                Err(error) => {
                    if let Some(error) = read_error(error) {
                        return Err(error);
                    }
                    if let Some(tombstone) = tomb::read(self, volume, op)? {
                        entries.push(facts_of_tombstone(&part, &tombstone, &now));
                    }
                }
            }
        }
        Ok(entries)
    }

    /// Lists the numbers of the entries in the reap directory of `layout`, in ascending order.
    ///
    /// # Errors
    ///
    /// Returns the error of listing the reap directory.
    fn reaped_ops(&self, layout: &TrashLayout) -> Result<Vec<OpId>> {
        let mut ops: Vec<OpId> = list_names(self.fs(), &layout.reap_dir()?)?
            .iter()
            .filter_map(|name| layout::parse_entry_name(name))
            .collect();
        ops.sort_unstable();
        Ok(ops)
    }

    /// Returns the reason why the entry expired, when it did.
    fn reason(&self, entry: &EntryLayout) -> Result<Option<ExpiryReason>> {
        match manifest::read_bytes(self.fs(), &entry.dir().join_name(EXPIRY_FILE)?) {
            Ok(content) => Ok(parse_reason(&content)),
            Err(error) if error.kind == FsErrorKind::NotFound => Ok(None),
            Err(error) => Err(error.into()),
        }
    }

    /// Returns the path of the user configuration file.
    fn user_config(&self) -> Result<AbsPath> {
        self.0
            .limits
            .user_config()
            .ok_or_else(user_config_unavailable)
    }

    /// Directories above `path` that do not exist, outermost first.
    fn missing_parents(&self, path: &AbsPath) -> Result<Vec<AbsPath>> {
        let mut missing = Vec::new();
        let mut current = path.parent();
        while let Some(dir) = current {
            if exists(self.fs(), &dir)? {
                break;
            }
            current = dir.parent();
            missing.push(dir);
        }
        missing.reverse();
        Ok(missing)
    }
}

/// Decides which entries were rolled back before their commit.
///
/// Such an entry is not an operation of the log: `history` does not list
/// it, `log.status` does not count it, its removal writes no tombstone and
/// expiry does not report it. The decision is the same for every caller. An
/// entry in the state `undone` was rolled back before the commit exactly when
/// the account index has no row for it, because the row is written at commit;
/// an entry undone after its commit, by `undo` or by a rollback of a committed
/// entry, keeps its row. The index is read at most once and only for entries
/// in the state `undone`; when it cannot be read no entry is hidden.
pub(crate) struct Commits<'a> {
    ctx: &'a LogCtx,
    committed: OnceCell<Option<BTreeSet<OpId>>>,
}

impl<'a> Commits<'a> {
    /// Decision source for the log of `ctx`.
    pub(crate) fn new(ctx: &'a LogCtx) -> Self {
        Self {
            ctx,
            committed: OnceCell::new(),
        }
    }

    /// Whether the entry `op` with the state `record` was rolled back before
    /// its commit.
    pub(crate) fn rolled_back(&self, op: OpId, record: &StateRecord) -> bool {
        if record.state != EntryState::Undone
            || record.after_commit
            || record.cause == Some(UndoneCause::Undo)
        {
            return false;
        }
        self.committed
            .get_or_init(|| self.read())
            .as_ref()
            .is_some_and(|committed| !committed.contains(&op))
    }

    /// Reads the set of the operations that the index lists.
    fn read(&self) -> Option<BTreeSet<OpId>> {
        let index = self.ctx.state.index().ok()?;
        let rows = manifest::read_index(self.ctx.fs.as_ref(), &index).ok()?;
        Some(rows.into_iter().map(|row| row.op).collect())
    }
}

/// What the store knows about one entry part besides its manifest.
struct PartState<'a> {
    volume: &'a AbsPath,
    op: OpId,
    state: EntryState,
    reason: Option<ExpiryReason>,
    pinned: bool,
    rolled_back: bool,
}

/// Builds the facts of the entry from the part, the manifest and the time basis.
fn facts_of(part: &PartState<'_>, manifest: &Manifest, basis: EntryTimeBasis) -> EntryFacts {
    let mut irreversible: Vec<_> = Vec::new();
    for reason in manifest
        .irreversible
        .iter()
        .map(|entry| entry.reason)
        .chain(
            manifest
                .targets
                .iter()
                .filter_map(|target| target.irreversible),
        )
    {
        if !irreversible.contains(&reason) {
            irreversible.push(reason);
        }
    }
    EntryFacts {
        op: part.op,
        volume: part.volume.clone(),
        state: part.state,
        reason: part.reason,
        account: manifest.account.clone(),
        kind: manifest.kind.clone(),
        session: manifest.session.as_ref().map(|session| session.0.clone()),
        time: manifest.time,
        basis,
        files: u64::try_from(manifest.targets.len()).unwrap_or(u64::MAX),
        bytes_held: manifest.bytes_held,
        bytes_physical: manifest
            .targets
            .iter()
            .filter(|target| target.before.store != PreserveMode::Clone)
            .map(|target| target.bytes_held)
            .sum(),
        irreversible,
        pinned: part.pinned,
        rolled_back: part.rolled_back,
    }
}

/// Facts of a reclaimed part whose manifest is already removed, from its
/// tombstone.
fn facts_of_tombstone(
    part: &PartState<'_>,
    tombstone: &tomb::Tombstone,
    now: &ClockStamp,
) -> EntryFacts {
    EntryFacts {
        op: part.op,
        volume: part.volume.clone(),
        state: part.state,
        reason: part.reason.or(Some(tombstone.reason)),
        account: tombstone.account.clone(),
        kind: tombstone.kind.clone(),
        session: None,
        time: tombstone.time,
        basis: EntryTimeBasis {
            committed: now.clone(),
            effective_wall: tombstone.time,
            active_at_commit: now.since_boot_active,
        },
        files: tombstone.files,
        bytes_held: tombstone.bytes,
        bytes_physical: 0,
        irreversible: tombstone.irreversible.clone(),
        pinned: false,
        rolled_back: false,
    }
}

/// Time basis of an entry from the clock readings recorded at commit.
///
/// The running time accumulated at commit is derived from the persisted age
/// state: exactly for an entry of the current boot, and from the start of
/// the current boot otherwise, so that an entry measured by running time
/// never expires earlier than its real running age.
fn basis_of(committed: &ClockStamp, age: &AgeState, now: &ClockStamp) -> EntryTimeBasis {
    let total = age.active_total(now);
    let since_commit = if committed.boot == now.boot {
        now.since_boot_active
            .saturating_sub(committed.since_boot_active)
    } else {
        now.since_boot_active
    };
    EntryTimeBasis {
        committed: committed.clone(),
        effective_wall: committed.wall,
        active_at_commit: total.saturating_sub(since_commit),
    }
}

/// Content of the file [`EXPIRY_FILE`] for `reason`.
pub(crate) fn reason_text(reason: ExpiryReason) -> String {
    match serde_json::to_value(reason) {
        Ok(serde_json::Value::String(name)) => format!("{name}\n"),
        _ => String::new(),
    }
}

/// Parses the expiry reason from the content.
fn parse_reason(content: &[u8]) -> Option<ExpiryReason> {
    let text = std::str::from_utf8(content).ok()?.trim_end();
    serde_json::from_value(serde_json::Value::String(text.to_owned())).ok()
}

/// Returns the names of the entries of the directory.
fn list_names(fs: &dyn FsWrite, dir: &AbsPath) -> Result<Vec<String>> {
    let entries = match fs.read_dir(dir) {
        Ok(entries) => entries,
        Err(error) if error.kind == FsErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error.into()),
    };
    let mut names = Vec::new();
    for entry in entries {
        names.push(entry?.name.to_string_lossy().into_owned());
    }
    Ok(names)
}

/// Returns whether the path exists.
fn exists(fs: &dyn FsWrite, path: &AbsPath) -> FsResult<bool> {
    match fs.metadata(path, Follow::NoFollow) {
        Ok(_) => Ok(true),
        Err(error) if error.kind == FsErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

/// Converts the read error into an error, ignoring the missing file.
fn read_error(error: ReadError) -> Option<Error> {
    match error {
        ReadError::Fs(error) if error.kind == FsErrorKind::NotFound => None,
        ReadError::Format(_) => None,
        ReadError::Fs(error) => Some(error.into()),
    }
}

impl RetentionStore for CtxStore<'_> {
    /// Returns the identifier of the account.
    fn account_id(&self) -> Option<String> {
        Some(self.0.state.account_id())
    }

    /// Returns the configuration layers of the limits.
    fn config_layers(&self) -> Vec<ConfigLayer> {
        self.0.limits.layers()
    }

    /// Returns whether the project configuration is trusted.
    fn project_trusted(&self) -> bool {
        self.0.limits.project_trusted()
    }

    /// Returns the stamp of the clock.
    fn clock(&self) -> ClockStamp {
        self.0.clock.stamp()
    }

    /// Returns the facts of the volume that holds the path.
    fn volume_at(&self, path: &AbsPath) -> Result<Option<VolumeFacts>> {
        let info = match self.0.fs.volume(path) {
            Ok(info) => info,
            Err(error) if error.kind == FsErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error.into()),
        };
        let space = self.0.fs.space(&info.id)?;
        let inactive = if self.0.admission.liveness() == ServiceLiveness::Down {
            Some(InactiveReason::ServiceDown)
        } else if let Eligibility::Inactive(reason) = self.0.admission.eligibility(&info) {
            Some(reason)
        } else {
            None
        };
        Ok(Some(VolumeFacts {
            mount: info.mount,
            capacity: space.total,
            free: space.available,
            inactive,
        }))
    }

    /// Lists the volumes with an active log together with their capacity and free space, and marks them inactive while the space service is down.
    ///
    /// # Errors
    ///
    /// Returns the error of looking up a volume or of reading its space.
    fn volumes(&self) -> Result<Vec<VolumeFacts>> {
        let inactive = (self.0.admission.liveness() == ServiceLiveness::Down)
            .then_some(InactiveReason::ServiceDown);
        let mut volumes: BTreeMap<AbsPath, VolumeFacts> = BTreeMap::new();
        for layout in self.0.active_logs() {
            let info = self.0.fs.volume(layout.root())?;
            let space = self.0.fs.space(&info.id)?;
            volumes.insert(
                info.mount.clone(),
                VolumeFacts {
                    mount: info.mount,
                    capacity: space.total,
                    free: space.available,
                    inactive,
                },
            );
        }
        Ok(volumes.into_values().collect())
    }

    /// Returns the facts of the entries of the volume.
    fn entries(&self, volume: &AbsPath) -> Result<Vec<EntryFacts>> {
        self.collect_entries(volume, false, None)
    }

    /// Returns the facts of the entries of the volume for the review.
    fn review_entries(&self, volume: &AbsPath) -> Result<Vec<EntryFacts>> {
        self.collect_entries(volume, true, None)
    }

    /// Returns the facts of the parts of the entry `op` on the volume.
    fn entry_parts(&self, volume: &AbsPath, op: OpId) -> Result<Vec<EntryFacts>> {
        self.collect_entries(volume, false, Some(op))
    }

    /// Returns the length of the file in the area when it exists.
    fn file_len(&self, area: Area<'_>, name: &str) -> Result<Option<u64>> {
        match self
            .fs()
            .metadata(&self.path(area, name)?, Follow::NoFollow)
        {
            Ok(meta) => Ok(Some(meta.size)),
            Err(error) if error.kind == FsErrorKind::NotFound => Ok(None),
            Err(error) => Err(error.into()),
        }
    }

    /// Returns the length of the operation index in the command log of the
    /// account.
    fn index_len(&self) -> Result<u64> {
        match self.fs().metadata(&self.0.state.index()?, Follow::NoFollow) {
            Ok(meta) => Ok(meta.size),
            Err(error) if error.kind == FsErrorKind::NotFound => Ok(0),
            Err(error) => Err(error.into()),
        }
    }

    /// Returns the step marks recorded in the index.
    fn steps(&self) -> Result<Vec<StepMark>> {
        let rows = manifest::read_index(self.fs(), &self.0.state.index()?)?;
        Ok(rows
            .into_iter()
            .map(|row| StepMark {
                op: row.op,
                kind: if !row.counts_as_step {
                    StepKind::NotCounted
                } else if UNDO_KINDS.contains(&row.kind.command.as_str()) {
                    StepKind::Undo
                } else {
                    StepKind::Operation
                },
            })
            .collect())
    }

    /// Locks the entry `op` of `volume` exclusively and returns the lock.
    ///
    /// # Errors
    ///
    /// Returns an error when the volume has no active log, when the lock directory cannot be created or when the lock cannot be taken.
    fn lock_entry(&self, volume: &AbsPath, op: OpId) -> Result<Box<dyn FileLock>> {
        let layout = self.log(volume)?;
        self.ensure_dir(&layout.lock_dir()?)?;
        Ok(self
            .fs()
            .lock_exclusive(&layout.entry_lock(op)?, self.0.settings.lock_timeout)?)
    }

    /// Discards the orphan locks of the volume up to the limit.
    fn discard_orphan_locks(&self, volume: &AbsPath, limit: usize) -> Result<usize> {
        orphans::discard(self, volume, limit)
    }

    /// Discards the stale temporary files of atomic writes of the area up to the limit.
    fn discard_stale_temporaries(&self, area: Area<'_>, limit: usize) -> Result<usize> {
        temporaries::discard(self, area, limit)
    }

    /// Begins the reap of the entry `op` of `volume`: records the reason, moves the entry to the reap directory and marks it as expiring unless it was rolled back; an entry that is already reaped is accepted.
    ///
    /// # Errors
    ///
    /// Returns a no-op error when the entry exists neither in the log nor in the reap directory, or the error of writing, renaming or syncing.
    fn begin_reap(&self, volume: &AbsPath, op: OpId, reason: ExpiryReason) -> Result<()> {
        let layout = self.log(volume)?;
        let entry = layout.entry(op)?;
        let reaped = layout.reaped(op)?;
        let fs = self.fs();
        let scope = scope(op, ScopePurpose::Reclaim);
        if !exists(fs, entry.dir())? {
            if exists(fs, reaped.dir())? {
                return Ok(());
            }
            return Err(Error::new(
                ErrorCode::LogNoop,
                format!("entry {} does not exist on {volume}", op.0),
            ));
        }
        manifest::write_atomic(
            fs,
            &scope,
            entry.dir(),
            &entry.dir().join_name(EXPIRY_FILE)?,
            reason_text(reason).as_bytes(),
        )?;
        let reap_dir = layout.reap_dir()?;
        self.ensure_dir(&reap_dir)?;
        fs.rename(&scope, entry.dir(), reaped.dir(), RenameMode::NoReplace)?;
        crate::blob::sync_parents(fs, &scope, &[entry.dir(), reaped.dir(), &reap_dir])?;
        let rolled_back = manifest::read_state(fs, &reaped.state()?)
            .is_ok_and(|record| Commits::new(self.0).rolled_back(op, &record));
        if !rolled_back {
            manifest::write_state(
                fs,
                &scope,
                reaped.dir(),
                &reaped.state()?,
                StateRecord::new(EntryState::Expiring),
            )?;
        }
        Ok(())
    }

    /// Removes the reaped entry `op` of `volume`: releases its rescued content, removes its tree and its lock, and syncs the reap directory.
    ///
    /// # Errors
    ///
    /// Returns the error of the volume lookup, of removing the tree or of syncing the directory.
    fn remove_reaped(&self, volume: &AbsPath, op: OpId) -> Result<()> {
        let layout = self.log(volume)?;
        let reaped = layout.reaped(op)?;
        let scope = scope(op, ScopePurpose::Reclaim);
        if let Ok(recorded) = manifest::read_manifest(self.fs(), &reaped.manifest()?) {
            crate::rescue::release_entry(self.fs(), &scope, &recorded);
        }
        match self
            .fs()
            .remove_tree(&scope, reaped.dir(), REMOVE_PARALLELISM)
        {
            Ok(_) => {}
            Err(error) if error.kind == FsErrorKind::NotFound => {
                self.discard_entry_lock(&layout, &scope, op);
                return Ok(());
            }
            Err(error) => return Err(error.into()),
        }
        self.discard_entry_lock(&layout, &scope, op);
        Ok(self.fs().sync_dir(&scope, &layout.reap_dir()?)?)
    }

    /// Triggers the fail point of the tests.
    fn hit(&self, point: FailPoint) -> Result<()> {
        self.0.hit(point, None).map_err(|fault| match fault {
            Fault::Fs(error) => error.into(),
            Fault::Halt => Error::new(
                ErrorCode::Internal,
                format!("stopped at the simulated crash point {}", point.as_str()),
            ),
        })
    }

    /// Reads the file of the area when it exists.
    fn read_file(&self, area: Area<'_>, name: &str) -> Result<Option<Vec<u8>>> {
        match manifest::read_bytes(self.fs(), &self.path(area, name)?) {
            Ok(content) => Ok(Some(content)),
            Err(error) if error.kind == FsErrorKind::NotFound => Ok(None),
            Err(error) => Err(error.into()),
        }
    }

    /// Writes the content to the file of the area.
    fn write_file(&self, area: Area<'_>, name: &str, content: &[u8]) -> Result<()> {
        let path = self.path(area, name)?;
        let parent = path.parent().ok_or_else(|| {
            Error::from(FsError::new(
                FsErrorKind::InvalidPath,
                "write_file",
                Some(path.as_path()),
            ))
        })?;
        self.ensure_dir(&parent)?;
        let scope = scope(MAINTENANCE_OP, ScopePurpose::Maintenance);
        Ok(manifest::write_atomic(
            self.fs(),
            &scope,
            &parent,
            &path,
            content,
        )?)
    }

    /// Removes the file of the area.
    fn remove_file(&self, area: Area<'_>, name: &str) -> Result<()> {
        let scope = scope(MAINTENANCE_OP, ScopePurpose::Maintenance);
        match self.fs().remove_file(&scope, &self.path(area, name)?) {
            Ok(()) => Ok(()),
            Err(error) if error.kind == FsErrorKind::NotFound => Ok(()),
            Err(error) => Err(error.into()),
        }
    }

    /// Returns the names of the entries of the directory of the area.
    fn list_dir(&self, area: Area<'_>, dir: &str) -> Result<Vec<String>> {
        list_names(self.fs(), &self.path(area, dir)?)
    }

    /// Appends the record to the audit file.
    fn audit(&self, record: &serde_json::Value) -> Result<()> {
        let path = self.0.state.root().join_name(AUDIT_FILE)?;
        let mut line = serde_json::to_vec(record).map_err(|error| {
            Error::new(
                ErrorCode::Internal,
                format!("cannot serialize the audit record: {error}"),
            )
        })?;
        line.push(b'\n');
        let fs = self.fs();
        let scope = scope(MAINTENANCE_OP, ScopePurpose::Maintenance);
        let mut handle = match fs.open_in_place(&scope, &path) {
            Ok(handle) => handle,
            Err(error) if error.kind == FsErrorKind::NotFound => fs.create_new(&scope, &path)?,
            Err(error) => return Err(error.into()),
        };
        handle
            .seek(SeekFrom::End(0))
            .map_err(|_| FsError::new(FsErrorKind::Io, "seek", Some(path.as_path())))?;
        manifest::write_all(handle.as_mut(), &line)?;
        Ok(handle.sync(Durability::Data)?)
    }

    /// Reads the content of the user configuration when it exists.
    fn read_user_config(&self) -> Result<Option<String>> {
        let path = self.user_config()?;
        let content = match manifest::read_bytes(self.fs(), &path) {
            Ok(content) => content,
            Err(error) if error.kind == FsErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error.into()),
        };
        String::from_utf8(content).map(Some).map_err(|_| {
            Error::new(
                ErrorCode::Config,
                format!("the user configuration file {path} is not valid UTF-8; correct it first"),
            )
        })
    }

    /// Writes the user configuration file in a transaction of kind
    /// `trash.limits` that does not count as a step; missing parent
    /// directories are created by the same transaction, so undo of the entry
    /// restores the previous state completely.
    fn write_user_config(&self, content: &str) -> Result<OpId> {
        let path = self.user_config()?;
        let mut ops: Vec<FileOp> = self
            .missing_parents(&path)?
            .into_iter()
            .map(|dir| FileOp::create_dir(dir, DIR_MODE))
            .collect();
        ops.push(FileOp::write(path.clone(), content.as_bytes().to_vec()));
        // A failed recovery is recorded in the context; the transaction then
        // keeps no previous content and reports `trash_error`.
        recovery::ensure_recovered(self.0).ok();
        let mut transaction = tx::begin(
            self.0,
            BeginRequest {
                kind: OpKind::command(LIMITS_KIND),
                session: None,
                program: BoundDocument::new(
                    NO_REVISION,
                    NO_REVISION,
                    BoundProgram {
                        statements: Vec::new(),
                    },
                ),
                corrections: Vec::new(),
                bulk: ops.len() > 1,
                counts_as_step: false,
                preserve_budget: None,
            },
        );
        apply_ops(transaction.as_mut(), ops)?;
        transaction.commit()?.op.ok_or_else(|| {
            Error::new(
                ErrorCode::Internal,
                format!("the change of {path} created no trash entry"),
            )
        })
    }
}

/// Builds the error that reports that the user configuration is unavailable.
fn user_config_unavailable() -> Error {
    Error::new(
        ErrorCode::Unsupported,
        "the trash has no user configuration file; configure its path or use scope: session",
    )
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod durability_tests {
    use nurt_contracts::bound::{BoundDocument, BoundProgram};
    use nurt_contracts::log::{
        BeginRequest, Expect, ExpiryReason, Mutation, OpKind, TargetAction, TargetIndex,
        TargetPath, TargetSpec,
    };

    use super::CtxStore;
    use crate::retention::port::RetentionStore as _;
    use crate::store::test_support::{Fixture, unflushed};
    use crate::tx;
    use nurt_contracts::fs::AbsPath;

    /// Builds the begin request of a write command.
    fn request() -> BeginRequest {
        BeginRequest {
            kind: OpKind::command("write"),
            session: None,
            program: BoundDocument::new(
                "cat-1",
                "corr-1",
                BoundProgram {
                    statements: Vec::new(),
                },
            ),
            corrections: Vec::new(),
            bulk: false,
            counts_as_step: true,
            preserve_budget: None,
        }
    }

    /// Builds the target specification for the path and the action.
    fn spec(path: &AbsPath, action: TargetAction) -> TargetSpec {
        TargetSpec {
            path: TargetPath::Fs(path.clone()),
            action,
            expect: Expect::Unchecked,
            size_hint: None,
        }
    }

    /// Covers the case: begin reap flushes both directories of the rename.
    #[test]
    fn begin_reap_flushes_both_directories_of_the_rename() {
        let fixture = Fixture::new();
        let ctx = fixture.ctx();
        let path = fixture.fs.path("vol-a/a.txt");
        fixture.write(&path, b"a");
        let mut transaction = tx::begin(&ctx, request());
        transaction
            .preserve(&[spec(&path, TargetAction::Delete)])
            .unwrap();
        transaction.apply(TargetIndex(0), Mutation::Remove).unwrap();
        let handle = transaction.commit().unwrap();
        let op = handle.op.unwrap();
        let volume = fixture.fs.path("vol-a");
        fixture.fs.clear_log();
        CtxStore(&ctx)
            .begin_reap(&volume, op, ExpiryReason::Time)
            .unwrap();
        let log = fixture.fs.log();
        let pending = unflushed(&log, log.len());
        assert!(pending.is_empty(), "{pending:#?}\n{log:#?}");
    }

    /// Covers the case: complete reclaim of a purged entry keeps its tombstone.
    #[test]
    fn complete_reclaim_of_a_purged_entry_keeps_its_tombstone() {
        use nurt_contracts::fs::Fs as _;

        let fixture = Fixture::new();
        let ctx = fixture.ctx();
        let path = fixture.fs.path("vol-a/a.txt");
        fixture.write(&path, b"a");
        let mut transaction = tx::begin(&ctx, request());
        transaction
            .preserve(&[spec(&path, TargetAction::Delete)])
            .unwrap();
        transaction.apply(TargetIndex(0), Mutation::Remove).unwrap();
        let op = transaction.commit().unwrap().op.unwrap();
        let volume = fixture.fs.path("vol-a");
        CtxStore(&ctx)
            .begin_reap(&volume, op, ExpiryReason::Purge)
            .unwrap();
        let id = fixture.fs.volume(&volume).unwrap().id;
        let expired = crate::catalog::complete_reclaim(&ctx, &id, op).unwrap();
        assert_eq!(expired.reason, ExpiryReason::Purge);
        assert!(CtxStore(&ctx).entries(&volume).unwrap().is_empty());
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
