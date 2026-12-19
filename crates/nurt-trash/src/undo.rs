// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-trash::undo
// Responsibility:   Undo, redo and the rollback of committed entries.
// Dependencies:     nurt_contracts, nurt_fs, nurt_testkit, sha2
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-08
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
    MergedItem, Mutation, MutationTx, OnConflict, OpId, OpKind, PreserveMode, Preserved,
    PreviewItem, RedoRequest, RollbackReason, RollbackReport, SessionId, Since, SkippedEntry,
    TargetAction, TargetIndex, TargetOutcome, TargetPath, TargetSpec, UndoOutcome, UndoPreview,
    UndoRequest, UndoScope, UndoSelector, UndoneCause, Unrestorable, UnrestorableItem,
};
use nurt_contracts::report::IrreversibleEntry;
use nurt_fs::failpoint::{FailAction, FailPoint, Failpoints};
use sha2::{Digest, Sha256};

use crate::blob;
use crate::conflict::{self, Expected, ItemKey, MergeSource, Refusal, Refused, TargetProbe};
use crate::history::{
    EntryItem, EntrySource, ItemSource, LogEntry, RecordIndex, RoleIndex, StoredPart, record_index,
    role_index, stored_parts,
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
        _ => {
            let mut plan = select(store, &view, request)?;
            // A mode that decides the differences gives the preview the
            // outcome of the undo itself: the error the undo would fail
            // with, or the plan it settles on, with the later entries that
            // `include_later` adds.
            if matches!(
                request.on_conflict,
                OnConflict::IncludeLater
                    | OnConflict::Force
                    | OnConflict::Merge
                    | OnConflict::Abort
            ) {
                settle(store, &view, &mut plan, request.on_conflict)?;
            }
            (plan, Vec::new())
        }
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
        merges: strict_merge::items(&plan),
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

/// Returns the cause of the undo for the rollback reason.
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

/// Returns the stop condition for the selector and the session.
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
    /// Loads the entries up to the stop condition.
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
    /// Returns the selection that the since value describes.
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
    /// The merge as reported: the hunks undone and kept.
    item: MergedItem,
}

impl Plan {
    /// Creates the plan for the scope.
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

    /// Returns whether the plan holds no items.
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

/// Selects the plan of the undo that the request describes.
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

/// Selects the plan that undoes the newest entry.
fn select_last(view: &View, session: Option<&SessionId>) -> Result<Plan> {
    let entry = view
        .newest_first()
        .find(|entry| is_undo_candidate(entry, session))
        .ok_or_else(|| {
            conflict::nothing_error("nothing to undo in this session; list operations with history")
        })?;
    select_op(view, entry.op)
}

/// Selects the plan that undoes the operation.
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

/// Selects the plan that undoes all operations after the given operation.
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

/// Builds the error that reports that nothing remains to undo after the operation.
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

/// Selects the plan that restores the file to its state before the change.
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

/// Selects the plan that undoes the changes of the paths in the operation.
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
        // The entry itself is committed or partial here: only the items of
        // the paths are undone, or they kept nothing to restore.
        let undone = entry
            .items
            .iter()
            .filter(|item| matched.contains(&item.target.index))
            .all(|item| !item.is_in_effect());
        if undone {
            return Err(conflict::paths_undone_error(op, entry.state));
        }
        return Err(conflict::noop_error(op, Some(entry.state)).with_problem("nothing_restorable"));
    }
    Ok(plan)
}

/// Selects the plan of the redo of the undo entry.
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
            OnConflict::Force | OnConflict::Merge => {
                let mut report = plan_merge(store, plan, &conflicts)?;
                if mode == OnConflict::Merge {
                    let refused =
                        strict_merge::strict_gate(store, view, plan, &conflicts, &report)?;
                    report.refused.extend(refused);
                }
                if !report.refused.is_empty() {
                    return Err(conflict::merge_refused_error(&report.refused, &plan.fixes));
                }
                plan.merged = report.merged;
                // The strict merge overrides no difference: what it resolved
                // is checked against the hash of the merged content.
                return Ok(if mode == OnConflict::Merge {
                    Vec::new()
                } else {
                    conflicts
                });
            }
            OnConflict::Abort => return Err(conflict::aborted_error(conflicts.len())),
            OnConflict::IncludeLater if plan.scope != UndoScope::To => {
                if !include_later(view, plan, &conflicts)? {
                    return Err(conflict::conflict_error(&conflicts, &plan.fixes));
                }
            }
            OnConflict::Partial => {
                return Err(conflict::partial_conflict_error(&conflicts, &plan.fixes));
            }
            OnConflict::Report => {
                let fixes = strict_merge::offer_merge(store, view, plan, &conflicts);
                return Err(conflict::conflict_error(&conflicts, &fixes));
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
        let detailed = merge::undo_changes_with_hunks(&before, &after, &current);
        match detailed.merge.clone() {
            Merge::Merged(content) => {
                let item = strict_merge::merged_item(
                    planned.op,
                    &target.path,
                    &current,
                    &content,
                    detailed,
                );
                report.merged.insert(
                    (planned.op, target.index),
                    Merged {
                        content,
                        current: ContentHash(Sha256::digest(&current).into()),
                        item,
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
    if conflicts.is_empty()
        || !matches!(
            mode,
            OnConflict::Force | OnConflict::Merge | OnConflict::Restore
        )
    {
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
            Refusal::NotContentChange(_) | Refusal::LaterEntryBeyondContent(_) => format!(
                "{path}: the difference is no change of text content; on_conflict: merge refuses the undo, on_conflict: force overwrites it"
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
            let blocking = if planned.item.target.action == TargetAction::Attributes {
                &later.beyond_content
            } else {
                &later.any
            };
            if let Some(&op) = blocking.get(&key).filter(|&&op| op > planned.op) {
                let actual = conflict::current_hash(store, &path)?;
                conflicts.push(Conflict {
                    op: planned.op,
                    path,
                    kind: ConflictKind::LaterEntry { op },
                    expected: expected.hash(),
                    actual,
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
        if !created_directory
            || restored_by_undo(view, planned.op)
            || (created_by_program(target)
                && !changed_inside_later(view, plan, planned.op, &target.path))
        {
            continue;
        }
        for child in store.children(&target.path)? {
            if !covered.contains(&store.item_key(&child)?) {
                let actual = conflict::current_hash(store, &child)?;
                found.push(Conflict {
                    op: planned.op,
                    path: child,
                    kind: ConflictKind::Created,
                    expected: None,
                    actual,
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

/// Whether a launched program created the directory. The log records a new
/// directory found after the program as one target, without the entries the
/// program wrote into it, so those entries are the work of the same program.
fn created_by_program(target: &TargetOutcome) -> bool {
    target.action == TargetAction::ExternalWrite
}

/// Whether an available entry newer than `op` and outside the plan changed an
/// address inside the directory `dir` and that change is still in effect.
fn changed_inside_later(view: &View, plan: &Plan, op: OpId, dir: &TargetPath) -> bool {
    let TargetPath::Fs(dir) = dir else {
        return false;
    };
    view.newest_first()
        .filter(|entry| entry.op > op && !plan.entries.contains(&entry.op) && entry.is_available())
        .flat_map(|entry| &entry.items)
        .filter(|item| item.is_in_effect())
        .any(|item| {
            matches!(&item.target.path, TargetPath::Fs(path) if path != dir && path.starts_with(dir))
        })
}

/// The later entries that change an address, newest per address key.
#[derive(Debug, Default)]
struct LaterChanges {
    /// Entries of any kind of change.
    any: HashMap<ItemKey, OpId>,
    /// Entries that do more than replace or extend the content: a change of
    /// attributes, a removal, a rename or the creation of an entry. A change
    /// of attributes conflicts only with these; a later write of the content
    /// leaves the attributes that it recorded as they were.
    beyond_content: HashMap<ItemKey, OpId>,
}

/// Whether the action only replaces, extends or cuts the content of a file.
fn changes_content_only(action: &TargetAction) -> bool {
    matches!(
        action,
        TargetAction::Modify
            | TargetAction::Append
            | TargetAction::Truncate
            | TargetAction::ExternalWrite
    )
}

/// Newest entry outside the plan, newer than its oldest entry, whose change
/// of an address is still in effect, per address key.
fn later_changes<S>(store: &S, view: &View, plan: &Plan) -> Result<LaterChanges>
where
    S: TargetProbe + ?Sized,
{
    let mut later = LaterChanges::default();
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
            let beyond = !changes_content_only(&item.target.action);
            for address in conflict::addresses(&item.target, item.role) {
                let key = store.item_key(&address)?;
                later.any.entry(key.clone()).or_insert(entry.op);
                if beyond {
                    later.beyond_content.entry(key).or_insert(entry.op);
                }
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
    // checks it once against the state after the newest change. An older
    // item takes the place of the newest item of the address that precedes
    // it, so that the restores of one address keep their order.
    let mut plain_at: HashMap<ItemKey, usize> = HashMap::new();
    // Positions in `items` whose address holds a regular file when their
    // restore runs.
    let mut file_at: HashSet<usize> = HashSet::new();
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
            && !(older.expect != Expect::Absent
                && recreates_entry(target, file_at.contains(&position)))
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
        let after = state_after_restore(target, role);
        if plain {
            if target
                .after
                .as_ref()
                .is_some_and(|after| after.exists && after.kind == Some(FileKind::File))
            {
                file_at.insert(items.len());
            }
            plain_at.insert(key, items.len());
        } else {
            // A rename restores its source too: a plain item of that address
            // that follows must not take the place of one that precedes it.
            restored_otherwise.insert(key);
            for (address, _) in &after {
                restored_otherwise.insert(store.item_key(address)?);
            }
        }
        for (address, state) in after {
            restored.insert(store.item_key(&address)?, state);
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

/// Whether restoring the item creates its entry anew, which needs a free
/// address: a directory, a link or a special node is recreated, and a file is
/// written in place only over a regular file (`over_file`), never through a
/// link or into a directory. Such an item does not take the place of a newer
/// item that leaves the address occupied; the newer item is restored first.
fn recreates_entry(target: &TargetOutcome, over_file: bool) -> bool {
    let file = target.before.kind == Some(FileKind::File);
    target.before.exists
        && !(file && over_file)
        && matches!(
            target.mode,
            PreserveMode::Moved
                | PreserveMode::Exchange
                | PreserveMode::ReplaceBackup
                | PreserveMode::Hardlink
                | PreserveMode::Clone
                | PreserveMode::Copy
        )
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

/// Passes the fail point for the number.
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

/// Stops the restore transaction and returns the error for the halt.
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

/// Builds the outcome of the undo from the executed plan and the forced conflicts.
fn outcome(executed: Executed, plan: Plan, forced: Vec<Conflict>) -> UndoOutcome {
    let sources = plan.sources();
    let merged = strict_merge::items(&plan);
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
        merged,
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

/// Returns the file system paths as one quoted text when there are any.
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

mod restore_context;
mod strict_merge;
#[cfg(test)]
use self::restore_context::*;
#[cfg(test)]
pub(crate) mod testkit;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod log_ctx_tests;

#[cfg(test)]
mod copy_children_tests {
    use nurt_contracts::log::OpId;

    use super::copy_children;
    use crate::store::test_support::{Fixture, unflushed};

    /// Covers the case: restored directory content is durable.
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

    /// Checks that two names of one file among the entries of a restored directory stay hard links of one file.
    #[cfg(unix)]
    #[test]
    fn hard_links_among_the_entries_of_a_restored_directory_stay_one_file() {
        use std::os::unix::fs::MetadataExt;

        let fixture = Fixture::new();
        let ctx = fixture.ctx();
        let from = fixture.fs.path("vol-a/preserved");
        let to = fixture.fs.path("vol-a/restored");
        std::fs::create_dir_all(from.as_path()).unwrap();
        std::fs::write(from.as_path().join("file"), b"payload").unwrap();
        std::fs::hard_link(from.as_path().join("file"), from.as_path().join("hard")).unwrap();
        std::fs::create_dir_all(to.as_path()).unwrap();
        copy_children(&ctx, OpId(1), &from, &to).unwrap();
        let file = std::fs::metadata(to.as_path().join("file")).unwrap();
        let hard = std::fs::metadata(to.as_path().join("hard")).unwrap();
        assert_eq!(file.ino(), hard.ino());
        assert_eq!(file.nlink(), 2);
    }
}

#[cfg(test)]
mod planned_again_tests {
    use std::cell::Cell;

    use nurt_contracts::error::{Error, ErrorCode, Result};

    use super::planned_again;

    /// Builds the error that reports that the path changed after it was read.
    fn stale() -> Error {
        Error::new(ErrorCode::Stale, "changed after it was read")
    }

    /// Covers the case: a stale plan is made once more and the second answer is returned.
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

    /// Covers the case: a plan that is stale twice fails after two runs.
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
