// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-trash::undo
// Responsibility:   Undo, redo and the rollback of committed entries.
// Dependencies:     nurt_contracts, nurt_fs, nurt_testkit, sha2
// Author:           Danaco Official
// Version:          0.1.9, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Undo, redo and the rollback of committed entries.
//!
//! An undo runs in three phases. Selection turns the request into a plan:
//! the items to restore, newest entry first and, within an entry, in reverse
//! order of declaration. The check compares every item of the whole plan
//! with the log before anything is written; a difference changes
//! nothing, consumes no operation number and, depending on `on_conflict`,
//! fails, aborts, extends the plan by later entries or is overridden.
//! Execution is an ordinary recorded transaction of kind `undo` (or `redo`):
//! the current state of every target is preserved in the new entry first, so
//! the undo itself can be undone, then the items are restored.
//!
//! # Ranges and undo entries
//!
//! Undo and redo entries are ordinary entries and appear inside ranges
//! (`undo to:`, `undo file:`). An item of such an entry reverses the item it
//! names as its source. Within a range, an item is undone only when the chain
//! of sources that lies inside the range has even length: an undo whose
//! source is in the range cancels it and is skipped together with it, while a
//! redo of such an undo restores the effect and is undone. The same rule
//! decides whether a later entry still changes an item.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use nurt_contracts::bound::BoundDocument;
use nurt_contracts::env::WallTime;
use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::fs::{
    AbsPath, ContentHash, ExtendedMeta, FileKind, Follow, FsError, FsErrorKind, LinkKind,
    MetaChange, ProviderSnapshot, ScopePurpose,
};
use nurt_contracts::log::{
    AfterState, BeginRequest, CloneMode, Conflict, ConflictKind, EntryState, Expect, ExpiryReason,
    Mutation, MutationTx, OnConflict, OpId, OpKind, PreserveMode, Preserved, PreviewItem,
    RedoRequest, RollbackReason, RollbackReport, SessionId, Since, SkippedEntry, TargetAction,
    TargetIndex, TargetOutcome, TargetPath, TargetSpec, UndoOutcome, UndoPreview, UndoRequest,
    UndoScope, UndoSelector, UndoneCause, Unrestorable, UnrestorableItem,
};
use nurt_contracts::report::IrreversibleEntry;
use nurt_fs::failpoint::{FailAction, FailPoint, Failpoints};
use sha2::{Digest, Sha256};

use crate::blob;
use crate::conflict::{self, Expected, ItemKey, MergeSource, Refusal, Refused, TargetProbe};
use crate::history::{
    EntryItem, EntrySource, ItemSource, LogEntry, RecordIndex, StoredPart, record_for,
    record_index, stored_parts,
};
use crate::layout::EntryLayout;
use crate::manifest::{
    self, BeforeRecord, ItemRef, ItemState, Manifest, StateRecord, TargetRecord, TargetRole,
};
use crate::merge::{self, Merge};
use crate::store::{self, LogCtx};
use crate::tx::{self, Link, RecordedMeta};

/// Whether undo and redo entries count as steps (`nurt-log.count_undo_as_op`).
const COUNT_UNDO_AS_OP: bool = true;

/// Permission bits of a restored directory whose bits were not recorded.
const DEFAULT_DIR_MODE: u32 = 0o755;

/// One item to restore.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct RestoreItem {
    /// Entry and index of the item being reversed.
    pub(crate) source: ItemSource,
    /// Newer items of the same address that the restore of `source` makes
    /// unnecessary: they are undone with it.
    pub(crate) also: Vec<ItemSource>,
    /// The item as recorded by its entry.
    pub(crate) target: TargetOutcome,
    /// Role of the record for renames across volumes.
    pub(crate) role: TargetRole,
    /// State the address where the entry is now (the destination of a
    /// rename, otherwise the target) must have immediately before the
    /// restore; checked atomically with the change.
    pub(crate) expect: Expect,
    /// Content to write instead of the preserved one: the current content of
    /// a text file with the changes of the operation undone and the later
    /// changes kept.
    pub(crate) merged: Option<Vec<u8>>,
}

impl RestoreItem {
    /// Every item that the restore of this one reverses: the item itself and
    /// the newer items of its address that it supersedes.
    pub(crate) fn sources(&self) -> impl Iterator<Item = ItemSource> + '_ {
        std::iter::once(self.source).chain(self.also.iter().copied())
    }
}

/// Transaction parameters of an undo or redo entry.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct RestorePlan {
    /// `undo` or `redo`.
    pub(crate) kind: OpKind,
    /// Session of the caller; for a rollback, the session of the source.
    pub(crate) session: Option<SessionId>,
    /// Bound program of the call; `None` for a rollback after a failed
    /// check, which records the program of the source entry.
    pub(crate) program: Option<BoundDocument>,
    /// The entry counts towards the step limit (`nurt-log.count_undo_as_op`).
    pub(crate) counts_as_step: bool,
    /// Scope recorded in the entry.
    pub(crate) scope: UndoScope,
    /// Entries undone, newest first; empty for a redo.
    pub(crate) undo_of: Vec<OpId>,
    /// Undo entry redone.
    pub(crate) redo_of: Option<OpId>,
    /// Items in restore order; recorded as the `items` of the entry.
    pub(crate) items: Vec<RestoreItem>,
    /// Cause recorded on source entries that become undone.
    pub(crate) cause: UndoneCause,
}

/// Result of a committed restoring transaction.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Executed {
    /// New entry.
    pub(crate) entry: OpId,
    /// Outcome of every restored item, in plan order.
    pub(crate) restored: Vec<TargetOutcome>,
    /// Irreversible markers of the new entry (current state not preserved).
    pub(crate) irreversible: Vec<IrreversibleEntry>,
}

/// Transaction that restores the items of a plan.
pub(crate) trait RestoreTx {
    /// Assigns the number, writes the prepared entry and preserves the
    /// current state of every target of the plan before any change. Lack of
    /// space never fails: the target is restored without preservation and
    /// marked irreversible.
    fn preserve(&mut self) -> Result<()>;

    /// Restores item `n` of the plan from the data of its source entry,
    /// after checking its expected state.
    fn restore(&mut self, n: usize) -> Result<TargetOutcome>;

    /// Makes the new entry durable (`committed`), then records its effect on
    /// the source entries of the plan with [`update_sources`] while the entry
    /// is still pending, and only then removes it from the pending entries.
    /// After a crash in between, recovery repeats the source updates with
    /// [`apply_source_updates`]. A failure before the entry is durable rolls
    /// the transaction back.
    fn commit(self: Box<Self>) -> Result<Executed>;

    /// Restores the targets changed so far in reverse order.
    fn rollback(self: Box<Self>) -> Result<RollbackReport>;
}

/// Log services used by undo and redo.
pub(crate) trait UndoBackend: EntrySource + TargetProbe {
    /// Opens the restoring transaction of a plan.
    fn begin_restore<'a>(&'a self, plan: &'a RestorePlan) -> Box<dyn RestoreTx + 'a>;

    /// Records in the item state file of `op` that its items were undone by
    /// the entry `by`.
    fn mark_items_undone(&self, op: OpId, items: &[TargetIndex], by: OpId) -> Result<()>;

    /// Changes the persistent state of an entry.
    fn set_state(&self, op: OpId, state: EntryState, cause: Option<UndoneCause>) -> Result<()>;

    /// Fault injection registry.
    fn failpoints(&self) -> &dyn Failpoints;

    /// Whether undo and redo entries count as steps.
    fn count_undo_as_op(&self) -> bool;
}

/// Undoes the entries of the log of the account selected by the request.
///
/// Fails as [`undo_with`]; a plan that went stale is made again once.
pub(crate) fn undo(ctx: &LogCtx, request: &UndoRequest) -> Result<UndoOutcome> {
    planned_again(|| undo_with(ctx, request))
}

/// Redoes an undo entry of the log of the account.
///
/// Fails as [`undo_with`]; a plan that went stale is made again once.
pub(crate) fn redo(ctx: &LogCtx, request: &RedoRequest) -> Result<UndoOutcome> {
    planned_again(|| redo_with(ctx, request))
}

/// Runs an undo or a redo and, when its transaction found a file changed
/// since the plan was made (`E_STALE`, after the rollback), runs it once more
/// from the log as it is now. Another process that undid the same entry
/// meanwhile then gives the answer of the new state (nothing left to undo, or
/// the conflict), instead of a failure that names no cause.
fn planned_again<T>(run: impl Fn() -> Result<T>) -> Result<T> {
    match run() {
        Err(error) if error.code == ErrorCode::Stale => run(),
        other => other,
    }
}

/// Undoes a committed entry of the log of the account because a check
/// after its commit failed.
///
/// Fails as [`rollback_committed_with`].
pub(crate) fn rollback_committed(
    ctx: &LogCtx,
    op: OpId,
    reason: RollbackReason,
) -> Result<UndoOutcome> {
    rollback_committed_with(ctx, op, reason)
}

/// Undoes the entries selected by the request.
///
/// Fails with `E_LOG_NOOP`, `E_TRASH_EXPIRED`, `E_TRASH_CORRUPT`,
/// `E_LOG_PARTIAL` or `E_LOG_CONFLICT` before anything is written,
/// and with the error of the restoring transaction (`E_STALE`,
/// `E_ROLLBACK_FAILED`, a file system error) after it was rolled back.
pub(crate) fn undo_with<S>(store: &S, request: &UndoRequest) -> Result<UndoOutcome>
where
    S: UndoBackend + ?Sized,
{
    let session = request.session.as_ref();
    let view = View::load(store, &stop_for(&request.selector, session))?;
    let mut plan = select(store, &view, request)?;
    let forced = settle(store, &view, &mut plan, request.on_conflict)?;
    if plan.items.is_empty() {
        return Err(conflict::nothing_error(
            "nothing left to undo in the selection; list operations with history",
        ));
    }
    let restore = RestorePlan {
        kind: OpKind::undo(),
        session: request.session.clone(),
        program: Some(request.program.clone()),
        counts_as_step: store.count_undo_as_op(),
        scope: plan.scope,
        undo_of: plan.sources(),
        redo_of: None,
        items: restore_items(store, &plan, &forced)?,
        cause: UndoneCause::Undo,
    };
    let executed = execute(store, &restore)?;
    Ok(outcome(executed, plan, forced))
}

/// Redoes an undo entry: undoes it, with the same check as `undo` and
/// `on_conflict: report`.
///
/// Fails as [`undo_with`].
pub(crate) fn redo_with<S>(store: &S, request: &RedoRequest) -> Result<UndoOutcome>
where
    S: UndoBackend + ?Sized,
{
    let session = request.session.as_ref();
    let stop = match request.undo_entry {
        Some(op) => Stop::AtOrBelow(op),
        None => Stop::RedoCandidate(session),
    };
    let view = View::load(store, &stop)?;
    let (mut plan, undo_entry) = select_redo(&view, request.undo_entry, session)?;
    let forced = settle(store, &view, &mut plan, OnConflict::Report)?;
    if plan.items.is_empty() {
        return Err(conflict::noop_error(undo_entry, None).with_problem("nothing_restorable"));
    }
    let restore = RestorePlan {
        kind: OpKind::redo(),
        session: request.session.clone(),
        program: Some(request.program.clone()),
        counts_as_step: store.count_undo_as_op(),
        scope: UndoScope::Op,
        undo_of: Vec::new(),
        redo_of: Some(undo_entry),
        items: restore_items(store, &plan, &forced)?,
        cause: UndoneCause::Undo,
    };
    let executed = execute(store, &restore)?;
    Ok(outcome(executed, plan, forced))
}

/// Effects of the undo selected by the request, computed without writing.
///
/// Fails as [`preview_with`].
pub(crate) fn preview(ctx: &LogCtx, request: &UndoRequest) -> Result<UndoPreview> {
    preview_with(ctx, request)
}

/// Effects of the undo selected by the request: the files that return to an
/// earlier state, the items that cannot be restored, the differences between
/// the current state and the log and the entries of other sessions that
/// stay alone. Nothing is written and no number is consumed.
///
/// Differences and expired entries are reported, not raised: a call of `undo`
/// with `on_conflict: report` would fail with them. Fails with
/// `E_LOG_NOOP` when the selection holds nothing at all, and with
/// `E_TRASH_CORRUPT` for a corrupt entry of it.
pub(crate) fn preview_with<S>(store: &S, request: &UndoRequest) -> Result<UndoPreview>
where
    S: UndoBackend + ?Sized,
{
    let session = request.session.as_ref();
    let view = View::load(store, &stop_for(&request.selector, session))?;
    let (plan, expired) = match &request.selector {
        UndoSelector::To {
            after,
            all_sessions,
        } => {
            let (plan, expired) = collect_to(&view, *after, *all_sessions, session)?;
            if plan.is_empty() && plan.unrestorable.is_empty() && expired.is_empty() {
                return Err(nothing_after(*after));
            }
            (plan, expired)
        }
        _ => (select(store, &view, request)?, Vec::new()),
    };
    let conflicts = check_plan(store, &view, &plan)?;
    let warnings = preview_warnings(store, &plan, &conflicts, request.on_conflict)?;
    Ok(UndoPreview {
        scope: plan.scope,
        sources: plan.sources(),
        items: preview_items(store, &plan),
        unrestorable: plan.unrestorable.clone(),
        conflicts,
        skipped: plan.skipped.clone(),
        expired,
        warnings,
    })
}

/// State of the address of an item found now, read from the file system or
/// the provider when the preview is made; the state recorded after the change
/// when the address cannot be read.
fn observed_now<S>(store: &S, planned: &Planned) -> Option<AfterState>
where
    S: TargetProbe + ?Sized,
{
    let item = &planned.item;
    let address = conflict::primary(&item.target, item.role);
    match store.observe(&address, true) {
        Ok(seen) => Some(AfterState {
            exists: seen.exists,
            kind: seen.kind,
            size: seen.size,
            hash: seen.hash,
            mode: seen.mode,
            meta: None,
        }),
        Err(_) => item.target.after.clone(),
    }
}

/// Items of a plan joined by address: the newest item gives the state the
/// address has now, the oldest the state it returns to.
fn preview_items<S>(store: &S, plan: &Plan) -> Vec<PreviewItem>
where
    S: TargetProbe + ?Sized,
{
    let mut joined: BTreeMap<TargetPath, PreviewItem> = BTreeMap::new();
    for planned in &plan.items {
        let target = &planned.item.target;
        joined
            .entry(target.path.clone())
            .and_modify(|found| {
                found.ops.push(planned.op);
                found.restored = target.before.clone();
            })
            .or_insert_with(|| PreviewItem {
                path: target.path.clone(),
                ops: vec![planned.op],
                action: target.action.clone(),
                now: observed_now(store, planned),
                restored: target.before.clone(),
            });
    }
    joined.into_values().collect()
}

/// Undoes a committed entry because a check after its commit failed.
///
/// Differences found by the check do not stop the rollback; they are
/// reported in `forced`, and the current state is preserved in the new
/// entry. The source entry becomes undone with the cause of the reason.
///
/// Fails with `E_LOG_NOOP` when the entry does not exist, is not
/// committed or has nothing to restore, and with `E_ROLLBACK_FAILED` listing
/// the items when the restore fails.
pub(crate) fn rollback_committed_with<S>(
    store: &S,
    op: OpId,
    reason: RollbackReason,
) -> Result<UndoOutcome>
where
    S: UndoBackend + ?Sized,
{
    let view = View::load(store, &Stop::AtOrBelow(op))?;
    let entry = match view.get(op) {
        Some(entry) if entry.state == EntryState::Committed => entry,
        found => return Err(conflict::noop_error(op, found.map(|entry| entry.state))),
    };
    let mut plan = Plan::new(UndoScope::Op);
    plan.add_entry(entry, |_| true);
    if plan.items.is_empty() {
        return Err(conflict::noop_error(op, Some(entry.state)).with_problem("nothing_restorable"));
    }
    let forced = check_plan(store, &view, &plan)?;
    let restore = RestorePlan {
        kind: OpKind::undo(),
        session: entry.session.clone(),
        program: None,
        counts_as_step: store.count_undo_as_op(),
        scope: UndoScope::Op,
        undo_of: vec![op],
        redo_of: None,
        items: restore_items(store, &plan, &forced)?,
        cause: cause_of(reason),
    };
    let executed = execute(store, &restore).map_err(|error| {
        if error.code == ErrorCode::RollbackFailed || error.effect_applied {
            error
        } else {
            let paths: Vec<TargetPath> = plan
                .items
                .iter()
                .map(|planned| planned.item.target.path.clone())
                .collect();
            conflict::rollback_failed_error(&paths).with_cause(error)
        }
    })?;
    Ok(outcome(executed, plan, forced))
}

fn cause_of(reason: RollbackReason) -> UndoneCause {
    match reason {
        RollbackReason::VerifyFailed => UndoneCause::VerifyFailed,
        RollbackReason::ValidateFailed => UndoneCause::ValidateFailed,
        _ => UndoneCause::RolledBack,
    }
}

/// Entries loaded for one call, newest first.
struct View {
    entries: Vec<LogEntry>,
    index: HashMap<OpId, usize>,
    /// Positions of the items by target index, for entries whose item at
    /// position `n` does not have target index `n` (entries with several
    /// parts); the first item of an index is kept.
    positions: HashMap<OpId, HashMap<TargetIndex, usize>>,
}

/// Last entry a call needs, scanning from the newest.
enum Stop<'a> {
    /// Every entry.
    Never,
    /// Down to the first entry with a number at or below this one.
    AtOrBelow(OpId),
    /// Down to the default candidate of `undo`.
    UndoCandidate(Option<&'a SessionId>),
    /// Down to the default candidate of `redo`.
    RedoCandidate(Option<&'a SessionId>),
}

impl Stop<'_> {
    /// Tells whether the loading of the history has reached `entry`, which is the entry that stops it.
    fn reached(&self, entry: &LogEntry) -> bool {
        match self {
            Self::Never => false,
            Self::AtOrBelow(op) => entry.op <= *op,
            Self::UndoCandidate(session) => is_undo_candidate(entry, *session),
            Self::RedoCandidate(session) => is_redo_candidate(entry, *session),
        }
    }
}

/// Tells whether `entry` is available, not an undo and in `session`, so that an undo would pick it.
fn is_undo_candidate(entry: &LogEntry, session: Option<&SessionId>) -> bool {
    entry.is_available() && !entry.is_undo() && entry.in_session(session)
}

/// Tells whether `entry` is available, an undo and in `session`, so that a redo would pick it.
fn is_redo_candidate(entry: &LogEntry, session: Option<&SessionId>) -> bool {
    entry.is_available() && entry.is_undo() && entry.in_session(session)
}

fn stop_for<'a>(selector: &UndoSelector, session: Option<&'a SessionId>) -> Stop<'a> {
    match selector {
        UndoSelector::Last => Stop::UndoCandidate(session),
        UndoSelector::Op(op)
        | UndoSelector::Paths { op, .. }
        | UndoSelector::To { after: op, .. }
        | UndoSelector::File {
            since: Some(Since::Op(op)),
            ..
        } => Stop::AtOrBelow(*op),
        UndoSelector::File { .. } => Stop::Never,
    }
}

impl View {
    fn load<S>(store: &S, stop: &Stop<'_>) -> Result<Self>
    where
        S: EntrySource + ?Sized,
    {
        let mut entries = Vec::new();
        for op in store.entry_ids()? {
            let Some(entry) = store.load(op)? else {
                continue;
            };
            let reached = stop.reached(&entry);
            entries.push(entry);
            if reached {
                break;
            }
        }
        Ok(Self::from_entries(entries))
    }

    /// Builds the view from `entries` and indexes them by operation and by the position of each target item.
    fn from_entries(entries: Vec<LogEntry>) -> Self {
        let index = entries
            .iter()
            .enumerate()
            .map(|(position, entry)| (entry.op, position))
            .collect();
        let positions = entries
            .iter()
            .filter(|entry| !is_positional(entry))
            .map(|entry| {
                let mut positions = HashMap::with_capacity(entry.items.len());
                for (position, item) in entry.items.iter().enumerate() {
                    positions.entry(item.target.index).or_insert(position);
                }
                (entry.op, positions)
            })
            .collect();
        Self {
            entries,
            index,
            positions,
        }
    }

    /// Returns the loaded entry `op`, when there is one.
    fn get(&self, op: OpId) -> Option<&LogEntry> {
        self.index
            .get(&op)
            .and_then(|&position| self.entries.get(position))
    }

    /// Item of a loaded entry with the given target index.
    fn item<'v>(&'v self, entry: &'v LogEntry, index: TargetIndex) -> Option<&'v EntryItem> {
        let position = match self.positions.get(&entry.op) {
            Some(positions) => *positions.get(&index)?,
            None => usize::try_from(index.0).ok()?,
        };
        entry.items.get(position)
    }

    /// Iterates over the loaded entries, newest first.
    fn newest_first(&self) -> impl Iterator<Item = &LogEntry> {
        self.entries.iter()
    }
}

/// Whether every item of the entry is stored at the position of its target
/// index.
fn is_positional(entry: &LogEntry) -> bool {
    entry.items.iter().enumerate().all(|(position, item)| {
        usize::try_from(item.target.index.0).is_ok_and(|index| index == position)
    })
}

/// Entries whose effect a range covers.
#[derive(Debug, Clone, Copy)]
enum Bound {
    All,
    After(OpId),
    Since(WallTime),
}

impl Bound {
    fn of(since: Option<&Since>) -> Self {
        match since {
            None => Self::All,
            Some(Since::Op(op)) => Self::After(*op),
            Some(Since::Time(time)) => Self::Since(*time),
        }
    }

    /// Tells whether `entry` lies in the range: every entry for the whole history, a newer operation than the one given, or an entry made at or after the given time.
    fn contains(self, entry: &LogEntry) -> bool {
        match self {
            Self::All => true,
            Self::After(op) => entry.op > op,
            Self::Since(time) => entry.time >= time,
        }
    }
}

/// Whether the change of an item is still in effect with respect to the
/// range: the chain of its sources inside the range has even length.
///
/// A source that was already visited ends the chain, so that a damaged
/// manifest whose source names its own item cannot loop.
fn net_applied(view: &View, item: &EntryItem, bound: Bound) -> bool {
    let mut applied = true;
    let mut visited = HashSet::new();
    let mut next = item.source;
    while let Some(source) = next {
        if !visited.insert(source) {
            break;
        }
        let Some(entry) = view.get(source.op).filter(|entry| bound.contains(entry)) else {
            break;
        };
        applied = !applied;
        next = view
            .item(entry, source.index)
            .and_then(|found| found.source);
    }
    applied
}

/// Item of the plan.
#[derive(Debug, Clone)]
struct Planned {
    op: OpId,
    item: EntryItem,
}

/// Selection of an undo or redo.
#[derive(Debug)]
struct Plan {
    scope: UndoScope,
    /// Items in restore order.
    items: Vec<Planned>,
    /// Entries considered, including those that contributed no item.
    entries: BTreeSet<OpId>,
    skipped: Vec<SkippedEntry>,
    /// Items released for space.
    released: Vec<TargetPath>,
    /// Entries with items released for space.
    released_in: Vec<OpId>,
    /// Items whose previous state was never kept.
    unpreserved: Vec<TargetPath>,
    /// Items that cannot be restored, with their entry and the reason.
    unrestorable: Vec<UnrestorableItem>,
    /// Ready programs offered with a conflict.
    fixes: Vec<String>,
    /// Content that `on_conflict: force` writes for the items whose file
    /// changed after the operation, by entry and item.
    merged: HashMap<(OpId, TargetIndex), Merged>,
}

/// Content of a file with the changes of one operation undone.
#[derive(Debug, Clone)]
struct Merged {
    /// The content to write.
    content: Vec<u8>,
    /// Hash of the content found now, which the write checks.
    current: ContentHash,
}

impl Plan {
    fn new(scope: UndoScope) -> Self {
        Self {
            scope,
            items: Vec::new(),
            entries: BTreeSet::new(),
            skipped: Vec::new(),
            released: Vec::new(),
            released_in: Vec::new(),
            unpreserved: Vec::new(),
            unrestorable: Vec::new(),
            fixes: Vec::new(),
            merged: HashMap::new(),
        }
    }

    /// Adds the items of an entry selected by `keep` that are still in
    /// effect, in reverse order of declaration.
    fn add_entry(&mut self, entry: &LogEntry, keep: impl Fn(&EntryItem) -> bool) {
        self.entries.insert(entry.op);
        let mut released = false;
        for item in entry.items.iter().rev() {
            if !item.is_in_effect() || !keep(item) {
                continue;
            }
            if item.is_restorable() {
                self.items.push(Planned {
                    op: entry.op,
                    item: item.clone(),
                });
            } else if item.released {
                self.released.push(item.target.path.clone());
                self.unrestorable.push(UnrestorableItem {
                    op: entry.op,
                    path: item.target.path.clone(),
                    reason: Unrestorable::ReleasedForSpace,
                    irreversible: item.target.irreversible,
                });
                released = true;
            } else {
                self.unpreserved.push(item.target.path.clone());
                self.unrestorable.push(UnrestorableItem {
                    op: entry.op,
                    path: item.target.path.clone(),
                    reason: Unrestorable::NotKept,
                    irreversible: item.target.irreversible,
                });
            }
        }
        if released {
            self.released_in.push(entry.op);
        }
    }

    /// Restores the order newest entry first after entries were added.
    fn sort(&mut self) {
        self.items
            .sort_by_key(|planned| std::cmp::Reverse(planned.op));
    }

    /// Entries with items in the plan, newest first.
    fn sources(&self) -> Vec<OpId> {
        let mut sources: Vec<OpId> = self.items.iter().map(|planned| planned.op).collect();
        sources.dedup();
        sources
    }

    fn is_empty(&self) -> bool {
        self.items.is_empty() && self.released.is_empty()
    }
}

/// `E_TRASH_EXPIRED` for the entries `ops` of the view, each with the reason
/// that the log recorded when it released the entry.
fn expired_in(view: &View, ops: &[OpId]) -> Error {
    let entries: Vec<(OpId, Option<ExpiryReason>)> = ops
        .iter()
        .map(|op| (*op, view.get(*op).and_then(|entry| entry.expired_by)))
        .collect();
    conflict::expired_error(&entries)
}

/// Returns the entry `op` when it can be undone or redone, which means committed or partial.
///
/// # Errors
///
/// Returns a no-op error when the entry is unknown or not in a usable state, an expired error when it expired, and a corrupt error when it is corrupt.
fn entry_gate(view: &View, op: OpId) -> Result<&LogEntry> {
    let entry = view.get(op).ok_or_else(|| conflict::noop_error(op, None))?;
    match entry.state {
        EntryState::Committed | EntryState::Partial => Ok(entry),
        EntryState::Expiring | EntryState::Expired => Err(expired_in(view, &[op])),
        EntryState::Corrupt => Err(conflict::corrupt_error(op)),
        state => Err(conflict::noop_error(op, Some(state))),
    }
}

fn select<S>(store: &S, view: &View, request: &UndoRequest) -> Result<Plan>
where
    S: TargetProbe + ?Sized,
{
    let session = request.session.as_ref();
    let mut plan = match &request.selector {
        UndoSelector::Last => select_last(view, session)?,
        UndoSelector::Op(op) => select_op(view, *op)?,
        UndoSelector::To {
            after,
            all_sessions,
        } => select_to(view, *after, *all_sessions, session)?,
        UndoSelector::File { path, since } => select_file(store, view, path, since.as_ref())?,
        UndoSelector::Paths { op, paths } => select_paths(store, view, *op, paths)?,
    };
    plan.fixes = fixes(&request.selector, &plan);
    Ok(plan)
}

fn select_last(view: &View, session: Option<&SessionId>) -> Result<Plan> {
    let entry = view
        .newest_first()
        .find(|entry| is_undo_candidate(entry, session))
        .ok_or_else(|| {
            conflict::nothing_error("nothing to undo in this session; list operations with history")
        })?;
    select_op(view, entry.op)
}

fn select_op(view: &View, op: OpId) -> Result<Plan> {
    let entry = entry_gate(view, op)?;
    let mut plan = Plan::new(UndoScope::Op);
    plan.add_entry(entry, |_| true);
    if plan.is_empty() {
        if entry.kind.is_erase() {
            return Err(conflict::erased_error(op));
        }
        return Err(conflict::noop_error(op, Some(entry.state)).with_problem("nothing_restorable"));
    }
    Ok(plan)
}

fn select_to(
    view: &View,
    after: OpId,
    all_sessions: bool,
    session: Option<&SessionId>,
) -> Result<Plan> {
    let (plan, expired) = collect_to(view, after, all_sessions, session)?;
    if !expired.is_empty() {
        return Err(expired_in(view, &expired));
    }
    if plan.is_empty() {
        return Err(nothing_after(after));
    }
    Ok(plan)
}

fn nothing_after(after: OpId) -> Error {
    conflict::nothing_error(&format!(
        "nothing to undo after operation {}; list operations with history",
        after.0
    ))
}

/// Plan of the entries newer than `after` that the session may undo, and the
/// entries of the range that expired. Fails only for a corrupt entry.
fn collect_to(
    view: &View,
    after: OpId,
    all_sessions: bool,
    session: Option<&SessionId>,
) -> Result<(Plan, Vec<OpId>)> {
    let bound = Bound::After(after);
    let mut plan = Plan::new(UndoScope::To);
    let mut expired = Vec::new();
    for entry in view.newest_first().filter(|entry| bound.contains(entry)) {
        if !all_sessions && !entry.in_session(session) {
            if entry.is_available() {
                plan.skipped.push(SkippedEntry {
                    op: entry.op,
                    session: entry.session.clone(),
                });
            }
            continue;
        }
        match entry.state {
            EntryState::Committed | EntryState::Partial => {
                plan.add_entry(entry, |item| net_applied(view, item, bound));
            }
            EntryState::Expiring | EntryState::Expired => expired.push(entry.op),
            EntryState::Corrupt => return Err(conflict::corrupt_error(entry.op)),
            _ => {}
        }
    }
    Ok((plan, expired))
}

fn select_file<S>(store: &S, view: &View, path: &AbsPath, since: Option<&Since>) -> Result<Plan>
where
    S: TargetProbe + ?Sized,
{
    let key = store.item_key(&TargetPath::Fs(path.clone()))?;
    let bound = Bound::of(since);
    let mut plan = Plan::new(UndoScope::File);
    let mut expired = Vec::new();
    for entry in view.newest_first().filter(|entry| bound.contains(entry)) {
        let touching = touching_items(store, entry, &key)?;
        match entry.state {
            EntryState::Committed | EntryState::Partial => {
                plan.add_entry(entry, |item| {
                    touching.contains(&item.target.index) && net_applied(view, item, bound)
                });
            }
            EntryState::Expiring | EntryState::Expired if since.is_some() => {
                expired.push(entry.op);
            }
            EntryState::Corrupt if since.is_some() || !touching.is_empty() => {
                return Err(conflict::corrupt_error(entry.op));
            }
            _ => {}
        }
    }
    if !expired.is_empty() {
        return Err(expired_in(view, &expired));
    }
    if plan.is_empty() {
        return Err(conflict::nothing_error(&format!(
            "no available operation changed {}; list its operations with history path: {}",
            path.to_language_string(),
            quoted(&path.to_language_string())
        )));
    }
    Ok(plan)
}

/// Target indexes of the items of an entry that address the key.
fn touching_items<S>(store: &S, entry: &LogEntry, key: &ItemKey) -> Result<HashSet<TargetIndex>>
where
    S: TargetProbe + ?Sized,
{
    let mut touching = HashSet::new();
    for item in &entry.items {
        for address in conflict::addresses(&item.target, item.role) {
            if &store.item_key(&address)? == key {
                touching.insert(item.target.index);
            }
        }
    }
    Ok(touching)
}

fn select_paths<S>(store: &S, view: &View, op: OpId, paths: &[TargetPath]) -> Result<Plan>
where
    S: TargetProbe + ?Sized,
{
    let entry = entry_gate(view, op)?;
    let mut wanted = Vec::with_capacity(paths.len());
    for path in paths {
        wanted.push(store.item_key(path)?);
    }
    let wanted_keys: HashSet<&ItemKey> = wanted.iter().collect();
    let mut matched = HashSet::new();
    let mut found = HashSet::new();
    for item in &entry.items {
        for address in conflict::addresses(&item.target, item.role) {
            let key = store.item_key(&address)?;
            if wanted_keys.contains(&key) {
                matched.insert(item.target.index);
                found.insert(key);
            }
        }
    }
    let missing: Vec<&TargetPath> = paths
        .iter()
        .zip(&wanted)
        .filter(|(_, key)| !found.contains(*key))
        .map(|(path, _)| path)
        .collect();
    if !missing.is_empty() {
        let mut error = conflict::nothing_error(&format!(
            "operation {op} did not change {count} of the paths; list its items with history {op} details: true",
            op = op.0,
            count = missing.len()
        ))
        .with_problem("path_not_in_operation");
        for path in missing {
            error = error.with_sample(conflict::display_path(path));
        }
        return Err(error);
    }
    let mut plan = Plan::new(UndoScope::Paths);
    plan.add_entry(entry, |item| matched.contains(&item.target.index));
    if plan.is_empty() {
        return Err(
            conflict::noop_error(op, Some(EntryState::Undone)).with_problem("already_undone")
        );
    }
    Ok(plan)
}

fn select_redo(
    view: &View,
    undo_entry: Option<OpId>,
    session: Option<&SessionId>,
) -> Result<(Plan, OpId)> {
    let entry = match undo_entry {
        Some(op) => {
            let op = undo_that_undid(view, op).unwrap_or(op);
            let entry = entry_gate(view, op)?;
            if !entry.is_undo() {
                return Err(conflict::nothing_error(&format!(
                    "operation {} is not an undo; redo applies undo operations only",
                    op.0
                ))
                .with_problem("not_an_undo")
                .with_detail("op", serde_json::Value::from(op.0)));
            }
            entry
        }
        None => view
            .newest_first()
            .find(|entry| is_redo_candidate(entry, session))
            .ok_or_else(|| {
                conflict::nothing_error(
                    "no undo to redo in this session; list operations with history",
                )
            })?,
    };
    let mut plan = Plan::new(UndoScope::Op);
    plan.add_entry(entry, |_| true);
    Ok((plan, entry.op))
}

/// The newest available undo entry that undid `op`, when `op` is an undone
/// operation and not an undo itself, so that `redo` accepts the number of
/// the original operation as well as the number of its undo.
fn undo_that_undid(view: &View, op: OpId) -> Option<OpId> {
    let original = view.get(op)?;
    if original.is_undo() || original.state != EntryState::Undone {
        return None;
    }
    view.newest_first()
        .find(|entry| entry.is_available() && entry.is_undo() && entry.undo_of.contains(&op))
        .map(|entry| entry.op)
}

/// Applies the conflict policy; returns the conflicts overridden by `force`.
fn settle<S>(store: &S, view: &View, plan: &mut Plan, mode: OnConflict) -> Result<Vec<Conflict>>
where
    S: TargetProbe + ?Sized,
{
    let accepts_partial = matches!(
        mode,
        OnConflict::Partial | OnConflict::Force | OnConflict::Restore
    );
    loop {
        if !plan.released_in.is_empty() && !accepts_partial {
            let available: Vec<TargetPath> = plan
                .items
                .iter()
                .map(|p| p.item.target.path.clone())
                .collect();
            return Err(conflict::partial_error(
                &plan.released_in,
                &available,
                &plan.released,
            ));
        }
        let conflicts = check_plan(store, view, plan)?;
        if conflicts.is_empty() {
            return Ok(conflicts);
        }
        match mode {
            OnConflict::Restore => return Ok(conflicts),
            OnConflict::Force => {
                let report = plan_merge(store, plan, &conflicts)?;
                if !report.refused.is_empty() {
                    return Err(conflict::merge_refused_error(&report.refused, &plan.fixes));
                }
                plan.merged = report.merged;
                return Ok(conflicts);
            }
            OnConflict::Abort => return Err(conflict::aborted_error(conflicts.len())),
            OnConflict::IncludeLater if plan.scope != UndoScope::To => {
                if !include_later(view, plan, &conflicts)? {
                    return Err(conflict::conflict_error(&conflicts, &plan.fixes));
                }
            }
            _ => return Err(conflict::conflict_error(&conflicts, &plan.fixes)),
        }
    }
}

/// Outcome of the merge for the items of a plan whose file changed after the
/// operation.
#[derive(Debug, Default)]
struct MergeReport {
    /// Content to write, by entry and item.
    merged: HashMap<(OpId, TargetIndex), Merged>,
    /// Items that cannot be merged.
    refused: Vec<Refused>,
    /// Items whose later changes a whole restore removes, with the number of
    /// lines when it is known.
    lost: Vec<(TargetPath, Option<usize>)>,
}

/// Merges, for every item of the plan whose file differs from the log and
/// holds text, the undo of the operation into the current content.
///
/// Items that are no change of the content of a file are left to the plain
/// restore.
fn plan_merge<S>(store: &S, plan: &Plan, conflicts: &[Conflict]) -> Result<MergeReport>
where
    S: TargetProbe + ?Sized,
{
    let mut report = MergeReport::default();
    let mut per_address: HashMap<&TargetPath, usize> = HashMap::new();
    for planned in &plan.items {
        *per_address.entry(&planned.item.target.path).or_default() += 1;
    }
    for planned in &plan.items {
        let target = &planned.item.target;
        let differs = conflicts
            .iter()
            .any(|found| found.op == planned.op && found.path == target.path);
        if !differs || planned.item.role != TargetRole::Whole {
            continue;
        }
        let refuse = |reason| Refused {
            op: planned.op,
            path: target.path.clone(),
            reason,
        };
        let (before, after, current) = match store.merge_source(planned.op, target)? {
            MergeSource::NotApplicable => continue,
            MergeSource::NotKept => {
                let unchanged = target
                    .after
                    .as_ref()
                    .and_then(|after| after.hash)
                    .is_some_and(|recorded| {
                        store
                            .observe(&target.path, true)
                            .is_ok_and(|seen| seen.hash == Some(recorded))
                    });
                if !unchanged {
                    report.lost.push((target.path.clone(), None));
                    report.refused.push(refuse(Refusal::NotKept));
                }
                continue;
            }
            MergeSource::Texts {
                before,
                after,
                current,
            } => (before, after, current),
        };
        if after == current {
            continue;
        }
        report
            .lost
            .push((target.path.clone(), merge::changed_lines(&after, &current)));
        if per_address.get(&target.path).copied().unwrap_or(0) > 1 {
            report.refused.push(refuse(Refusal::SeveralOperations));
            continue;
        }
        match merge::undo_changes(&before, &after, &current) {
            Merge::Merged(content) => {
                report.merged.insert(
                    (planned.op, target.index),
                    Merged {
                        content,
                        current: ContentHash(Sha256::digest(&current).into()),
                    },
                );
            }
            Merge::Overlap(lines) => report.refused.push(refuse(Refusal::Overlap(lines))),
            Merge::NotText => report.refused.push(refuse(Refusal::NotText)),
        }
    }
    Ok(report)
}

/// Consequences of the requested conflict behaviour that the preview shows:
/// the lines a whole restore removes and the changes a merge cannot separate.
fn preview_warnings<S>(
    store: &S,
    plan: &Plan,
    conflicts: &[Conflict],
    mode: OnConflict,
) -> Result<Vec<String>>
where
    S: TargetProbe + ?Sized,
{
    if conflicts.is_empty() || !matches!(mode, OnConflict::Force | OnConflict::Restore) {
        return Ok(Vec::new());
    }
    let report = plan_merge(store, plan, conflicts)?;
    let mut warnings = Vec::new();
    if mode == OnConflict::Restore {
        for (path, lines) in &report.lost {
            let removed = match lines {
                Some(lines) => conflict::count_phrase(*lines, "line"),
                None => "an unknown number of lines".to_owned(),
            };
            warnings.push(format!(
                "{}: restores the whole file; removes later changes: {removed}",
                conflict::display_path(path)
            ));
        }
        return Ok(warnings);
    }
    for found in &report.refused {
        let path = conflict::display_path(&found.path);
        warnings.push(match &found.reason {
            Refusal::Overlap(lines) => format!(
                "{path}: lines {} changed after the operation overlap its changes; the undo is refused, on_conflict: restore removes the later changes",
                conflict::lines_text(lines)
            ),
            Refusal::NotText => format!(
                "{path}: the content is not text that can be merged; the undo is refused, on_conflict: restore removes the later changes"
            ),
            Refusal::NotKept => format!(
                "{path}: the content after the operation was not kept; the undo is refused, on_conflict: restore removes the later changes"
            ),
            Refusal::SeveralOperations => format!(
                "{path}: several operations of the selection changed the file; the undo is refused, on_conflict: restore removes the later changes"
            ),
        });
    }
    Ok(warnings)
}

/// Adds the later entries named by the conflicts to the plan; returns false
/// when no entry was added.
fn include_later(view: &View, plan: &mut Plan, conflicts: &[Conflict]) -> Result<bool> {
    let later: BTreeSet<OpId> = conflicts
        .iter()
        .filter_map(|found| match found.kind {
            ConflictKind::LaterEntry { op } if !plan.entries.contains(&op) => Some(op),
            _ => None,
        })
        .collect();
    let Some(oldest) = plan.entries.first().copied() else {
        return Ok(false);
    };
    let bound = Bound::After(oldest);
    let mut expired = Vec::new();
    for &op in later.iter().rev() {
        let Some(entry) = view.get(op) else {
            continue;
        };
        match entry.state {
            EntryState::Committed | EntryState::Partial => {
                plan.add_entry(entry, |item| net_applied(view, item, bound));
            }
            EntryState::Corrupt => return Err(conflict::corrupt_error(op)),
            _ => expired.push(op),
        }
    }
    if !expired.is_empty() {
        return Err(expired_in(view, &expired));
    }
    plan.sort();
    Ok(!later.is_empty())
}

/// Compares every item of the plan with the log.
///
/// The current state of an address is compared once, with the newest item
/// of the plan that changed it; older items of the same address are restored
/// on top of the newer ones. Every item is checked for later entries outside
/// the plan and for changed preserved content; the preserved content of each
/// entry is located with one read of the entry.
fn check_plan<S>(store: &S, view: &View, plan: &Plan) -> Result<Vec<Conflict>>
where
    S: TargetProbe + ?Sized,
{
    let later = later_changes(store, view, plan)?;
    let hashes = conflict::preserved_hashes(
        store,
        plan.items
            .iter()
            .map(|planned| (planned.op, &planned.item.target)),
    )?;
    let mut seen = HashSet::new();
    let mut conflicts = Vec::new();
    for planned in &plan.items {
        for (path, expected) in conflict::expected_after(&planned.item.target, planned.item.role) {
            let key = store.item_key(&path)?;
            if let Some(&op) = later.get(&key).filter(|&&op| op > planned.op) {
                conflicts.push(Conflict {
                    op: planned.op,
                    path,
                    kind: ConflictKind::LaterEntry { op },
                    expected: expected.hash(),
                    actual: None,
                });
                seen.insert(key);
                continue;
            }
            if seen.insert(key) {
                conflicts.extend(conflict::check_address(
                    store, planned.op, &path, &expected,
                )?);
            }
        }
        conflicts.extend(conflict::check_blob(
            &hashes,
            planned.op,
            &planned.item.target,
        )?);
    }
    conflicts.extend(foreign_children(store, view, plan)?);
    Ok(conflicts)
}

/// Entries that another program put into a directory which the plan removes
/// because its operation created it, and that no item of the plan removes.
/// The check compares a directory by kind and permission bits only, so
/// without this comparison the removal would take the later entries with it.
fn foreign_children<S>(store: &S, view: &View, plan: &Plan) -> Result<Vec<Conflict>>
where
    S: TargetProbe + ?Sized,
{
    let mut covered: HashSet<ItemKey> = HashSet::new();
    for planned in &plan.items {
        for address in conflict::addresses(&planned.item.target, planned.item.role) {
            covered.insert(store.item_key(&address)?);
        }
    }
    let mut found = Vec::new();
    for planned in &plan.items {
        let target = &planned.item.target;
        let created_directory = planned.item.role == TargetRole::Whole
            && target.mode == PreserveMode::Created
            && target
                .after
                .as_ref()
                .is_some_and(|after| after.exists && after.kind == Some(FileKind::Directory));
        if !created_directory || restored_by_undo(view, planned.op) {
            continue;
        }
        for child in store.children(&target.path)? {
            if !covered.contains(&store.item_key(&child)?) {
                found.push(Conflict {
                    op: planned.op,
                    path: child,
                    kind: ConflictKind::Created,
                    expected: None,
                    actual: None,
                });
            }
        }
    }
    Ok(found)
}

/// Whether the entry is an undo or a redo. Such an entry creates a directory
/// by restoring it from the trash together with its content and records only
/// the directory, so the entries found in it are not the work of another
/// program.
fn restored_by_undo(view: &View, op: OpId) -> bool {
    view.get(op)
        .is_some_and(|entry| !entry.undo_of.is_empty() || entry.redo_of.is_some())
}

/// Newest entry outside the plan, newer than its oldest entry, whose change
/// of an address is still in effect, per address key.
fn later_changes<S>(store: &S, view: &View, plan: &Plan) -> Result<HashMap<ItemKey, OpId>>
where
    S: TargetProbe + ?Sized,
{
    let mut later = HashMap::new();
    let Some(oldest) = plan.items.iter().map(|planned| planned.op).min() else {
        return Ok(later);
    };
    let bound = Bound::After(oldest);
    let candidates = view.newest_first().filter(|entry| {
        entry.op > oldest
            && !plan.entries.contains(&entry.op)
            && (entry.is_available() || entry.is_expired() || entry.state == EntryState::Corrupt)
    });
    for entry in candidates {
        let in_effect = entry
            .items
            .iter()
            .filter(|item| item.is_in_effect() && net_applied(view, item, bound));
        for item in in_effect {
            for address in conflict::addresses(&item.target, item.role) {
                later.entry(store.item_key(&address)?).or_insert(entry.op);
            }
        }
    }
    Ok(later)
}

/// Builds the restore items with the state each address must have
/// immediately before its restore.
fn restore_items<S>(store: &S, plan: &Plan, forced: &[Conflict]) -> Result<Vec<RestoreItem>>
where
    S: TargetProbe + ?Sized,
{
    let mut overridden: HashMap<(OpId, &TargetPath), &Conflict> = HashMap::new();
    for found in forced {
        overridden.entry((found.op, &found.path)).or_insert(found);
    }
    let mut restored: HashMap<ItemKey, Expect> = HashMap::new();
    let mut items: Vec<RestoreItem> = Vec::with_capacity(plan.items.len());
    // Position in `items` of the restore of an address that plain items
    // (no rename, no merge) restore, and the addresses restored by other
    // items. Plain items of one address are older and older changes of it:
    // the oldest of them that brings the address back completely takes the
    // place of the newer ones, so that one undo restores an address once and
    // checks it once against the state after the newest change.
    let mut plain_at: HashMap<ItemKey, usize> = HashMap::new();
    let mut restored_otherwise: HashSet<ItemKey> = HashSet::new();
    for planned in &plan.items {
        let target = &planned.item.target;
        let role = planned.item.role;
        let primary = conflict::primary(target, role);
        let key = store.item_key(&primary)?;
        let merged = plan.merged.get(&(planned.op, target.index));
        let plain = role == TargetRole::Whole
            && merged.is_none()
            && !matches!(target.action, TargetAction::Rename { .. });
        if plain
            && !restored_otherwise.contains(&key)
            && let Some(&position) = plain_at.get(&key)
            && let Some(older) = items.get(position)
            && supersedes(target.mode, older.target.mode)
            && !(target.mode == PreserveMode::Created && older.expect == Expect::Absent)
            && let Some(newest) = items.get_mut(position)
        {
            let replaced = std::mem::replace(
                &mut newest.source,
                ItemSource {
                    op: planned.op,
                    index: target.index,
                },
            );
            newest.also.push(replaced);
            newest.target = target.clone();
            for (address, state) in state_after_restore(target, role) {
                restored.insert(store.item_key(&address)?, state);
            }
            continue;
        }
        let expect = match (restored.get(&key), merged) {
            (Some(expect), _) => expect.clone(),
            (None, Some(merged)) => Expect::Hash(merged.current),
            (None, None) => {
                let forced_here = overridden.get(&(planned.op, &primary)).copied();
                current_expect(planned, &primary, forced_here)
            }
        };
        for (address, state) in state_after_restore(target, role) {
            restored.insert(store.item_key(&address)?, state);
        }
        if plain {
            plain_at.entry(key).or_insert(items.len());
        } else {
            restored_otherwise.insert(key);
        }
        items.push(RestoreItem {
            source: ItemSource {
                op: planned.op,
                index: target.index,
            },
            also: Vec::new(),
            target: target.clone(),
            role,
            expect,
            merged: merged.map(|merged| merged.content.clone()),
        });
    }
    Ok(items)
}

/// Whether restoring an older item of an address brings it to the state that
/// restoring a newer item and then the older one would reach: an item that
/// kept the whole entry supersedes any newer one, and the changes of
/// attributes and the appends supersede only those of their own kind.
fn supersedes(older: PreserveMode, newer: PreserveMode) -> bool {
    match older {
        PreserveMode::Moved
        | PreserveMode::Exchange
        | PreserveMode::ReplaceBackup
        | PreserveMode::Hardlink
        | PreserveMode::Clone
        | PreserveMode::Copy
        | PreserveMode::Created => true,
        PreserveMode::Meta | PreserveMode::Append => older == newer,
        _ => false,
    }
}

/// Expected state of the newest item of an address: the state after the
/// change, or the state found by the check when the difference `overridden`
/// of the address is forced.
fn current_expect(
    planned: &Planned,
    primary: &TargetPath,
    overridden: Option<&Conflict>,
) -> Expect {
    match overridden.map(|found| (&found.kind, found.actual)) {
        Some((ConflictKind::Deleted, _)) => Expect::Absent,
        Some((ConflictKind::BlobModified, _)) | None => {
            conflict::expected_after(&planned.item.target, planned.item.role)
                .into_iter()
                .find(|(path, _)| path == primary)
                .map_or(Expect::Unchecked, |(_, expected)| expected.to_expect())
        }
        Some((_, Some(hash))) => Expect::Hash(hash),
        Some((_, None)) => Expect::Unchecked,
    }
}

/// State of every address of a target after its restore.
fn state_after_restore(target: &TargetOutcome, role: TargetRole) -> Vec<(TargetPath, Expect)> {
    let before = Expected::before(&target.before).to_expect();
    match &target.action {
        TargetAction::Rename { to, replace } if role == TargetRole::Whole => {
            let destination = if *replace {
                Expect::Unchecked
            } else {
                Expect::Absent
            };
            vec![
                (target.path.clone(), before),
                (TargetPath::Fs(to.clone()), destination),
            ]
        }
        _ => vec![(target.path.clone(), before)],
    }
}

/// Stops a restoring transaction at an injected fault.
enum Halt {
    /// An error as a system call would return it; the transaction is rolled
    /// back.
    Fault(Error),
    /// A simulated crash; the transaction is abandoned without cleanup and
    /// left to recovery.
    Crash(Error),
}

fn hit(
    failpoints: &dyn Failpoints,
    point: FailPoint,
    n: Option<u32>,
) -> std::result::Result<(), Halt> {
    match failpoints.hit(point, n) {
        FailAction::Continue => Ok(()),
        FailAction::Error(kind) => {
            Err(Halt::Fault(FsError::new(kind, point.as_str(), None).into()))
        }
        FailAction::Crash => Err(Halt::Crash(Error::new(
            ErrorCode::Io,
            format!("execution stopped at {}", point.as_str()),
        ))),
    }
}

/// Runs the restoring transaction of a plan and records its effect on the
/// source entries.
///
/// The source updates are made by [`RestoreTx::commit`] after the new entry
/// is durably committed and before it leaves the set of pending entries.
fn execute<S>(store: &S, plan: &RestorePlan) -> Result<Executed>
where
    S: UndoBackend + ?Sized,
{
    let mut tx = store.begin_restore(plan);
    if let Err(error) = tx.preserve() {
        return Err(abandon(tx, error));
    }
    if let Err(halt) = hit(store.failpoints(), FailPoint::UndoChecked, None) {
        return Err(stop(tx, halt));
    }
    for n in 0..plan.items.len() {
        if let Err(error) = tx.restore(n) {
            return Err(abandon(tx, error));
        }
        let index = u32::try_from(n).unwrap_or(u32::MAX);
        if let Err(halt) = hit(store.failpoints(), FailPoint::UndoRestored, Some(index)) {
            return Err(stop(tx, halt));
        }
    }
    tx.commit()
}

fn stop(tx: Box<dyn RestoreTx + '_>, halt: Halt) -> Error {
    match halt {
        Halt::Fault(error) => abandon(tx, error),
        Halt::Crash(error) => error,
    }
}

/// Rolls the transaction back and returns the error that caused it, or
/// `E_ROLLBACK_FAILED` when targets could not be restored.
fn abandon(tx: Box<dyn RestoreTx + '_>, error: Error) -> Error {
    match tx.rollback() {
        Ok(report) if report.failed.is_empty() => error,
        Ok(report) => conflict::rollback_failed_error(&report.failed).with_cause(error),
        Err(failure) => failure.with_cause(error),
    }
}

/// Completes the source updates of a committed undo or redo entry from its
/// manifest; used by recovery for an entry that is committed and still
/// pending.
///
/// The cause recorded on sources that become undone is
/// [`UndoneCause::Undo`]; the manifest does not record the reason of a
/// rollback after a failed check.
///
/// Fails with the error of the state or item state file that cannot be
/// written; a repeated call completes the update.
pub(crate) fn apply_source_updates<S>(store: &S, manifest: &Manifest) -> Result<()>
where
    S: UndoBackend + ?Sized,
{
    let sources: Vec<ItemSource> = manifest
        .items
        .iter()
        .map(|item| ItemSource {
            op: item.op,
            index: item.index,
        })
        .collect();
    let scope = manifest.scope.unwrap_or(UndoScope::Op);
    update_sources(store, manifest.op, scope, &sources, UndoneCause::Undo)
}

/// Records on the source entries that the entry `by` restored their items.
///
/// An entry with no restorable item left becomes undone; otherwise it becomes
/// partial and the restored items are marked in its item state file, which
/// is also done for every `file` and `paths` scope. Idempotent: entries
/// already undone are left alone and markers are set, not toggled.
fn update_sources<S>(
    store: &S,
    by: OpId,
    scope: UndoScope,
    sources: &[ItemSource],
    cause: UndoneCause,
) -> Result<()>
where
    S: UndoBackend + ?Sized,
{
    let mut by_source: BTreeMap<OpId, Vec<TargetIndex>> = BTreeMap::new();
    for source in sources {
        by_source.entry(source.op).or_default().push(source.index);
    }
    let per_item = matches!(scope, UndoScope::File | UndoScope::Paths);
    for (op, indexes) in by_source {
        let Some(entry) = store.load(op)? else {
            continue;
        };
        if entry.state == EntryState::Undone {
            continue;
        }
        let undone: HashSet<TargetIndex> = indexes.iter().copied().collect();
        let remaining = entry
            .items
            .iter()
            .any(|item| item.is_restorable() && !undone.contains(&item.target.index));
        if per_item || remaining {
            store.mark_items_undone(op, &indexes, by)?;
        }
        if remaining {
            store.set_state(op, EntryState::Partial, None)?;
        } else {
            store.set_state(op, EntryState::Undone, Some(cause))?;
        }
    }
    Ok(())
}

fn outcome(executed: Executed, plan: Plan, forced: Vec<Conflict>) -> UndoOutcome {
    let sources = plan.sources();
    let mut unavailable = plan.released;
    unavailable.extend(plan.unpreserved);
    UndoOutcome {
        entry: executed.entry,
        scope: plan.scope,
        sources,
        restored: executed.restored,
        unavailable,
        skipped: plan.skipped,
        forced,
        irreversible: executed.irreversible,
    }
}

/// Ready programs that resolve a conflict of the selection.
fn fixes(selector: &UndoSelector, plan: &Plan) -> Vec<String> {
    const FORCE: &str = "on_conflict: force";
    const LATER: &str = "on_conflict: include_later";
    match selector {
        UndoSelector::Last | UndoSelector::Op(_) => plan
            .entries
            .first()
            .map(|op| {
                vec![
                    format!("undo {} {LATER}", op.0),
                    format!("undo {} {FORCE}", op.0),
                ]
            })
            .unwrap_or_default(),
        UndoSelector::To {
            after,
            all_sessions,
        } => {
            let sessions = if *all_sessions {
                " all_sessions: true"
            } else {
                ""
            };
            vec![format!("undo to: {}{sessions} {FORCE}", after.0)]
        }
        UndoSelector::File { path, since } => {
            let file = quoted(&path.to_language_string());
            match since {
                None => vec![format!("undo file: {file} {FORCE}")],
                Some(Since::Op(op)) => vec![format!("undo file: {file} since: {} {FORCE}", op.0)],
                Some(Since::Time(_)) => Vec::new(),
            }
        }
        UndoSelector::Paths { op, paths } => {
            let Some(list) = fs_path_list(paths) else {
                return Vec::new();
            };
            vec![
                format!("undo {} paths: [{list}] {LATER}", op.0),
                format!("undo {} paths: [{list}] {FORCE}", op.0),
            ]
        }
    }
}

fn fs_path_list(paths: &[TargetPath]) -> Option<String> {
    let mut quoted_paths = Vec::with_capacity(paths.len());
    for path in paths {
        match path {
            TargetPath::Fs(path) => quoted_paths.push(quoted(&path.to_language_string())),
            TargetPath::Provider(_) => return None,
        }
    }
    Some(quoted_paths.join(", "))
}

/// String literal of the language.
fn quoted(text: &str) -> String {
    let escaped = text.replace('\\', "\\\\").replace('"', "\\\"");
    format!("\"{escaped}\"")
}

/// Undo services of the log store: restoring transactions are linked
/// transactions of the store, and source updates write the state and item
/// state files of every part of the source entry.
impl UndoBackend for LogCtx {
    fn begin_restore<'a>(&'a self, plan: &'a RestorePlan) -> Box<dyn RestoreTx + 'a> {
        Box::new(CtxRestore {
            ctx: self,
            plan,
            tx: None,
            steps: Vec::new(),
            spans: Vec::new(),
            preserved: Vec::new(),
            failed: false,
        })
    }

    fn mark_items_undone(&self, op: OpId, items: &[TargetIndex], by: OpId) -> Result<()> {
        let fs = self.fs.as_ref();
        let scope = store::scope(op, ScopePurpose::Maintenance);
        let (parts, _) = stored_parts(self, op)?;
        for part in parts {
            let mut states = part.items;
            let mut changed = false;
            let targets: HashSet<TargetIndex> = part
                .manifest
                .targets
                .iter()
                .map(|record| record.index)
                .collect();
            let mut positions: HashMap<TargetIndex, usize> =
                HashMap::with_capacity(states.items.len());
            for (position, state) in states.items.iter().enumerate() {
                positions.entry(state.index).or_insert(position);
            }
            for &index in items.iter().filter(|index| targets.contains(index)) {
                match positions.get(&index).copied() {
                    Some(position) => {
                        if let Some(state) = states.items.get_mut(position)
                            && state.undone_by != Some(by)
                        {
                            state.undone_by = Some(by);
                            changed = true;
                        }
                    }
                    None => {
                        positions.insert(index, states.items.len());
                        states.items.push(ItemState {
                            index,
                            released: false,
                            undone_by: Some(by),
                        });
                        changed = true;
                    }
                }
            }
            if changed {
                states.items.sort_by_key(|state| state.index);
                manifest::write_items(
                    fs,
                    &scope,
                    &part.entry.tmp()?,
                    &part.entry.items()?,
                    &states,
                )?;
            }
        }
        Ok(())
    }

    fn set_state(&self, op: OpId, state: EntryState, cause: Option<UndoneCause>) -> Result<()> {
        let fs = self.fs.as_ref();
        let scope = store::scope(op, ScopePurpose::Maintenance);
        let record = match (state, cause) {
            (EntryState::Undone, Some(cause)) => StateRecord::undone_after_commit(cause),
            _ => StateRecord::new(state),
        };
        let (parts, _) = stored_parts(self, op)?;
        for part in parts.iter().filter(|part| part.state != record) {
            manifest::write_state(fs, &scope, &part.entry.tmp()?, &part.entry.state()?, record)?;
        }
        Ok(())
    }

    fn failpoints(&self) -> &dyn Failpoints {
        self.failpoints.as_ref()
    }

    fn count_undo_as_op(&self) -> bool {
        COUNT_UNDO_AS_OP
    }
}

/// Restoring transaction on the log store: a linked transaction whose
/// targets are the current addresses of the items, changed by the mutations
/// that bring back the recorded previous state. Its current state is
/// preserved like that of any operation, so the undo can itself be undone.
struct CtxRestore<'a> {
    ctx: &'a LogCtx,
    plan: &'a RestorePlan,
    tx: Option<Box<dyn MutationTx + 'a>>,
    steps: Vec<Step>,
    /// Range of `steps` that restores each plan item.
    spans: Vec<std::ops::Range<usize>>,
    preserved: Vec<Preserved>,
    /// A call failed and the log already rolled the transaction back.
    failed: bool,
}

/// Declaration and mutation that restore one item.
struct Step {
    spec: TargetSpec,
    mutation: Mutation,
    /// Preserved directory whose entries are copied into the directory the
    /// mutation recreates.
    tree: Option<AbsPath>,
    /// Metadata recorded with the state the step brings back.
    meta: RecordedMeta,
}

fn undeclared() -> Error {
    Error::new(
        ErrorCode::Internal,
        "the undo transaction was used out of order",
    )
}

impl<'a> RestoreTx for CtxRestore<'a> {
    fn preserve(&mut self) -> Result<()> {
        let mut sources: HashMap<OpId, Vec<StoredPart>> = HashMap::new();
        for item in &self.plan.items {
            if let std::collections::hash_map::Entry::Vacant(slot) = sources.entry(item.source.op) {
                slot.insert(stored_parts(self.ctx, item.source.op)?.0);
            }
        }
        let records: HashMap<OpId, RecordIndex<'_>> = sources
            .iter()
            .map(|(op, parts)| (*op, record_index(parts)))
            .collect();
        let mut steps = Vec::with_capacity(self.plan.items.len());
        let mut spans = Vec::with_capacity(self.plan.items.len());
        for item in &self.plan.items {
            // A rename across volumes keeps one record per role under one
            // index; the role of the item selects the record whose preserved
            // content belongs to the address being restored.
            let found = sources
                .get(&item.source.op)
                .and_then(|parts| record_for(parts, item.source.index, item.role))
                .or_else(|| {
                    records
                        .get(&item.source.op)
                        .and_then(|records| records.get(&item.source.index))
                        .copied()
                });
            let first = steps.len();
            steps.extend(restore_steps(self.ctx, found, item)?);
            spans.push(first..steps.len());
        }
        declare_vacated_destinations(&mut steps);
        let program = match &self.plan.program {
            Some(program) => program.clone(),
            None => source_program(&sources, &self.plan.undo_of)?,
        };
        let request = BeginRequest {
            kind: self.plan.kind.clone(),
            session: self.plan.session.clone(),
            program,
            corrections: Vec::new(),
            bulk: self.plan.items.len() > 1,
            counts_as_step: self.plan.counts_as_step,
            preserve_budget: None,
        };
        let mut tx: Box<dyn MutationTx + 'a> = Box::new(tx::begin_linked(
            self.ctx,
            request,
            link_of(self.plan, &spans, &steps),
        ));
        let specs: Vec<TargetSpec> = steps.iter().map(|step| step.spec.clone()).collect();
        match tx.preserve(&specs) {
            // Without an entry the restoration would be applied and the sources
            // would keep their state, so a later undo would restore them again.
            Ok(_) if tx.op().is_none() => {
                self.failed = true;
                let unrecorded = conflict::unrecorded_error();
                match tx.rollback(RollbackReason::TargetFailed) {
                    Ok(_) => Err(unrecorded),
                    Err(failure) => Err(failure.with_cause(unrecorded)),
                }
            }
            Ok(preserved) => {
                self.preserved = preserved;
                self.steps = steps;
                self.spans = spans;
                self.tx = Some(tx);
                Ok(())
            }
            Err(error) => {
                self.failed = true;
                Err(error)
            }
        }
    }

    fn restore(&mut self, n: usize) -> Result<TargetOutcome> {
        let span = self.spans.get(n).cloned().ok_or_else(undeclared)?;
        let mut outcome = None;
        for at in span {
            outcome = Some(self.apply_step(at)?);
        }
        outcome.ok_or_else(undeclared)
    }

    fn commit(self: Box<Self>) -> Result<Executed> {
        let tx = self.tx.ok_or_else(undeclared)?;
        let handle = tx.commit()?;
        let entry = handle.op.ok_or_else(undeclared)?;
        Ok(Executed {
            entry,
            restored: handle.targets,
            irreversible: handle.irreversible,
        })
    }

    fn rollback(self: Box<Self>) -> Result<RollbackReport> {
        let CtxRestore { tx, failed, .. } = *self;
        match tx {
            Some(tx) if !failed => tx.rollback(RollbackReason::TargetFailed),
            tx => Ok(RollbackReport {
                op: tx.and_then(|tx| tx.op()),
                restored: Vec::new(),
                failed: Vec::new(),
            }),
        }
    }
}

impl CtxRestore<'_> {
    /// Applies the mutation of step `at` and copies the entries of a
    /// recreated directory.
    fn apply_step(&mut self, at: usize) -> Result<TargetOutcome> {
        let (Some(tx), Some(step), Some(preserved)) =
            (self.tx.as_mut(), self.steps.get(at), self.preserved.get(at))
        else {
            return Err(undeclared());
        };
        let applied = match tx.apply(preserved.index, step.mutation.clone()) {
            Ok(done) => done,
            Err(error) => {
                self.failed = true;
                return Err(error);
            }
        };
        if let (Some(tree), TargetPath::Fs(dest)) = (&step.tree, &step.spec.path) {
            let op = tx.op().ok_or_else(undeclared)?;
            copy_children(self.ctx, op, tree, dest)?;
            restore_directory_meta(self.ctx, op, dest, &step.meta)?;
        }
        Ok(TargetOutcome {
            index: preserved.index,
            path: step.spec.path.clone(),
            action: step.spec.action.clone(),
            mode: preserved.mode,
            bytes_held: preserved.bytes_held,
            before: preserved.before.clone(),
            after: Some(applied.after),
            irreversible: preserved.irreversible,
            notable: preserved.notable.clone(),
        })
    }
}

/// Relation of the new entry to its sources; the source updates run inside
/// the commit, before the pending marker of the entry is removed. The entry
/// names the item it reverses once per target, so that target `n` of the
/// entry reverses `items[n]`; the newer items that a restore supersedes follow
/// the targets, so that recovery of an interrupted entry marks them undone too.
fn link_of(plan: &RestorePlan, spans: &[std::ops::Range<usize>], steps: &[Step]) -> Link {
    let sources: Vec<ItemSource> = plan.items.iter().flat_map(RestoreItem::sources).collect();
    let (scope, cause) = (plan.scope, plan.cause);
    let superseded = plan.items.iter().flat_map(|item| {
        item.also.iter().map(|source| ItemRef {
            op: source.op,
            index: source.index,
            path: item.target.path.clone(),
        })
    });
    Link {
        undo_of: plan.undo_of.clone(),
        redo_of: plan.redo_of,
        scope: Some(plan.scope),
        items: plan
            .items
            .iter()
            .zip(spans)
            .flat_map(|(item, span)| {
                span.clone().map(move |_| ItemRef {
                    op: item.source.op,
                    index: item.source.index,
                    path: item.target.path.clone(),
                })
            })
            .chain(superseded)
            .collect(),
        recorded: steps.iter().map(|step| step.meta.clone()).collect(),
        after_commit: Some(Box::new(move |ctx: &LogCtx, op: OpId| {
            update_sources(ctx, op, scope, &sources, cause)
        })),
    }
}

/// Bound program recorded by the newest source entry, for a rollback that
/// has no program of its own.
fn source_program(
    sources: &HashMap<OpId, Vec<StoredPart>>,
    undo_of: &[OpId],
) -> Result<BoundDocument> {
    let op = undo_of.first().copied().ok_or_else(undeclared)?;
    let part = sources
        .get(&op)
        .and_then(|parts| parts.first())
        .ok_or_else(|| conflict::noop_error(op, None))?;
    serde_json::from_value(part.manifest.ast.clone())
        .map_err(|_| conflict::corrupt_error(op).with_problem("damaged_program"))
}

fn unsupported(target: &TargetOutcome, what: &str) -> Error {
    Error::new(
        ErrorCode::Unsupported,
        format!(
            "undo cannot restore {} ({what}); nothing changed, restore it from the data listed by history details",
            conflict::display_path(&target.path)
        ),
    )
}

/// Declarations and mutations that bring the address of an item back to the
/// state recorded before its change, from the record `found` of the item in
/// its source entry. One step restores an item, except a rename over an
/// existing entry, which takes two.
fn restore_steps(
    ctx: &LogCtx,
    found: Option<(&EntryLayout, &TargetRecord)>,
    item: &RestoreItem,
) -> Result<Vec<Step>> {
    let target = &item.target;
    let op = item.source.op;
    let (entry, record) =
        found.ok_or_else(|| conflict::corrupt_error(op).with_problem("missing_item"))?;
    // A move across volumes has one record per volume, each for its own
    // address: the source gets its previous content back from the trash and
    // the destination returns to its state before the move (removed, or its
    // replaced content restored).
    if item.role != TargetRole::Whole {
        return restore_step(ctx, (entry, record), item).map(|step| vec![step]);
    }
    if let TargetAction::Rename { to, .. } = &target.action {
        let TargetPath::Fs(from) = &target.path else {
            return Err(unsupported(target, "rename of a provider key"));
        };
        let kept = record
            .replaced
            .as_ref()
            .filter(|replaced| replaced.exists && replaced.store != PreserveMode::None);
        return match kept {
            Some(replaced) => rename_over_steps(item, entry, replaced, (from, to)).map(Vec::from),
            None => Ok(vec![rename_step(to, from, false, item.expect.clone())]),
        };
    }
    restore_step(ctx, (entry, record), item).map(|step| vec![step])
}

/// Declares as replaced the destination of a rename that an earlier step of
/// the same transaction vacates, by renaming the entry away or by removing
/// it. The transaction checks every declaration before it applies the first
/// step, so the destination still exists when the later rename is declared,
/// as when redo repeats a rename over a file: the restore of a rename that
/// kept its replaced file in the trash of another volume removes the
/// destination, and the rename itself follows.
fn declare_vacated_destinations(steps: &mut [Step]) {
    let mut vacated: HashSet<AbsPath> = HashSet::with_capacity(steps.len());
    for step in steps {
        let TargetSpec { path, action, .. } = &mut step.spec;
        let TargetPath::Fs(from) = path else {
            continue;
        };
        match action {
            TargetAction::Rename { to, replace } => {
                *replace |= vacated.contains(to);
                vacated.insert(from.clone());
            }
            TargetAction::Delete => {
                vacated.insert(from.clone());
            }
            _ => {}
        }
    }
}

/// Step that renames `from` to `to`; the entry at `to` may exist when
/// `replace` is set and is then preserved by the transaction.
fn rename_step(from: &AbsPath, to: &AbsPath, replace: bool, expect: Expect) -> Step {
    Step {
        spec: TargetSpec {
            path: TargetPath::Fs(from.clone()),
            action: TargetAction::Rename {
                to: to.clone(),
                replace,
            },
            expect,
            size_hint: None,
        },
        mutation: Mutation::Rename,
        tree: None,
        meta: RecordedMeta::default(),
    }
}

/// Steps that undo a rename over a kept destination: the renamed entry
/// returns to its source name by a rename that keeps its identity, and the
/// block that holds the entry the rename displaced is renamed to the
/// destination name. The second rename declares the destination as
/// replaced; the transaction finds it vacated by the first one and keeps
/// nothing for it. Both are targets of the restoring transaction, so a
/// failure or a crash is rolled back by the log like any other change.
fn rename_over_steps(
    item: &RestoreItem,
    entry: &EntryLayout,
    replaced: &BeforeRecord,
    (from, to): (&AbsPath, &AbsPath),
) -> Result<[Step; 2]> {
    let name = replaced.blob.as_deref().ok_or_else(|| {
        conflict::corrupt_error(item.source.op).with_problem("missing_preserved_content")
    })?;
    let kept = entry.resolve(name)?;
    Ok([
        rename_step(to, from, false, item.expect.clone()),
        rename_step(&kept, to, true, Expect::Unchecked),
    ])
}

/// The step of `item` with the given `path`, `action` and `mutation`, checked by the expectation
/// of the item and without a tree or recorded metadata.
fn plain_step(item: &RestoreItem, path: TargetPath, action: TargetAction, mutation: Mutation) -> Step {
    Step {
        spec: TargetSpec {
            path,
            action,
            expect: item.expect.clone(),
            size_hint: None,
        },
        mutation,
        tree: None,
        meta: RecordedMeta::default(),
    }
}

/// The mutation that removes the target of `item`: a provider removes its own value.
fn removal_of(item: &RestoreItem) -> Mutation {
    if matches!(item.target.path, TargetPath::Provider(_)) {
        Mutation::ProviderRemove
    } else {
        Mutation::Remove
    }
}

/// Step that brings back the address of one item other than a rename.
fn restore_step(
    ctx: &LogCtx,
    (entry, record): (&EntryLayout, &TargetRecord),
    item: &RestoreItem,
) -> Result<Step> {
    let target = &item.target;
    let provider_state =
        matches!(target.path, TargetPath::Provider(_)) && target.mode == PreserveMode::Value;
    if !provider_state && (!record.before.exists || target.mode == PreserveMode::Created) {
        return Ok(plain_step(
            item,
            target.path.clone(),
            TargetAction::Delete,
            removal_of(item),
        ));
    }
    if let (Some(bytes), TargetPath::Fs(_)) = (&item.merged, &target.path) {
        return Ok(plain_step(
            item,
            target.path.clone(),
            TargetAction::Modify,
            Mutation::WriteBytes(bytes.clone()),
        ));
    }
    match target.mode {
        PreserveMode::Append => Ok(append_step(item, record)),
        PreserveMode::Meta => meta_restore_step(ctx, (entry, record), item),
        PreserveMode::Value | PreserveMode::Ref => provider_restore_step(ctx, (entry, record), item),
        PreserveMode::Moved
        | PreserveMode::Exchange
        | PreserveMode::ReplaceBackup
        | PreserveMode::Hardlink
        | PreserveMode::Clone
        | PreserveMode::Copy => preserved_content_step(ctx, (entry, record), item),
        _ => Err(unsupported(target, "nothing was preserved")),
    }
}

/// Step that cuts a file that was appended to back to its recorded length and time.
fn append_step(item: &RestoreItem, record: &TargetRecord) -> Step {
    let mut restored = plain_step(
        item,
        item.target.path.clone(),
        TargetAction::Truncate,
        Mutation::SetLength(record.before.size.unwrap_or(0)),
    );
    restored.meta.modified_ns = record.before.modified_ns;
    restored
}

/// Step that brings back the attributes of a target from the metadata kept in the entry.
fn meta_restore_step(
    ctx: &LogCtx,
    (entry, record): (&EntryLayout, &TargetRecord),
    item: &RestoreItem,
) -> Result<Step> {
    let target = &item.target;
    let kept = record
        .before
        .meta
        .as_deref()
        .and_then(|name| entry.resolve(name).ok())
        .and_then(|blob| manifest::read_meta(ctx.fs.as_ref(), &blob).ok());
    let change = meta_change(ctx, target, &record.before, kept.as_ref())?;
    Ok(plain_step(
        item,
        target.path.clone(),
        TargetAction::Attributes,
        Mutation::SetMeta(change),
    ))
}

/// Step that brings back the value of a provider target from the snapshot kept in the entry.
fn provider_restore_step(
    ctx: &LogCtx,
    (entry, record): (&EntryLayout, &TargetRecord),
    item: &RestoreItem,
) -> Result<Step> {
    let target = &item.target;
    let op = item.source.op;
    let bytes = manifest::read_bytes(ctx.fs.as_ref(), &preserved_path(entry, record, op)?)?;
    let snapshot: ProviderSnapshot = serde_json::from_slice(&bytes)
        .map_err(|_| conflict::corrupt_error(op).with_problem("damaged_preserved_value"))?;
    if target.mode == PreserveMode::Value {
        // A snapshot of a subtree or of a typed value is restored by
        // its provider; a value alone cannot bring back keys, types
        // and the absence of the keys the operation created.
        return Ok(plain_step(
            item,
            target.path.clone(),
            TargetAction::Modify,
            Mutation::ProviderRestore(snapshot),
        ));
    }
    Ok(match snapshot.value {
        Some(value) => plain_step(
            item,
            target.path.clone(),
            TargetAction::Modify,
            Mutation::ProviderSet(value),
        ),
        None => plain_step(
            item,
            target.path.clone(),
            TargetAction::Delete,
            removal_of(item),
        ),
    })
}

/// Step that brings back content that the log kept as a file, a clone, a link or a moved entry,
/// or in the manifest.
fn preserved_content_step(
    ctx: &LogCtx,
    (entry, record): (&EntryLayout, &TargetRecord),
    item: &RestoreItem,
) -> Result<Step> {
    let target = &item.target;
    let op = item.source.op;
    let shared = target.mode == PreserveMode::Moved
        && record.before.kind == Some(FileKind::File)
        && record.before.links.unwrap_or(1) > 1;
    if let (Some(bytes), TargetPath::Fs(_)) = (&record.before.inline, &target.path) {
        // Content kept in the manifest is written back from memory.
        let mut restored = plain_step(
            item,
            target.path.clone(),
            TargetAction::Modify,
            Mutation::WriteBytes(bytes.clone()),
        );
        restored.meta = RecordedMeta {
            blob: None,
            inline: record.before.plain_meta().map(Box::new),
            modified_ns: record.before.modified_ns,
        };
        return Ok(restored);
    }
    let data = preserved_path(entry, record, op)?;
    // A pipe, a socket or a device node cannot be copied; the node
    // that was moved into the log is moved back.
    let node = target.mode == PreserveMode::Moved && record.before.kind == Some(FileKind::Special);
    if let (true, Expect::Absent, TargetPath::Fs(path)) =
        (shared || node, &item.expect, &target.path)
    {
        return Ok(rename_step(&data, path, false, Expect::Unchecked));
    }
    let mut restored = content_step(
        ctx,
        Content {
            path: target.path.clone(),
            expect: item.expect.clone(),
            data,
            shared,
        },
        &record.before,
    )?;
    restored.meta = RecordedMeta {
        blob: record
            .before
            .meta
            .as_deref()
            .and_then(|name| entry.resolve(name).ok()),
        inline: None,
        modified_ns: record.before.modified_ns,
    };
    Ok(restored)
}

/// Where preserved or live content is put back and how it is checked.
struct Content {
    path: TargetPath,
    expect: Expect,
    /// File or directory the content is taken from.
    data: AbsPath,
    /// The data is a name of a file that has other hard links; the restored
    /// name becomes a hard link of it instead of an independent copy.
    shared: bool,
}

/// Step that brings back content of the kind `before`: a file by copying (or
/// cloning) it into place, or by linking it when it is shared, a link by
/// recreating it, a directory by recreating it and copying its entries.
fn content_step(ctx: &LogCtx, content: Content, before: &BeforeRecord) -> Result<Step> {
    let Content {
        path,
        expect,
        data,
        shared,
    } = content;
    let step = |action: TargetAction, mutation: Mutation, tree: Option<AbsPath>| Step {
        spec: TargetSpec {
            path: path.clone(),
            action,
            expect: expect.clone(),
            size_hint: None,
        },
        mutation,
        tree,
        meta: RecordedMeta::default(),
    };
    Ok(match before.kind {
        Some(FileKind::Directory) => step(
            TargetAction::CreateTree,
            Mutation::CreateDir {
                mode: before.mode.unwrap_or(DEFAULT_DIR_MODE),
            },
            Some(data),
        ),
        Some(kind @ (FileKind::Symlink | FileKind::Junction)) => step(
            TargetAction::Link,
            Mutation::CreateLink {
                target: ctx.fs.read_link(&data)?,
                kind: if kind == FileKind::Junction {
                    LinkKind::Junction
                } else {
                    LinkKind::SymlinkFile
                },
            },
            None,
        ),
        _ if shared => step(
            TargetAction::Link,
            Mutation::CreateHardLink { existing: data },
            None,
        ),
        _ => step(
            TargetAction::Modify,
            Mutation::CopyFrom {
                source: data,
                clone: CloneMode::Auto,
            },
            None,
        ),
    })
}

/// File of the preserved data of a record.
fn preserved_path(entry: &EntryLayout, record: &TargetRecord, op: OpId) -> Result<AbsPath> {
    let name = record
        .before
        .blob
        .as_deref()
        .ok_or_else(|| conflict::corrupt_error(op).with_problem("missing_preserved_content"))?;
    Ok(entry.resolve(name)?)
}

/// Metadata change back to the recorded permission bits and modification
/// time; the account and group of the file are set only when they differ.
/// Extended attributes and the ACL are brought back from the metadata block
/// `kept` when it exists, only where they differ from the current ones.
fn meta_change(
    ctx: &LogCtx,
    target: &TargetOutcome,
    before: &BeforeRecord,
    kept: Option<&ExtendedMeta>,
) -> Result<MetaChange> {
    let TargetPath::Fs(path) = &target.path else {
        return Err(unsupported(target, "metadata of a provider key"));
    };
    let current = ctx.fs.metadata(path, Follow::NoFollow)?;
    let mut change = MetaChange {
        mode: before.mode,
        uid: before.uid.filter(|uid| current.uid != Some(*uid)),
        gid: before.gid.filter(|gid| current.gid != Some(*gid)),
        modified_ns: before.modified_ns,
        ..MetaChange::default()
    };
    if let Some(kept) = kept {
        let now = ctx.fs.extended_metadata(path, Follow::NoFollow)?;
        for xattr in &kept.xattrs {
            if !now.xattrs.contains(xattr) {
                change.set_xattrs.push(xattr.clone());
            }
        }
        for xattr in &now.xattrs {
            if !kept.xattrs.iter().any(|old| old.name == xattr.name) {
                change.remove_xattrs.push(xattr.name.clone());
            }
        }
        if kept.acl.is_some() && kept.acl != now.acl {
            change.acl.clone_from(&kept.acl);
        }
    }
    Ok(change)
}

/// Puts the metadata the removed directory had on the recreated one, after its
/// entries were copied into it, because copying changes its modification
/// time. The metadata block keeps the attributes, the ACL and the account;
/// without it only the modification time is set.
fn restore_directory_meta(
    ctx: &LogCtx,
    op: OpId,
    path: &AbsPath,
    recorded: &RecordedMeta,
) -> Result<()> {
    let fs = ctx.fs.as_ref();
    let scope = store::scope(op, ScopePurpose::Operation);
    let kept = recorded
        .blob
        .as_ref()
        .and_then(|blob| manifest::read_meta(fs, blob).ok());
    match (kept, recorded.modified_ns) {
        (Some(kept), _) => {
            fs.restore_meta(&scope, path, &kept)?;
        }
        (None, Some(modified_ns)) => {
            let change = MetaChange {
                modified_ns: Some(modified_ns),
                ..MetaChange::default()
            };
            fs.set_meta(&scope, path, &change)?;
        }
        (None, None) => {}
    }
    Ok(())
}

/// Copies the entries of a preserved directory into the recreated directory.
fn copy_children(ctx: &LogCtx, op: OpId, from: &AbsPath, to: &AbsPath) -> Result<()> {
    let fs = ctx.fs.as_ref();
    let scope = store::scope(op, ScopePurpose::Operation);
    let mut names = Vec::new();
    for child in fs.read_dir(from)? {
        names.push(child?.name);
    }
    for name in names {
        let name = name
            .to_str()
            .ok_or_else(|| FsError::new(FsErrorKind::InvalidPath, "copy", Some(from.as_path())))?;
        blob::copy_entry(fs, &scope, &from.join_name(name)?, &to.join_name(name)?)?;
    }
    blob::sync_tree(fs, &scope, to)?;
    Ok(())
}

#[cfg(test)]
pub(crate) mod testkit {
    //! In-memory log of test builds: a world of files and provider
    //! values, entries with their preserved content, and a restoring
    //! transaction with the semantics of the log protocol.

    use std::collections::{BTreeMap, HashMap, HashSet};
    use std::path::PathBuf;
    use std::sync::{Mutex, MutexGuard, PoisonError};
    use std::time::Duration;

    use nurt_contracts::bound::{BoundDocument, BoundProgram};
    use nurt_contracts::env::WallTime;
    use nurt_contracts::error::{Error, ErrorCode, Result};
    use nurt_contracts::fs::{
        AbsPath, ContentHash, DirEntry, ExtendedMeta, FileId, FileKind, FileMeta, Follow, Fs,
        FsError, FsErrorKind, FsResult, Holder, PathKey, ProviderKey, ProviderScheme, ReadHandle,
        SpaceInfo, VolumeId, VolumeInfo,
    };
    use nurt_contracts::log::{
        AfterState, BeforeState, EntryState, Expect, ExpiryReason, OpId, OpKind, PreserveMode,
        RollbackReport, SessionId, TargetAction, TargetIndex, TargetOutcome, TargetPath,
        UndoneCause,
    };
    use nurt_contracts::report::{Irreversible, IrreversibleEntry};
    use nurt_fs::failpoint::{FailPoint, Failpoints, NoFailpoints};
    use sha2::{Digest, Sha256};

    use super::{Executed, RestoreItem, RestorePlan, RestoreTx, UndoBackend};
    use crate::conflict::{self, ItemKey, Observed, TargetProbe};
    use crate::history::{EntryItem, EntrySource, ItemSource, LogEntry};
    use crate::manifest::TargetRole;
    use crate::pin::{PinBackend, PinSet};

    const START_NS: i128 = 1_700_000_000_000_000_000;
    const SECOND_NS: i128 = 1_000_000_000;
    const FILE_MODE: u32 = 0o644;
    const DIR_MODE: u32 = 0o755;

    pub(crate) fn abs(path: &str) -> AbsPath {
        AbsPath::for_test(path)
    }

    pub(crate) fn fs_path(path: &str) -> TargetPath {
        TargetPath::Fs(abs(path))
    }

    pub(crate) fn value_path(name: &str) -> TargetPath {
        TargetPath::Provider(ProviderKey {
            scheme: ProviderScheme("env".to_owned()),
            segments: vec![name.to_owned()],
            value: None,
        })
    }

    pub(crate) fn hash_of(bytes: &[u8]) -> ContentHash {
        ContentHash(Sha256::digest(bytes).into())
    }

    pub(crate) fn volume(dev: u64) -> VolumeId {
        VolumeId {
            dev,
            uuid: None,
            subvolume: 0,
        }
    }

    pub(crate) fn program() -> BoundDocument {
        BoundDocument::new(
            "test",
            "test",
            BoundProgram {
                statements: Vec::new(),
            },
        )
    }

    pub(crate) fn session(name: &str) -> SessionId {
        SessionId(name.to_owned())
    }

    /// Entry of the world.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub(crate) enum Node {
        File { content: Vec<u8>, mode: u32 },
        Dir { mode: u32 },
    }

    impl Node {
        pub(crate) fn file(content: &[u8]) -> Self {
            Self::File {
                content: content.to_vec(),
                mode: FILE_MODE,
            }
        }

        fn kind(&self) -> FileKind {
            match self {
                Self::File { .. } => FileKind::File,
                Self::Dir { .. } => FileKind::Directory,
            }
        }

        fn hash(&self) -> Option<ContentHash> {
            match self {
                Self::File { content, .. } => Some(hash_of(content)),
                Self::Dir { .. } => None,
            }
        }

        fn size(&self) -> Option<u64> {
            match self {
                Self::File { content, .. } => Some(content.len() as u64),
                Self::Dir { .. } => None,
            }
        }

        fn mode(&self) -> u32 {
            match self {
                Self::File { mode, .. } | Self::Dir { mode } => *mode,
            }
        }

        fn set_mode(&mut self, new: u32) {
            match self {
                Self::File { mode, .. } | Self::Dir { mode } => *mode = new,
            }
        }
    }

    fn before_of(path: &TargetPath, node: Option<&Node>) -> BeforeState {
        let Some(node) = node else {
            return BeforeState::default();
        };
        let fs = matches!(path, TargetPath::Fs(_));
        BeforeState {
            exists: true,
            kind: fs.then(|| node.kind()),
            size: if fs { node.size() } else { None },
            hash: node.hash(),
            mode: fs.then(|| node.mode()),
        }
    }

    fn after_of(path: &TargetPath, node: Option<&Node>) -> AfterState {
        let before = before_of(path, node);
        AfterState {
            exists: before.exists,
            kind: before.kind,
            size: before.size,
            hash: before.hash,
            mode: before.mode,
            meta: None,
        }
    }

    /// Complete state of the test log and its world.
    #[derive(Debug, Clone, PartialEq)]
    pub(crate) struct State {
        world: BTreeMap<TargetPath, Node>,
        entries: BTreeMap<OpId, LogEntry>,
        blobs: BTreeMap<(OpId, u32), Node>,
        seq: u64,
        now: i128,
        pins: BTreeMap<VolumeId, Vec<u8>>,
        step_limit: Option<u64>,
        last_manifest: Option<ContentHash>,
        last_plan_counts_as_step: Option<bool>,
        fail_restore_at: Option<usize>,
        fail_rollback: bool,
    }

    /// Log of an account kept in memory.
    pub(crate) struct TestLog {
        state: Mutex<State>,
        failpoints: Box<dyn Failpoints>,
    }

    impl TestLog {
        pub(crate) fn new() -> Self {
            Self::with_failpoints(Box::new(NoFailpoints))
        }

        pub(crate) fn with_failpoints(failpoints: Box<dyn Failpoints>) -> Self {
            Self {
                state: Mutex::new(State {
                    world: BTreeMap::new(),
                    entries: BTreeMap::new(),
                    blobs: BTreeMap::new(),
                    seq: 0,
                    now: START_NS,
                    pins: BTreeMap::new(),
                    step_limit: None,
                    last_manifest: None,
                    last_plan_counts_as_step: None,
                    fail_restore_at: None,
                    fail_rollback: false,
                }),
                failpoints,
            }
        }

        fn lock(&self) -> MutexGuard<'_, State> {
            self.state.lock().unwrap_or_else(PoisonError::into_inner)
        }

        pub(crate) fn snapshot(&self) -> State {
            self.lock().clone()
        }

        pub(crate) fn world(&self) -> BTreeMap<TargetPath, Node> {
            self.lock().world.clone()
        }

        pub(crate) fn put(&self, path: &str, content: &[u8]) {
            self.lock().world.insert(fs_path(path), Node::file(content));
        }

        pub(crate) fn put_node(&self, path: TargetPath, node: Node) {
            self.lock().world.insert(path, node);
        }

        pub(crate) fn put_dir(&self, path: &str) {
            self.lock()
                .world
                .insert(fs_path(path), Node::Dir { mode: DIR_MODE });
        }

        pub(crate) fn remove(&self, path: &str) {
            self.lock().world.remove(&fs_path(path));
        }

        pub(crate) fn get(&self, path: &str) -> Option<Node> {
            self.lock().world.get(&fs_path(path)).cloned()
        }

        /// Returns a copy of the entry `op`; panics when the log has none.
        pub(crate) fn entry(&self, op: OpId) -> LogEntry {
            self.lock().entries[&op].clone()
        }

        pub(crate) fn seq(&self) -> u64 {
            self.lock().seq
        }

        pub(crate) fn now_time(&self) -> WallTime {
            WallTime::from_unix_nanos(self.lock().now)
        }

        pub(crate) fn advance(&self, duration: Duration) {
            self.lock().now += i128::try_from(duration.as_nanos()).unwrap();
        }

        /// Moves the clock back, so that later entries carry earlier times.
        pub(crate) fn rewind(&self, duration: Duration) {
            self.lock().now -= i128::try_from(duration.as_nanos()).unwrap();
        }

        pub(crate) fn set_state(&self, op: OpId, state: EntryState) {
            self.lock().entries.get_mut(&op).unwrap().state = state;
        }

        /// Replaces the entry by its tombstone.
        pub(crate) fn expire(&self, op: OpId) {
            let mut state = self.lock();
            state.blobs.retain(|(owner, _), _| *owner != op);
            let entry = state.entries.get_mut(&op).unwrap();
            entry.items.clear();
            entry.state = EntryState::Expired;
        }

        /// As [`TestLog::expire`], recording why the entry expired.
        pub(crate) fn expire_because(&self, op: OpId, reason: ExpiryReason) {
            self.expire(op);
            self.lock().entries.get_mut(&op).unwrap().expired_by = Some(reason);
        }

        /// Gives the entry the age limit of its volume.
        pub(crate) fn set_expires_after(&self, op: OpId, after: Duration) {
            self.lock().entries.get_mut(&op).unwrap().expires_after = Some(after);
        }

        pub(crate) fn release_item(&self, op: OpId, index: u32) {
            let mut state = self.lock();
            state.blobs.remove(&(op, index));
            let entry = state.entries.get_mut(&op).unwrap();
            entry.items[usize::try_from(index).unwrap()].released = true;
            entry.state = EntryState::Partial;
        }

        pub(crate) fn mark_undone(&self, op: OpId, index: u32, by: OpId) {
            let mut state = self.lock();
            let entry = state.entries.get_mut(&op).unwrap();
            entry.items[usize::try_from(index).unwrap()].undone_by = Some(by);
            entry.state = EntryState::Partial;
        }

        pub(crate) fn tamper_blob(&self, op: OpId, index: u32, content: &[u8]) {
            self.lock().blobs.insert((op, index), Node::file(content));
        }

        pub(crate) fn fail_restore_at(&self, n: usize) {
            self.lock().fail_restore_at = Some(n);
        }

        pub(crate) fn fail_rollback(&self) {
            self.lock().fail_rollback = true;
        }

        pub(crate) fn last_plan_counts_as_step(&self) -> Option<bool> {
            self.lock().last_plan_counts_as_step
        }

        pub(crate) fn pins_of(&self, volume: &VolumeId) -> PinSet {
            self.read_pins(volume).unwrap()
        }

        pub(crate) fn set_step_limit(&self, limit: u64) {
            self.lock().step_limit = Some(limit);
        }

        /// Expires available entries over the step limit unless pinned and
        /// returns them.
        pub(crate) fn sweep(&self) -> Vec<OpId> {
            let pins = self.pins().unwrap();
            let (limit, seq, now, ops) = {
                let state = self.lock();
                let ops: Vec<OpId> = state
                    .entries
                    .values()
                    .filter(|entry| entry.is_available())
                    .map(|entry| entry.op)
                    .collect();
                (
                    state.step_limit,
                    state.seq,
                    WallTime::from_unix_nanos(state.now),
                    ops,
                )
            };
            let Some(limit) = limit else {
                return Vec::new();
            };
            let mut expired = Vec::new();
            for op in ops {
                if seq - op.0 >= limit && !pins.is_pinned(op, now) {
                    self.expire(op);
                    expired.push(op);
                }
            }
            expired
        }

        pub(crate) fn with_fs<R>(&self, run: impl FnOnce(&dyn Fs) -> R) -> R {
            let state = self.lock();
            run(&WorldFs {
                world: &state.world,
            })
        }

        /// Starts the builder of an operation in `session` on one volume.
        pub(crate) fn op(&self, session: Option<&str>) -> OpBuilder<'_> {
            OpBuilder {
                log: self,
                session: session.map(self::session),
                changes: Vec::new(),
                volumes: vec![volume(1)],
                external: false,
            }
        }

        fn record(&self, builder: OpBuilder<'_>) -> OpId {
            let mut state = self.lock();
            state.seq += 1;
            let op = OpId(state.seq);
            let mut items = Vec::new();
            let mut irreversible = Vec::new();
            for (position, change) in builder.changes.into_iter().enumerate() {
                let index = u32::try_from(position).unwrap();
                let target = state.apply(op, index, change);
                if let Some(reason) = target.irreversible {
                    irreversible.push(IrreversibleEntry::new(reason));
                }
                items.push(EntryItem {
                    target,
                    role: TargetRole::Whole,
                    source: None,
                    undone_by: None,
                    released: false,
                });
            }
            if builder.external {
                irreversible.push(IrreversibleEntry::new(Irreversible::ExternalEffect));
            }
            let entry = state.entry_for(
                op,
                OpKind::command("test"),
                builder.session,
                builder.volumes,
                items,
                irreversible,
            );
            state.entries.insert(op, entry);
            state.now += SECOND_NS;
            op
        }
    }

    impl State {
        /// Builds the entry of the operation `op` from its items, with the next manifest hash chained to the previous one and the current time of the test log.
        fn entry_for(
            &mut self,
            op: OpId,
            kind: OpKind,
            session: Option<SessionId>,
            volumes: Vec<VolumeId>,
            items: Vec<EntryItem>,
            irreversible: Vec<IrreversibleEntry>,
        ) -> LogEntry {
            let manifest_hash = hash_of(format!("manifest {}", op.0).as_bytes());
            let chain = self.last_manifest.replace(manifest_hash);
            let bytes = items
                .iter()
                .filter_map(|item| item.target.after.as_ref().and_then(|after| after.size))
                .sum();
            LogEntry {
                op,
                time: WallTime::from_unix_nanos(self.now),
                kind,
                session,
                account: None,
                state: EntryState::Committed,
                bulk: items.len() > 1,
                volumes,
                files: items.len() as u64,
                bytes,
                items,
                irreversible,
                expires_after: None,
                expired_by: None,
                undo_of: Vec::new(),
                redo_of: None,
                scope: None,
                ast_hash: hash_of(format!("program {}", op.0).as_bytes()),
                manifest_hash,
                chain,
            }
        }

        #[allow(
            clippy::too_many_lines,
            reason = "one arm per kind of change of the test world"
        )]
        fn apply(&mut self, op: OpId, index: u32, change: Change) -> TargetOutcome {
            let (path, action, mode, before, after) = match change {
                Change::Write(path, content, mode) => {
                    let previous = self.world.insert(path.clone(), Node::file(&content));
                    let mode = if previous.is_some() {
                        mode
                    } else {
                        PreserveMode::Created
                    };
                    (path, TargetAction::Modify, mode, previous, None)
                }
                Change::Create(path, node) => {
                    let previous = self.world.insert(path.clone(), node);
                    (
                        path,
                        TargetAction::Create,
                        PreserveMode::Created,
                        previous,
                        None,
                    )
                }
                Change::Delete(path) => {
                    let previous = self.world.remove(&path);
                    (
                        path,
                        TargetAction::Delete,
                        PreserveMode::Moved,
                        previous,
                        None,
                    )
                }
                Change::Rename(from, to) => {
                    let node = self.world.remove(&TargetPath::Fs(from.clone()));
                    let after = node.clone();
                    if let Some(node) = node.clone() {
                        self.world.insert(TargetPath::Fs(to.clone()), node);
                    }
                    let action = TargetAction::Rename { to, replace: false };
                    (
                        TargetPath::Fs(from),
                        action,
                        PreserveMode::Rename,
                        node,
                        Some(after),
                    )
                }
                Change::Chmod(path, new) => {
                    let previous = self.world.get(&path).cloned();
                    if let Some(node) = self.world.get_mut(&path) {
                        node.set_mode(new);
                    }
                    (
                        path,
                        TargetAction::Attributes,
                        PreserveMode::Meta,
                        previous,
                        None,
                    )
                }
                Change::Append(path, bytes) => {
                    let previous = self.world.get(&path).cloned();
                    if let Some(Node::File { content, .. }) = self.world.get_mut(&path) {
                        content.extend_from_slice(&bytes);
                    }
                    (
                        path,
                        TargetAction::Append,
                        PreserveMode::Append,
                        previous,
                        None,
                    )
                }
                Change::SetValue(path, bytes) => {
                    let previous = self.world.insert(path.clone(), Node::file(&bytes));
                    (
                        path,
                        TargetAction::Modify,
                        PreserveMode::Value,
                        previous,
                        None,
                    )
                }
            };
            let after_node = match after {
                Some(after) => after,
                None => self.world.get(&path).cloned(),
            };
            let keeps_blob = !matches!(
                mode,
                PreserveMode::Created
                    | PreserveMode::Rename
                    | PreserveMode::Append
                    | PreserveMode::None
            );
            if keeps_blob && let Some(previous) = &before {
                self.blobs.insert((op, index), previous.clone());
            }
            let irreversible = (mode == PreserveMode::None).then_some(Irreversible::NoSpaceForCopy);
            TargetOutcome {
                index: TargetIndex(index),
                after: Some(after_of(&path, after_node.as_ref())),
                before: before_of(&path, before.as_ref()),
                path,
                action,
                mode,
                bytes_held: 0,
                irreversible,
                notable: Vec::new(),
            }
        }
    }

    enum Change {
        Write(TargetPath, Vec<u8>, PreserveMode),
        Create(TargetPath, Node),
        Delete(TargetPath),
        Rename(AbsPath, AbsPath),
        Chmod(TargetPath, u32),
        Append(TargetPath, Vec<u8>),
        SetValue(TargetPath, Vec<u8>),
    }

    /// Operation recorded in the test log.
    pub(crate) struct OpBuilder<'a> {
        log: &'a TestLog,
        session: Option<SessionId>,
        changes: Vec<Change>,
        volumes: Vec<VolumeId>,
        external: bool,
    }

    impl OpBuilder<'_> {
        pub(crate) fn write(self, path: &str, content: &[u8]) -> Self {
            self.write_with(path, content, PreserveMode::Exchange)
        }

        pub(crate) fn write_with(mut self, path: &str, content: &[u8], mode: PreserveMode) -> Self {
            self.changes
                .push(Change::Write(fs_path(path), content.to_vec(), mode));
            self
        }

        pub(crate) fn create(mut self, path: &str, content: &[u8]) -> Self {
            self.changes
                .push(Change::Create(fs_path(path), Node::file(content)));
            self
        }

        pub(crate) fn create_dir(mut self, path: &str) -> Self {
            self.changes
                .push(Change::Create(fs_path(path), Node::Dir { mode: DIR_MODE }));
            self
        }

        pub(crate) fn delete(mut self, path: &str) -> Self {
            self.changes.push(Change::Delete(fs_path(path)));
            self
        }

        pub(crate) fn rename(mut self, from: &str, to: &str) -> Self {
            self.changes.push(Change::Rename(abs(from), abs(to)));
            self
        }

        pub(crate) fn chmod(mut self, path: &str, mode: u32) -> Self {
            self.changes.push(Change::Chmod(fs_path(path), mode));
            self
        }

        pub(crate) fn append(mut self, path: &str, bytes: &[u8]) -> Self {
            self.changes
                .push(Change::Append(fs_path(path), bytes.to_vec()));
            self
        }

        pub(crate) fn set_value(mut self, name: &str, bytes: &[u8]) -> Self {
            self.changes
                .push(Change::SetValue(value_path(name), bytes.to_vec()));
            self
        }

        pub(crate) fn external_only(mut self) -> Self {
            self.external = true;
            self
        }

        pub(crate) fn on_volumes(mut self, devs: &[u64]) -> Self {
            self.volumes = devs.iter().map(|&dev| volume(dev)).collect();
            self
        }

        /// Records the operation described by the builder as an entry of the log and returns its id.
        pub(crate) fn commit(self) -> OpId {
            self.log.record(self)
        }
    }

    /// Read-only file system view of the world.
    struct WorldFs<'a> {
        world: &'a BTreeMap<TargetPath, Node>,
    }

    fn unsupported(op: &str, path: &AbsPath) -> FsError {
        FsError::new(FsErrorKind::Unsupported, op, Some(path.as_path()))
    }

    impl WorldFs<'_> {
        fn node(&self, op: &str, path: &AbsPath) -> FsResult<&Node> {
            if path
                .as_path()
                .starts_with(nurt_testkit::paths::abs_path("/denied"))
            {
                return Err(FsError::new(
                    FsErrorKind::PermissionDenied,
                    op,
                    Some(path.as_path()),
                ));
            }
            self.world
                .get(&TargetPath::Fs(path.clone()))
                .ok_or_else(|| FsError::new(FsErrorKind::NotFound, op, Some(path.as_path())))
        }
    }

    impl Fs for WorldFs<'_> {
        fn metadata(&self, path: &AbsPath, _follow: Follow) -> FsResult<FileMeta> {
            let node = self.node("stat", path)?;
            Ok(FileMeta {
                kind: node.kind(),
                size: node.size().unwrap_or(0),
                mode: node.mode(),
                uid: None,
                gid: None,
                links: 1,
                modified_ns: 0,
                accessed_ns: None,
                created_ns: None,
                changed_ns: None,
                file_id: FileId {
                    volume: 1,
                    low: 0,
                    high: 0,
                },
                windows_attributes: 0,
            })
        }

        fn extended_metadata(&self, path: &AbsPath, _follow: Follow) -> FsResult<ExtendedMeta> {
            Err(unsupported("extended_metadata", path))
        }

        fn open_read(&self, path: &AbsPath) -> FsResult<Box<dyn ReadHandle>> {
            Err(unsupported("open", path))
        }

        fn open_stream_read(&self, path: &AbsPath, _stream: &str) -> FsResult<Box<dyn ReadHandle>> {
            Err(unsupported("open_stream", path))
        }

        fn read_dir<'a>(
            &'a self,
            path: &AbsPath,
        ) -> FsResult<Box<dyn Iterator<Item = FsResult<DirEntry>> + Send + 'a>> {
            Err(unsupported("read_dir", path))
        }

        fn read_link(&self, path: &AbsPath) -> FsResult<PathBuf> {
            Err(unsupported("read_link", path))
        }

        fn real_path(&self, path: &AbsPath) -> FsResult<AbsPath> {
            Ok(path.clone())
        }

        fn content_hash(&self, path: &AbsPath) -> FsResult<ContentHash> {
            self.node("hash", path)?.hash().ok_or_else(|| {
                FsError::new(FsErrorKind::IsADirectory, "hash", Some(path.as_path()))
            })
        }

        fn volume(&self, path: &AbsPath) -> FsResult<VolumeInfo> {
            Err(unsupported("volume", path))
        }

        fn space(&self, _volume: &VolumeId) -> FsResult<SpaceInfo> {
            Err(FsError::new(FsErrorKind::Unsupported, "space", None))
        }

        fn path_key(&self, path: &AbsPath) -> FsResult<PathKey> {
            Ok(PathKey(
                path.as_path().as_os_str().as_encoded_bytes().to_vec(),
            ))
        }

        fn holders(&self, _path: &AbsPath) -> FsResult<Vec<Holder>> {
            Ok(Vec::new())
        }

        fn can_write_dir(&self, _dir: &AbsPath) -> FsResult<bool> {
            Ok(true)
        }
    }

    impl EntrySource for TestLog {
        fn entry_ids(&self) -> Result<Vec<OpId>> {
            Ok(self.lock().entries.keys().rev().copied().collect())
        }

        /// Returns the entry `op` of the test log, when it has one.
        ///
        /// # Errors
        ///
        /// Never fails.
        fn load(&self, op: OpId) -> Result<Option<LogEntry>> {
            Ok(self.lock().entries.get(&op).cloned())
        }

        fn pins(&self) -> Result<PinSet> {
            let files: Vec<Vec<u8>> = self.lock().pins.values().cloned().collect();
            let mut merged = PinSet::default();
            for file in files {
                merged.merge(&PinSet::parse(&file)?);
            }
            Ok(merged)
        }

        fn now(&self) -> WallTime {
            self.now_time()
        }
    }

    impl TargetProbe for TestLog {
        fn observe(&self, path: &TargetPath, with_hash: bool) -> Result<Observed> {
            let state = self.lock();
            match path {
                TargetPath::Fs(path) => conflict::observe_fs(
                    &WorldFs {
                        world: &state.world,
                    },
                    path,
                    with_hash,
                ),
                TargetPath::Provider(_) => {
                    Ok(state
                        .world
                        .get(path)
                        .map_or_else(Observed::default, |node| Observed {
                            exists: true,
                            hash: node.hash(),
                            ..Observed::default()
                        }))
                }
            }
        }

        fn item_key(&self, path: &TargetPath) -> Result<ItemKey> {
            let state = self.lock();
            conflict::fs_item_key(
                &WorldFs {
                    world: &state.world,
                },
                path,
            )
        }

        fn blob_hashes(
            &self,
            op: OpId,
            indexes: &[TargetIndex],
        ) -> Result<HashMap<TargetIndex, ContentHash>> {
            let state = self.lock();
            Ok(indexes
                .iter()
                .filter_map(|&index| {
                    let hash = state.blobs.get(&(op, index.0)).and_then(Node::hash)?;
                    Some((index, hash))
                })
                .collect())
        }
    }

    impl UndoBackend for TestLog {
        /// Opens a restore transaction over `plan` and records whether the plan counts as a step.
        fn begin_restore<'a>(&'a self, plan: &'a RestorePlan) -> Box<dyn RestoreTx + 'a> {
            self.lock().last_plan_counts_as_step = Some(plan.counts_as_step);
            Box::new(TestTx {
                log: self,
                plan,
                op: None,
                done: Vec::new(),
                taken: Vec::new(),
                finished: false,
            })
        }

        fn mark_items_undone(&self, op: OpId, items: &[TargetIndex], by: OpId) -> Result<()> {
            let items: HashSet<TargetIndex> = items.iter().copied().collect();
            let mut state = self.lock();
            let entry = state.entries.get_mut(&op).unwrap();
            for item in &mut entry.items {
                if items.contains(&item.target.index) {
                    item.undone_by = Some(by);
                }
            }
            Ok(())
        }

        fn set_state(
            &self,
            op: OpId,
            state: EntryState,
            _cause: Option<UndoneCause>,
        ) -> Result<()> {
            self.lock().entries.get_mut(&op).unwrap().state = state;
            Ok(())
        }

        fn failpoints(&self) -> &dyn Failpoints {
            &*self.failpoints
        }

        fn count_undo_as_op(&self) -> bool {
            true
        }
    }

    impl PinBackend for TestLog {
        fn read_pins(&self, volume: &VolumeId) -> Result<PinSet> {
            match self.lock().pins.get(volume) {
                Some(bytes) => PinSet::parse(bytes),
                None => Ok(PinSet::default()),
            }
        }

        fn write_pins(&self, volume: &VolumeId, pins: &PinSet) -> Result<()> {
            let bytes = pins.to_bytes()?;
            self.lock().pins.insert(volume.clone(), bytes);
            Ok(())
        }

        fn pin_max_age(&self) -> Duration {
            crate::pin::DEFAULT_PIN_MAX_AGE
        }

        fn expire_over_limits(&self) -> Result<Vec<OpId>> {
            Ok(self.sweep())
        }
    }

    /// Restoring transaction of the test log: the current state of every
    /// address is kept as the preserved content of the new entry, restores
    /// check the expected state and move the preserved content of the source
    /// into place, and an unfinished transaction is rolled back when dropped,
    /// as recovery does, giving the moved content back to its source.
    struct TestTx<'a> {
        log: &'a TestLog,
        plan: &'a RestorePlan,
        op: Option<OpId>,
        /// Restored items: address changed, previous node, new item.
        done: Vec<(TargetPath, TargetPath, Option<Node>, TargetOutcome)>,
        /// Preserved content moved out of source entries.
        taken: Vec<((OpId, u32), Node)>,
        finished: bool,
    }

    /// Brings the world of the test log back for `item`: a rename moves the node back, and any
    /// other change puts the preserved node back, cuts the appended bytes or restores the mode,
    /// as the mode of the target says. Returns the address where the item lands.
    fn put_back(
        state: &mut State,
        item: &RestoreItem,
        origin: &TargetPath,
        taken: &mut Vec<((OpId, u32), Node)>,
    ) -> Result<TargetPath> {
        let target = &item.target;
        if let TargetAction::Rename { .. } = &target.action {
            if let Some(node) = state.world.remove(origin) {
                state.world.insert(target.path.clone(), node);
            }
            return Ok(target.path.clone());
        }
        let source = (item.source.op, item.source.index.0);
        match target.mode {
            PreserveMode::Created => {
                state.world.remove(origin);
            }
            PreserveMode::Meta => {
                let mode = target.before.mode.unwrap();
                state.world.get_mut(origin).unwrap().set_mode(mode);
            }
            PreserveMode::Append => {
                let size = usize::try_from(target.before.size.unwrap()).unwrap();
                if let Some(Node::File { content, .. }) = state.world.get_mut(origin) {
                    content.truncate(size);
                }
            }
            _ => match state.blobs.remove(&source) {
                Some(node) => {
                    taken.push((source, node.clone()));
                    state.world.insert(origin.clone(), node);
                }
                None if !target.before.exists => {
                    state.world.remove(origin);
                }
                None => {
                    return Err(Error::new(ErrorCode::LogCorrupt, "blob missing"));
                }
            },
        }
        Ok(origin.clone())
    }

    /// The outcome of the restore of the target at `origin` that landed at `landing`; `rename`
    /// tells whether the target was a rename. `current` and `after` are the nodes before and after.
    fn restore_outcome(
        index: TargetIndex,
        (origin, landing): (&TargetPath, &TargetPath),
        (current, after): (Option<&Node>, Option<&Node>),
        rename: bool,
    ) -> TargetOutcome {
        if rename {
            return TargetOutcome {
                index,
                path: origin.clone(),
                action: TargetAction::Rename {
                    to: match landing {
                        TargetPath::Fs(path) => path.clone(),
                        TargetPath::Provider(_) => unreachable!(),
                    },
                    replace: false,
                },
                mode: PreserveMode::Rename,
                bytes_held: 0,
                before: before_of(origin, current),
                after: Some(after_of(landing, after)),
                irreversible: None,
                notable: Vec::new(),
            };
        }
        TargetOutcome {
            index,
            path: origin.clone(),
            action: TargetAction::Modify,
            mode: match (current, after) {
                (None, Some(_)) => PreserveMode::Created,
                (Some(_), None) => PreserveMode::Moved,
                _ => PreserveMode::Exchange,
            },
            bytes_held: 0,
            before: before_of(origin, current),
            after: Some(after_of(landing, after)),
            irreversible: None,
            notable: Vec::new(),
        }
    }

    fn stale(path: &TargetPath) -> Error {
        Error::new(ErrorCode::Stale, "the target changed during the undo")
            .with_detail("path", serde_json::to_value(path).unwrap())
    }

    fn expect_holds(expect: &Expect, node: Option<&Node>) -> bool {
        match expect {
            Expect::Absent => node.is_none(),
            Expect::Hash(hash) => node.and_then(Node::hash) == Some(*hash),
            _ => true,
        }
    }

    impl TestTx<'_> {
        /// Reverts the changes done so far, newest first, and returns the paths it restored.
        fn undo_changes(&mut self) -> Vec<TargetPath> {
            let mut state = self.log.lock();
            let mut restored = Vec::new();
            while let Some((origin, landing, previous, _)) = self.done.pop() {
                let moved = state.world.remove(&landing);
                if landing != origin
                    && let Some(node) = moved
                {
                    state.world.insert(origin.clone(), node);
                }
                match previous {
                    Some(node) => state.world.insert(origin.clone(), node),
                    None if landing == origin => None,
                    None => state.world.remove(&origin),
                };
                restored.push(origin);
            }
            if let Some(op) = self.op {
                state.blobs.retain(|(owner, _), _| *owner != op);
            }
            for (source, node) in self.taken.drain(..) {
                state.blobs.insert(source, node);
            }
            self.finished = true;
            restored
        }
    }

    impl RestoreTx for TestTx<'_> {
        /// Keeps the current content of the items of the plan as blobs of a new operation.
        ///
        /// # Errors
        ///
        /// Never fails.
        fn preserve(&mut self) -> Result<()> {
            let mut state = self.log.lock();
            state.seq += 1;
            let op = OpId(state.seq);
            for (n, item) in self.plan.items.iter().enumerate() {
                let address = conflict::primary(&item.target, item.role);
                if let Some(node) = state.world.get(&address).cloned() {
                    state.blobs.insert((op, u32::try_from(n).unwrap()), node);
                }
            }
            self.op = Some(op);
            Ok(())
        }

        /// Restores the item `n` of the plan in the world and returns its outcome.
        ///
        /// # Errors
        ///
        /// Returns an error when the test sets this item to fail or when the expected state of the target does not hold.
        fn restore(&mut self, n: usize) -> Result<TargetOutcome> {
            let mut state = self.log.lock();
            if state.fail_restore_at == Some(n) {
                return Err(Error::new(ErrorCode::Io, "restore failed"));
            }
            let item = &self.plan.items[n];
            let target = &item.target;
            let origin = conflict::primary(target, item.role);
            let current = state.world.get(&origin).cloned();
            if !expect_holds(&item.expect, current.as_ref()) {
                return Err(stale(&origin));
            }
            let landing = put_back(&mut state, item, &origin, &mut self.taken)?;
            let after = state.world.get(&landing).cloned();
            let index = TargetIndex(u32::try_from(n).unwrap());
            let rename = matches!(target.action, TargetAction::Rename { .. });
            let outcome = restore_outcome(
                index,
                (&origin, &landing),
                (current.as_ref(), after.as_ref()),
                rename,
            );
            self.done.push((origin, landing, current, outcome.clone()));
            Ok(outcome)
        }

        /// Commits the restore as a new entry of the test log, updates the sources of the restored items and returns the executed restore.
        ///
        /// # Errors
        ///
        /// Returns the error of updating the sources, marked as applied.
        fn commit(mut self: Box<Self>) -> Result<Executed> {
            let op = self.op.unwrap();
            let restored: Vec<TargetOutcome> =
                self.done.iter().map(|done| done.3.clone()).collect();
            let items = restored
                .iter()
                .zip(&self.plan.items)
                .map(|(target, item)| EntryItem {
                    target: target.clone(),
                    role: TargetRole::Whole,
                    source: Some(item.source),
                    undone_by: None,
                    released: false,
                })
                .collect();
            let mut state = self.log.lock();
            let mut entry = state.entry_for(
                op,
                self.plan.kind.clone(),
                self.plan.session.clone(),
                vec![volume(1)],
                items,
                Vec::new(),
            );
            entry.undo_of.clone_from(&self.plan.undo_of);
            entry.redo_of = self.plan.redo_of;
            entry.scope = Some(self.plan.scope);
            state.entries.insert(op, entry);
            state.now += SECOND_NS;
            drop(state);
            self.finished = true;
            self.taken.clear();
            let sources: Vec<ItemSource> = self
                .plan
                .items
                .iter()
                .flat_map(RestoreItem::sources)
                .collect();
            super::update_sources(self.log, op, self.plan.scope, &sources, self.plan.cause)
                .map_err(|error| error.with_effect_applied(true))?;
            Ok(Executed {
                entry: op,
                restored,
                irreversible: Vec::new(),
            })
        }

        /// Rolls the restore back: returns the restored paths after reverting the changes, or reports every path as failed while the rollback is set to fail.
        ///
        /// # Errors
        ///
        /// Never fails.
        fn rollback(mut self: Box<Self>) -> Result<RollbackReport> {
            let failing = self.log.lock().fail_rollback;
            let paths: Vec<TargetPath> = self.done.iter().map(|done| done.0.clone()).collect();
            if failing {
                self.finished = true;
                return Ok(RollbackReport {
                    op: self.op,
                    restored: Vec::new(),
                    failed: paths,
                });
            }
            let restored = self.undo_changes();
            Ok(RollbackReport {
                op: self.op,
                restored,
                failed: Vec::new(),
            })
        }
    }

    impl Drop for TestTx<'_> {
        fn drop(&mut self) {
            if !self.finished {
                self.undo_changes();
            }
        }
    }

    /// Registry that fails one point once.
    pub(crate) struct FailOnce {
        point: FailPoint,
        n: Option<u32>,
        action: nurt_fs::failpoint::FailAction,
        fired: Mutex<bool>,
    }

    impl FailOnce {
        pub(crate) fn new(
            point: FailPoint,
            n: Option<u32>,
            action: nurt_fs::failpoint::FailAction,
        ) -> Self {
            Self {
                point,
                n,
                action,
                fired: Mutex::new(false),
            }
        }
    }

    impl Failpoints for FailOnce {
        fn hit(&self, point: FailPoint, n: Option<u32>) -> nurt_fs::failpoint::FailAction {
            let mut fired = self.fired.lock().unwrap_or_else(PoisonError::into_inner);
            if !*fired && point == self.point && n == self.n {
                *fired = true;
                return self.action;
            }
            nurt_fs::failpoint::FailAction::Continue
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use nurt_contracts::env::{BootId, ClockStamp, WallTime};
    use nurt_contracts::error::{Error, ErrorCode, Result};
    use nurt_contracts::fs::FileKind;
    use nurt_contracts::log::{
        EntryState, ExpiryReason, HistoryQuery, OnConflict, OpId, OpKind, PinRequest, PreserveMode,
        RedoRequest, RollbackReason, Since, TargetAction, TargetIndex, UndoOutcome, UndoRequest,
        UndoScope, UndoSelector,
    };
    use nurt_fs::failpoint::{FailAction, FailPoint};

    use super::testkit::{
        FailOnce, Node, TestLog, abs, fs_path, hash_of, program, value_path, volume,
    };
    use super::{
        apply_source_updates, redo_with as redo, rollback_committed_with as rollback_committed,
        undo_with as undo,
    };
    use crate::history::{self, ItemSource, LogEntry};
    use crate::manifest::{
        AfterRecord, BeforeRecord, FORMAT_VERSION, Integrity, ItemRef, ItemState, Items, Manifest,
        PartRef, StateRecord, TargetRecord, TargetRole,
    };
    use crate::pin;

    /// Number of targets of the bulk tests of the regular run.
    const BULK: usize = 10_000;
    /// Number of targets of the full-scale bulk run.
    const FULL_SCALE: usize = 1_000_000;

    fn request(
        selector: UndoSelector,
        on_conflict: OnConflict,
        session: Option<&str>,
    ) -> UndoRequest {
        UndoRequest {
            selector,
            on_conflict,
            session: session.map(super::testkit::session),
            program: program(),
        }
    }

    /// Undoes the operation `op` with the conflict policy `on_conflict`.
    fn undo_op(log: &TestLog, op: u64, on_conflict: OnConflict) -> Result<UndoOutcome> {
        undo(
            log,
            &request(UndoSelector::Op(OpId(op)), on_conflict, None),
        )
    }

    /// Redoes the undo entry `undo_entry`, or the default one, in `session`.
    fn redo_entry(
        log: &TestLog,
        undo_entry: Option<u64>,
        session: Option<&str>,
    ) -> Result<UndoOutcome> {
        redo(
            log,
            &RedoRequest {
                undo_entry: undo_entry.map(OpId),
                session: session.map(super::testkit::session),
                program: program(),
            },
        )
    }

    fn code<T: std::fmt::Debug>(result: Result<T>) -> ErrorCode {
        result.unwrap_err().code
    }

    fn conflict_kinds(error: &Error) -> Vec<String> {
        error.details["conflicts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|found| found["kind"]["kind"].as_str().unwrap().to_owned())
            .collect()
    }

    #[allow(
        clippy::unnecessary_wraps,
        reason = "compared with the optional node found at an address"
    )]
    fn file(content: &[u8]) -> Option<Node> {
        Some(Node::file(content))
    }

    /// Checks that undo last selects newest entry of the session.
    #[test]
    fn undo_last_selects_newest_entry_of_the_session() {
        let log = TestLog::new();
        log.op(Some("a")).create("/home/user/a", b"a").commit();
        log.op(Some("b")).create("/home/user/b", b"b").commit();
        let outcome = undo(
            &log,
            &request(UndoSelector::Last, OnConflict::Report, Some("a")),
        )
        .unwrap();
        assert_eq!(outcome.sources, [OpId(1)]);
        assert_eq!(outcome.scope, UndoScope::Op);
        assert_eq!(log.get("/home/user/a"), None);
        assert_eq!(log.get("/home/user/b"), file(b"b"));
    }

    /// Checks that undo last without session selects newest entry of the account.
    #[test]
    fn undo_last_without_session_selects_newest_entry_of_the_account() {
        let log = TestLog::new();
        log.op(Some("a")).create("/home/user/a", b"a").commit();
        log.op(Some("b")).create("/home/user/b", b"b").commit();
        let outcome = undo(
            &log,
            &request(UndoSelector::Last, OnConflict::Report, None),
        )
        .unwrap();
        assert_eq!(outcome.sources, [OpId(2)]);
    }

    /// Checks that undo last skips undo entries and accepts redo entries.
    #[test]
    fn undo_last_skips_undo_entries_and_accepts_redo_entries() {
        let log = TestLog::new();
        log.op(None).create("/home/user/a", b"a").commit();
        log.op(None).create("/home/user/b", b"b").commit();
        let last = request(UndoSelector::Last, OnConflict::Report, None);
        assert_eq!(undo(&log, &last).unwrap().sources, [OpId(2)]);
        assert_eq!(undo(&log, &last).unwrap().sources, [OpId(1)]);
        let redone = redo_entry(&log, None, None).unwrap();
        assert_eq!(log.get("/home/user/a"), file(b"a"));
        assert_eq!(undo(&log, &last).unwrap().sources, [redone.entry]);
        assert_eq!(log.get("/home/user/a"), None);
    }

    /// Checks that undo last without candidate reports noop.
    #[test]
    fn undo_last_without_candidate_reports_noop() {
        let log = TestLog::new();
        let last = request(UndoSelector::Last, OnConflict::Report, None);
        assert_eq!(code(undo(&log, &last)), ErrorCode::LogNoop);
        log.op(Some("a")).create("/home/user/a", b"a").commit();
        let other = request(UndoSelector::Last, OnConflict::Report, Some("x"));
        assert_eq!(code(undo(&log, &other)), ErrorCode::LogNoop);
    }

    /// Undoes `op`, compares the world with `before`, redoes and compares the
    /// world with the state after the operation.
    fn roundtrip(
        log: &TestLog,
        op: OpId,
        before: &std::collections::BTreeMap<nurt_contracts::log::TargetPath, Node>,
    ) -> bool {
        let after = log.world();
        let outcome = undo_op(log, op.0, OnConflict::Report).unwrap();
        assert_eq!(&log.world(), before);
        assert_eq!(log.entry(op).state, EntryState::Undone);
        redo_entry(log, Some(outcome.entry.0), None).unwrap();
        assert_eq!(log.world(), after);
        assert_eq!(log.entry(outcome.entry).state, EntryState::Undone);
        true
    }

    /// Checks that undo op roundtrip restores overwritten file for every overwrite mode.
    #[test]
    fn undo_op_roundtrip_restores_overwritten_file_for_every_overwrite_mode() {
        let modes = [
            PreserveMode::Exchange,
            PreserveMode::ReplaceBackup,
            PreserveMode::Hardlink,
            PreserveMode::Clone,
            PreserveMode::Copy,
        ];
        for mode in modes {
            let log = TestLog::new();
            log.put("/home/user/a", b"old");
            let before = log.world();
            let op = log
                .op(None)
                .write_with("/home/user/a", b"new", mode)
                .commit();
            assert!(roundtrip(&log, op, &before));
        }
    }

    /// Checks that undo op roundtrip restores deleted file and directory.
    #[test]
    fn undo_op_roundtrip_restores_deleted_file_and_directory() {
        let log = TestLog::new();
        log.put("/home/user/a", b"a");
        log.put_dir("/home/user/d");
        let before = log.world();
        let op = log
            .op(None)
            .delete("/home/user/a")
            .delete("/home/user/d")
            .commit();
        assert!(roundtrip(&log, op, &before));
    }

    /// Checks that undo op roundtrip removes created entries.
    #[test]
    fn undo_op_roundtrip_removes_created_entries() {
        let log = TestLog::new();
        let before = log.world();
        let op = log
            .op(None)
            .create("/home/user/a", b"a")
            .create_dir("/home/user/d")
            .commit();
        assert!(roundtrip(&log, op, &before));
    }

    /// Checks that undo op roundtrip restores metadata append value and rename.
    #[test]
    fn undo_op_roundtrip_restores_metadata_append_value_and_rename() {
        let log = TestLog::new();
        log.put("/home/user/m", b"m");
        log.put("/home/user/log", b"abc");
        log.put("/home/user/r", b"r");
        log.put_node(value_path("PATH"), Node::file(b"/usr/bin"));
        let before = log.world();
        let op = log
            .op(None)
            .chmod("/home/user/m", 0o600)
            .append("/home/user/log", b"def")
            .set_value("PATH", b"/opt/bin")
            .rename("/home/user/r", "/home/user/s")
            .commit();
        assert_eq!(log.get("/home/user/s"), file(b"r"));
        roundtrip(&log, op, &before);
        let prior = log.world();
        let created = log.op(None).set_value("HOME", b"/home/user").commit();
        let before_value = log.entry(created).items[0].target.before.exists;
        assert!(!before_value);
        undo_op(&log, created.0, OnConflict::Report).unwrap();
        assert_eq!(log.world(), prior);
    }

    /// Checks that undo of an expired entry says why it expired.
    #[test]
    fn undo_of_an_expired_entry_says_why_it_expired() {
        let log = TestLog::new();
        for name in ["a", "b", "c"] {
            log
                .op(None)
                .create(&format!("/home/user/{name}"), b"x")
                .commit();
        }
        log.expire_because(OpId(1), ExpiryReason::Time);
        log.expire_because(OpId(2), ExpiryReason::Space);
        let error = undo_op(&log, 1, OnConflict::Report).unwrap_err();
        assert_eq!(error.code, ErrorCode::LogExpired);
        assert_eq!(error.details["reasons"], serde_json::json!({"1": "time"}));
        assert!(
            error.message.contains("nurt-trash.max_age"),
            "{}",
            error.message
        );
        let error = undo_op(&log, 2, OnConflict::Report).unwrap_err();
        assert_eq!(error.details["reasons"], serde_json::json!({"2": "space"}));
        assert!(error.message.contains("free space"), "{}", error.message);
    }

    /// Checks that undo states report expired undone corrupt unknown and transient entries.
    #[test]
    fn undo_states_report_expired_undone_corrupt_unknown_and_transient_entries() {
        let log = TestLog::new();
        for name in ["a", "b", "c", "d"] {
            log
                .op(None)
                .create(&format!("/home/user/{name}"), b"x")
                .commit();
        }
        log.expire(OpId(1));
        log.set_state(OpId(2), EntryState::Undone);
        log.set_state(OpId(3), EntryState::Corrupt);
        log.set_state(OpId(4), EntryState::Prepared);
        let expired = undo_op(&log, 1, OnConflict::Report).unwrap_err();
        assert_eq!(expired.code, ErrorCode::LogExpired);
        assert_eq!(expired.details["expired"], serde_json::json!([1]));
        assert_eq!(
            code(undo_op(&log, 2, OnConflict::Report)),
            ErrorCode::LogNoop
        );
        assert_eq!(
            code(undo_op(&log, 3, OnConflict::Report)),
            ErrorCode::LogCorrupt
        );
        assert_eq!(
            code(undo_op(&log, 4, OnConflict::Report)),
            ErrorCode::LogNoop
        );
        assert_eq!(
            code(undo_op(&log, 9, OnConflict::Report)),
            ErrorCode::LogNoop
        );
    }

    /// Checks that undo of external effect only reports noop.
    #[test]
    fn undo_of_external_effect_only_reports_noop() {
        let log = TestLog::new();
        log.op(None).external_only().commit();
        let error = undo_op(&log, 1, OnConflict::Report).unwrap_err();
        assert_eq!(error.code, ErrorCode::LogNoop);
        assert_eq!(error.problem.as_deref(), Some("nothing_restorable"));
    }

    /// Checks that conflict kinds report each difference.
    #[test]
    fn conflict_kinds_report_each_difference() {
        let later = TestLog::new();
        later.put("/home/user/a", b"0");
        later.op(None).write("/home/user/a", b"1").commit();
        later.op(None).write("/home/user/a", b"2").commit();
        let error = undo_op(&later, 1, OnConflict::Report).unwrap_err();
        assert_eq!(conflict_kinds(&error), ["later_entry"]);
        assert_eq!(error.details["conflicts"][0]["kind"]["op"], 2);

        let modified = TestLog::new();
        modified.op(None).create("/home/user/a", b"x").commit();
        modified.put("/home/user/a", b"y");
        let error = undo_op(&modified, 1, OnConflict::Report).unwrap_err();
        assert_eq!(conflict_kinds(&error), ["modified"]);
        assert_eq!(
            error.details["conflicts"][0]["actual"],
            hash_of(b"y").to_string()
        );

        let deleted = TestLog::new();
        deleted.op(None).create("/home/user/a", b"x").commit();
        deleted.remove("/home/user/a");
        assert_eq!(
            conflict_kinds(&undo_op(&deleted, 1, OnConflict::Report).unwrap_err()),
            ["deleted"]
        );

        let created = TestLog::new();
        created.put("/home/user/a", b"x");
        created.op(None).delete("/home/user/a").commit();
        created.put("/home/user/a", b"new");
        assert_eq!(
            conflict_kinds(&undo_op(&created, 1, OnConflict::Report).unwrap_err()),
            ["created"]
        );

        let replaced = TestLog::new();
        replaced.op(None).create("/home/user/a", b"x").commit();
        replaced.remove("/home/user/a");
        replaced.put_dir("/home/user/a");
        assert_eq!(
            conflict_kinds(&undo_op(&replaced, 1, OnConflict::Report).unwrap_err()),
            ["type_changed"]
        );

        let blob = TestLog::new();
        blob.put("/home/user/a", b"old");
        blob.op(None).write("/home/user/a", b"new").commit();
        blob.tamper_blob(OpId(1), 0, b"written through an open descriptor");
        assert_eq!(
            conflict_kinds(&undo_op(&blob, 1, OnConflict::Report).unwrap_err()),
            ["blob_modified"]
        );
    }

    /// Checks that conflict writes nothing.
    #[test]
    fn conflict_writes_nothing() {
        type Scenario = (UndoSelector, fn(&TestLog));
        let scenarios: Vec<Scenario> = vec![
            (UndoSelector::Op(OpId(1)), |j| {
                j.put("/home/user/a", b"other");
            }),
            (UndoSelector::Op(OpId(1)), |j| {
                j.op(None).write("/home/user/a", b"later").commit();
            }),
            (UndoSelector::Last, |j| j.remove("/home/user/b")),
            (
                UndoSelector::To {
                    after: OpId(0),
                    all_sessions: false,
                },
                |j| j.put("/home/user/b", b"x"),
            ),
            (
                UndoSelector::File {
                    path: abs("/home/user/a"),
                    since: None,
                },
                |j| j.put("/home/user/a", b"x"),
            ),
            (
                UndoSelector::Paths {
                    op: OpId(1),
                    paths: vec![fs_path("/home/user/a")],
                },
                |j| j.tamper_blob(OpId(1), 0, b"changed"),
            ),
        ];
        for (selector, disturb) in scenarios {
            let log = TestLog::new();
            log.put("/home/user/a", b"0");
            log
                .op(None)
                .write("/home/user/a", b"1")
                .create("/home/user/b", b"b")
                .commit();
            disturb(&log);
            let snapshot = log.snapshot();
            let error = undo(
                &log,
                &request(selector.clone(), OnConflict::Report, None),
            )
            .unwrap_err();
            assert_eq!(error.code, ErrorCode::LogConflict, "{selector:?}");
            assert_eq!(log.snapshot(), snapshot, "{selector:?}");
        }
    }

    /// Checks that on conflict report lists conflicts and ready programs.
    #[test]
    fn on_conflict_report_lists_conflicts_and_ready_programs() {
        let log = TestLog::new();
        log.op(None).create("/home/user/a", b"x").commit();
        log.put("/home/user/a", b"y");
        let error = undo_op(&log, 1, OnConflict::Report).unwrap_err();
        assert!(error.fix.contains(&"undo 1 on_conflict: force".to_owned()));
        assert!(
            error
                .fix
                .contains(&"undo 1 on_conflict: include_later".to_owned())
        );
        let file = undo(
            &log,
            &request(
                UndoSelector::File {
                    path: abs("/home/user/a"),
                    since: Some(Since::Op(OpId(0))),
                },
                OnConflict::Report,
                None,
            ),
        )
        .unwrap_err();
        assert_eq!(
            file.fix,
            [format!(
                "undo file: \"{}\" since: 0 on_conflict: force",
                nurt_testkit::paths::abs("/home/user/a")
            )]
        );
    }

    /// Checks that on conflict force keeps current content in the undo entry.
    #[test]
    fn on_conflict_force_keeps_current_content_in_the_undo_entry() {
        let log = TestLog::new();
        log.op(None).create("/home/user/a", b"x").commit();
        log.put("/home/user/a", b"y");
        let outcome = undo_op(&log, 1, OnConflict::Force).unwrap();
        assert_eq!(outcome.forced.len(), 1);
        assert_eq!(log.get("/home/user/a"), None);
        redo_entry(&log, Some(outcome.entry.0), None).unwrap();
        assert_eq!(log.get("/home/user/a"), file(b"y"));
    }

    /// Checks that on conflict include later undoes later entries transitively newest first.
    #[test]
    fn on_conflict_include_later_undoes_later_entries_transitively_newest_first() {
        let log = TestLog::new();
        log.put("/home/user/a", b"0");
        log.op(None).write("/home/user/a", b"1").commit();
        log
            .op(None)
            .write("/home/user/a", b"2")
            .create("/home/user/b", b"b")
            .commit();
        log.op(None).write("/home/user/b", b"b2").commit();
        log.op(None).create("/home/user/c", b"c").commit();
        let outcome = undo_op(&log, 1, OnConflict::IncludeLater).unwrap();
        assert_eq!(outcome.sources, [OpId(3), OpId(2), OpId(1)]);
        assert_eq!(log.get("/home/user/a"), file(b"0"));
        assert_eq!(log.get("/home/user/b"), None);
        assert_eq!(log.get("/home/user/c"), file(b"c"));
    }

    /// Checks that on conflict include later with expiring later entry changes nothing.
    #[test]
    fn on_conflict_include_later_with_expiring_later_entry_changes_nothing() {
        let log = TestLog::new();
        log.put("/home/user/a", b"0");
        log.op(None).write("/home/user/a", b"1").commit();
        log.op(None).write("/home/user/a", b"2").commit();
        log.set_state(OpId(2), EntryState::Expiring);
        let snapshot = log.snapshot();
        let error = undo_op(&log, 1, OnConflict::IncludeLater).unwrap_err();
        assert_eq!(error.code, ErrorCode::LogExpired);
        assert_eq!(error.details["expired"], serde_json::json!([2]));
        assert_eq!(log.snapshot(), snapshot);
    }

    /// Checks that on conflict abort reports only the abort.
    #[test]
    fn on_conflict_abort_reports_only_the_abort() {
        let log = TestLog::new();
        log.op(None).create("/home/user/a", b"x").commit();
        log.op(None).create("/home/user/b", b"x").commit();
        log.put("/home/user/a", b"y");
        let error = undo_op(&log, 1, OnConflict::Abort).unwrap_err();
        assert_eq!(error.code, ErrorCode::LogConflict);
        assert_eq!(error.problem.as_deref(), Some("aborted"));
        assert!(!error.details.contains_key("conflicts"));
        undo_op(&log, 2, OnConflict::Abort).unwrap();
        assert_eq!(log.get("/home/user/b"), None);
    }

    /// Checks that undo partial entry follows on conflict.
    #[test]
    fn undo_partial_entry_follows_on_conflict() {
        let setup = || {
            let log = TestLog::new();
            log
                .op(None)
                .create("/home/user/a", b"a")
                .create("/home/user/b", b"b")
                .commit();
            log.release_item(OpId(1), 1);
            log
        };
        for mode in [
            OnConflict::Report,
            OnConflict::Abort,
            OnConflict::IncludeLater,
        ] {
            let log = setup();
            let snapshot = log.snapshot();
            let error = undo_op(&log, 1, mode).unwrap_err();
            assert_eq!(error.code, ErrorCode::LogPartial);
            assert_eq!(
                error.details["unavailable"].as_array().map(Vec::len),
                Some(1)
            );
            assert_eq!(log.snapshot(), snapshot);
        }
        for mode in [OnConflict::Partial, OnConflict::Force] {
            let log = setup();
            let outcome = undo_op(&log, 1, mode).unwrap();
            assert_eq!(outcome.unavailable, [fs_path("/home/user/b")]);
            assert_eq!(log.get("/home/user/a"), None);
            assert_eq!(log.get("/home/user/b"), file(b"b"));
            assert_eq!(log.entry(OpId(1)).state, EntryState::Undone);
        }
    }

    /// Checks that undo to undoes the range newest first in one entry.
    #[test]
    fn undo_to_undoes_the_range_newest_first_in_one_entry() {
        let log = TestLog::new();
        for name in ["a", "b", "c"] {
            log
                .op(None)
                .create(&format!("/home/user/{name}"), b"x")
                .commit();
        }
        let outcome = undo(
            &log,
            &request(
                UndoSelector::To {
                    after: OpId(1),
                    all_sessions: false,
                },
                OnConflict::Report,
                None,
            ),
        )
        .unwrap();
        assert_eq!(outcome.sources, [OpId(3), OpId(2)]);
        let entry = log.entry(outcome.entry);
        assert_eq!(entry.undo_of, [OpId(3), OpId(2)]);
        assert_eq!(entry.scope, Some(UndoScope::To));
        assert_eq!(log.get("/home/user/a"), file(b"x"));
        assert_eq!(
            (log.get("/home/user/b"), log.get("/home/user/c")),
            (None, None)
        );
        assert_eq!(log.entry(OpId(2)).state, EntryState::Undone);
    }

    /// Checks that undo to with conflict in the middle changes nothing.
    #[test]
    fn undo_to_with_conflict_in_the_middle_changes_nothing() {
        let log = TestLog::new();
        for name in ["a", "b", "c"] {
            log
                .op(None)
                .create(&format!("/home/user/{name}"), b"x")
                .commit();
        }
        log.put("/home/user/b", b"edited");
        let snapshot = log.snapshot();
        let to = request(
            UndoSelector::To {
                after: OpId(1),
                all_sessions: false,
            },
            OnConflict::Report,
            None,
        );
        assert_eq!(code(undo(&log, &to)), ErrorCode::LogConflict);
        assert_eq!(log.snapshot(), snapshot);
        let forced = request(
            UndoSelector::To {
                after: OpId(1),
                all_sessions: false,
            },
            OnConflict::IncludeLater,
            None,
        );
        assert_eq!(code(undo(&log, &forced)), ErrorCode::LogConflict);
    }

    /// Checks that undo to skips other sessions unless all sessions.
    #[test]
    fn undo_to_skips_other_sessions_unless_all_sessions() {
        let setup = || {
            let log = TestLog::new();
            log.op(Some("a")).create("/home/user/a", b"a").commit();
            log.op(Some("b")).create("/home/user/b", b"b").commit();
            log.op(Some("a")).create("/home/user/c", b"c").commit();
            log
        };
        let log = setup();
        let own = request(
            UndoSelector::To {
                after: OpId(1),
                all_sessions: false,
            },
            OnConflict::Report,
            Some("a"),
        );
        let outcome = undo(&log, &own).unwrap();
        assert_eq!(
            outcome.skipped.iter().map(|s| s.op).collect::<Vec<_>>(),
            [OpId(2)]
        );
        assert_eq!(log.get("/home/user/b"), file(b"b"));
        assert_eq!(log.get("/home/user/c"), None);
        let log = setup();
        let all = request(
            UndoSelector::To {
                after: OpId(1),
                all_sessions: true,
            },
            OnConflict::Report,
            Some("a"),
        );
        let outcome = undo(&log, &all).unwrap();
        assert!(outcome.skipped.is_empty());
        assert_eq!(log.get("/home/user/b"), None);
    }

    /// Checks that undo to with expired entry in the range reports expired.
    #[test]
    fn undo_to_with_expired_entry_in_the_range_reports_expired() {
        let log = TestLog::new();
        for name in ["a", "b", "c"] {
            log
                .op(None)
                .create(&format!("/home/user/{name}"), b"x")
                .commit();
        }
        log.expire(OpId(2));
        let snapshot = log.snapshot();
        let error = undo(
            &log,
            &request(
                UndoSelector::To {
                    after: OpId(1),
                    all_sessions: false,
                },
                OnConflict::Force,
                None,
            ),
        )
        .unwrap_err();
        assert_eq!(error.code, ErrorCode::LogExpired);
        assert_eq!(error.details["expired"], serde_json::json!([2]));
        assert_eq!(log.snapshot(), snapshot);
    }

    /// Checks that undo to skips undo pairs and undoes redo inside the range.
    #[test]
    fn undo_to_skips_undo_pairs_and_undoes_redo_inside_the_range() {
        let log = TestLog::new();
        log.op(None).create("/home/user/a", b"a").commit();
        log.op(None).create("/home/user/b", b"b").commit();
        undo_op(&log, 2, OnConflict::Report).unwrap();
        let to = request(
            UndoSelector::To {
                after: OpId(1),
                all_sessions: false,
            },
            OnConflict::Report,
            None,
        );
        assert_eq!(code(undo(&log, &to)), ErrorCode::LogNoop);
        redo_entry(&log, Some(3), None).unwrap();
        assert_eq!(log.get("/home/user/b"), file(b"b"));
        let outcome = undo(&log, &to).unwrap();
        assert_eq!(outcome.sources, [OpId(4)]);
        assert_eq!(log.get("/home/user/b"), None);
        assert_eq!(log.get("/home/user/a"), file(b"a"));
    }

    /// Builds a test log in which `/home/user/a` and `/home/user/c` are created and then `a` is rewritten.
    fn file_history() -> TestLog {
        let log = TestLog::new();
        log
            .op(None)
            .create("/home/user/a", b"1")
            .create("/home/user/c", b"c")
            .commit();
        log.op(None).write("/home/user/a", b"2").commit();
        log
            .op(None)
            .write("/home/user/a", b"3")
            .create("/home/user/d", b"d")
            .commit();
        log
    }

    /// Checks that undo file restores state before oldest entry and leaves other targets.
    #[test]
    fn undo_file_restores_state_before_oldest_entry_and_leaves_other_targets() {
        let log = file_history();
        let outcome = undo(
            &log,
            &request(
                UndoSelector::File {
                    path: abs("/home/user/a"),
                    since: None,
                },
                OnConflict::Report,
                None,
            ),
        )
        .unwrap();
        assert_eq!(outcome.scope, UndoScope::File);
        assert_eq!(outcome.sources, [OpId(3), OpId(2), OpId(1)]);
        assert_eq!(log.get("/home/user/a"), None);
        assert_eq!(log.get("/home/user/c"), file(b"c"));
        assert_eq!(log.get("/home/user/d"), file(b"d"));
        assert_eq!(log.entry(OpId(1)).state, EntryState::Partial);
        assert_eq!(log.entry(OpId(2)).state, EntryState::Undone);
        assert_eq!(log.entry(OpId(3)).state, EntryState::Partial);
        assert_eq!(
            log.entry(OpId(1)).items[0].undone_by,
            Some(outcome.entry)
        );
    }

    /// Checks that undo file since operation or instant.
    #[test]
    fn undo_file_since_operation_or_instant() {
        let log = file_history();
        let since_op = request(
            UndoSelector::File {
                path: abs("/home/user/a"),
                since: Some(Since::Op(OpId(1))),
            },
            OnConflict::Report,
            None,
        );
        assert_eq!(
            undo(&log, &since_op).unwrap().sources,
            [OpId(3), OpId(2)]
        );
        assert_eq!(log.get("/home/user/a"), file(b"1"));
        let log = file_history();
        let instant = log.entry(OpId(3)).time;
        let since_time = request(
            UndoSelector::File {
                path: abs("/home/user/a"),
                since: Some(Since::Time(instant)),
            },
            OnConflict::Report,
            None,
        );
        assert_eq!(undo(&log, &since_time).unwrap().sources, [OpId(3)]);
        assert_eq!(log.get("/home/user/a"), file(b"2"));
        log.expire(OpId(1));
        let expired = request(
            UndoSelector::File {
                path: abs("/home/user/a"),
                since: Some(Since::Op(OpId(0))),
            },
            OnConflict::Report,
            None,
        );
        assert_eq!(code(undo(&log, &expired)), ErrorCode::LogExpired);
        let untouched = request(
            UndoSelector::File {
                path: abs("/home/user/none"),
                since: None,
            },
            OnConflict::Report,
            None,
        );
        assert_eq!(code(undo(&log, &untouched)), ErrorCode::LogNoop);
    }

    /// Checks that undo paths undoes selected items until the entry is undone.
    #[test]
    fn undo_paths_undoes_selected_items_until_the_entry_is_undone() {
        let log = TestLog::new();
        log
            .op(None)
            .create("/home/user/a", b"a")
            .create("/home/user/b", b"b")
            .create("/home/user/c", b"c")
            .commit();
        let first = undo(
            &log,
            &request(
                UndoSelector::Paths {
                    op: OpId(1),
                    paths: vec![fs_path("/home/user/a")],
                },
                OnConflict::Report,
                None,
            ),
        )
        .unwrap();
        assert_eq!(first.scope, UndoScope::Paths);
        assert_eq!(log.get("/home/user/a"), None);
        assert_eq!(log.get("/home/user/b"), file(b"b"));
        assert_eq!(log.entry(OpId(1)).state, EntryState::Partial);
        assert_eq!(log.entry(OpId(1)).items[0].undone_by, Some(first.entry));
        let again = request(
            UndoSelector::Paths {
                op: OpId(1),
                paths: vec![fs_path("/home/user/a")],
            },
            OnConflict::Report,
            None,
        );
        assert_eq!(code(undo(&log, &again)), ErrorCode::LogNoop);
        let rest = vec![fs_path("/home/user/b"), fs_path("/home/user/c")];
        undo(
            &log,
            &request(
                UndoSelector::Paths {
                    op: OpId(1),
                    paths: rest,
                },
                OnConflict::Report,
                None,
            ),
        )
        .unwrap();
        assert_eq!(log.entry(OpId(1)).state, EntryState::Undone);
        let whole = undo_op(&log, 1, OnConflict::Report).unwrap_err();
        assert_eq!(whole.code, ErrorCode::LogNoop);
    }

    /// Checks that undo paths checks only selected items.
    #[test]
    fn undo_paths_checks_only_selected_items() {
        let log = TestLog::new();
        log
            .op(None)
            .create("/home/user/a", b"a")
            .create("/home/user/b", b"b")
            .commit();
        log.put("/home/user/b", b"edited");
        undo(
            &log,
            &request(
                UndoSelector::Paths {
                    op: OpId(1),
                    paths: vec![fs_path("/home/user/a")],
                },
                OnConflict::Report,
                None,
            ),
        )
        .unwrap();
        let unknown = request(
            UndoSelector::Paths {
                op: OpId(1),
                paths: vec![fs_path("/home/user/z")],
            },
            OnConflict::Report,
            None,
        );
        let error = undo(&log, &unknown).unwrap_err();
        assert_eq!(error.code, ErrorCode::LogNoop);
        assert_eq!(error.problem.as_deref(), Some("path_not_in_operation"));
        assert_eq!(error.sample, [nurt_testkit::paths::abs("/home/user/z")]);
    }

    /// Checks that undo entry manifest records sources scope and step.
    #[test]
    fn undo_entry_manifest_records_sources_scope_and_step() {
        let log = TestLog::new();
        log
            .op(None)
            .create("/home/user/a", b"a")
            .create("/home/user/b", b"b")
            .commit();
        let seq = log.seq();
        let outcome = undo_op(&log, 1, OnConflict::Report).unwrap();
        assert_eq!(log.seq(), seq + 1);
        assert_eq!(log.last_plan_counts_as_step(), Some(true));
        let entry = log.entry(outcome.entry);
        assert_eq!(entry.kind, OpKind::undo());
        assert_eq!(entry.undo_of, [OpId(1)]);
        assert_eq!(entry.scope, Some(UndoScope::Op));
        let sources: Vec<_> = entry.items.iter().map(|item| item.source).collect();
        assert_eq!(
            sources,
            [
                Some(ItemSource {
                    op: OpId(1),
                    index: TargetIndex(1)
                }),
                Some(ItemSource {
                    op: OpId(1),
                    index: TargetIndex(0)
                }),
            ]
        );
        assert_eq!(outcome.restored.len(), 2);
    }

    /// Checks that redo selects latest undo of the session.
    #[test]
    fn redo_selects_latest_undo_of_the_session() {
        let log = TestLog::new();
        log.op(Some("a")).create("/home/user/a", b"a").commit();
        log.op(Some("b")).create("/home/user/b", b"b").commit();
        undo(
            &log,
            &request(UndoSelector::Last, OnConflict::Report, Some("a")),
        )
        .unwrap();
        undo(
            &log,
            &request(UndoSelector::Last, OnConflict::Report, Some("b")),
        )
        .unwrap();
        let outcome = redo_entry(&log, None, Some("a")).unwrap();
        assert_eq!(outcome.sources, [OpId(3)]);
        assert_eq!(log.entry(outcome.entry).redo_of, Some(OpId(3)));
        assert_eq!(log.get("/home/user/a"), file(b"a"));
        assert_eq!(log.get("/home/user/b"), None);
        assert_eq!(
            code(redo_entry(&log, None, Some("c"))),
            ErrorCode::LogNoop
        );
    }

    /// Checks that redo of file scope restores only its items.
    #[test]
    fn redo_of_file_scope_restores_only_its_items() {
        let log = TestLog::new();
        log
            .op(None)
            .create("/home/user/a", b"a")
            .create("/home/user/c", b"c")
            .commit();
        let undone = undo(
            &log,
            &request(
                UndoSelector::File {
                    path: abs("/home/user/a"),
                    since: None,
                },
                OnConflict::Report,
                None,
            ),
        )
        .unwrap();
        log.remove("/home/user/c");
        redo_entry(&log, Some(undone.entry.0), None).unwrap();
        assert_eq!(log.get("/home/user/a"), file(b"a"));
        assert_eq!(log.get("/home/user/c"), None);
        assert_eq!(log.entry(undone.entry).state, EntryState::Undone);
    }

    /// Checks that redo is invalidated by a later operation and requires an undo entry.
    #[test]
    fn redo_is_invalidated_by_a_later_operation_and_requires_an_undo_entry() {
        let log = TestLog::new();
        log.op(None).create("/home/user/a", b"a").commit();
        undo_op(&log, 1, OnConflict::Report).unwrap();
        log.op(None).create("/home/user/a", b"new").commit();
        let snapshot = log.snapshot();
        let error = redo_entry(&log, Some(2), None).unwrap_err();
        assert_eq!(error.code, ErrorCode::LogConflict);
        assert_eq!(log.snapshot(), snapshot);
        let not_undo = redo_entry(&log, Some(3), None).unwrap_err();
        assert_eq!(not_undo.problem.as_deref(), Some("not_an_undo"));
    }

    /// Checks that undo crash at each point leaves the state before the undo.
    #[test]
    fn undo_crash_at_each_point_leaves_the_state_before_the_undo() {
        let points = [
            (FailPoint::UndoChecked, None),
            (FailPoint::UndoRestored, Some(0)),
            (FailPoint::UndoRestored, Some(1)),
        ];
        for (point, n) in points {
            let log =
                TestLog::with_failpoints(Box::new(FailOnce::new(point, n, FailAction::Crash)));
            log.put("/home/user/a", b"0");
            log
                .op(None)
                .write("/home/user/a", b"1")
                .create("/home/user/b", b"b")
                .commit();
            let world = log.world();
            assert_eq!(
                code(undo_op(&log, 1, OnConflict::Report)),
                ErrorCode::Io
            );
            assert_eq!(log.world(), world, "{point:?} {n:?}");
            assert_eq!(log.entry(OpId(1)).state, EntryState::Committed);
            undo_op(&log, 1, OnConflict::Report).unwrap();
            assert_eq!(log.get("/home/user/a"), file(b"0"));
        }
    }

    /// Checks that undo fault rolls back and reports the error.
    #[test]
    fn undo_fault_rolls_back_and_reports_the_error() {
        let fault = FailAction::Error(nurt_contracts::fs::FsErrorKind::PermissionDenied);
        let log = TestLog::with_failpoints(Box::new(FailOnce::new(
            FailPoint::UndoRestored,
            Some(0),
            fault,
        )));
        log
            .op(None)
            .create("/home/user/a", b"a")
            .create("/home/user/b", b"b")
            .commit();
        let world = log.world();
        assert_eq!(
            code(undo_op(&log, 1, OnConflict::Report)),
            ErrorCode::Permission
        );
        assert_eq!(log.world(), world);
        log.fail_restore_at(1);
        log.fail_rollback();
        assert_eq!(
            code(undo_op(&log, 1, OnConflict::Report)),
            ErrorCode::RollbackFailed
        );
    }

    /// Records one bulk operation of `count` targets and checks that undo
    /// restores the world byte for byte; returns the durations of the
    /// operation and of the undo.
    fn bulk(count: usize, kind: &str) -> (Duration, Duration) {
        let log = TestLog::new();
        for n in 0..count {
            log.put(&format!("/home/user/f{n}"), format!("{n}").as_bytes());
        }
        let before = log.world();
        let started = Instant::now();
        let mut builder = log.op(None);
        for n in 0..count {
            let path = format!("/home/user/f{n}");
            builder = match kind {
                "remove" => builder.delete(&path),
                "move" => builder.rename(&path, &format!("/home/user/g{n}")),
                "replace" => builder.write(&path, b"replaced"),
                _ => builder.create(&format!("/home/user/x/e{n}"), b"extracted"),
            };
        }
        let op = builder.commit();
        let operation = started.elapsed();
        let started = Instant::now();
        undo_op(&log, op.0, OnConflict::Report).unwrap();
        let restore = started.elapsed();
        assert_eq!(log.world(), before, "{kind}");
        (operation, restore)
    }

    #[test]
    fn undo_mass_operations_restore_every_target() {
        for kind in ["remove", "move", "replace", "extract"] {
            let (_, restore) = bulk(BULK, kind);
            assert!(
                restore < std::time::Duration::from_secs(120),
                "{kind}: the restore took {restore:?}"
            );
        }
    }

    #[test]
    #[ignore = "full-scale run"]
    fn undo_mass_full_scale_within_six_times_the_operation() {
        for kind in ["remove", "move", "replace", "extract"] {
            let (operation, restore) = bulk(FULL_SCALE, kind);
            assert!(
                restore <= operation * 6,
                "{kind}: {restore:?} > 6 x {operation:?}"
            );
        }
    }

    /// Checks that undo multi volume entry restores every part.
    #[test]
    fn undo_multi_volume_entry_restores_every_part() {
        let log = TestLog::new();
        log
            .op(None)
            .create("/home/user/a", b"a")
            .create("/media/disk/b", b"b")
            .on_volumes(&[1, 2])
            .commit();
        let outcome = undo_op(&log, 1, OnConflict::Report).unwrap();
        assert_eq!(outcome.restored.len(), 2);
        assert_eq!(
            (log.get("/home/user/a"), log.get("/media/disk/b")),
            (None, None)
        );
    }

    /// Checks that history no expiry fields.
    #[test]
    fn history_no_expiry_fields() {
        let log = TestLog::new();
        log.op(None).create("/home/user/a", b"a").commit();
        log.op(None).create("/home/user/b", b"b").commit();
        let pinned = pin::pin_with(
            &log,
            &PinRequest {
                ids: vec![OpId(1)],
                release: false,
                until: None,
            },
        )
        .unwrap();
        let outcome = undo_op(&log, 2, OnConflict::Report).unwrap();
        let records = history::history_with(&log, &HistoryQuery::default()).unwrap();
        let details = history::details_with(&log, OpId(1)).unwrap();
        let texts = [
            serde_json::to_string(&records).unwrap(),
            serde_json::to_string(&details).unwrap(),
            serde_json::to_string(&outcome).unwrap(),
            serde_json::to_string(&pinned).unwrap(),
        ];
        for text in texts {
            for forbidden in [
                "deadline",
                "after_seconds",
                "after_ops",
                "expires",
                "until",
                "remaining",
            ] {
                assert!(!text.contains(forbidden), "{forbidden} in {text}");
            }
        }
    }

    /// Checks that rollback committed restores and marks the source.
    #[test]
    fn rollback_committed_restores_and_marks_the_source() {
        let log = TestLog::new();
        log.put("/home/user/a", b"0");
        log.op(None).write("/home/user/a", b"1").commit();
        let outcome = rollback_committed(&log, OpId(1), RollbackReason::VerifyFailed).unwrap();
        assert_eq!(outcome.sources, [OpId(1)]);
        assert_eq!(log.get("/home/user/a"), file(b"0"));
        assert_eq!(log.entry(OpId(1)).state, EntryState::Undone);
        assert_eq!(log.entry(outcome.entry).undo_of, [OpId(1)]);
        let last = request(UndoSelector::Last, OnConflict::Report, None);
        assert_eq!(code(undo(&log, &last)), ErrorCode::LogNoop);
        assert_eq!(
            code(rollback_committed(
                &log,
                OpId(1),
                RollbackReason::ValidateFailed
            )),
            ErrorCode::LogNoop
        );
        assert_eq!(
            code(rollback_committed(
                &log,
                OpId(9),
                RollbackReason::Cancelled
            )),
            ErrorCode::LogNoop
        );
    }

    /// Checks that rollback committed reports items not restored.
    #[test]
    fn rollback_committed_reports_items_not_restored() {
        let log = TestLog::new();
        log.op(None).create("/home/user/a", b"a").commit();
        log.fail_restore_at(0);
        let error =
            rollback_committed(&log, OpId(1), RollbackReason::TargetFailed).unwrap_err();
        assert_eq!(error.code, ErrorCode::RollbackFailed);
        assert_eq!(error.details["failed"].as_array().map(Vec::len), Some(1));
        log.op(None).external_only().commit();
        assert_eq!(
            code(rollback_committed(
                &log,
                OpId(2),
                RollbackReason::VerifyFailed
            )),
            ErrorCode::LogNoop
        );
    }

    /// Checks that concurrent undo of one entry restores once.
    #[test]
    fn concurrent_undo_of_one_entry_restores_once() {
        let log = TestLog::new();
        log
            .op(None)
            .create("/home/user/a", b"a")
            .create("/home/user/b", b"b")
            .commit();
        let results: Vec<Result<UndoOutcome>> = std::thread::scope(|scope| {
            let first = scope.spawn(|| undo_op(&log, 1, OnConflict::Report));
            let second = scope.spawn(|| undo_op(&log, 1, OnConflict::Report));
            vec![first.join().unwrap(), second.join().unwrap()]
        });
        let succeeded = results.iter().filter(|result| result.is_ok()).count();
        assert_eq!(succeeded, 1);
        for result in results.iter().filter_map(|result| result.as_ref().err()) {
            assert!(
                matches!(
                    result.code,
                    ErrorCode::LogNoop | ErrorCode::Stale | ErrorCode::LogConflict
                ),
                "{result:?}"
            );
        }
        assert_eq!(
            (log.get("/home/user/a"), log.get("/home/user/b")),
            (None, None)
        );
        assert_eq!(log.entry(OpId(1)).state, EntryState::Undone);
    }

    fn manifest(op: u64, targets: Vec<TargetRecord>) -> Manifest {
        let time = WallTime::from_unix_nanos(5);
        Manifest {
            v: FORMAT_VERSION,
            op: OpId(op),
            uuid: uuid::Uuid::nil(),
            time,
            time_basis: ClockStamp {
                wall: time,
                boot: BootId("boot".to_owned()),
                since_boot_with_suspend: Duration::ZERO,
                since_boot_active: Duration::ZERO,
            },
            kind: OpKind::undo(),
            session: None,
            account: None,
            ast_hash: hash_of(b"program"),
            ast: serde_json::Value::Null,
            corrections: Vec::new(),
            bulk: false,
            counts_as_step: true,
            targets,
            parts: vec![
                PartRef {
                    vol: volume(1),
                    dir: abs("/home/user/nurt.trash"),
                },
                PartRef {
                    vol: volume(2),
                    dir: abs("/media/disk/nurt.trash"),
                },
            ],
            bytes_held: 0,
            irreversible: Vec::new(),
            notable: Vec::new(),
            exempt: Vec::new(),
            expires: None,
            undo_of: vec![OpId(3)],
            redo_of: None,
            scope: Some(UndoScope::Paths),
            items: Vec::new(),
            integrity: Integrity::default(),
        }
    }

    fn record(index: u32, path: &str) -> TargetRecord {
        TargetRecord {
            index: TargetIndex(index),
            path: fs_path(path),
            action: TargetAction::Modify,
            role: TargetRole::Whole,
            before: BeforeRecord {
                exists: true,
                kind: Some(FileKind::File),
                size: Some(1),
                mode: Some(0o644),
                uid: None,
                gid: None,
                modified_ns: None,
                hash: Some(hash_of(b"x")),
                links: Some(1),
                file_id: None,
                store: PreserveMode::Exchange,
                blob: None,
                meta: None,
                inline: None,
            },
            replaced: None,
            after: Some(AfterRecord {
                exists: true,
                kind: Some(FileKind::File),
                size: Some(4),
                mode: Some(0o644),
                hash: Some(hash_of(b"yyyy")),
                modified_ns: None,
                content: None,
            }),
            in_place: false,
            bytes_held: 1,
            irreversible: None,
            notable: Vec::new(),
        }
    }

    /// Checks that entry from parts joins manifests states and item states.
    #[test]
    fn entry_from_parts_joins_manifests_states_and_item_states() {
        let mut first = manifest(7, vec![record(0, "/home/user/a")]);
        first.items = vec![
            ItemRef {
                op: OpId(3),
                index: TargetIndex(4),
                path: fs_path("/home/user/a"),
            },
            ItemRef {
                op: OpId(3),
                index: TargetIndex(5),
                path: fs_path("/media/disk/b"),
            },
        ];
        first.integrity.manifest_sha256 = Some(hash_of(b"manifest"));
        let mut second = first.clone();
        second.targets = vec![record(1, "/media/disk/b")];
        let released = Items {
            items: vec![ItemState {
                index: TargetIndex(1),
                released: true,
                undone_by: None,
            }],
        };
        let parts = vec![
            (
                first,
                StateRecord::new(EntryState::Committed),
                Items { items: Vec::new() },
            ),
            (second, StateRecord::new(EntryState::Partial), released),
        ];
        let entry = LogEntry::from_parts(&parts).unwrap();
        assert_eq!(entry.state, EntryState::Partial);
        assert_eq!(entry.files, 2);
        assert_eq!(entry.bytes, 8);
        assert_eq!(entry.volumes, [volume(1), volume(2)]);
        assert_eq!(entry.manifest_hash, hash_of(b"manifest"));
        assert_eq!(
            entry.items[1].source,
            Some(ItemSource {
                op: OpId(3),
                index: TargetIndex(5)
            })
        );
        assert!(entry.items[1].released && !entry.items[0].released);
        assert!(LogEntry::from_parts(&[]).is_none());
    }

    /// Checks that view finds items of parts stored out of index order.
    #[test]
    fn view_finds_items_of_parts_stored_out_of_index_order() {
        let first = manifest(7, vec![record(1, "/home/user/b")]);
        let mut second = first.clone();
        second.targets = vec![record(0, "/home/user/a")];
        let committed = || StateRecord::new(EntryState::Committed);
        let parts = vec![
            (first, committed(), Items { items: Vec::new() }),
            (second, committed(), Items { items: Vec::new() }),
        ];
        let entry = LogEntry::from_parts(&parts).unwrap();
        let view = super::View::from_entries(vec![entry.clone()]);
        let path_of = |index: u32| {
            view.item(&entry, TargetIndex(index))
                .map(|item| item.target.path.clone())
        };
        assert_eq!(path_of(0), Some(fs_path("/home/user/a")));
        assert_eq!(path_of(1), Some(fs_path("/home/user/b")));
        assert_eq!(path_of(2), None);
    }

    /// Checks that apply source updates completes an interrupted update idempotently.
    #[test]
    fn apply_source_updates_completes_an_interrupted_update_idempotently() {
        let log = TestLog::new();
        log
            .op(None)
            .create("/home/user/a", b"a")
            .create("/home/user/b", b"b")
            .commit();
        let mut undo_entry = manifest(7, vec![record(0, "/home/user/a")]);
        undo_entry.items = vec![ItemRef {
            op: OpId(1),
            index: TargetIndex(0),
            path: fs_path("/home/user/a"),
        }];
        apply_source_updates(&log, &undo_entry).unwrap();
        let once = log.entry(OpId(1));
        apply_source_updates(&log, &undo_entry).unwrap();
        assert_eq!(log.entry(OpId(1)), once);
        assert_eq!(once.state, EntryState::Partial);
        assert_eq!(once.items[0].undone_by, Some(OpId(7)));
        assert_eq!(once.items[1].undone_by, None);
        undo_entry.items.push(ItemRef {
            op: OpId(1),
            index: TargetIndex(1),
            path: fs_path("/home/user/b"),
        });
        undo_entry.scope = None;
        apply_source_updates(&log, &undo_entry).unwrap();
        assert_eq!(log.entry(OpId(1)).state, EntryState::Undone);
    }

    /// Checks that net applied ends a chain of sources that loops.
    #[test]
    fn net_applied_ends_a_chain_of_sources_that_loops() {
        let log = TestLog::new();
        let op = log.op(None).create("/home/user/a", b"a").commit();
        let mut entry = log.entry(op);
        entry.items[0].source = Some(ItemSource {
            op,
            index: TargetIndex(0),
        });
        let view = super::View::from_entries(vec![entry.clone()]);
        assert!(!super::net_applied(
            &view,
            &entry.items[0],
            super::Bound::All
        ));
    }

    /// Checks that net applied counts the sources inside the range.
    #[test]
    fn net_applied_counts_the_sources_inside_the_range() {
        let log = TestLog::new();
        log.op(None).create("/home/user/a", b"a").commit();
        undo_op(&log, 1, OnConflict::Report).unwrap();
        redo_entry(&log, Some(2), None).unwrap();
        let entries: Vec<LogEntry> = (1..=3).map(|op| log.entry(OpId(op))).collect();
        let view = super::View::from_entries(entries.clone());
        let item = |op: usize| &entries[op - 1].items[0];
        assert!(super::net_applied(&view, item(1), super::Bound::All));
        assert!(!super::net_applied(&view, item(2), super::Bound::All));
        assert!(super::net_applied(&view, item(3), super::Bound::All));
        let after_first = super::Bound::After(OpId(1));
        assert!(super::net_applied(&view, item(2), after_first));
        assert!(!super::net_applied(&view, item(3), after_first));
    }

    #[test]
    fn quoted_escapes_backslashes_and_quotes_and_keeps_multi_byte_text() {
        assert_eq!(super::quoted("a\"b\\c"), "\"a\\\"b\\\\c\"");
        assert_eq!(super::quoted(""), "\"\"");
        assert_eq!(super::quoted("zażółć/ü"), "\"zażółć/ü\"");
    }

    #[test]
    fn path_list_of_a_selection_names_file_paths_only() {
        assert_eq!(
            super::fs_path_list(&[fs_path("/home/user/a"), fs_path("/home/user/b")]),
            Some(format!(
                "\"{}\", \"{}\"",
                nurt_testkit::paths::abs("/home/user/a"),
                nurt_testkit::paths::abs("/home/user/b")
            ))
        );
        assert_eq!(
            super::fs_path_list(&[fs_path("/home/user/a"), value_path("PATH")]),
            None
        );
        assert_eq!(super::fs_path_list(&[]), Some(String::new()));
    }

    /// Checks that rollback reasons map to the cause of the undone entry.
    #[test]
    fn rollback_reasons_map_to_the_cause_of_the_undone_entry() {
        use nurt_contracts::log::UndoneCause;

        assert_eq!(
            super::cause_of(RollbackReason::VerifyFailed),
            UndoneCause::VerifyFailed
        );
        assert_eq!(
            super::cause_of(RollbackReason::ValidateFailed),
            UndoneCause::ValidateFailed
        );
        assert_eq!(
            super::cause_of(RollbackReason::Cancelled),
            UndoneCause::RolledBack
        );
    }

    /// Checks that undo of a rename reports a recreated source and a changed destination.
    #[test]
    fn undo_of_a_rename_reports_a_recreated_source_and_a_changed_destination() {
        let recreated = TestLog::new();
        recreated.put("/home/user/r", b"r");
        let op = recreated
            .op(None)
            .rename("/home/user/r", "/home/user/s")
            .commit();
        recreated.put("/home/user/r", b"new");
        let error = undo_op(&recreated, op.0, OnConflict::Report).unwrap_err();
        assert_eq!(conflict_kinds(&error), ["created"]);
        assert_eq!(recreated.get("/home/user/r"), file(b"new"));

        let changed = TestLog::new();
        changed.put("/home/user/r", b"r");
        let op = changed
            .op(None)
            .rename("/home/user/r", "/home/user/s")
            .commit();
        changed.put("/home/user/s", b"x");
        let error = undo_op(&changed, op.0, OnConflict::Report).unwrap_err();
        assert_eq!(conflict_kinds(&error), ["modified"]);
        assert_eq!(changed.get("/home/user/s"), file(b"x"));
    }

    /// Checks that on conflict force undoes over a later entry.
    #[test]
    fn on_conflict_force_undoes_over_a_later_entry() {
        let log = TestLog::new();
        log.put("/home/user/a", b"0");
        log.op(None).write("/home/user/a", b"1").commit();
        log.op(None).write("/home/user/a", b"2").commit();
        let outcome = undo_op(&log, 1, OnConflict::Force).unwrap();
        assert_eq!(outcome.forced.len(), 1);
        assert_eq!(log.get("/home/user/a"), file(b"0"));
        assert_eq!(log.entry(OpId(1)).state, EntryState::Undone);
        assert_eq!(log.entry(OpId(2)).state, EntryState::Committed);
    }

    /// Checks that undo to reports a corrupt entry of the range.
    #[test]
    fn undo_to_reports_a_corrupt_entry_of_the_range() {
        let log = TestLog::new();
        for name in ["a", "b", "c"] {
            log
                .op(None)
                .create(&format!("/home/user/{name}"), b"x")
                .commit();
        }
        log.set_state(OpId(2), EntryState::Corrupt);
        let snapshot = log.snapshot();
        let to = request(
            UndoSelector::To {
                after: OpId(1),
                all_sessions: false,
            },
            OnConflict::Report,
            None,
        );
        assert_eq!(code(undo(&log, &to)), ErrorCode::LogCorrupt);
        assert_eq!(log.snapshot(), snapshot);
    }

    /// Checks that undo to without newer entries reports noop.
    #[test]
    fn undo_to_without_newer_entries_reports_noop() {
        let log = TestLog::new();
        log.op(None).create("/home/user/a", b"a").commit();
        let to = request(
            UndoSelector::To {
                after: OpId(1),
                all_sessions: false,
            },
            OnConflict::Report,
            None,
        );
        assert_eq!(code(undo(&log, &to)), ErrorCode::LogNoop);
        assert_eq!(log.get("/home/user/a"), file(b"a"));
    }

    /// Checks that undo file reports a corrupt entry only when it touched the file.
    #[test]
    fn undo_file_reports_a_corrupt_entry_only_when_it_touched_the_file() {
        let select_a = || {
            request(
                UndoSelector::File {
                    path: abs("/home/user/a"),
                    since: None,
                },
                OnConflict::Report,
                None,
            )
        };
        let other = TestLog::new();
        other.op(None).create("/home/user/a", b"a").commit();
        other.op(None).create("/home/user/b", b"b").commit();
        other.set_state(OpId(2), EntryState::Corrupt);
        assert_eq!(undo(&other, &select_a()).unwrap().sources, [OpId(1)]);
        assert_eq!(other.get("/home/user/a"), None);

        let touching = TestLog::new();
        touching.op(None).create("/home/user/a", b"a").commit();
        touching.op(None).create("/home/user/b", b"b").commit();
        touching.set_state(OpId(1), EntryState::Corrupt);
        assert_eq!(
            code(undo(&touching, &select_a())),
            ErrorCode::LogCorrupt
        );
        assert_eq!(touching.get("/home/user/a"), file(b"a"));
    }

    /// Checks that rollback committed rejects an entry that is not committed.
    #[test]
    fn rollback_committed_rejects_an_entry_that_is_not_committed() {
        let log = TestLog::new();
        log.op(None).create("/home/user/a", b"a").commit();
        log.set_state(OpId(1), EntryState::Partial);
        assert_eq!(
            code(rollback_committed(
                &log,
                OpId(1),
                RollbackReason::VerifyFailed
            )),
            ErrorCode::LogNoop
        );
        assert_eq!(log.get("/home/user/a"), file(b"a"));
    }

    /// Checks that paths conflict offers ready programs with quoted paths.
    #[test]
    fn paths_conflict_offers_ready_programs_with_quoted_paths() {
        let log = TestLog::new();
        log
            .op(None)
            .create("/home/user/a", b"a")
            .create("/home/user/b", b"b")
            .commit();
        log.put("/home/user/a", b"y");
        let error = undo(
            &log,
            &request(
                UndoSelector::Paths {
                    op: OpId(1),
                    paths: vec![fs_path("/home/user/a")],
                },
                OnConflict::Report,
                None,
            ),
        )
        .unwrap_err();
        assert_eq!(error.code, ErrorCode::LogConflict);
        assert_eq!(
            error.fix,
            ["include_later", "force"].map(|mode| format!(
                "undo 1 paths: [\"{}\"] on_conflict: {mode}",
                nurt_testkit::paths::abs("/home/user/a")
            ))
        );
    }

    /// Checks that redo of an expired or unknown undo entry is refused.
    #[test]
    fn redo_of_an_expired_or_unknown_undo_entry_is_refused() {
        let log = TestLog::new();
        log.op(None).create("/home/user/a", b"a").commit();
        undo_op(&log, 1, OnConflict::Report).unwrap();
        log.expire(OpId(2));
        assert_eq!(
            code(redo_entry(&log, Some(2), None)),
            ErrorCode::LogExpired
        );
        assert_eq!(
            code(redo_entry(&log, Some(9), None)),
            ErrorCode::LogNoop
        );
        assert_eq!(log.get("/home/user/a"), None);
    }
}

#[cfg(test)]
mod log_ctx_tests {
    use std::collections::HashMap;
    use std::path::{Path, PathBuf};
    use std::sync::{Arc, Mutex, OnceLock};
    use std::time::Duration;

    use nurt_contracts::config::OverwriteStrategy;
    use nurt_contracts::error::ErrorCode;
    use nurt_contracts::fs::{
        AbsPath, ContentHash, DirEntry, ExtendedMeta, FileLock, FileMeta, Follow, Fs, FsFeatures,
        FsResult, FsWrite, Holder, LinkKind, MetaChange, MetaTransferReport, PathKey, ProviderKey,
        ProviderScheme, ProviderValue, ReadHandle, RemoveStats, RenameMode, ScopePurpose,
        SpaceInfo, TxScope, VolumeId, VolumeInfo, WriteHandle,
    };
    use nurt_contracts::log::{
        BeginRequest, EntryState, Expect, ExpiryReason, FileOp, HistoryQuery, Mutation, OnConflict,
        OpId, OpKind, OpState, PinRequest, RedoRequest, RollbackReason, TargetAction, TargetPath,
        TargetSpec, UndoRequest, UndoScope, UndoSelector, UndoneCause, apply_ops,
    };
    use nurt_fs::clock::VirtualClock;
    use nurt_fs::failpoint::NoFailpoints;
    use nurt_fs::mem::{MemFs, VolumeSpec};

    use super::testkit::program;
    use super::{apply_source_updates, redo, rollback_committed, undo};
    use crate::history::{details, history};
    use crate::layout::{TrashLayout, StateLayout};
    use crate::manifest;
    use crate::pin::{PinSet, pin};
    use crate::retention::ctx::CtxStore;
    use crate::retention::tomb::{self, Tombstone};
    use crate::store::test_support::{
        MemProvider, TestAdmission, TestLogs, TestLimits, default_retention,
    };
    use crate::store::{self, LogCtx, TrashLocation, Settings};

    /// Mount point of the single test volume.
    const MOUNT: &str = "/a";
    /// Log directory of the test volume.
    const LOG: &str = "/a/nurt.trash";

    fn abs(text: &str) -> AbsPath {
        AbsPath::for_test(text)
    }

    fn fs_path(text: &str) -> TargetPath {
        TargetPath::Fs(abs(text))
    }

    /// One volume `/a` with its log and the account state in `/a/state`.
    struct World {
        fs: Arc<MemFs>,
        ctx: LogCtx,
        registry: Arc<MemProvider>,
    }

    impl World {
        /// Creates the world: a memory file system with one volume that has the features of a modern POSIX volume, an empty trash directory, and a registry provider.
        fn new() -> Self {
            let features = FsFeatures {
                exchange: true,
                rename_noreplace: true,
                replace_with_backup: false,
                hardlink: true,
                reflink: false,
                xattr: true,
                acl: false,
                alternate_streams: false,
                durable_metadata: true,
                case_sensitive: true,
                decomposes_names: false,
            };
            let fs = Arc::new(
                MemFs::builder()
                    .volume(VolumeSpec::posix(abs(MOUNT)).with_features(features))
                    .build()
                    .unwrap(),
            );
            let log = TrashLayout::new(abs(LOG));
            for dir in log.structure().unwrap() {
                fs.seed_dir(&dir).unwrap();
            }
            fs.seed_dir(&abs("/a/state")).unwrap();
            let dev = fs.volume(&abs(MOUNT)).unwrap().id.dev;
            let locations = HashMap::from([(dev, TrashLocation::Active(abs(LOG)))]);
            let registry = Arc::new(MemProvider::new("registry"));
            let ctx = LogCtx {
                fs: fs.clone(),
                providers: vec![registry.clone()],
                admission: Arc::new(TestAdmission::default()),
                limits: Arc::new(TestLimits(Mutex::new(default_retention()))),
                clock: Arc::new(VirtualClock::new(VirtualClock::DEFAULT_START)),
                logs: Arc::new(TestLogs(Mutex::new(locations))),
                state: StateLayout::new(abs("/a/state")),
                failpoints: Arc::new(NoFailpoints),
                settings: Settings {
                    overwrite: OverwriteStrategy::Exchange,
                    lock_timeout: Duration::from_millis(50),
                    reference_schemes: Vec::new(),
                    review_interval: std::time::Duration::ZERO,
                },
                space: None,
                startup: OnceLock::new(),
                rescue: crate::rescue::Rescue::default(),
            };
            Self { fs, ctx, registry }
        }

        fn read(&self, path: &str) -> Option<Vec<u8>> {
            manifest::read_bytes(&*self.fs, &abs(path)).ok()
        }

        /// Overwrites a file outside the log, as another program would.
        fn overwrite(&self, path: &str, content: &[u8]) {
            let scope = store::scope(OpId(0), ScopePurpose::Operation);
            manifest::write_atomic(&*self.fs, &scope, &abs(MOUNT), &abs(path), content).unwrap();
        }

        /// Runs one recorded operation.
        fn run(&self, ops: Vec<FileOp>) -> OpId {
            let mut tx = crate::tx::begin(&self.ctx, begin("write"));
            apply_ops(tx.as_mut(), ops).unwrap();
            tx.commit().unwrap().op.unwrap()
        }

        /// Reads the state record of the entry `op` from the world file system.
        fn state(&self, op: OpId) -> manifest::StateRecord {
            let entry = TrashLayout::new(abs(LOG)).entry(op).unwrap();
            manifest::read_state(&*self.fs, &entry.state().unwrap()).unwrap()
        }

        /// Reads the manifest of the entry `op` from the world file system.
        fn manifest(&self, op: OpId) -> manifest::Manifest {
            let entry = TrashLayout::new(abs(LOG)).entry(op).unwrap();
            manifest::read_manifest(&*self.fs, &entry.manifest().unwrap()).unwrap()
        }

        fn mode(&self, path: &str) -> u32 {
            self.fs.metadata(&abs(path), Follow::NoFollow).unwrap().mode
        }

        /// The same world with the log store reading through a
        /// [`ReadCounter`].
        fn with_read_counter() -> (Self, Arc<ReadCounter>) {
            let mut world = Self::new();
            let counter = Arc::new(ReadCounter {
                inner: world.fs.clone(),
                reads: Mutex::default(),
            });
            world.ctx.fs = counter.clone();
            (world, counter)
        }
    }

    /// File system that forwards every call to a [`MemFs`] and counts the
    /// files opened for reading, per path.
    struct ReadCounter {
        inner: Arc<MemFs>,
        reads: Mutex<HashMap<AbsPath, usize>>,
    }

    impl ReadCounter {
        fn reads_of(&self, path: &AbsPath) -> usize {
            self.reads
                .lock()
                .unwrap()
                .get(path)
                .copied()
                .unwrap_or_default()
        }

        fn reset(&self) {
            self.reads.lock().unwrap().clear();
        }
    }

    impl Fs for ReadCounter {
        fn metadata(&self, path: &AbsPath, follow: Follow) -> FsResult<FileMeta> {
            self.inner.metadata(path, follow)
        }

        fn extended_metadata(&self, path: &AbsPath, follow: Follow) -> FsResult<ExtendedMeta> {
            self.inner.extended_metadata(path, follow)
        }

        fn open_read(&self, path: &AbsPath) -> FsResult<Box<dyn ReadHandle>> {
            *self.reads.lock().unwrap().entry(path.clone()).or_default() += 1;
            self.inner.open_read(path)
        }

        fn open_stream_read(&self, path: &AbsPath, stream: &str) -> FsResult<Box<dyn ReadHandle>> {
            self.inner.open_stream_read(path, stream)
        }

        fn read_dir<'a>(
            &'a self,
            path: &AbsPath,
        ) -> FsResult<Box<dyn Iterator<Item = FsResult<DirEntry>> + Send + 'a>> {
            self.inner.read_dir(path)
        }

        fn read_link(&self, path: &AbsPath) -> FsResult<PathBuf> {
            self.inner.read_link(path)
        }

        fn real_path(&self, path: &AbsPath) -> FsResult<AbsPath> {
            self.inner.real_path(path)
        }

        fn content_hash(&self, path: &AbsPath) -> FsResult<ContentHash> {
            self.inner.content_hash(path)
        }

        fn volume(&self, path: &AbsPath) -> FsResult<VolumeInfo> {
            self.inner.volume(path)
        }

        fn space(&self, volume: &VolumeId) -> FsResult<SpaceInfo> {
            self.inner.space(volume)
        }

        fn path_key(&self, path: &AbsPath) -> FsResult<PathKey> {
            self.inner.path_key(path)
        }

        fn holders(&self, path: &AbsPath) -> FsResult<Vec<Holder>> {
            self.inner.holders(path)
        }

        fn can_write_dir(&self, dir: &AbsPath) -> FsResult<bool> {
            self.inner.can_write_dir(dir)
        }
    }

    impl FsWrite for ReadCounter {
        fn create_temp_in(
            &self,
            scope: &TxScope,
            dir: &AbsPath,
            name_hint: &str,
        ) -> FsResult<Box<dyn WriteHandle>> {
            self.inner.create_temp_in(scope, dir, name_hint)
        }

        fn create_new(&self, scope: &TxScope, path: &AbsPath) -> FsResult<Box<dyn WriteHandle>> {
            self.inner.create_new(scope, path)
        }

        fn open_in_place(&self, scope: &TxScope, path: &AbsPath) -> FsResult<Box<dyn WriteHandle>> {
            self.inner.open_in_place(scope, path)
        }

        fn open_stream_write(
            &self,
            scope: &TxScope,
            path: &AbsPath,
            stream: &str,
        ) -> FsResult<Box<dyn WriteHandle>> {
            self.inner.open_stream_write(scope, path, stream)
        }

        fn rename(
            &self,
            scope: &TxScope,
            from: &AbsPath,
            to: &AbsPath,
            mode: RenameMode,
        ) -> FsResult<()> {
            self.inner.rename(scope, from, to, mode)
        }

        fn exchange(&self, scope: &TxScope, a: &AbsPath, b: &AbsPath) -> FsResult<()> {
            self.inner.exchange(scope, a, b)
        }

        fn replace_with_backup(
            &self,
            scope: &TxScope,
            target: &AbsPath,
            replacement: &AbsPath,
            backup: &AbsPath,
        ) -> FsResult<()> {
            self.inner
                .replace_with_backup(scope, target, replacement, backup)
        }

        fn hard_link(&self, scope: &TxScope, existing: &AbsPath, new: &AbsPath) -> FsResult<()> {
            self.inner.hard_link(scope, existing, new)
        }

        fn clone_file(&self, scope: &TxScope, src: &AbsPath, dst: &AbsPath) -> FsResult<()> {
            self.inner.clone_file(scope, src, dst)
        }

        fn copy_file(&self, scope: &TxScope, src: &AbsPath, dst: &AbsPath) -> FsResult<u64> {
            self.inner.copy_file(scope, src, dst)
        }

        fn remove_file(&self, scope: &TxScope, path: &AbsPath) -> FsResult<()> {
            self.inner.remove_file(scope, path)
        }

        fn remove_dir(&self, scope: &TxScope, path: &AbsPath) -> FsResult<()> {
            self.inner.remove_dir(scope, path)
        }

        fn remove_tree(
            &self,
            scope: &TxScope,
            path: &AbsPath,
            parallelism: usize,
        ) -> FsResult<RemoveStats> {
            self.inner.remove_tree(scope, path, parallelism)
        }

        fn create_dir(&self, scope: &TxScope, path: &AbsPath, mode: u32) -> FsResult<()> {
            self.inner.create_dir(scope, path, mode)
        }

        fn create_link(
            &self,
            scope: &TxScope,
            target: &Path,
            link: &AbsPath,
            kind: LinkKind,
        ) -> FsResult<()> {
            self.inner.create_link(scope, target, link, kind)
        }

        fn set_meta(&self, scope: &TxScope, path: &AbsPath, change: &MetaChange) -> FsResult<()> {
            self.inner.set_meta(scope, path, change)
        }

        fn restore_meta(
            &self,
            scope: &TxScope,
            path: &AbsPath,
            meta: &ExtendedMeta,
        ) -> FsResult<MetaTransferReport> {
            self.inner.restore_meta(scope, path, meta)
        }

        fn truncate(&self, scope: &TxScope, path: &AbsPath, length: u64) -> FsResult<()> {
            self.inner.truncate(scope, path, length)
        }

        fn sync_dir(&self, scope: &TxScope, dir: &AbsPath) -> FsResult<()> {
            self.inner.sync_dir(scope, dir)
        }

        fn lock_exclusive(&self, path: &AbsPath, timeout: Duration) -> FsResult<Box<dyn FileLock>> {
            self.inner.lock_exclusive(path, timeout)
        }

        fn mark_hidden(&self, scope: &TxScope, path: &AbsPath) -> FsResult<()> {
            self.inner.mark_hidden(scope, path)
        }
    }

    /// Numbers of files removed by the two bulk operations whose undo is
    /// compared.
    const SMALL_BULK: usize = 4;
    const LARGE_BULK: usize = 64;
    /// Upper bound of the reads of the source manifest by one undo.
    const MAX_MANIFEST_READS: usize = 8;

    /// Removes `count` files in one operation, undoes it and returns how many
    /// times the undo opened the manifest of the removed entry.
    fn manifest_reads_of_bulk_undo(count: usize) -> usize {
        let (world, counter) = World::with_read_counter();
        let paths: Vec<AbsPath> = (0..count).map(|n| abs(&format!("/a/f{n}"))).collect();
        for path in &paths {
            world.fs.seed_file(path, b"kept").unwrap();
        }
        let op = world.run(paths.iter().cloned().map(FileOp::remove).collect());
        let source = TrashLayout::new(abs(LOG))
            .entry(op)
            .unwrap()
            .manifest()
            .unwrap();
        counter.reset();
        let outcome = undo(&world.ctx, &select(UndoSelector::Op(op))).unwrap();
        assert_eq!(outcome.restored.len(), count);
        for path in &paths {
            assert_eq!(manifest::read_bytes(&*world.fs, path).unwrap(), b"kept");
        }
        counter.reads_of(&source)
    }

    #[test]
    fn bulk_undo_reads_the_source_manifest_a_constant_number_of_times() {
        let small = manifest_reads_of_bulk_undo(SMALL_BULK);
        let large = manifest_reads_of_bulk_undo(LARGE_BULK);
        assert_eq!(small, large);
        assert!(
            (1..=MAX_MANIFEST_READS).contains(&large),
            "{large} reads of the source manifest"
        );
    }

    /// Creates `link` as a hard link of `existing` in one operation.
    fn link_operation(world: &World, existing: &str, link: &str) -> OpId {
        let mut tx = crate::tx::begin(&world.ctx, begin("link"));
        let spec = TargetSpec {
            path: fs_path(link),
            action: TargetAction::Link,
            expect: Expect::Absent,
            size_hint: None,
        };
        let preserved = tx.preserve(&[spec]).unwrap();
        tx.apply(
            preserved[0].index,
            Mutation::CreateHardLink {
                existing: abs(existing),
            },
        )
        .unwrap();
        tx.commit().unwrap().op.unwrap()
    }

    fn meta(world: &World, path: &str) -> nurt_contracts::fs::FileMeta {
        world.fs.metadata(&abs(path), Follow::NoFollow).unwrap()
    }

    #[test]
    fn undo_of_a_rename_over_a_file_restores_both_names_and_redo_repeats_it() {
        let world = World::new();
        world.fs.seed_file(&abs("/a/src"), b"source").unwrap();
        world.fs.seed_file(&abs("/a/dst"), b"displaced").unwrap();
        let source_meta = meta(&world, "/a/src");
        let op = world.run(vec![FileOp::rename(abs("/a/src"), abs("/a/dst"), true)]);
        assert_eq!(world.read("/a/src"), None);
        assert_eq!(world.read("/a/dst").as_deref(), Some(&b"source"[..]));
        let undone = undo(&world.ctx, &select(UndoSelector::Op(op))).unwrap();
        assert_eq!(world.read("/a/src").as_deref(), Some(&b"source"[..]));
        assert_eq!(world.read("/a/dst").as_deref(), Some(&b"displaced"[..]));
        assert_eq!(meta(&world, "/a/src").mode, source_meta.mode);
        assert_eq!(meta(&world, "/a/src").links, 1);
        assert_eq!(world.state(op).state, EntryState::Undone);
        redo(&world.ctx, &redo_latest()).unwrap();
        assert_eq!(world.read("/a/src"), None);
        assert_eq!(world.read("/a/dst").as_deref(), Some(&b"source"[..]));
        assert_eq!(world.state(undone.entry).state, EntryState::Undone);
        undo(&world.ctx, &select(UndoSelector::Last)).unwrap();
        assert_eq!(world.read("/a/src").as_deref(), Some(&b"source"[..]));
        assert_eq!(world.read("/a/dst").as_deref(), Some(&b"displaced"[..]));
    }

    #[test]
    fn undo_of_an_entry_that_changes_one_file_twice_restores_the_oldest_content_once() {
        let world = World::new();
        world.fs.seed_file(&abs("/a/f"), b"old").unwrap();
        let op = world.run(vec![
            FileOp::write(abs("/a/f"), b"one".to_vec()),
            FileOp::write(abs("/a/f"), b"two".to_vec()),
        ]);
        assert_eq!(world.read("/a/f").as_deref(), Some(&b"two"[..]));
        undo(&world.ctx, &select(UndoSelector::Op(op))).unwrap();
        assert_eq!(world.read("/a/f").as_deref(), Some(&b"old"[..]));
        assert_eq!(world.state(op).state, EntryState::Undone);
        redo(&world.ctx, &redo_latest()).unwrap();
        assert_eq!(world.read("/a/f").as_deref(), Some(&b"two"[..]));
        undo(&world.ctx, &select(UndoSelector::Last)).unwrap();
        assert_eq!(world.read("/a/f").as_deref(), Some(&b"old"[..]));
    }

    #[test]
    fn undo_of_an_entry_that_writes_and_then_removes_a_file_restores_the_oldest_content() {
        let world = World::new();
        world.fs.seed_file(&abs("/a/f"), b"old").unwrap();
        let op = world.run(vec![
            FileOp::write(abs("/a/f"), b"new".to_vec()),
            FileOp::remove(abs("/a/f")),
        ]);
        assert_eq!(world.read("/a/f"), None);
        undo(&world.ctx, &select(UndoSelector::Op(op))).unwrap();
        assert_eq!(world.read("/a/f").as_deref(), Some(&b"old"[..]));
        assert_eq!(world.state(op).state, EntryState::Undone);
    }

    /// Checks that undo of a created directory is refused while another program keeps an entry in it.
    #[test]
    fn undo_of_a_created_directory_is_refused_while_another_program_keeps_an_entry_in_it() {
        let world = World::new();
        let op = world.run(vec![FileOp::create_dir(abs("/a/newdir"), 0o755)]);
        world
            .fs
            .seed_file(&abs("/a/newdir/inner"), b"later")
            .unwrap();
        let error = undo(&world.ctx, &select(UndoSelector::Op(op))).unwrap_err();
        assert_eq!(error.code, ErrorCode::LogConflict);
        assert_eq!(
            world.read("/a/newdir/inner").as_deref(),
            Some(&b"later"[..])
        );
        assert_eq!(world.state(op).state, EntryState::Committed);
        let forced = UndoRequest {
            on_conflict: OnConflict::Force,
            ..select(UndoSelector::Op(op))
        };
        undo(&world.ctx, &forced).unwrap();
        assert_eq!(world.read("/a/newdir/inner"), None);
        redo(&world.ctx, &redo_latest()).unwrap();
        assert_eq!(
            world.read("/a/newdir/inner").as_deref(),
            Some(&b"later"[..])
        );
    }

    #[test]
    fn undo_of_a_created_directory_removes_it_when_it_holds_only_what_the_operation_created() {
        let world = World::new();
        let op = world.run(vec![
            FileOp::create_dir(abs("/a/newdir"), 0o755),
            FileOp::create(abs("/a/newdir/inner"), b"mine".to_vec()),
        ]);
        undo(&world.ctx, &select(UndoSelector::Op(op))).unwrap();
        assert_eq!(world.read("/a/newdir/inner"), None);
        assert_eq!(world.state(op).state, EntryState::Undone);
    }

    #[test]
    fn undo_of_an_entry_that_appends_twice_truncates_to_the_oldest_length() {
        let world = World::new();
        world.fs.seed_file(&abs("/a/f"), b"old\n").unwrap();
        let op = world.run(vec![
            FileOp::append(abs("/a/f"), b"one\n".to_vec()),
            FileOp::append(abs("/a/f"), b"two\n".to_vec()),
        ]);
        assert_eq!(world.read("/a/f").as_deref(), Some(&b"old\none\ntwo\n"[..]));
        undo(&world.ctx, &select(UndoSelector::Op(op))).unwrap();
        assert_eq!(world.read("/a/f").as_deref(), Some(&b"old\n"[..]));
        assert_eq!(world.state(op).state, EntryState::Undone);
    }

    #[test]
    fn undo_of_several_entries_that_change_one_file_restores_the_oldest_content() {
        let world = World::new();
        world.fs.seed_file(&abs("/a/f"), b"old").unwrap();
        let first = world.run(vec![FileOp::write(abs("/a/f"), b"one".to_vec())]);
        world.run(vec![FileOp::write(abs("/a/f"), b"two".to_vec())]);
        undo(
            &world.ctx,
            &select(UndoSelector::To {
                after: OpId(first.0 - 1),
                all_sessions: false,
            }),
        )
        .unwrap();
        assert_eq!(world.read("/a/f").as_deref(), Some(&b"old"[..]));
        assert_eq!(world.state(first).state, EntryState::Undone);
    }

    /// Checks that undo of a rename over a file reports a changed destination and force restores both.
    #[test]
    fn undo_of_a_rename_over_a_file_reports_a_changed_destination_and_force_restores_both() {
        let world = World::new();
        world.fs.seed_file(&abs("/a/src"), b"source").unwrap();
        world.fs.seed_file(&abs("/a/dst"), b"displaced").unwrap();
        let op = world.run(vec![FileOp::rename(abs("/a/src"), abs("/a/dst"), true)]);
        world.overwrite("/a/dst", b"edited elsewhere");
        let error = undo(&world.ctx, &select(UndoSelector::Op(op))).unwrap_err();
        assert_eq!(error.code, ErrorCode::LogConflict);
        assert_eq!(world.read("/a/src"), None);
        assert_eq!(
            world.read("/a/dst").as_deref(),
            Some(&b"edited elsewhere"[..])
        );
        let forced = UndoRequest {
            on_conflict: OnConflict::Force,
            ..select(UndoSelector::Op(op))
        };
        undo(&world.ctx, &forced).unwrap();
        assert_eq!(
            world.read("/a/src").as_deref(),
            Some(&b"edited elsewhere"[..])
        );
        assert_eq!(world.read("/a/dst").as_deref(), Some(&b"displaced"[..]));
    }

    /// Marks the log of `world` as one whose start failed.
    fn fail_start(world: &World) {
        let failure = nurt_contracts::error::Error::new(ErrorCode::Io, "recovery failed");
        assert!(world.ctx.startup.set(Err(failure)).is_ok());
    }

    /// Checks that undo without a started log changes nothing.
    #[test]
    fn undo_without_a_started_log_changes_nothing() {
        let world = World::new();
        world.fs.seed_file(&abs("/a/f"), b"old").unwrap();
        let op = world.run(vec![FileOp::write(abs("/a/f"), b"new".to_vec())]);
        fail_start(&world);
        let error = undo(&world.ctx, &select(UndoSelector::Op(op))).unwrap_err();
        assert_eq!(error.code, ErrorCode::Io);
        assert_eq!(error.problem.as_deref(), Some("log_unavailable"));
        assert_eq!(world.read("/a/f").as_deref(), Some(&b"new"[..]));
        assert_eq!(world.state(op).state, EntryState::Committed);
    }

    /// Checks that redo without a started log changes nothing.
    #[test]
    fn redo_without_a_started_log_changes_nothing() {
        let world = World::new();
        world.fs.seed_file(&abs("/a/f"), b"old").unwrap();
        let op = world.run(vec![FileOp::write(abs("/a/f"), b"new".to_vec())]);
        let undone = undo(&world.ctx, &select(UndoSelector::Op(op))).unwrap();
        fail_start(&world);
        let error = redo(&world.ctx, &redo_latest()).unwrap_err();
        assert_eq!(error.code, ErrorCode::Io);
        assert_eq!(error.problem.as_deref(), Some("log_unavailable"));
        assert_eq!(world.read("/a/f").as_deref(), Some(&b"old"[..]));
        assert_eq!(world.state(undone.entry).state, EntryState::Committed);
    }

    #[test]
    fn undo_of_a_rename_over_a_file_is_one_entry_of_two_targets() {
        let world = World::new();
        world.fs.seed_file(&abs("/a/src"), b"source").unwrap();
        world.fs.seed_file(&abs("/a/dst"), b"displaced").unwrap();
        let op = world.run(vec![FileOp::rename(abs("/a/src"), abs("/a/dst"), true)]);
        let outcome = undo(&world.ctx, &select(UndoSelector::Op(op))).unwrap();
        let entry = world.manifest(outcome.entry);
        assert_eq!(entry.undo_of, [op]);
        assert_eq!(entry.targets.len(), 2);
        assert_eq!(entry.items.len(), entry.targets.len());
        assert_eq!(entry.items[0].index, entry.items[1].index);
    }

    #[test]
    fn redo_of_a_removed_hard_link_recreates_a_link_to_the_same_file() {
        let world = World::new();
        world.fs.seed_file(&abs("/a/original"), b"shared").unwrap();
        let op = link_operation(&world, "/a/original", "/a/link");
        assert_eq!(meta(&world, "/a/link").links, 2);
        undo(&world.ctx, &select(UndoSelector::Op(op))).unwrap();
        assert_eq!(world.read("/a/link"), None);
        redo(&world.ctx, &redo_latest()).unwrap();
        let (link, original) = (meta(&world, "/a/link"), meta(&world, "/a/original"));
        assert_eq!(link.file_id, original.file_id);
        assert!(link.links >= 2, "{} links", link.links);
        assert_eq!(world.read("/a/link").as_deref(), Some(&b"shared"[..]));
    }

    fn begin(command: &str) -> BeginRequest {
        BeginRequest {
            kind: OpKind::command(command),
            session: None,
            program: program(),
            corrections: Vec::new(),
            bulk: false,
            counts_as_step: true,
            preserve_budget: None,
        }
    }

    fn select(selector: UndoSelector) -> UndoRequest {
        UndoRequest {
            selector,
            on_conflict: OnConflict::Report,
            session: None,
            program: program(),
        }
    }

    fn redo_latest() -> RedoRequest {
        RedoRequest {
            undo_entry: None,
            session: None,
            program: program(),
        }
    }

    fn registry_key() -> ProviderKey {
        ProviderKey {
            scheme: ProviderScheme("registry".to_owned()),
            segments: vec!["HKCU".to_owned(), "Environment".to_owned()],
            value: Some("PATH".to_owned()),
        }
    }

    /// Overwrites `/a/f`, removes `/a/g` and creates `/a/h` in one operation.
    fn mixed_operation(world: &World) -> OpId {
        world.fs.seed_file(&abs("/a/f"), b"old").unwrap();
        world.fs.seed_file(&abs("/a/g"), b"gone").unwrap();
        world.run(vec![
            FileOp::write(abs("/a/f"), b"new".to_vec()),
            FileOp::remove(abs("/a/g")),
            FileOp::create(abs("/a/h"), b"made".to_vec()),
        ])
    }

    /// Checks that undo redo on the log store reapplies the undone operation.
    #[test]
    fn undo_redo_on_the_log_store_reapplies_the_undone_operation() {
        let world = World::new();
        let op = mixed_operation(&world);
        let outcome = undo(&world.ctx, &select(UndoSelector::Op(op))).unwrap();
        let redone = redo(&world.ctx, &redo_latest()).unwrap();
        assert_eq!(redone.sources, [outcome.entry]);
        assert_eq!(world.read("/a/f").as_deref(), Some(&b"new"[..]));
        assert_eq!(world.read("/a/g"), None);
        assert_eq!(world.read("/a/h").as_deref(), Some(&b"made"[..]));
        assert_eq!(world.state(outcome.entry).state, EntryState::Undone);
        assert_eq!(world.manifest(redone.entry).redo_of, Some(outcome.entry));
    }

    /// Checks that undo on the log store restores files and records the undo entry.
    #[test]
    fn undo_on_the_log_store_restores_files_and_records_the_undo_entry() {
        let world = World::new();
        let op = mixed_operation(&world);
        let outcome = undo(&world.ctx, &select(UndoSelector::Op(op))).unwrap();
        assert_eq!(outcome.sources, [op]);
        assert_eq!(outcome.restored.len(), 3);
        assert_eq!(world.read("/a/f").as_deref(), Some(&b"old"[..]));
        assert_eq!(world.read("/a/g").as_deref(), Some(&b"gone"[..]));
        assert_eq!(world.read("/a/h"), None);
        assert_eq!(world.state(op).state, EntryState::Undone);
        let undo_entry = world.manifest(outcome.entry);
        assert_eq!(undo_entry.kind, OpKind::undo());
        assert_eq!(undo_entry.undo_of, [op]);
        assert_eq!(undo_entry.scope, Some(UndoScope::Op));
        assert_eq!(undo_entry.items.len(), 3);
        let records = history(&world.ctx, &HistoryQuery::default()).unwrap();
        assert_eq!(
            records.iter().map(|r| r.id).collect::<Vec<_>>(),
            [outcome.entry.0, op.0]
        );
        assert_eq!(records[0].undo_of, [op.0]);
        assert_eq!(records[1].state, OpState::Undone);
    }

    /// Checks that undo on the log store reports a conflict and writes nothing.
    #[test]
    fn undo_on_the_log_store_reports_a_conflict_and_writes_nothing() {
        let world = World::new();
        world.fs.seed_file(&abs("/a/f"), b"old").unwrap();
        let op = world.run(vec![FileOp::write(abs("/a/f"), b"new".to_vec())]);
        world.overwrite("/a/f", b"edited elsewhere");
        let before = world.fs.snapshot(&abs(MOUNT)).unwrap();
        let error = undo(&world.ctx, &select(UndoSelector::Op(op))).unwrap_err();
        assert_eq!(error.code, ErrorCode::LogConflict);
        let after = world.fs.snapshot(&abs(MOUNT)).unwrap();
        assert!(before.diff(&after).is_empty(), "{:?}", before.diff(&after));
        let refused = undo(
            &world.ctx,
            &UndoRequest {
                on_conflict: OnConflict::Force,
                ..select(UndoSelector::Op(op))
            },
        )
        .unwrap_err();
        assert_eq!(refused.code, ErrorCode::LogConflict);
        assert_eq!(refused.problem.as_deref(), Some("overlap"));
        assert_eq!(
            world.read("/a/f").as_deref(),
            Some(&b"edited elsewhere"[..])
        );
        let restored = undo(
            &world.ctx,
            &UndoRequest {
                on_conflict: OnConflict::Restore,
                ..select(UndoSelector::Op(op))
            },
        )
        .unwrap();
        assert_eq!(restored.forced.len(), 1);
        assert_eq!(world.read("/a/f").as_deref(), Some(&b"old"[..]));
    }

    /// Checks that force on the log store removes an append and keeps later changes.
    #[test]
    fn force_on_the_log_store_removes_an_append_and_keeps_later_changes() {
        let world = World::new();
        world.fs.seed_file(&abs("/a/f"), b"l1\nl2\n").unwrap();
        let op = world.run(vec![FileOp::append(abs("/a/f"), b"l3\n".to_vec())]);
        world.overwrite("/a/f", b"LATE1\nl2\nl3\n");
        let forced = undo(
            &world.ctx,
            &UndoRequest {
                on_conflict: OnConflict::Force,
                ..select(UndoSelector::Op(op))
            },
        )
        .unwrap();
        assert_eq!(forced.restored.len(), 1);
        assert_eq!(world.read("/a/f").as_deref(), Some(&b"LATE1\nl2\n"[..]));
    }

    /// Checks that force on the log store keeps later changes of other lines.
    #[test]
    fn force_on_the_log_store_keeps_later_changes_of_other_lines() {
        let world = World::new();
        world
            .fs
            .seed_file(&abs("/a/f"), b"l1\nl2\nl3\nl4\n")
            .unwrap();
        let op = world.run(vec![FileOp::write(
            abs("/a/f"),
            b"l1\nl2\nOP3\nl4\n".to_vec(),
        )]);
        world.overwrite("/a/f", b"LATE1\nl2\nOP3\nl4\nLATE5\n");
        let forced = undo(
            &world.ctx,
            &UndoRequest {
                on_conflict: OnConflict::Force,
                ..select(UndoSelector::Op(op))
            },
        )
        .unwrap();
        assert_eq!(forced.forced.len(), 1);
        assert_eq!(
            world.read("/a/f").as_deref(),
            Some(&b"LATE1\nl2\nl3\nl4\nLATE5\n"[..])
        );
        let redone = redo(
            &world.ctx,
            &RedoRequest {
                undo_entry: Some(forced.entry),
                session: None,
                program: select(UndoSelector::Op(op)).program,
            },
        )
        .unwrap();
        assert_eq!(redone.restored.len(), 1);
        assert_eq!(
            world.read("/a/f").as_deref(),
            Some(&b"LATE1\nl2\nOP3\nl4\nLATE5\n"[..]),
            "the redo brings the merged change back and keeps the later changes"
        );
    }

    /// Checks that undo paths on the log store marks items for details.
    #[test]
    fn undo_paths_on_the_log_store_marks_items_for_details() {
        let world = World::new();
        let op = world.run(vec![
            FileOp::create(abs("/a/x"), b"x".to_vec()),
            FileOp::create(abs("/a/y"), b"y".to_vec()),
        ]);
        let first = undo(
            &world.ctx,
            &select(UndoSelector::Paths {
                op,
                paths: vec![fs_path("/a/x")],
            }),
        )
        .unwrap();
        assert_eq!(first.scope, UndoScope::Paths);
        assert_eq!(world.read("/a/x"), None);
        assert_eq!(world.read("/a/y").as_deref(), Some(&b"y"[..]));
        let found = details(&world.ctx, op).unwrap();
        assert_eq!(found.record.state, OpState::Partial);
        assert_eq!(
            found
                .items
                .iter()
                .map(|item| (item.path.clone(), item.undone))
                .collect::<Vec<_>>(),
            [(fs_path("/a/x"), true), (fs_path("/a/y"), false)]
        );
        let undo_manifest = world.manifest(first.entry);
        apply_source_updates(&world.ctx, &undo_manifest).unwrap();
        assert_eq!(details(&world.ctx, op).unwrap(), found);
        undo(&world.ctx, &select(UndoSelector::Op(op))).unwrap();
        assert_eq!(world.read("/a/y"), None);
        assert_eq!(world.state(op).state, EntryState::Undone);
    }

    /// Checks that undo on the log store restores a tree metadata and a value.
    #[test]
    fn undo_on_the_log_store_restores_a_tree_metadata_and_a_value() {
        let world = World::new();
        world.fs.seed_file(&abs("/a/d/x"), b"x").unwrap();
        world.fs.seed_file(&abs("/a/d/sub/y"), b"y").unwrap();
        world.fs.seed_file(&abs("/a/m"), b"m").unwrap();
        let mode = world.mode("/a/m");
        world
            .registry
            .values
            .lock()
            .unwrap()
            .insert(registry_key(), ProviderValue::Text("old".to_owned()));
        let value = FileOp {
            target: TargetSpec {
                path: TargetPath::Provider(registry_key()),
                action: TargetAction::Modify,
                expect: Expect::Unchecked,
                size_hint: None,
            },
            mutation: Mutation::ProviderSet(ProviderValue::Text("new".to_owned())),
        };
        let chmod = MetaChange {
            mode: Some(0o600),
            ..MetaChange::default()
        };
        let op = world.run(vec![
            FileOp::remove(abs("/a/d")),
            FileOp::set_meta(abs("/a/m"), chmod),
            value,
        ]);
        assert_eq!(world.read("/a/d/x"), None);
        assert_eq!(world.mode("/a/m"), 0o600);
        undo(&world.ctx, &select(UndoSelector::Op(op))).unwrap();
        assert_eq!(world.read("/a/d/x").as_deref(), Some(&b"x"[..]));
        assert_eq!(world.read("/a/d/sub/y").as_deref(), Some(&b"y"[..]));
        assert_eq!(world.mode("/a/m"), mode);
        assert_eq!(
            world.registry.values.lock().unwrap().get(&registry_key()),
            Some(&ProviderValue::Text("old".to_owned()))
        );
    }

    fn xattr(name: &str, value: &[u8]) -> nurt_contracts::fs::Xattr {
        nurt_contracts::fs::Xattr {
            name: name.into(),
            value: value.to_vec(),
        }
    }

    fn xattrs_of(world: &World, path: &str) -> Vec<nurt_contracts::fs::Xattr> {
        world
            .fs
            .extended_metadata(&abs(path), Follow::NoFollow)
            .unwrap()
            .xattrs
    }

    #[test]
    fn undo_of_a_removed_directory_restores_its_time_and_attributes() {
        let world = World::new();
        world.fs.seed_file(&abs("/a/d/x"), b"x").unwrap();
        let wanted = MetaChange {
            mode: Some(0o750),
            modified_ns: Some(1_500_000_000_000_000_000),
            set_xattrs: vec![xattr("user.k", b"v")],
            ..MetaChange::default()
        };
        let scope = store::scope(OpId(0), ScopePurpose::Operation);
        world.fs.set_meta(&scope, &abs("/a/d"), &wanted).unwrap();
        let op = world.run(vec![FileOp::remove(abs("/a/d"))]);
        undo(&world.ctx, &select(UndoSelector::Op(op))).unwrap();
        assert_eq!(world.read("/a/d/x").as_deref(), Some(&b"x"[..]));
        let restored = world
            .fs
            .extended_metadata(&abs("/a/d"), Follow::NoFollow)
            .unwrap();
        assert_eq!(restored.basic.mode, 0o750);
        assert_eq!(restored.basic.modified_ns, 1_500_000_000_000_000_000);
        assert_eq!(restored.xattrs, wanted.set_xattrs);
    }

    #[test]
    fn undo_of_an_attribute_change_restores_the_extended_attributes() {
        let world = World::new();
        world.fs.seed_file(&abs("/a/m"), b"m").unwrap();
        let scope = store::scope(OpId(0), ScopePurpose::Operation);
        let before = MetaChange {
            set_xattrs: vec![xattr("user.change", b"old"), xattr("user.keep", b"1")],
            ..MetaChange::default()
        };
        world.fs.set_meta(&scope, &abs("/a/m"), &before).unwrap();
        let change = MetaChange {
            set_xattrs: vec![xattr("user.added", b"x"), xattr("user.change", b"new")],
            remove_xattrs: vec!["user.keep".into()],
            ..MetaChange::default()
        };
        let op = world.run(vec![FileOp::set_meta(abs("/a/m"), change)]);
        assert_eq!(
            xattrs_of(&world, "/a/m"),
            [xattr("user.added", b"x"), xattr("user.change", b"new")]
        );
        undo(&world.ctx, &select(UndoSelector::Op(op))).unwrap();
        assert_eq!(xattrs_of(&world, "/a/m"), before.set_xattrs);
    }
    fn provider_set(value: &str) -> FileOp {
        FileOp {
            target: TargetSpec {
                path: TargetPath::Provider(registry_key()),
                action: TargetAction::Modify,
                expect: Expect::Unchecked,
                size_hint: None,
            },
            mutation: Mutation::ProviderSet(ProviderValue::Text(value.to_owned())),
        }
    }

    #[test]
    fn undo_of_a_provider_change_is_a_restore_of_the_kept_snapshot() {
        let world = World::new();
        world
            .registry
            .values
            .lock()
            .unwrap()
            .insert(registry_key(), ProviderValue::Text("old".to_owned()));
        let op = world.run(vec![provider_set("new")]);
        undo(&world.ctx, &select(UndoSelector::Op(op))).unwrap();
        let restored = world.registry.restored.lock().unwrap();
        assert_eq!(restored.len(), 1, "the provider restores its own snapshot");
        assert!(restored[0].existed);
        assert_eq!(
            restored[0].value,
            Some(ProviderValue::Text("old".to_owned()))
        );
    }

    #[test]
    fn undo_of_a_created_provider_target_restores_its_absence_through_the_provider() {
        let world = World::new();
        let op = world.run(vec![provider_set("new")]);
        assert!(
            world
                .registry
                .values
                .lock()
                .unwrap()
                .contains_key(&registry_key())
        );
        undo(&world.ctx, &select(UndoSelector::Op(op))).unwrap();
        let restored = world.registry.restored.lock().unwrap();
        assert_eq!(restored.len(), 1);
        assert!(!restored[0].existed, "the target did not exist before");
        assert!(world.registry.values.lock().unwrap().is_empty());
    }

    /// Checks that undo rollback on the log store records the failed check.
    #[test]
    fn undo_rollback_on_the_log_store_records_the_failed_check() {
        let world = World::new();
        world.fs.seed_file(&abs("/a/f"), b"old").unwrap();
        let op = world.run(vec![FileOp::write(abs("/a/f"), b"new".to_vec())]);
        let outcome = rollback_committed(&world.ctx, op, RollbackReason::VerifyFailed).unwrap();
        assert_eq!(world.read("/a/f").as_deref(), Some(&b"old"[..]));
        assert_eq!(
            world.state(op),
            manifest::StateRecord::undone_after_commit(UndoneCause::VerifyFailed)
        );
        assert_eq!(world.manifest(outcome.entry).undo_of, [op]);
        assert_eq!(
            undo(&world.ctx, &select(UndoSelector::Last))
                .unwrap_err()
                .code,
            ErrorCode::LogNoop
        );
    }

    #[test]
    fn rollback_after_the_commit_marks_the_source_whatever_the_reason() {
        for reason in [
            RollbackReason::VerifyFailed,
            RollbackReason::ValidateFailed,
            RollbackReason::Cancelled,
            RollbackReason::TargetFailed,
        ] {
            let world = World::new();
            world.fs.seed_file(&abs("/a/f"), b"old").unwrap();
            let op = world.run(vec![FileOp::write(abs("/a/f"), b"new".to_vec())]);
            rollback_committed(&world.ctx, op, reason).unwrap();
            let state = world.state(op);
            assert_eq!(state.state, EntryState::Undone, "{reason:?}");
            assert!(state.after_commit, "{reason:?}");
        }
    }

    /// Checks that pin on the log store keeps pins outside the manifest.
    #[test]
    fn pin_on_the_log_store_keeps_pins_outside_the_manifest() {
        let world = World::new();
        let op = world.run(vec![FileOp::create(abs("/a/x"), b"x".to_vec())]);
        let sealed = history(&world.ctx, &HistoryQuery::default()).unwrap()[0]
            .manifest_sha256
            .clone();
        let request = PinRequest {
            ids: vec![op, OpId(9)],
            release: false,
            until: None,
        };
        let outcome = pin(&world.ctx, &request).unwrap();
        assert_eq!(outcome.changed, [op]);
        assert_eq!(outcome.not_available, [OpId(9)]);
        let file = manifest::read_bytes(
            &*world.fs,
            &TrashLayout::new(abs(LOG)).pins().unwrap(),
        )
        .unwrap();
        let now = nurt_contracts::env::Clock::now(&*world.ctx.clock);
        assert!(PinSet::parse(&file).unwrap().is_pinned(op, now));
        let record = history(&world.ctx, &HistoryQuery::default()).unwrap()[0].clone();
        assert!(record.pinned);
        assert_eq!(record.manifest_sha256, sealed);
        let released = pin(
            &world.ctx,
            &PinRequest {
                release: true,
                ..request
            },
        )
        .unwrap();
        assert_eq!(released.changed, [op]);
        assert!(!history(&world.ctx, &HistoryQuery::default()).unwrap()[0].pinned);
    }

    /// Checks that history on the log store lists tombstones as expired.
    #[test]
    fn history_on_the_log_store_lists_tombstones_as_expired() {
        let world = World::new();
        let op = world.run(vec![FileOp::create(abs("/a/x"), b"x".to_vec())]);
        let tombstone = Tombstone {
            op: OpId(op.0 + 1),
            time: nurt_contracts::env::Clock::now(&*world.ctx.clock),
            account: None,
            kind: OpKind::command("remove"),
            files: 3,
            bytes: 10,
            irreversible: Vec::new(),
            state: EntryState::Expired,
            reason: ExpiryReason::Ops,
        };
        tomb::write(&CtxStore(&world.ctx), &abs(MOUNT), &tombstone).unwrap();
        let records = history(&world.ctx, &HistoryQuery::default()).unwrap();
        assert_eq!(
            records.iter().map(|r| r.id).collect::<Vec<_>>(),
            [op.0 + 1, op.0]
        );
        assert_eq!(records[0].state, OpState::Expired);
        assert_eq!(records[0].files, 3);
        let error = undo(&world.ctx, &select(UndoSelector::Op(OpId(op.0 + 1)))).unwrap_err();
        assert_eq!(error.code, ErrorCode::LogExpired);
    }

    #[test]
    fn history_lists_the_tombstones_of_the_account_and_of_no_account_only() {
        let world = World::new();
        let op = world.run(vec![FileOp::create(abs("/a/x"), b"x".to_vec())]);
        let tombstone = |number: u64, account: Option<String>| Tombstone {
            op: OpId(number),
            time: nurt_contracts::env::Clock::now(&*world.ctx.clock),
            account,
            kind: OpKind::command("remove"),
            files: 1,
            bytes: 1,
            irreversible: Vec::new(),
            state: EntryState::Expired,
            reason: ExpiryReason::Ops,
        };
        let store = CtxStore(&world.ctx);
        let mine = Some(world.ctx.state.account_id());
        let theirs = Some(nurt_testkit::paths::abs("/home/other/.local/state/nurt"));
        tomb::write(&store, &abs(MOUNT), &tombstone(op.0 + 1, mine)).unwrap();
        tomb::write(&store, &abs(MOUNT), &tombstone(op.0 + 2, theirs)).unwrap();
        tomb::write(&store, &abs(MOUNT), &tombstone(op.0 + 3, None)).unwrap();
        let records = history(&world.ctx, &HistoryQuery::default()).unwrap();
        assert_eq!(
            records.iter().map(|r| r.id).collect::<Vec<_>>(),
            [op.0 + 3, op.0 + 1, op.0]
        );
    }

    /// Checks that undo of a provider value with a damaged snapshot reports corruption.
    #[test]
    fn undo_of_a_provider_value_with_a_damaged_snapshot_reports_corruption() {
        let world = World::new();
        world
            .registry
            .values
            .lock()
            .unwrap()
            .insert(registry_key(), ProviderValue::Text("old".to_owned()));
        let value = FileOp {
            target: TargetSpec {
                path: TargetPath::Provider(registry_key()),
                action: TargetAction::Modify,
                expect: Expect::Unchecked,
                size_hint: None,
            },
            mutation: Mutation::ProviderSet(ProviderValue::Text("new".to_owned())),
        };
        let op = world.run(vec![value]);
        let entry = TrashLayout::new(abs(LOG)).entry(op).unwrap();
        let snapshot = entry
            .blob(crate::layout::BlobId::new(
                nurt_contracts::log::TargetIndex(0),
                crate::layout::BlobRole::Previous,
            ))
            .unwrap();
        world.overwrite(&snapshot.to_string(), b"not json");
        let error = undo(&world.ctx, &select(UndoSelector::Op(op))).unwrap_err();
        assert_eq!(error.code, ErrorCode::LogCorrupt);
        assert_eq!(error.problem.as_deref(), Some("damaged_preserved_value"));
        assert_eq!(world.state(op).state, EntryState::Committed);
        assert_eq!(
            world.registry.values.lock().unwrap().get(&registry_key()),
            Some(&ProviderValue::Text("new".to_owned()))
        );
    }

    /// Modification time of a file left untouched since the first second of
    /// the epoch, far before the time of the virtual clock.
    const OLD_MTIME_NS: i64 = 1_000_000_000;

    /// Gives `path` the permission bits and the old modification time.
    fn age(world: &World, path: &str, mode: u32) {
        let scope = store::scope(OpId(0), ScopePurpose::Operation);
        let change = MetaChange {
            mode: Some(mode),
            modified_ns: Some(OLD_MTIME_NS),
            ..MetaChange::default()
        };
        world.fs.set_meta(&scope, &abs(path), &change).unwrap();
    }

    #[test]
    fn overwrite_keeps_the_mode_and_dates_the_new_content_while_undo_restores_the_old_time() {
        let world = World::new();
        world.fs.seed_file(&abs("/a/f"), b"old").unwrap();
        age(&world, "/a/f", 0o600);
        let op = world.run(vec![FileOp::write(abs("/a/f"), b"new".to_vec())]);
        let written = meta(&world, "/a/f");
        assert_eq!(world.read("/a/f").as_deref(), Some(&b"new"[..]));
        assert_eq!(written.mode & 0o777, 0o600);
        assert_ne!(written.modified_ns, OLD_MTIME_NS);
        undo(&world.ctx, &select(UndoSelector::Op(op))).unwrap();
        let restored = meta(&world, "/a/f");
        assert_eq!(world.read("/a/f").as_deref(), Some(&b"old"[..]));
        assert_eq!(restored.mode & 0o777, 0o600);
        assert_eq!(restored.modified_ns, OLD_MTIME_NS);
    }

    #[test]
    fn undo_of_a_removed_file_restores_its_mode_and_time_and_redo_finds_no_conflict() {
        let world = World::new();
        world.fs.seed_file(&abs("/a/secret"), b"key").unwrap();
        age(&world, "/a/secret", 0o600);
        let op = world.run(vec![FileOp::remove(abs("/a/secret"))]);
        assert_eq!(world.read("/a/secret"), None);
        undo(&world.ctx, &select(UndoSelector::Op(op))).unwrap();
        let restored = meta(&world, "/a/secret");
        assert_eq!(world.read("/a/secret").as_deref(), Some(&b"key"[..]));
        assert_eq!(restored.mode & 0o777, 0o600);
        assert_eq!(restored.modified_ns, OLD_MTIME_NS);
        redo(&world.ctx, &redo_latest()).unwrap();
        assert_eq!(world.read("/a/secret"), None);
    }

    #[test]
    fn undo_of_an_append_restores_the_previous_modification_time() {
        let world = World::new();
        world.fs.seed_file(&abs("/a/log"), b"abc").unwrap();
        age(&world, "/a/log", 0o640);
        let op = world.run(vec![FileOp::append(abs("/a/log"), b"def".to_vec())]);
        assert_ne!(meta(&world, "/a/log").modified_ns, OLD_MTIME_NS);
        undo(&world.ctx, &select(UndoSelector::Op(op))).unwrap();
        let restored = meta(&world, "/a/log");
        assert_eq!(world.read("/a/log").as_deref(), Some(&b"abc"[..]));
        assert_eq!(restored.mode & 0o777, 0o640);
        assert_eq!(restored.modified_ns, OLD_MTIME_NS);
    }
}

#[cfg(test)]
mod copy_children_tests {
    use nurt_contracts::log::OpId;

    use super::copy_children;
    use crate::store::test_support::{Fixture, unflushed};

    #[test]
    fn restored_directory_content_is_durable() {
        let fixture = Fixture::new();
        let ctx = fixture.ctx();
        let from = fixture.fs.path("vol-a/preserved");
        let to = fixture.fs.path("vol-a/restored");
        std::fs::create_dir_all(from.as_path().join("sub")).unwrap();
        std::fs::write(from.as_path().join("x"), b"x").unwrap();
        std::fs::write(from.as_path().join("sub/y"), b"y").unwrap();
        std::fs::create_dir_all(to.as_path()).unwrap();
        fixture.fs.clear_log();
        copy_children(&ctx, OpId(1), &from, &to).unwrap();
        let log = fixture.fs.log();
        let pending = unflushed(&log, log.len());
        assert!(pending.is_empty(), "{pending:#?}\n{log:#?}");
        assert_eq!(std::fs::read(to.as_path().join("sub/y")).unwrap(), b"y");
    }
}

#[cfg(test)]
mod planned_again_tests {
    use std::cell::Cell;

    use nurt_contracts::error::{Error, ErrorCode, Result};

    use super::planned_again;

    fn stale() -> Error {
        Error::new(ErrorCode::Stale, "changed after it was read")
    }

    #[test]
    fn a_stale_plan_is_made_once_more_and_the_second_answer_is_returned() {
        let calls = Cell::new(0);
        let result: Result<u32> = planned_again(|| {
            calls.set(calls.get() + 1);
            if calls.get() == 1 {
                Err(stale())
            } else {
                Ok(calls.get())
            }
        });
        assert_eq!(result.unwrap(), 2);
    }

    #[test]
    fn a_plan_that_is_stale_twice_fails_after_two_runs() {
        let calls = Cell::new(0);
        let result: Result<u32> = planned_again(|| {
            calls.set(calls.get() + 1);
            Err(stale())
        });
        assert_eq!(result.unwrap_err().code, ErrorCode::Stale);
        assert_eq!(calls.get(), 2);
    }

    /// Checks that another failure is returned without a second run.
    #[test]
    fn another_failure_is_returned_without_a_second_run() {
        let calls = Cell::new(0);
        let result: Result<u32> = planned_again(|| {
            calls.set(calls.get() + 1);
            Err(Error::new(ErrorCode::LogConflict, "conflict"))
        });
        assert_eq!(result.unwrap_err().code, ErrorCode::LogConflict);
        assert_eq!(calls.get(), 1);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
