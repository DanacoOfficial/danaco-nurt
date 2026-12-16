// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-trash::history
// Responsibility:   Log entries as seen by `history`, `undo`, `redo` and `trash.pin`.
// Dependencies:     nurt_contracts, nurt_testkit, sha2
// Author:           Danaco Official
// Version:          0.1.12, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Log entries as seen by `history`, `undo`, `redo` and `trash.pin`.
//!
//! [`LogEntry`] joins the immutable manifest of an entry with its mutable
//! state (`STATE`, the item state file `ITEMS`) or, for an expired entry, with
//! its tombstone. A record of `history` carries the time at which the age
//! limit expires an available entry and the reason why an expired entry
//! expired; every other quantity of the retention state is reported only by
//! `log.status`.

use std::collections::hash_map::Entry;
use std::collections::{BTreeSet, HashMap};
use std::fmt::Write as _;
use std::time::Duration;

use nurt_contracts::config::AgeLimit;
use nurt_contracts::env::WallTime;
use nurt_contracts::error::Result;
use nurt_contracts::fs::{AbsPath, ContentHash, Follow, FsErrorKind, VolumeId};
use nurt_contracts::log::{
    EntryStanding, EntryState, ExpiryReason, HistoryQuery, ItemDetail, OpId, OpKind, OpState,
    OperationDetails, OperationRecord, SessionId, TargetAction, TargetIndex, TargetOutcome,
    TargetPath, UndoScope,
};
use nurt_contracts::report::IrreversibleEntry;
use nurt_contracts::value::{Instant, Size};
use sha2::{Digest, Sha256};

use crate::conflict::{self, ItemKey, TargetProbe};
use crate::layout::{self, EntryLayout};
use crate::manifest::{
    self, AfterRecord, ItemState, Items, Manifest, StateRecord, TargetRecord, TargetRole,
};
use crate::pin::{self, PinSet};
use crate::retention::ctx::{Commits, CtxStore};
use crate::retention::tomb;
use crate::store::LogCtx;

/// Number of entries listed when the query sets no limit.
pub(crate) const DEFAULT_LIMIT: u32 = 20;

/// Manifest hash of an entry whose manifest is not sealed yet. Such entries
/// are in a transient state and are never listed.
const UNSEALED: ContentHash = ContentHash([0; 32]);

/// Item restored by an item of an undo or redo entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct ItemSource {
    /// Entry that recorded the restored item.
    pub(crate) op: OpId,
    /// Index of the restored item in that entry.
    pub(crate) index: TargetIndex,
}

/// One item of an entry together with its state from the item state file.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct EntryItem {
    /// Target as recorded in the manifest.
    pub(crate) target: TargetOutcome,
    /// Role of the record for renames across volumes.
    pub(crate) role: TargetRole,
    /// Item restored by this item; set for every item of undo and redo
    /// entries.
    pub(crate) source: Option<ItemSource>,
    /// Undo entry that undid this item individually.
    pub(crate) undone_by: Option<OpId>,
    /// The preserved content was released to free disk space.
    pub(crate) released: bool,
}

impl EntryItem {
    /// Whether the previous state of the item is kept and not yet restored.
    pub(crate) fn is_restorable(&self) -> bool {
        !self.released
            && self.undone_by.is_none()
            && self.target.mode.is_preserved()
            && self.target.after.is_some()
    }

    /// Whether the change recorded by the item is still in effect: the item
    /// was not undone individually. A released item still changed its target.
    pub(crate) fn is_in_effect(&self) -> bool {
        self.undone_by.is_none()
    }
}

/// An entry of the log, or the tombstone of an expired entry.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct LogEntry {
    /// Number.
    pub(crate) op: OpId,
    /// Commit time.
    pub(crate) time: WallTime,
    /// Kind.
    pub(crate) kind: OpKind,
    /// Session of the request that created the entry.
    pub(crate) session: Option<SessionId>,
    /// Account that made the operation; `None` for entries written before the
    /// account was recorded.
    pub(crate) account: Option<String>,
    /// Persistent state.
    pub(crate) state: EntryState,
    /// Bulk operation.
    pub(crate) bulk: bool,
    /// Volumes holding a part of the entry.
    pub(crate) volumes: Vec<VolumeId>,
    /// Items in declaration order; empty for tombstones and for entries
    /// whose manifest cannot be read.
    pub(crate) items: Vec<EntryItem>,
    /// Number of items, also known for tombstones.
    pub(crate) files: u64,
    /// Logical bytes changed, also known for tombstones.
    pub(crate) bytes: u64,
    /// Irreversible markers of the operation.
    pub(crate) irreversible: Vec<IrreversibleEntry>,
    /// Time after the commit at which the age limit of the volume of the entry
    /// expires it; `None` for an unlimited age and for entries that were not
    /// loaded with the limits.
    pub(crate) expires_after: Option<Duration>,
    /// Why an expired entry expired; known from its tombstone.
    pub(crate) expired_by: Option<ExpiryReason>,
    /// Entries undone by this entry.
    pub(crate) undo_of: Vec<OpId>,
    /// Undo entry redone by this entry.
    pub(crate) redo_of: Option<OpId>,
    /// Scope of an undo entry.
    pub(crate) scope: Option<UndoScope>,
    /// Hash of the canonical bound program.
    pub(crate) ast_hash: ContentHash,
    /// Hash of the manifest.
    pub(crate) manifest_hash: ContentHash,
    /// Manifest hash of the previous entry of the account.
    pub(crate) chain: Option<ContentHash>,
}

impl LogEntry {
    /// Whether the entry can be undone, completely or for its remaining
    /// items.
    pub(crate) fn is_available(&self) -> bool {
        matches!(self.state, EntryState::Committed | EntryState::Partial)
    }

    /// Whether the entry no longer holds its preserved data.
    pub(crate) fn is_expired(&self) -> bool {
        matches!(self.state, EntryState::Expiring | EntryState::Expired)
    }

    /// Whether the entry records an undo.
    pub(crate) fn is_undo(&self) -> bool {
        self.kind == OpKind::undo()
    }

    /// Whether another account than `account` made the entry. The log
    /// directory of a volume is shared by all accounts; entries that record no
    /// account belong to every account.
    pub(crate) fn is_foreign_to(&self, account: &str) -> bool {
        self.account
            .as_deref()
            .is_some_and(|recorded| recorded != account)
    }

    /// Whether the entry belongs to the session; without a session every
    /// entry of the account belongs to the caller.
    pub(crate) fn in_session(&self, session: Option<&SessionId>) -> bool {
        session.is_none_or(|session| self.session.as_ref() == Some(session))
    }

    /// Returns whether the entry deletes at least one item.
    fn has_deletion(&self) -> bool {
        self.items
            .iter()
            .any(|item| matches!(item.target.action, TargetAction::Delete))
    }
}

/// The items and the irreversible entries of the entry, collected from its parts in order: every record of a manifest becomes an item with the state of its part, and the markers of the manifests and of the records that were not kept are listed once.
fn collect_items(
    parts: &[(Manifest, StateRecord, Items)],
) -> (Vec<EntryItem>, Vec<IrreversibleEntry>) {
    let mut items = Vec::new();
    let mut irreversible: Vec<IrreversibleEntry> = Vec::new();
    for (manifest, _, states) in parts {
        let states: HashMap<TargetIndex, &ItemState> = states
            .items
            .iter()
            .map(|state| (state.index, state))
            .collect();
        for marker in &manifest.irreversible {
            if !irreversible.contains(marker) {
                irreversible.push(marker.clone());
            }
        }
        for record in &manifest.targets {
            if let Some(reason) = record.irreversible {
                irreversible.push(IrreversibleEntry {
                    path: Some(conflict::display_path(&record.path)),
                    raw_path: conflict::raw_path(&record.path),
                    ..IrreversibleEntry::new(reason)
                });
            }
            let state = states.get(&record.index);
            items.push(EntryItem {
                target: target_outcome(record),
                role: record.role,
                source: usize::try_from(record.index.0)
                    .ok()
                    .and_then(|position| manifest.items.get(position))
                    .map(|item| ItemSource {
                        op: item.op,
                        index: item.index,
                    }),
                undone_by: state.and_then(|state| state.undone_by),
                released: state.is_some_and(|state| state.released),
            });
        }
    }
    (items, irreversible)
}

impl LogEntry {
    /// Entry built from the parts read from its volumes: the manifest, the
    /// state file and the item state file of every part, ordered by volume.
    ///
    /// Item `n` of an undo or redo entry restores `items[n]` of its manifest.
    /// When the states of the parts disagree (an update interrupted by a
    /// crash) the most advanced state is taken; recovery makes the parts
    /// agree. Returns `None` without parts.
    pub(crate) fn from_parts(parts: &[(Manifest, StateRecord, Items)]) -> Option<Self> {
        let (first, _, _) = parts.first()?;
        let (items, irreversible) = collect_items(parts);
        let mut indexes: Vec<TargetIndex> = items.iter().map(|item| item.target.index).collect();
        indexes.sort_unstable();
        indexes.dedup();
        // A rename across volumes has one record per volume for one target.
        let mut counted = BTreeSet::new();
        let bytes = items
            .iter()
            .filter(|item| counted.insert(item.target.index))
            .map(|item| changed_bytes(&item.target))
            .sum();
        Some(Self {
            op: first.op,
            time: first.time,
            kind: first.kind.clone(),
            session: first.session.clone(),
            account: first.account.clone(),
            state: merged_state(parts.iter().map(|(_, state, _)| state.state)),
            bulk: first.bulk,
            volumes: first.parts.iter().map(|part| part.vol.clone()).collect(),
            files: indexes.len() as u64,
            bytes,
            items,
            irreversible,
            expires_after: None,
            expired_by: None,
            undo_of: first.undo_of.clone(),
            redo_of: first.redo_of,
            scope: first.scope,
            ast_hash: first.ast_hash,
            manifest_hash: first.integrity.manifest_sha256.unwrap_or(UNSEALED),
            chain: first.integrity.chain,
        })
    }
}

/// Converts the target record into the target outcome.
fn target_outcome(record: &TargetRecord) -> TargetOutcome {
    TargetOutcome {
        index: record.index,
        path: record.path.clone(),
        action: record.action.clone(),
        mode: record.before.store,
        bytes_held: record.bytes_held,
        before: record.before.to_state(),
        after: record.after.as_ref().map(AfterRecord::to_state),
        irreversible: record.irreversible,
        notable: record.notable.clone(),
    }
}

/// Logical bytes changed by a target: the size of the removed entry for a
/// deletion, otherwise the size of the new state.
fn changed_bytes(target: &TargetOutcome) -> u64 {
    match &target.after {
        Some(after) if after.exists => after.size.unwrap_or(0),
        _ => target.before.size.unwrap_or(0),
    }
}

/// State of an entry from the states of its parts: the part that advanced
/// furthest decides.
fn merged_state(states: impl Iterator<Item = EntryState>) -> EntryState {
    /// Returns the rank of the entry state for ordering.
    fn rank(state: EntryState) -> u8 {
        match state {
            EntryState::Committed => 0,
            EntryState::Partial => 1,
            EntryState::Undone => 2,
            EntryState::Expiring => 3,
            EntryState::Expired => 4,
            EntryState::Prepared => 5,
            EntryState::RollingBack => 6,
            _ => 7,
        }
    }
    states
        .max_by_key(|state| rank(*state))
        .unwrap_or(EntryState::Corrupt)
}

/// Read access to the entries of the log of an account.
pub(crate) trait EntrySource {
    /// Numbers of all entries and tombstones, newest first.
    fn entry_ids(&self) -> Result<Vec<OpId>>;

    /// Entry or tombstone with the number; `None` when the number is unknown.
    fn load(&self, op: OpId) -> Result<Option<LogEntry>>;

    /// Pins of every volume, merged.
    fn pins(&self) -> Result<PinSet>;

    /// Current wall time.
    fn now(&self) -> WallTime;
}

/// One part of an entry as stored in the trash directory of its volume.
pub(crate) struct StoredPart {
    /// Trash directory of the volume.
    pub(crate) root: AbsPath,
    /// Directory of the entry.
    pub(crate) entry: EntryLayout,
    /// Manifest.
    pub(crate) manifest: Manifest,
    /// State file.
    pub(crate) state: StateRecord,
    /// Item state file.
    pub(crate) items: Items,
}

/// Parts of an entry found in the active logs, ordered as the manifest
/// lists its parts, and whether a part exists whose files cannot be read.
///
/// Fails with the file system error when an entry directory cannot be
/// inspected.
pub(crate) fn stored_parts(ctx: &LogCtx, op: OpId) -> Result<(Vec<StoredPart>, bool)> {
    let fs = ctx.fs.as_ref();
    let mut parts = Vec::new();
    let mut damaged = false;
    for log in ctx.active_logs() {
        let entry = log.entry(op)?;
        match fs.metadata(entry.dir(), Follow::NoFollow) {
            Ok(_) => {}
            Err(error) if error.kind == FsErrorKind::NotFound => continue,
            Err(error) => return Err(error.into()),
        }
        let read = manifest::read_manifest(fs, &entry.manifest()?).and_then(|found| {
            let state = manifest::read_state(fs, &entry.state()?)?;
            let items = manifest::read_items(fs, &entry.items()?)?;
            Ok((found, state, items))
        });
        match read {
            Ok((manifest, state, items)) => parts.push(StoredPart {
                root: log.root().clone(),
                entry,
                manifest,
                state,
                items,
            }),
            Err(_) => damaged = true,
        }
    }
    let order: Vec<AbsPath> = parts
        .first()
        .map(|part| {
            part.manifest
                .parts
                .iter()
                .map(|p| ctx.logs.current_dir(&p.dir))
                .collect()
        })
        .unwrap_or_default();
    parts.sort_by_key(|part| order.iter().position(|dir| dir == &part.root));
    Ok((parts, damaged))
}

/// Whether the manifest of the entry names another account than the one of
/// the context. Only the manifest of the first part found is read, so an
/// entry of another account costs one small file and not its states and
/// items; the trash directory of a volume is shared by all accounts, and a
/// listing would otherwise read every entry of the others whole to drop it.
/// An entry without a readable manifest or without an account is not
/// decided here.
fn made_by_another_account(ctx: &LogCtx, op: OpId) -> bool {
    let fs = ctx.fs.as_ref();
    let account = ctx.state.account_id();
    for log in ctx.active_logs() {
        let Ok(entry) = log.entry(op) else {
            continue;
        };
        let Ok(path) = entry.manifest() else {
            continue;
        };
        if let Ok(found) = manifest::read_manifest(fs, &path) {
            return found
                .account
                .as_deref()
                .is_some_and(|recorded| recorded != account);
        }
    }
    false
}

/// Records of the targets of an entry by target index, with the directory
/// of their part.
pub(crate) type RecordIndex<'a> = HashMap<TargetIndex, (&'a EntryLayout, &'a TargetRecord)>;

/// Index of the records among the parts of an entry. Of several records of
/// one target (a rename across volumes) the last one that keeps preserved
/// data is taken, or the last one when none does.
pub(crate) fn record_index(parts: &[StoredPart]) -> RecordIndex<'_> {
    let mut index = RecordIndex::new();
    for part in parts {
        for record in &part.manifest.targets {
            match index.entry(record.index) {
                Entry::Occupied(mut slot) => {
                    if record.before.blob.is_some() || slot.get().1.before.blob.is_none() {
                        slot.insert((&part.entry, record));
                    }
                }
                Entry::Vacant(slot) => {
                    slot.insert((&part.entry, record));
                }
            }
        }
    }
    index
}

/// Records of the targets of an entry by target index and role, with the
/// directory of their part.
pub(crate) type RoleIndex<'a> =
    HashMap<(TargetIndex, TargetRole), (&'a EntryLayout, &'a TargetRecord)>;

/// Index of the records among the parts of an entry by target index and
/// role; the first record of a pair in the order of the parts is taken. A
/// rename across volumes keeps one record per role under one index, so the
/// role decides which preserved content belongs to which address. The index
/// is built once, because a restore of many targets looks up each of them.
pub(crate) fn role_index(parts: &[StoredPart]) -> RoleIndex<'_> {
    let mut index = RoleIndex::new();
    for part in parts {
        for record in &part.manifest.targets {
            index
                .entry((record.index, record.role))
                .or_insert((&part.entry, record));
        }
    }
    index
}

/// Preserved content of one target.
pub(crate) enum PreservedData {
    /// File holding the content.
    File(AbsPath),
    /// Content kept in the manifest, represented by its hash.
    Inline(ContentHash),
}

/// Preserved content of the targets `indexes` of entry `op`: the files that
/// hold it and the hashes of content kept in the manifest. Targets for which
/// the entry keeps no content are left out. The entry is read once.
///
/// Fails when the entry cannot be read or names a file outside its
/// directory.
pub(crate) fn preserved_files(
    ctx: &LogCtx,
    op: OpId,
    indexes: &[TargetIndex],
) -> Result<Vec<(TargetIndex, PreservedData)>> {
    let (parts, _) = stored_parts(ctx, op)?;
    let records = record_index(&parts);
    let mut files = Vec::with_capacity(indexes.len());
    for index in indexes {
        let Some((entry, record)) = records.get(index) else {
            continue;
        };
        if let Some(name) = &record.before.blob {
            files.push((*index, PreservedData::File(entry.resolve(name)?)));
        } else if let Some(bytes) = &record.before.inline {
            let hash = ContentHash(Sha256::digest(bytes).into());
            files.push((*index, PreservedData::Inline(hash)));
        }
    }
    Ok(files)
}

/// Entries of the trash directories of all active volumes, their
/// tombstones and their pin files.
///
/// An entry whose manifest cannot be read is listed as corrupt from its row
/// in the account index; a damaged pin file counts as empty.
impl EntrySource for LogCtx {
    /// Lists the ids of the entries of the active logs and of their tombstones, newest first.
    ///
    /// # Errors
    ///
    /// Returns the error of listing the entries, of resolving a volume or of reading the tombstones.
    fn entry_ids(&self) -> Result<Vec<OpId>> {
        let fs = self.fs.as_ref();
        let store = CtxStore(self);
        let mut ids = BTreeSet::new();
        for log in self.active_logs() {
            ids.extend(layout::entries(fs, &log)?);
            let mount = fs.volume(log.root())?.mount;
            ids.extend(tomb::list(&store, &mount)?);
        }
        Ok(ids.into_iter().rev().collect())
    }

    /// Loads the entry `op` from the stored parts of its active logs, and returns nothing when another account made it.
    ///
    /// # Errors
    ///
    /// Returns the error of reading the stored parts of the entry.
    fn load(&self, op: OpId) -> Result<Option<LogEntry>> {
        if made_by_another_account(self, op) {
            return Ok(None);
        }
        let (parts, damaged) = stored_parts(self, op)?;
        if !damaged && !parts.is_empty() {
            let commits = Commits::new(self);
            if parts
                .iter()
                .all(|part| commits.rolled_back(op, &part.state))
            {
                return Ok(None);
            }
        }
        if parts.is_empty() {
            return if damaged {
                corrupt_from_index(self, op)
            } else {
                tombstone_entry(self, op)
            };
        }
        let age_limit = parts
            .first()
            .and_then(|part| self.fs.volume(&part.root).ok())
            .map(|volume| self.limits.effective(&volume).max_age.value);
        let joined: Vec<(Manifest, StateRecord, Items)> = parts
            .into_iter()
            .map(|part| (part.manifest, part.state, part.items))
            .collect();
        let account = self.state.account_id();
        Ok(LogEntry::from_parts(&joined)
            .filter(|entry| !entry.is_foreign_to(&account))
            .map(|mut entry| {
                if damaged {
                    entry.state = EntryState::Corrupt;
                }
                if let Some(AgeLimit::Limited(age)) = age_limit {
                    entry.expires_after = Some(age.as_std());
                }
                entry
            }))
    }

    /// Returns the pins merged from the pin files of the active logs.
    ///
    /// # Errors
    ///
    /// Returns the error of reading a pin file.
    fn pins(&self) -> Result<PinSet> {
        let mut merged = PinSet::default();
        for log in self.active_logs() {
            merged.merge(&pin::read_pin_file(self, &log)?);
        }
        Ok(merged)
    }

    /// Returns the current time of the clock.
    fn now(&self) -> WallTime {
        self.clock.now()
    }
}

/// Entry built from the tombstone of an expired entry.
fn tombstone_entry(ctx: &LogCtx, op: OpId) -> Result<Option<LogEntry>> {
    let store = CtxStore(ctx);
    for log in ctx.active_logs() {
        let mount = ctx.fs.volume(log.root())?.mount;
        if let Some(found) = tomb::read(&store, &mount, op)? {
            if found
                .account
                .as_deref()
                .is_some_and(|recorded| recorded != ctx.state.account_id())
            {
                continue;
            }
            return Ok(Some(LogEntry {
                op,
                time: found.time,
                kind: found.kind,
                session: None,
                account: found.account,
                state: found.state,
                bulk: found.files > 1,
                volumes: Vec::new(),
                items: Vec::new(),
                files: found.files,
                bytes: found.bytes,
                irreversible: found
                    .irreversible
                    .into_iter()
                    .map(IrreversibleEntry::new)
                    .collect(),
                expires_after: None,
                expired_by: Some(found.reason),
                undo_of: Vec::new(),
                redo_of: None,
                scope: None,
                ast_hash: UNSEALED,
                manifest_hash: UNSEALED,
                chain: None,
            }));
        }
    }
    Ok(None)
}

/// Corrupt entry built from its row in the account index; `None` when the
/// index cannot be read or has no row for the entry.
fn corrupt_from_index(ctx: &LogCtx, op: OpId) -> Result<Option<LogEntry>> {
    let Ok(rows) = manifest::read_index(ctx.fs.as_ref(), &ctx.state.index()?) else {
        return Ok(None);
    };
    Ok(rows.into_iter().find(|row| row.op == op).map(|row| {
        let manifest_hash = row.digest().unwrap_or(UNSEALED);
        LogEntry {
            op,
            time: row.time,
            kind: row.kind,
            session: row.session,
            account: None,
            state: EntryState::Corrupt,
            bulk: row.bulk,
            volumes: row.parts.into_iter().map(|part| part.vol).collect(),
            items: Vec::new(),
            files: 0,
            bytes: 0,
            irreversible: Vec::new(),
            expires_after: None,
            expired_by: None,
            undo_of: Vec::new(),
            redo_of: None,
            scope: None,
            ast_hash: UNSEALED,
            manifest_hash,
            chain: None,
        }
    }))
}

/// Lists the entries of the log of the account, newest first.
///
/// Fails as [`history_with`].
pub(crate) fn history(ctx: &LogCtx, query: &HistoryQuery) -> Result<Vec<OperationRecord>> {
    let mut records = history_with(ctx, query)?;
    // The protection of the sessions only moves `expires` later; a store whose
    // configuration cannot be read keeps the times of the age limit. Only the
    // configuration is read, not the entries of the logs.
    if records.iter().any(|record| record.expires.is_some())
        && let Ok(resolved) = crate::retention::expiry::resolve_config(&CtxStore(ctx))
    {
        let idle = resolved.config.nurt_log.session_idle.as_std();
        let now = Instant::saturating_from_wall(ctx.clock.now());
        protect_sessions_of(ctx, &mut records, idle, now);
    }
    Ok(records)
}

/// Lists entries as [`history`] does, with the states that the host gives
/// through `standing` applied before the filter of the state: an entry that
/// the log keeps as available is `undone` or `expired` when the host says so,
/// so `state: available` does not list it and `state: undone` or
/// `state: expired` does. The other filters stay in the log; a query with one
/// of these states reads the entries without the filter of the state, in
/// growing pages from the newest, until the limit is filled after the states
/// or the log has no more entries.
///
/// Fails as [`history`].
pub(crate) fn history_standing(
    ctx: &LogCtx,
    query: &HistoryQuery,
    standing: &dyn EntryStanding,
) -> Result<Vec<OperationRecord>> {
    listed_with(query, standing, |query| history(ctx, query))
}

/// The listing of [`history_standing`] over the history `list`.
fn listed_with(
    query: &HistoryQuery,
    standing: &dyn EntryStanding,
    list: impl Fn(&HistoryQuery) -> Result<Vec<OperationRecord>>,
) -> Result<Vec<OperationRecord>> {
    let wanted = query.state;
    let relaxed = matches!(
        wanted,
        Some(OpState::Available | OpState::Undone | OpState::Expired)
    );
    if !relaxed {
        let mut records = list(query)?;
        apply_standing(&mut records, standing);
        return Ok(records);
    }
    let limit = query.limit.unwrap_or(DEFAULT_LIMIT);
    let mut page = limit.max(1);
    loop {
        let mut records = list(&HistoryQuery {
            state: None,
            limit: Some(page),
            ..query.clone()
        })?;
        let exhausted = records.len() < usize::try_from(page).unwrap_or(usize::MAX);
        apply_standing(&mut records, standing);
        records.retain(|record| Some(record.state) == wanted);
        let wanted_count = usize::try_from(limit).unwrap_or(usize::MAX);
        if exhausted || records.len() >= wanted_count || page == u32::MAX {
            records.truncate(wanted_count);
            return Ok(records);
        }
        page = page.saturating_mul(PAGE_GROWTH);
    }
}

/// Factor by which the page of entries read grows while a filter of the state
/// that the host gives leaves fewer entries than the limit.
const PAGE_GROWTH: u32 = 4;

/// Gives the available `records` the states that `standing` knows, asked for
/// all of them at once. An entry that can no longer be undone has no time of
/// expiry.
fn apply_standing(records: &mut [OperationRecord], standing: &dyn EntryStanding) {
    let asked: Vec<(OpId, u64, bool)> = records
        .iter()
        .filter(|record| record.state == OpState::Available)
        .map(|record| {
            (
                OpId(record.id),
                record.files,
                !record.irreversible.is_empty(),
            )
        })
        .collect();
    if asked.is_empty() {
        return;
    }
    let mut states = standing.states_of(&asked).into_iter();
    for record in records
        .iter_mut()
        .filter(|record| record.state == OpState::Available)
    {
        let Some(found) = states.next() else {
            break;
        };
        let Some((state, reason)) = found else {
            continue;
        };
        record.state = state;
        record.expires = None;
        if state == OpState::Expired {
            record.expired_by = reason.map(|reason| reason.as_str().to_owned());
        }
    }
}

/// Moves `expires` of the records of sessions that have not ended, the newest
/// entry of each session read from `store`; see [`protect_sessions`].
fn protect_sessions_of<S>(
    store: &S,
    records: &mut [OperationRecord],
    idle: std::time::Duration,
    now: Instant,
) where
    S: EntrySource + TargetProbe + ?Sized,
{
    let newest = newest_of_sessions(store, records);
    protect_sessions(records, &newest, idle, now);
}

/// Time of the newest entry of each session of `records`, in nanoseconds
/// since the Unix epoch.
///
/// A query with `before`, `limit`, `state` or `path` may leave out the newest
/// entry of a session, so the newest entry of every session is read again
/// with a query of that session alone.
fn newest_of_sessions<S>(
    store: &S,
    records: &[OperationRecord],
) -> std::collections::BTreeMap<String, i64>
where
    S: EntrySource + TargetProbe + ?Sized,
{
    let mut newest = std::collections::BTreeMap::new();
    for record in records {
        if let Some(session) = &record.session {
            let time = record.time.as_unix_nanos();
            newest
                .entry(session.clone())
                .and_modify(|known: &mut i64| *known = (*known).max(time))
                .or_insert(time);
        }
    }
    for (session, time) in &mut newest {
        let query = HistoryQuery {
            session: Some(nurt_contracts::log::SessionId(session.clone())),
            limit: Some(1),
            ..HistoryQuery::default()
        };
        if let Ok(found) = history_with(store, &query)
            && let Some(first) = found.first()
        {
            *time = (*time).max(first.time.as_unix_nanos());
        }
    }
    newest
}

/// Moves `expires` of the operations of a session that has not ended to the
/// end of the session at the earliest: the step and age limits do not expire
/// the entries of such a session, so `undo` works at least until the newest
/// entry of the session (`newest`) is older than `idle`
/// (`nurt-log.session_idle`).
fn protect_sessions(
    records: &mut [OperationRecord],
    newest: &std::collections::BTreeMap<String, i64>,
    idle: std::time::Duration,
    now: Instant,
) {
    let idle = i64::try_from(idle.as_nanos()).unwrap_or(i64::MAX);
    let ends: std::collections::BTreeMap<&str, Instant> = newest
        .iter()
        .map(|(session, time)| {
            (
                session.as_str(),
                Instant::from_unix_nanos(time.saturating_add(idle)),
            )
        })
        .collect();
    for record in records {
        let OperationRecord {
            session: Some(session),
            expires: Some(expires),
            ..
        } = record
        else {
            continue;
        };
        if let Some(&end) = ends.get(session.as_str())
            && end > now
            && end > *expires
        {
            *expires = end;
        }
    }
}

/// Number of the newest entry or tombstone of the active logs, read from
/// the names of the entries and so without loading any of them. The number
/// counts whatever the account and the state of the entry.
///
/// Fails with the error of the listing of a trash directory.
pub(crate) fn newest_op(ctx: &LogCtx) -> Result<Option<OpId>> {
    Ok(EntrySource::entry_ids(ctx)?.into_iter().max())
}

/// Details of one entry of the log of the account.
///
/// Fails as [`details_with`].
pub(crate) fn details(ctx: &LogCtx, op: OpId) -> Result<OperationDetails> {
    details_with(ctx, op)
}

/// Lists entries, newest first, filtered by the query.
///
/// Entries in transient states and entries rolled back before their commit
/// are not listed; expiring and corrupt entries are listed as expired. Without a limit at most [`DEFAULT_LIMIT`] entries
/// are returned.
///
/// Fails with the error of the entry source.
pub(crate) fn history_with<S>(store: &S, query: &HistoryQuery) -> Result<Vec<OperationRecord>>
where
    S: EntrySource + TargetProbe + ?Sized,
{
    let limit = usize::try_from(query.limit.unwrap_or(DEFAULT_LIMIT)).unwrap_or(usize::MAX);
    let path_key = match &query.path {
        Some(path) => Some(store.item_key(&TargetPath::Fs(path.clone()))?),
        None => None,
    };
    let ids = match query.id {
        Some(id) => vec![id],
        None => {
            let mut ids = store.entry_ids()?;
            ids.sort_unstable_by(|left, right| right.cmp(left));
            ids.dedup();
            ids
        }
    };
    let pins = store.pins()?;
    let now = store.now();
    let mut records = Vec::new();
    for op in ids {
        if records.len() >= limit || query.since.is_some_and(|since| op <= since) {
            break;
        }
        if query.before.is_some_and(|before| op >= before) {
            continue;
        }
        let Some(entry) = store.load(op)? else {
            continue;
        };
        let Some(state) = OpState::from_entry(entry.state) else {
            continue;
        };
        if matches_filters(store, &entry, state, query, path_key.as_ref()) {
            records.push(record(&entry, state, pins.is_pinned(op, now)));
        }
    }
    Ok(records)
}

/// Details of one entry with its items.
///
/// Fails with `E_LOG_NOOP` for an unknown entry or an entry in a
/// transient state, and with `E_TRASH_CORRUPT` for an entry that failed
/// its integrity check.
pub(crate) fn details_with<S>(store: &S, op: OpId) -> Result<OperationDetails>
where
    S: EntrySource + ?Sized,
{
    let entry = store
        .load(op)?
        .ok_or_else(|| conflict::noop_error(op, None))?;
    if entry.state == EntryState::Corrupt {
        return Err(conflict::corrupt_error(op));
    }
    let state = OpState::from_entry(entry.state)
        .ok_or_else(|| conflict::noop_error(op, Some(entry.state)))?;
    let pinned = store.pins()?.is_pinned(op, store.now());
    let items = entry.items.iter().map(item_detail).collect();
    Ok(OperationDetails {
        record: record(&entry, state, pinned),
        items,
    })
}

/// Record of `history` for an entry in a listed state.
pub(crate) fn record(entry: &LogEntry, state: OpState, pinned: bool) -> OperationRecord {
    OperationRecord {
        id: entry.op.0,
        time: Instant::saturating_from_wall(entry.time),
        kind: entry.kind.command.clone(),
        action: entry.kind.action.clone(),
        summary: summary(entry),
        state,
        files: entry.files,
        bytes: Size::from_bytes(entry.bytes),
        irreversible: entry.irreversible.clone(),
        bulk: entry.bulk,
        session: entry.session.as_ref().map(|session| session.0.clone()),
        undo_of: entry.undo_of.iter().map(|op| op.0).collect(),
        redo_of: entry.redo_of.map(|op| op.0),
        undo_scope: entry.scope,
        ast_hash: entry.ast_hash.to_string(),
        manifest_sha256: entry.manifest_hash.to_string(),
        chain: entry.chain.map(|chain| chain.to_string()),
        pinned,
        expires: expiry_time(entry, pinned),
        expired_by: entry.expired_by.map(|reason| reason.as_str().to_owned()),
        items: None,
    }
}

/// Time at which the age limit expires an available entry. A pinned entry is
/// exempt from the age limit and an entry of a session that has not ended
/// expires later than this time, so the value is the earliest time.
fn expiry_time(entry: &LogEntry, pinned: bool) -> Option<Instant> {
    if pinned || !entry.is_available() {
        return None;
    }
    let after = entry.expires_after?;
    Some(Instant::saturating_from_wall(
        entry.time.saturating_add(after),
    ))
}

/// Tells whether the entry in `state` passes the filters of `query`: the state, the deletion-only flag, the session and, when `path_key` is given, a touched item.
fn matches_filters<S>(
    store: &S,
    entry: &LogEntry,
    state: OpState,
    query: &HistoryQuery,
    path_key: Option<&ItemKey>,
) -> bool
where
    S: TargetProbe + ?Sized,
{
    if query.state.is_some_and(|wanted| wanted != state) {
        return false;
    }
    if query.deleted_only && !entry.has_deletion() {
        return false;
    }
    if let Some(session) = query.session.as_ref()
        && entry.session.as_ref() != Some(session)
    {
        return false;
    }
    path_key.is_none_or(|key| touches(store, entry, key))
}

/// Whether an item of the entry addresses the key. Items whose key cannot be
/// computed (for example on a volume that is no longer mounted) do not match.
fn touches<S>(store: &S, entry: &LogEntry, key: &ItemKey) -> bool
where
    S: TargetProbe + ?Sized,
{
    entry.items.iter().any(|item| {
        conflict::addresses(&item.target, item.role)
            .iter()
            .any(|path| store.item_key(path).is_ok_and(|found| &found == key))
    })
}

/// Converts the entry item into the item detail.
fn item_detail(item: &EntryItem) -> ItemDetail {
    ItemDetail {
        path: item.target.path.clone(),
        action: item.target.action.clone(),
        mode: item.target.mode,
        before_hash: item.target.before.hash,
        after_hash: item.target.after.as_ref().and_then(|after| after.hash),
        undone: item.undone_by.is_some(),
        released: item.released,
    }
}

/// One-line English summary of the effect of an entry.
fn summary(entry: &LogEntry) -> String {
    let restored = count_phrase(entry.files, "item", "items");
    if entry.is_undo() {
        return format!("undo of {}: {restored} restored", op_list(&entry.undo_of));
    }
    if let Some(undo) = entry.redo_of {
        return format!("redo of {undo}: {restored} restored", undo = undo.0);
    }
    if entry.items.is_empty() {
        return match (entry.files, entry.irreversible.is_empty()) {
            (0, false) => "external effect only".to_owned(),
            (0, true) => "no changes".to_owned(),
            (files, _) => count_phrase(files, "item", "items"),
        };
    }
    action_counts(&entry.items)
}

/// Returns the counts of the actions of the items as text.
fn action_counts(items: &[EntryItem]) -> String {
    const LABELS: [&str; 10] = [
        "created",
        "modified",
        "appended",
        "deleted",
        "replaced",
        "renamed",
        "attributes changed",
        "linked",
        "truncated",
        "written externally",
    ];
    let mut counts = [0_u64; LABELS.len()];
    let mut counted = BTreeSet::new();
    for item in items {
        if !counted.insert(item.target.index) {
            continue;
        }
        let slot = match item.target.action {
            TargetAction::Create | TargetAction::CreateTree => 0,
            TargetAction::Append => 2,
            TargetAction::Delete => 3,
            TargetAction::Replace => 4,
            TargetAction::Rename { .. } => 5,
            TargetAction::Attributes => 6,
            TargetAction::Link => 7,
            TargetAction::Truncate => 8,
            TargetAction::ExternalWrite => 9,
            _ => 1,
        };
        if let Some(count) = counts.get_mut(slot) {
            *count += 1;
        }
    }
    let mut text = String::new();
    for (count, label) in counts.iter().zip(LABELS) {
        if *count > 0 {
            if !text.is_empty() {
                text.push_str(", ");
            }
            write!(text, "{count} {label}").ok();
        }
    }
    text
}

/// Returns the count followed by the singular or the plural noun.
fn count_phrase(count: u64, one: &str, many: &str) -> String {
    if count == 1 {
        format!("1 {one}")
    } else {
        format!("{count} {many}")
    }
}

/// Returns the operation identifiers as text.
fn op_list(ops: &[OpId]) -> String {
    let mut text = String::new();
    for (position, op) in ops.iter().enumerate() {
        if position > 0 {
            text.push_str(", ");
        }
        write!(text, "{}", op.0).ok();
    }
    text
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use nurt_contracts::error::ErrorCode;
    use nurt_contracts::log::{
        EntryState, ExpiryReason, HistoryQuery, OpId, OpState, PinRequest, SessionId,
    };
    use nurt_contracts::value::Instant;

    use super::{DEFAULT_LIMIT, details_with as details, history_with as history};
    use crate::pin::pin_with as pin;
    use crate::undo::testkit::{TestLog, abs, fs_path};

    /// Returns the default history query.
    fn query() -> HistoryQuery {
        HistoryQuery::default()
    }

    /// Checks that a rename across volumes counts once in bytes and summary.
    #[test]
    fn a_rename_across_volumes_counts_once_in_bytes_and_summary() {
        use nurt_contracts::log::TargetAction;

        use super::{LogEntry, summary};
        use crate::manifest::tests::sample;
        use crate::manifest::{Items, StateRecord, TargetRole};

        let mut manifest = sample();
        let mut source = manifest.targets[0].clone();
        source.action = TargetAction::Rename {
            to: abs("/mnt/b/file"),
            replace: false,
        };
        source.role = TargetRole::Source;
        let mut destination = source.clone();
        destination.role = TargetRole::Destination;
        manifest.targets = vec![source, destination];
        let state = StateRecord::new(EntryState::Committed);
        let entry = LogEntry::from_parts(&[(manifest, state, Items::default())]).unwrap();
        assert_eq!(entry.items.len(), 2);
        assert_eq!(entry.files, 1);
        assert_eq!(entry.bytes, 1131);
        assert_eq!(summary(&entry), "1 renamed");
    }

    /// Checks that the record of a rename across volumes is found by its role.
    #[test]
    fn the_record_of_a_rename_across_volumes_is_found_by_its_role() {
        use nurt_contracts::log::TargetAction;

        use super::{StoredPart, record_index, role_index};
        use crate::layout::EntryLayout;
        use crate::manifest::tests::sample;
        use crate::manifest::{Items, StateRecord, TargetRole};

        let mut manifest = sample();
        let mut source = manifest.targets[0].clone();
        source.action = TargetAction::Rename {
            to: abs("/mnt/b/file"),
            replace: true,
        };
        source.role = TargetRole::Source;
        source.before.blob = Some("source-blob".to_owned());
        let mut destination = source.clone();
        destination.role = TargetRole::Destination;
        destination.before.blob = Some("destination-blob".to_owned());
        let index = source.index;
        manifest.targets = vec![source, destination];
        let part = StoredPart {
            root: abs("/mnt/a/nurt.trash"),
            entry: EntryLayout::new(abs("/mnt/a/nurt.trash/entry")),
            manifest,
            state: StateRecord::new(EntryState::Committed),
            items: Items::default(),
        };
        let parts = [part];
        let roles = role_index(&parts);
        let blob = |role| {
            roles
                .get(&(index, role))
                .and_then(|(_, record)| record.before.blob.clone())
        };
        assert_eq!(blob(TargetRole::Source).as_deref(), Some("source-blob"));
        assert_eq!(
            blob(TargetRole::Destination).as_deref(),
            Some("destination-blob")
        );
        assert_eq!(blob(TargetRole::Whole), None);
        // The index alone names one of the two records, which is why the
        // restore of an address looks its record up by role.
        assert!(record_index(&parts).contains_key(&index));
    }

    /// Checks that history filters by session.
    #[test]
    fn history_filters_by_session() {
        let log = TestLog::new();
        log.op(Some("agent-a"))
            .create("/home/user/a", b"x")
            .commit();
        log.op(Some("agent-b"))
            .create("/home/user/b", b"x")
            .commit();
        log.op(Some("agent-a"))
            .create("/home/user/c", b"x")
            .commit();
        let records = history(
            &log,
            &HistoryQuery {
                session: Some(SessionId("agent-a".to_owned())),
                ..query()
            },
        )
        .unwrap();
        assert_eq!(
            records.iter().map(|r| OpId(r.id)).collect::<Vec<_>>(),
            [OpId(3), OpId(1)]
        );
    }
    /// Checks that history orders by id whatever the wall clock says.
    #[test]
    fn history_orders_by_id_whatever_the_wall_clock_says() {
        let log = TestLog::new();
        log.op(None).create("/home/user/a", b"x").commit();
        log.advance(Duration::from_secs(3600));
        log.op(None).create("/home/user/b", b"x").commit();
        log.rewind(Duration::from_secs(7200));
        log.op(None).create("/home/user/c", b"x").commit();
        let records = history(&log, &query()).unwrap();
        let times: Vec<_> = records.iter().map(|r| r.time).collect();
        assert!(
            times[0] < times[1],
            "the clock must run backwards in this test"
        );
        assert_eq!(records.iter().map(|r| r.id).collect::<Vec<_>>(), [3, 2, 1]);
    }

    /// Checks that history lists newest first with default limit.
    #[test]
    fn history_lists_newest_first_with_default_limit() {
        let log = TestLog::new();
        for n in 0..25 {
            log.op(None)
                .create(&format!("/home/user/f{n}"), b"x")
                .commit();
        }
        let records = history(&log, &query()).unwrap();
        assert_eq!(records.len(), usize::try_from(DEFAULT_LIMIT).unwrap());
        assert_eq!(records[0].id, 25);
        assert_eq!(records[19].id, 6);
    }

    /// Checks that history applies id before since and limit.
    #[test]
    fn history_applies_id_before_since_and_limit() {
        let log = TestLog::new();
        for n in 0..6 {
            log.op(None)
                .create(&format!("/home/user/f{n}"), b"x")
                .commit();
        }
        let single = history(
            &log,
            &HistoryQuery {
                id: Some(OpId(3)),
                ..query()
            },
        )
        .unwrap();
        assert_eq!(
            single.iter().map(|r| OpId(r.id)).collect::<Vec<_>>(),
            [OpId(3)]
        );
        let range = history(
            &log,
            &HistoryQuery {
                before: Some(OpId(5)),
                since: Some(OpId(2)),
                ..query()
            },
        )
        .unwrap();
        assert_eq!(
            range.iter().map(|r| OpId(r.id)).collect::<Vec<_>>(),
            [OpId(4), OpId(3)]
        );
        let limited = history(
            &log,
            &HistoryQuery {
                limit: Some(2),
                ..query()
            },
        )
        .unwrap();
        assert_eq!(limited.len(), 2);
        let unknown = history(
            &log,
            &HistoryQuery {
                id: Some(OpId(99)),
                ..query()
            },
        )
        .unwrap();
        assert!(unknown.is_empty());
    }

    /// Checks that history filters by state path and deletions.
    #[test]
    fn history_filters_by_state_path_and_deletions() {
        let log = TestLog::new();
        log.put("/home/user/a", b"a");
        log.op(None).write("/home/user/a", b"a2").commit();
        log.op(None).delete("/home/user/a").commit();
        log.op(None).create("/home/user/b", b"b").commit();
        log.expire(OpId(1));
        let expired = history(
            &log,
            &HistoryQuery {
                state: Some(OpState::Expired),
                ..query()
            },
        )
        .unwrap();
        assert_eq!(
            expired.iter().map(|r| OpId(r.id)).collect::<Vec<_>>(),
            [OpId(1)]
        );
        let by_path = history(
            &log,
            &HistoryQuery {
                path: Some(abs("/home/user/a")),
                ..query()
            },
        )
        .unwrap();
        assert_eq!(
            by_path.iter().map(|r| OpId(r.id)).collect::<Vec<_>>(),
            [OpId(2)]
        );
        let deleted = history(
            &log,
            &HistoryQuery {
                deleted_only: true,
                ..query()
            },
        )
        .unwrap();
        assert_eq!(
            deleted.iter().map(|r| OpId(r.id)).collect::<Vec<_>>(),
            [OpId(2)]
        );
    }

    /// Checks that history hides transient entries and shows corrupt as expired.
    #[test]
    fn history_hides_transient_entries_and_shows_corrupt_as_expired() {
        let log = TestLog::new();
        log.op(None).create("/home/user/a", b"a").commit();
        log.op(None).create("/home/user/b", b"b").commit();
        log.op(None).create("/home/user/c", b"c").commit();
        log.set_state(OpId(2), EntryState::Prepared);
        log.set_state(OpId(3), EntryState::Corrupt);
        let records = history(&log, &query()).unwrap();
        assert_eq!(
            records.iter().map(|r| OpId(r.id)).collect::<Vec<_>>(),
            [OpId(3), OpId(1)]
        );
        assert_eq!(records[0].state, OpState::Expired);
    }

    /// Checks that history shows tombstones as expired with metrics.
    #[test]
    fn history_shows_tombstones_as_expired_with_metrics() {
        let log = TestLog::new();
        log.op(None)
            .create("/home/user/a", b"a")
            .create("/home/user/b", b"b")
            .commit();
        log.expire(OpId(1));
        let records = history(&log, &query()).unwrap();
        assert_eq!(records[0].state, OpState::Expired);
        assert_eq!(records[0].files, 2);
        assert_eq!(records[0].summary, "2 items");
    }

    /// Checks that history shows when an available entry expires by age.
    #[test]
    fn history_shows_when_an_available_entry_expires_by_age() {
        let log = TestLog::new();
        log.op(None).create("/home/user/a", b"a").commit();
        log.op(None).create("/home/user/b", b"b").commit();
        log.op(None).create("/home/user/c", b"c").commit();
        log.set_expires_after(OpId(1), Duration::from_mins(30));
        log.set_expires_after(OpId(2), Duration::from_mins(30));
        pin(
            &log,
            &PinRequest {
                ids: vec![OpId(2)],
                release: false,
                until: None,
            },
        )
        .unwrap();
        let records = history(&log, &query()).unwrap();
        // Newest first: the entry without an age limit, the pinned one and the
        // plain one.
        assert_eq!(records[0].expires, None);
        assert_eq!(
            records[1].expires, None,
            "a pinned entry does not expire by age"
        );
        let expected = Instant::saturating_from_wall(
            log.entry(OpId(1))
                .time
                .saturating_add(Duration::from_mins(30)),
        );
        assert_eq!(records[2].expires, Some(expected));
        log.set_state(OpId(1), EntryState::Undone);
        let undone = history(&log, &query()).unwrap();
        assert_eq!(undone[2].expires, None, "an undone entry has no deadline");
    }

    /// History with the protection of the sessions, one hour of idle time and
    /// the clock at the time of the first entry.
    fn protected(log: &TestLog, query: &HistoryQuery) -> Vec<super::OperationRecord> {
        let mut records = history(log, query).unwrap();
        let now = Instant::saturating_from_wall(log.entry(OpId(1)).time);
        super::protect_sessions_of(log, &mut records, Duration::from_hours(1), now);
        records
    }

    /// Checks that an entry of a session that has not ended expires no
    /// earlier than the end of the session.
    #[test]
    fn an_entry_of_a_session_that_has_not_ended_expires_when_the_session_ends() {
        let log = TestLog::new();
        log.op(Some("s1")).create("/home/user/a", b"a").commit();
        log.set_expires_after(OpId(1), Duration::from_mins(30));
        let records = protected(&log, &query());
        let by_age = Instant::saturating_from_wall(
            log.entry(OpId(1))
                .time
                .saturating_add(Duration::from_mins(30)),
        );
        assert!(
            records[0].expires > Some(by_age),
            "{:?} is not after {by_age:?}",
            records[0].expires
        );
    }

    /// Checks that a query that leaves out the newest entry of a session
    /// gives the same `expires` as a query that shows it.
    #[test]
    fn a_query_before_the_newest_entry_of_a_session_keeps_the_end_of_the_session() {
        let log = TestLog::new();
        log.op(Some("s1")).create("/home/user/a", b"a").commit();
        log.op(Some("s1")).create("/home/user/b", b"b").commit();
        log.set_expires_after(OpId(1), Duration::from_mins(30));
        let all = protected(&log, &query());
        let older = protected(
            &log,
            &HistoryQuery {
                before: Some(OpId(2)),
                ..query()
            },
        );
        let first = |records: &[super::OperationRecord]| {
            records
                .iter()
                .find(|record| record.id == 1)
                .and_then(|record| record.expires)
        };
        assert!(first(&older).is_some());
        assert_eq!(first(&older), first(&all));
    }

    /// Checks that history names why an entry expired.
    #[test]
    fn history_names_why_an_entry_expired() {
        let log = TestLog::new();
        log.op(None).create("/home/user/a", b"a").commit();
        log.op(None).create("/home/user/b", b"b").commit();
        log.op(None).create("/home/user/c", b"c").commit();
        log.expire_because(OpId(1), ExpiryReason::Space);
        log.expire_because(OpId(2), ExpiryReason::Time);
        let records = history(&log, &query()).unwrap();
        assert_eq!(records[0].expired_by, None);
        assert_eq!(records[1].expired_by.as_deref(), Some("time"));
        assert_eq!(records[2].expired_by.as_deref(), Some("space"));
        assert_eq!(records[1].expires, None);
    }

    /// Checks that history marks pinned entries.
    #[test]
    fn history_marks_pinned_entries() {
        let log = TestLog::new();
        log.op(None).create("/home/user/a", b"a").commit();
        log.op(None).create("/home/user/b", b"b").commit();
        pin(
            &log,
            &PinRequest {
                ids: vec![OpId(1)],
                release: false,
                until: None,
            },
        )
        .unwrap();
        let records = history(&log, &query()).unwrap();
        assert!(!records[0].pinned);
        assert!(records[1].pinned);
        log.advance(Duration::from_hours(25));
        let later = history(&log, &query()).unwrap();
        assert!(!later[1].pinned);
    }

    /// Checks that history summarizes effects.
    #[test]
    fn history_summarizes_effects() {
        let log = TestLog::new();
        log.put("/home/user/a", b"a");
        log.op(None)
            .write("/home/user/a", b"a2")
            .create("/home/user/b", b"b")
            .create("/home/user/c", b"c")
            .commit();
        log.op(None).external_only().commit();
        let records = history(&log, &query()).unwrap();
        assert_eq!(records[0].summary, "external effect only");
        assert_eq!(records[1].summary, "2 created, 1 modified");
    }

    /// Checks that details reports items with undone and released markers.
    #[test]
    fn details_reports_items_with_undone_and_released_markers() {
        let log = TestLog::new();
        log.op(None)
            .create("/home/user/a", b"a")
            .create("/home/user/b", b"b")
            .commit();
        log.mark_undone(OpId(1), 0, OpId(7));
        log.release_item(OpId(1), 1);
        let found = details(&log, OpId(1)).unwrap();
        assert_eq!(found.record.state, OpState::Partial);
        assert_eq!(found.items.len(), 2);
        assert!(found.items[0].undone && !found.items[0].released);
        assert!(found.items[1].released && !found.items[1].undone);
        assert_eq!(found.items[0].path, fs_path("/home/user/a"));
    }

    /// Checks that details rejects unknown transient and corrupt entries.
    #[test]
    fn details_rejects_unknown_transient_and_corrupt_entries() {
        let log = TestLog::new();
        log.op(None).create("/home/user/a", b"a").commit();
        log.op(None).create("/home/user/b", b"b").commit();
        assert_eq!(details(&log, OpId(9)).unwrap_err().code, ErrorCode::LogNoop);
        log.set_state(OpId(1), EntryState::RollingBack);
        assert_eq!(details(&log, OpId(1)).unwrap_err().code, ErrorCode::LogNoop);
        log.set_state(OpId(2), EntryState::Corrupt);
        assert_eq!(
            details(&log, OpId(2)).unwrap_err().code,
            ErrorCode::TrashCorrupt
        );
    }

    /// Builds the manifest, the state record and the items of the entry in the given state.
    fn part(state: EntryState) -> (Manifest, StateRecord, Items) {
        (
            crate::manifest::tests::sample(),
            StateRecord::new(state),
            Items::default(),
        )
    }

    use super::LogEntry;
    use crate::manifest::{ItemState, Items, Manifest, StateRecord};

    /// Checks that an entry without parts does not exist.
    #[test]
    fn an_entry_without_parts_does_not_exist() {
        assert!(LogEntry::from_parts(&[]).is_none());
    }

    /// Checks that an entry with a committed and a prepared part is in progress and stays unlisted.
    #[test]
    fn an_entry_with_a_committed_and_a_prepared_part_is_in_progress_and_stays_unlisted() {
        for parts in [
            [part(EntryState::Committed), part(EntryState::Prepared)],
            [part(EntryState::Prepared), part(EntryState::Committed)],
        ] {
            let entry = LogEntry::from_parts(&parts).unwrap();
            assert_eq!(entry.state, EntryState::Prepared);
            assert!(!entry.is_available());
            assert!(!entry.is_expired());
        }
    }

    /// Checks that an entry takes the most advanced state of its parts.
    #[test]
    fn an_entry_takes_the_most_advanced_state_of_its_parts() {
        let table = [
            (
                EntryState::Committed,
                EntryState::Partial,
                EntryState::Partial,
            ),
            (EntryState::Partial, EntryState::Undone, EntryState::Undone),
            (
                EntryState::Undone,
                EntryState::Expiring,
                EntryState::Expiring,
            ),
            (
                EntryState::Expiring,
                EntryState::Expired,
                EntryState::Expired,
            ),
            (
                EntryState::Committed,
                EntryState::Corrupt,
                EntryState::Corrupt,
            ),
            (
                EntryState::Committed,
                EntryState::Committed,
                EntryState::Committed,
            ),
        ];
        for (first, second, merged) in table {
            for parts in [[part(first), part(second)], [part(second), part(first)]] {
                let entry = LogEntry::from_parts(&parts).unwrap();
                assert_eq!(entry.state, merged, "{first:?} {second:?}");
            }
        }
        let single = LogEntry::from_parts(&[part(EntryState::Committed)]).unwrap();
        assert!(single.is_available());
        assert!(!single.is_expired());
        let expired = LogEntry::from_parts(&[part(EntryState::Expiring)]).unwrap();
        assert!(!expired.is_available());
        assert!(expired.is_expired());
    }

    /// Checks that an entry reports the metrics hash and items of its manifest.
    #[test]
    #[allow(clippy::cognitive_complexity)] // one scenario with many checks
    fn an_entry_reports_the_metrics_hash_and_items_of_its_manifest() {
        use nurt_contracts::log::{SessionId, TargetIndex};
        let mut manifest = crate::manifest::tests::sample();
        let digest = manifest.seal().unwrap();
        let states = Items {
            items: vec![ItemState {
                index: TargetIndex(0),
                released: true,
                undone_by: Some(OpId(40)),
            }],
        };
        let entry =
            LogEntry::from_parts(&[(manifest, StateRecord::new(EntryState::Committed), states)])
                .unwrap();
        assert_eq!(entry.op, OpId(18));
        assert_eq!((entry.files, entry.bytes), (1, 1131));
        assert_eq!(entry.manifest_hash, digest);
        assert_eq!(entry.volumes.len(), 1);
        assert_eq!(entry.items.len(), 1);
        assert!(entry.items[0].released);
        assert_eq!(entry.items[0].undone_by, Some(OpId(40)));
        assert!(!entry.items[0].is_restorable());
        assert!(!entry.items[0].is_in_effect());
        assert!(entry.in_session(None));
        assert!(entry.in_session(Some(&SessionId("s-1".to_owned()))));
        assert!(!entry.in_session(Some(&SessionId("other".to_owned()))));
    }

    /// Checks that an entry reports irreversible targets of its manifest.
    #[test]
    fn an_entry_reports_irreversible_targets_of_its_manifest() {
        use nurt_contracts::report::Irreversible;

        let mut manifest = crate::manifest::tests::sample();
        manifest.targets[0].irreversible = Some(Irreversible::TrashError);
        let entry = LogEntry::from_parts(&[(
            manifest,
            StateRecord::new(EntryState::Committed),
            Items { items: Vec::new() },
        )])
        .unwrap();
        assert_eq!(entry.irreversible.len(), 1);
        assert_eq!(entry.irreversible[0].reason, Irreversible::TrashError);
        assert_eq!(
            entry.irreversible[0].path.as_deref(),
            Some(nurt_testkit::paths::abs("/srv/app/src/a.go").as_str())
        );
    }

    /// Checks that an unsealed manifest has the zero hash and untouched items are restorable.
    #[test]
    fn an_unsealed_manifest_has_the_zero_hash_and_untouched_items_are_restorable() {
        let entry = LogEntry::from_parts(&[part(EntryState::Committed)]).unwrap();
        assert_eq!(entry.manifest_hash, super::UNSEALED);
        assert!(entry.items[0].is_restorable());
        assert!(entry.items[0].is_in_effect());
        assert!(!entry.is_undo());
    }

    /// Returns the ids of the `records`.
    fn ids(records: &[nurt_contracts::log::OperationRecord]) -> Vec<u64> {
        records.iter().map(|record| record.id).collect()
    }

    /// Checks that history bounds exclude the named entry and a zero limit lists nothing.
    #[test]
    fn history_bounds_exclude_the_named_entry_and_a_zero_limit_lists_nothing() {
        let log = TestLog::new();
        for n in 0..5 {
            log.op(None)
                .create(&format!("/home/user/f{n}"), b"x")
                .commit();
        }
        let with = |query: HistoryQuery| ids(&history(&log, &query).unwrap());
        assert_eq!(
            with(HistoryQuery {
                before: Some(OpId(3)),
                ..query()
            }),
            [2, 1]
        );
        assert!(
            with(HistoryQuery {
                before: Some(OpId(1)),
                ..query()
            })
            .is_empty()
        );
        assert!(
            with(HistoryQuery {
                since: Some(OpId(5)),
                ..query()
            })
            .is_empty()
        );
        assert_eq!(
            with(HistoryQuery {
                since: Some(OpId(0)),
                ..query()
            }),
            [5, 4, 3, 2, 1]
        );
        assert_eq!(
            with(HistoryQuery {
                limit: Some(1),
                ..query()
            }),
            [5]
        );
        assert!(
            with(HistoryQuery {
                limit: Some(0),
                ..query()
            })
            .is_empty()
        );
        assert_eq!(
            with(HistoryQuery {
                limit: Some(u32::MAX),
                ..query()
            })
            .len(),
            5
        );
    }

    /// Checks that history of an empty log is empty.
    #[test]
    fn history_of_an_empty_log_is_empty() {
        let log = TestLog::new();
        assert!(history(&log, &query()).unwrap().is_empty());
        let by_path = HistoryQuery {
            path: Some(abs("/home/user/none")),
            ..query()
        };
        assert!(history(&log, &by_path).unwrap().is_empty());
    }

    /// Checks that details of an expired entry list no items.
    #[test]
    fn details_of_an_expired_entry_list_no_items() {
        let log = TestLog::new();
        log.op(None).create("/home/user/a", b"a").commit();
        log.expire(OpId(1));
        let found = details(&log, OpId(1)).unwrap();
        assert_eq!(found.record.state, OpState::Expired);
        assert_eq!(found.record.files, 1);
        assert_eq!(found.record.summary, "1 item");
        assert!(found.items.is_empty());
    }

    /// Checks that history state filter separates available and expired entries.
    #[test]
    fn history_state_filter_separates_available_and_expired_entries() {
        let log = TestLog::new();
        log.op(None).create("/home/user/a", b"a").commit();
        log.op(None).create("/home/user/b", b"b").commit();
        log.expire(OpId(1));
        let listed = |state: OpState| {
            ids(&history(
                &log,
                &HistoryQuery {
                    state: Some(state),
                    ..query()
                },
            )
            .unwrap())
        };
        assert_eq!(listed(OpState::Available), [2]);
        assert_eq!(listed(OpState::Expired), [1]);
        assert!(listed(OpState::Partial).is_empty());
    }

    /// The states of the host in the test: entry 3 was undone by inverse
    /// programs and entry 2 left nothing to restore.
    #[derive(Default)]
    struct HostStates {
        /// How many times the log asked for states.
        asked: std::sync::atomic::AtomicUsize,
    }

    impl nurt_contracts::log::EntryStanding for HostStates {
        /// The states of entries 2 and 3; the others stay available. Each
        /// listing asks once, with every available entry of the page.
        fn states_of(
            &self,
            entries: &[(OpId, u64, bool)],
        ) -> Vec<Option<(OpState, Option<nurt_contracts::log::ExpiryReason>)>> {
            self.asked
                .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            entries
                .iter()
                .map(|(op, _, _)| match op.0 {
                    3 => Some((OpState::Undone, None)),
                    2 => Some((
                        OpState::Expired,
                        Some(nurt_contracts::log::ExpiryReason::Irreversible),
                    )),
                    _ => None,
                })
                .collect()
        }
    }

    /// Checks that the states of the host apply before the filter of the state
    /// and the limit, and that an expired entry names why.
    #[test]
    fn the_states_of_the_host_apply_before_the_filter_of_the_state() {
        let log = TestLog::new();
        for name in ["a", "b", "c", "d"] {
            log.op(None)
                .create(&format!("/home/user/{name}"), b"x")
                .commit();
        }
        let host = HostStates::default();
        let listed = |state: Option<OpState>, limit: Option<u32>| {
            super::listed_with(
                &HistoryQuery {
                    state,
                    limit,
                    ..query()
                },
                &host,
                |query| history(&log, query),
            )
            .unwrap()
        };
        assert_eq!(ids(&listed(Some(OpState::Available), None)), [4, 1]);
        assert_eq!(ids(&listed(Some(OpState::Available), Some(1))), [4]);
        assert_eq!(ids(&listed(Some(OpState::Undone), None)), [3]);
        let expired = listed(Some(OpState::Expired), None);
        assert_eq!(ids(&expired), [2]);
        assert_eq!(expired[0].expired_by.as_deref(), Some("irreversible"));
        assert_eq!(expired[0].expires, None);
        let all = listed(None, None);
        let states: Vec<OpState> = all.iter().map(|record| record.state).collect();
        assert_eq!(
            states,
            [
                OpState::Available,
                OpState::Undone,
                OpState::Expired,
                OpState::Available
            ]
        );
        let before = host.asked.load(std::sync::atomic::Ordering::Relaxed);
        listed(None, None);
        assert_eq!(
            host.asked.load(std::sync::atomic::Ordering::Relaxed),
            before + 1,
            "one listing asks the host once"
        );
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
