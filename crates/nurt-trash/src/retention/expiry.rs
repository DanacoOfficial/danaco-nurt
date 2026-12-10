// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-trash::retention::expiry
// Responsibility:   Expiry passes and removal order.
// Dependencies:     nurt_contracts, nurt_fs, serde_json
// Author:           Danaco Official
// Version:          0.1.9, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Expiry passes and removal order.
//!
//! An entry expires when any limit is exceeded:
//!
//! * steps: the distance of entry `n`, the number of counted committed
//!   entries with a number greater than `n`, reaches `nurt-log.max_ops`;
//! * age: the age of the entry reaches `nurt-trash.max_age`;
//! * size: the logical bytes held on a volume exceed its budget, or the
//!   bytes held on all volumes exceed `nurt-trash.max_size_total`.
//!
//! Entries over the step or age limit are removed first, oldest first; then
//! entries over a size budget, oldest first. An entry is a unit: a bulk
//! operation and an operation spanning several volumes expire as a whole.
//! Pinned entries and entries kept above the budget with `oversize = keep`
//! are not removed for size. The plan depends only on its input, so the
//! order is deterministic.
//!
//! An entry is reclaimed in three steps: `ops/<N>` is renamed to `reap/<N>`
//! with the state `expiring` and the reason, the tombstone is written, and
//! `reap/<N>` is removed. Each step is idempotent, so an interrupted reclaim
//! is completed by [`complete_reap`].

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use nurt_contracts::config::{
    AgeClock, AgeLimit, ByteLimit, Oversize, Resolved, StepLimit, resolve,
};
use nurt_contracts::env::{ClockStamp, WallTime};
use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::fs::{AbsPath, FileLock};
use nurt_contracts::log::{
    EffectiveRetention, EntryState, ExpiredEntry, ExpiryReason, LogNotable, LogScope, OpId,
    PurgeOutcome, PurgeRequest, PurgeSelector, SessionId, SweepReport,
};
use nurt_fs::failpoint::FailPoint;

use super::age::{AGE_STATE_FILE, AgeEvaluator, AgeState};
use super::ctx::CtxStore;
use super::limits::runtime_limits;
use super::port::{Area, EntryFacts, RetentionStore, StepKind, StepMark, VolumeFacts};
use super::resolve::{ResolutionInput, RetentionResolver, RuntimeLimits};
use super::review;
use super::tomb::{self, Tombstone};
use crate::store::LogCtx;

/// Whether retention may expire an entry in this state.
pub(crate) fn expirable(state: EntryState) -> bool {
    matches!(
        state,
        EntryState::Committed | EntryState::Partial | EntryState::Undone
    )
}

/// Whether an entry in this state holds bytes counted against the budget.
fn holds_space(state: EntryState) -> bool {
    !matches!(state, EntryState::Expiring | EntryState::Expired)
}

/// Distances of entries in steps.
struct Distances {
    counted: Vec<OpId>,
}

impl Distances {
    fn new(steps: &[StepMark], count_undo_as_op: bool) -> Self {
        let mut counted: Vec<OpId> = steps
            .iter()
            .filter(|mark| match mark.kind {
                StepKind::Operation => true,
                StepKind::Undo => count_undo_as_op,
                StepKind::NotCounted => false,
            })
            .map(|mark| mark.op)
            .collect();
        counted.sort_unstable();
        counted.dedup();
        Self { counted }
    }

    /// Counted entries with a number greater than `op`.
    fn after(&self, op: OpId) -> u64 {
        let newer = self.counted.len() - self.counted.partition_point(|mark| *mark <= op);
        u64::try_from(newer).unwrap_or(u64::MAX)
    }
}

/// Everything an expiry plan depends on.
pub(crate) struct ExpiryInput<'a> {
    /// Entry parts of every volume.
    pub(crate) entries: &'a [EntryFacts],
    /// Committed entries of the account with their step class.
    pub(crate) steps: &'a [StepMark],
    /// Effective limits per volume.
    pub(crate) limits: &'a BTreeMap<AbsPath, EffectiveRetention>,
    /// Whether undo and redo entries count as steps.
    pub(crate) count_undo_as_op: bool,
    /// Budget summed over all volumes, when set.
    pub(crate) max_size_total: Option<u64>,
    /// Entry ages at the moment of the plan.
    pub(crate) ages: AgeEvaluator<'a>,
    /// Time without an operation after which a session counts as ended
    /// (`nurt-log.session_idle`), measured by the wall clock as the age of an
    /// entry is: a wall clock moved backwards never keeps a session open, and
    /// suspension and power-off count. The entries of a session that has not
    /// ended are exempt from the step and age limits.
    pub(crate) session_idle: Duration,
    /// Account that runs the call; only its entries (and entries without an
    /// account) are expired.
    pub(crate) account: Option<&'a str>,
}

/// Parts of every entry, by number.
type Groups<'a> = BTreeMap<OpId, Vec<&'a EntryFacts>>;

pub(crate) fn grouped<'a>(parts: impl Iterator<Item = &'a EntryFacts>) -> Groups<'a> {
    let mut groups: Groups<'a> = BTreeMap::new();
    for part in parts {
        groups.entry(part.op).or_default().push(part);
    }
    groups
}

/// Parts of the entries of the journal. Entries rolled back before their
/// commit are not entries: limits neither expire them nor count their bytes.
fn groups(entries: &[EntryFacts]) -> Groups<'_> {
    grouped(entries.iter().filter(|part| !part.rolled_back))
}

/// Whether the entry belongs to `account`: it was made by it or before the
/// account was recorded. Without a known account every entry is own.
fn is_own(parts: &[&EntryFacts], account: Option<&str>) -> bool {
    let Some(account) = account else {
        return true;
    };
    parts
        .iter()
        .all(|part| part.account.as_deref().is_none_or(|owner| owner == account))
}

/// Whether an entry, given by its parts, lies in the scope of a call: of
/// every account, of `account`, or of the entries of `account` made by
/// `session` (every entry of the account without a session).
pub(crate) fn in_log_scope(
    scope: LogScope,
    session: Option<&SessionId>,
    parts: &[&EntryFacts],
    account: Option<&str>,
) -> bool {
    match scope {
        LogScope::AllAccounts => true,
        LogScope::Account => is_own(parts, account),
        LogScope::Session => {
            is_own(parts, account)
                && session.is_none_or(|session| {
                    parts
                        .iter()
                        .all(|part| part.session.as_deref() == Some(session.0.as_str()))
                })
        }
    }
}

/// Whether limits may expire the entry: every part is expirable and none
/// is pinned.
fn removable(parts: &[&EntryFacts]) -> bool {
    parts
        .iter()
        .all(|part| expirable(part.state) && !part.pinned)
}

/// Entries to expire, in removal order.
pub(crate) fn plan(input: &ExpiryInput<'_>) -> Vec<ExpiredEntry> {
    let groups = groups(input.entries);
    let own: Groups<'_> = groups
        .iter()
        .filter(|(_, parts)| is_own(parts, input.account))
        .map(|(op, parts)| (*op, parts.clone()))
        .collect();
    let mut plan = Vec::new();
    let mut taken = BTreeSet::new();
    let distances = Distances::new(input.steps, input.count_undo_as_op);
    let active = active_sessions(&own, input);
    for (op, parts) in &own {
        if !removable(parts) || in_active_session(parts, &active) {
            continue;
        }
        let reason = parts
            .iter()
            .find_map(|part| overdue(part, &distances, input));
        if let Some(reason) = reason {
            plan.push(ExpiredEntry { op: *op, reason });
            taken.insert(*op);
        }
    }
    let mut held = held_bytes(&groups, &taken);
    for (volume, limits) in input.limits {
        if let Some(budget) = limits.max_size_bytes {
            let keep_oversize = limits.oversize.value == Oversize::Keep;
            let over =
                |held: &BTreeMap<AbsPath, u64>| held.get(volume).copied().unwrap_or(0) > budget;
            let victim = |part: &EntryFacts| {
                &part.volume == volume && !(keep_oversize && part.bytes_held > budget)
            };
            evict(&own, &mut held, &mut taken, &mut plan, over, victim);
        }
    }
    if let Some(total) = input.max_size_total {
        let over = |held: &BTreeMap<AbsPath, u64>| held.values().sum::<u64>() > total;
        evict(&own, &mut held, &mut taken, &mut plan, over, |_| true);
    }
    plan
}

/// Entries of the account that the step and age limits cannot expire yet:
/// they can be removed, and the session that made them has not ended.
pub(crate) fn in_active_sessions(input: &ExpiryInput<'_>) -> BTreeSet<OpId> {
    let groups = groups(input.entries);
    let own: Groups<'_> = groups
        .iter()
        .filter(|(_, parts)| is_own(parts, input.account))
        .map(|(op, parts)| (*op, parts.clone()))
        .collect();
    let active = active_sessions(&own, input);
    own.iter()
        .filter(|(_, parts)| removable(parts) && in_active_session(parts, &active))
        .map(|(op, _)| *op)
        .collect()
}

/// Sessions that have not ended: the newest entry of the session is younger
/// than `nurt-log.session_idle`. The entries of such a session stay undoable
/// whatever their number and age; the limits apply to them after the session
/// ends. Entries without a session belong to no session.
fn active_sessions<'a>(own: &'a Groups<'a>, input: &ExpiryInput<'_>) -> BTreeSet<&'a str> {
    let mut idle: BTreeMap<&str, Duration> = BTreeMap::new();
    for part in own.values().flatten() {
        let Some(session) = part.session.as_deref() else {
            continue;
        };
        if !expirable(part.state) && part.state != EntryState::Prepared {
            continue;
        }
        let age = input.ages.age(AgeClock::Wall, &part.basis);
        idle.entry(session)
            .and_modify(|least| *least = (*least).min(age))
            .or_insert(age);
    }
    idle.into_iter()
        .filter(|(_, least)| *least < input.session_idle)
        .map(|(session, _)| session)
        .collect()
}

/// Whether an entry belongs to a session that has not ended.
fn in_active_session(parts: &[&EntryFacts], active: &BTreeSet<&str>) -> bool {
    parts.iter().any(|part| {
        part.session
            .as_deref()
            .is_some_and(|session| active.contains(session))
    })
}

fn overdue(
    part: &EntryFacts,
    distances: &Distances,
    input: &ExpiryInput<'_>,
) -> Option<ExpiryReason> {
    let limits = input.limits.get(&part.volume)?;
    if let StepLimit::Limited(max) = limits.max_ops.value
        && distances.after(part.op) >= u64::from(max)
    {
        return Some(ExpiryReason::Ops);
    }
    if let AgeLimit::Limited(max) = limits.max_age.value
        && input.ages.age(limits.age_clock.value, &part.basis) >= max.as_std()
    {
        return Some(ExpiryReason::Time);
    }
    None
}

fn held_bytes(groups: &Groups<'_>, taken: &BTreeSet<OpId>) -> BTreeMap<AbsPath, u64> {
    let mut held: BTreeMap<AbsPath, u64> = BTreeMap::new();
    for (op, parts) in groups {
        if taken.contains(op) {
            continue;
        }
        for part in parts.iter().filter(|part| holds_space(part.state)) {
            let sum = held.entry(part.volume.clone()).or_default();
            *sum = sum.saturating_add(part.bytes_held);
        }
    }
    held
}

/// Expires the oldest removable entries with a part accepted by `victim`
/// while `over` holds.
fn evict(
    groups: &Groups<'_>,
    held: &mut BTreeMap<AbsPath, u64>,
    taken: &mut BTreeSet<OpId>,
    plan: &mut Vec<ExpiredEntry>,
    over: impl Fn(&BTreeMap<AbsPath, u64>) -> bool,
    victim: impl Fn(&EntryFacts) -> bool,
) {
    for (op, parts) in groups {
        if !over(held) {
            return;
        }
        if taken.contains(op) || !removable(parts) || !parts.iter().any(|part| victim(part)) {
            continue;
        }
        for part in parts {
            if let Some(sum) = held.get_mut(&part.volume) {
                *sum = sum.saturating_sub(part.bytes_held);
            }
        }
        taken.insert(*op);
        plan.push(ExpiredEntry {
            op: *op,
            reason: ExpiryReason::Size,
        });
    }
}

/// Configuration, clock and entries read once for a retention call.
pub(crate) struct Snapshot {
    /// Merged configuration.
    pub(crate) resolved: Resolved,
    /// Limits of the live sessions.
    pub(crate) runtime: Option<RuntimeLimits>,
    /// Clock readings of the call.
    pub(crate) now: ClockStamp,
    /// Persisted age state.
    pub(crate) age: AgeState,
    /// Volumes of the journal.
    pub(crate) volumes: Vec<VolumeFacts>,
    /// Entry parts of every volume.
    pub(crate) entries: Vec<EntryFacts>,
    /// Account that runs the call, when the store tells it.
    pub(crate) account: Option<String>,
    /// Committed entries of the account.
    pub(crate) steps: Vec<StepMark>,
}

impl Snapshot {
    /// Reads the state of the store.
    ///
    /// # Errors
    ///
    /// Returns `E_CONFIG` for an invalid configuration and `E_IO` when the
    /// store cannot be read.
    pub(crate) fn load(store: &dyn RetentionStore) -> Result<Self> {
        Self::read(store, false)
    }

    /// Reads the state of the store for an expiry review, which expires only
    /// the entries of the account: the entries of other accounts are read as
    /// [`RetentionStore::review_entries`] gives them.
    ///
    /// # Errors
    ///
    /// As [`Snapshot::load`].
    pub(crate) fn load_for_review(store: &dyn RetentionStore) -> Result<Self> {
        Self::read(store, true)
    }

    fn read(store: &dyn RetentionStore, review: bool) -> Result<Self> {
        let resolved = resolve_config(store)?;
        let now = store.clock();
        let runtime = runtime_limits(store, &resolved, &now)?;
        let age = match store.read_file(Area::State, AGE_STATE_FILE)? {
            Some(content) => AgeState::decode(&content).unwrap_or_default(),
            None => AgeState::default(),
        };
        let volumes = store.volumes()?;
        let mut entries = Vec::new();
        for volume in &volumes {
            entries.extend(if review {
                store.review_entries(&volume.mount)?
            } else {
                store.entries(&volume.mount)?
            });
        }
        Ok(Self {
            resolved,
            runtime,
            now,
            age,
            volumes,
            entries,
            steps: store.steps()?,
            account: store.account_id(),
        })
    }

    /// Resolver of the snapshot configuration.
    pub(crate) fn resolver(&self) -> RetentionResolver<'_> {
        RetentionResolver::new(&self.resolved, self.runtime.as_ref())
    }

    /// Effective limits of every volume.
    ///
    /// A budget given as a share of free space is computed from the free
    /// bytes of the volume plus the bytes held by the journal there (`F + J`),
    /// so that the journal does not shrink its own budget by growing.
    pub(crate) fn limits(&self) -> BTreeMap<AbsPath, EffectiveRetention> {
        let resolver = self.resolver();
        self.volumes
            .iter()
            .map(|volume| {
                let key = volume.mount.to_language_string();
                let held = self
                    .entries
                    .iter()
                    .filter(|part| {
                        part.volume == volume.mount && !part.rolled_back && holds_space(part.state)
                    })
                    .fold(0_u64, |sum, part| sum.saturating_add(part.bytes_held));
                let input = ResolutionInput {
                    mount: &key,
                    capacity: volume.capacity,
                    free_with_log: volume.free.saturating_add(held),
                };
                (volume.mount.clone(), resolver.resolve(&input))
            })
            .collect()
    }

    /// Expiry plan under `limits`.
    pub(crate) fn plan(&self, limits: &BTreeMap<AbsPath, EffectiveRetention>) -> Vec<ExpiredEntry> {
        plan(&self.input(limits))
    }

    /// Entries of the account that the step and age limits do not expire
    /// yet, because the session that made them has not ended.
    pub(crate) fn in_active_sessions(
        &self,
        limits: &BTreeMap<AbsPath, EffectiveRetention>,
    ) -> BTreeSet<OpId> {
        in_active_sessions(&self.input(limits))
    }

    /// Seconds without an operation after which a session has ended.
    pub(crate) fn session_idle_secs(&self) -> u64 {
        self.resolved.config.nurt_log.session_idle.as_std().as_secs()
    }

    /// Input of the expiry plan: entries, steps, `limits` and the settings of
    /// `[nurt-trash]` and `[nurt-log]`.
    fn input<'a>(&'a self, limits: &'a BTreeMap<AbsPath, EffectiveRetention>) -> ExpiryInput<'a> {
        let trash = &self.resolved.config.nurt_trash;
        let log = &self.resolved.config.nurt_log;
        ExpiryInput {
            entries: &self.entries,
            steps: &self.steps,
            limits,
            count_undo_as_op: log.count_undo_as_op,
            max_size_total: match trash.max_size_total {
                ByteLimit::Bytes(size) => Some(size.bytes()),
                ByteLimit::Unlimited => None,
            },
            ages: AgeEvaluator::new(&self.age, &self.now),
            session_idle: log.session_idle.as_std(),
            account: self.account.as_deref(),
        }
    }

    /// Expires the planned entries and records the clock observation.
    ///
    /// # Errors
    ///
    /// Returns `E_IO` when an entry cannot be reclaimed.
    pub(crate) fn execute(
        &mut self,
        store: &dyn RetentionStore,
        plan: &[ExpiredEntry],
    ) -> Result<u64> {
        Ok(self.reclaim(store, plan, Busy::Fail)?.bytes)
    }

    /// Expires the planned entries that no other holder keeps locked and
    /// records the clock observation. An entry whose lock is held is left
    /// for a later pass and named in the result.
    ///
    /// # Errors
    ///
    /// Returns `E_IO` when an entry cannot be reclaimed.
    pub(crate) fn execute_free(
        &mut self,
        store: &dyn RetentionStore,
        plan: &[ExpiredEntry],
    ) -> Result<Reclaimed> {
        self.reclaim(store, plan, Busy::Skip)
    }

    /// Discards the rolled-back entries over `history_keep`, expires the
    /// planned entries under the `busy` policy and records the clock
    /// observation.
    ///
    /// # Errors
    ///
    /// Returns `E_IO` when an entry cannot be reclaimed or the clock state
    /// cannot be written.
    fn reclaim(
        &mut self,
        store: &dyn RetentionStore,
        plan: &[ExpiredEntry],
        busy: Busy,
    ) -> Result<Reclaimed> {
        let history_keep = self.resolved.config.nurt_log.history_keep;
        discard_rolled_back(store, &self.entries, history_keep)?;
        let reclaimed = execute(store, &self.entries, plan, history_keep, busy)?;
        self.age.observe(&self.now);
        store.write_file(Area::State, AGE_STATE_FILE, &self.age.encode()?)?;
        Ok(reclaimed)
    }
}

/// Merges the configuration layers of the store.
///
/// # Errors
///
/// Returns `E_CONFIG` naming the key, level and file of an invalid value.
pub(crate) fn resolve_config(store: &dyn RetentionStore) -> Result<Resolved> {
    resolve(&store.config_layers(), store.project_trusted())
        .map_err(|error| Error::new(ErrorCode::Config, error.to_string()))
}

/// Volumes selected by a `volume` parameter: all volumes, or the volume
/// whose mount point is the longest prefix of the path.
///
/// # Errors
///
/// Returns `E_NOT_FOUND` when no volume contains the path.
pub(crate) fn select_volumes<'a>(
    volumes: &'a [VolumeFacts],
    path: Option<&AbsPath>,
) -> Result<Vec<&'a VolumeFacts>> {
    let Some(path) = path else {
        return Ok(volumes.iter().collect());
    };
    volumes
        .iter()
        .filter(|volume| path.starts_with(&volume.mount))
        .max_by_key(|volume| volume.mount.as_path().components().count())
        .map(|volume| vec![volume])
        .ok_or_else(|| {
            Error::new(
                ErrorCode::NotFound,
                format!("no trash volume contains {path}; omit volume to select all volumes"),
            )
        })
}

/// What a reclaim does with an entry whose lock another holder keeps beyond
/// the lock timeout.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Busy {
    /// The reclaim ends with `E_IN_USE`.
    Fail,
    /// The entry is left for a later pass.
    Skip,
}

/// Result of a reclaim.
#[derive(Debug, Default)]
pub(crate) struct Reclaimed {
    /// Logical bytes released.
    pub(crate) bytes: u64,
    /// Entries left alone because another holder kept their lock.
    pub(crate) skipped: BTreeSet<OpId>,
}

/// Takes the lock of every part of an entry; `None` when another holder
/// keeps one of the locks beyond the lock timeout and `busy` allows the
/// entry to be skipped.
fn lock_parts(
    store: &dyn RetentionStore,
    parts: &[&EntryFacts],
    busy: Busy,
) -> Result<Option<Vec<Box<dyn FileLock>>>> {
    let mut locks = Vec::with_capacity(parts.len());
    for part in parts {
        match store.lock_entry(&part.volume, part.op) {
            Ok(lock) => locks.push(lock),
            Err(error) if busy == Busy::Skip && error.code() == ErrorCode::InUse => {
                return Ok(None);
            }
            Err(error) => return Err(error),
        }
    }
    Ok(Some(locks))
}

/// Reclaims the planned entries: every part is moved to `reap/`, then
/// tombstones are written and the data is removed. Returns the logical
/// bytes released and the entries skipped under [`Busy::Skip`].
fn execute(
    store: &dyn RetentionStore,
    entries: &[EntryFacts],
    plan: &[ExpiredEntry],
    history_keep: u32,
    busy: Busy,
) -> Result<Reclaimed> {
    let groups = grouped(entries.iter());
    let mut bytes: u64 = 0;
    let mut skipped = BTreeSet::new();
    let mut touched = BTreeSet::new();
    for expired in plan {
        let parts = groups
            .get(&expired.op)
            .map(Vec::as_slice)
            .unwrap_or_default();
        // A holder of the lock of a part is reclaiming the entry or still
        // uses it: the entry is left to that holder or to a later pass.
        let Some(locks) = lock_parts(store, parts, busy)? else {
            skipped.insert(expired.op);
            continue;
        };
        let mut moved = Vec::with_capacity(parts.len());
        for part in parts {
            match store.begin_reap(&part.volume, part.op, expired.reason) {
                Ok(()) => moved.push(part),
                // Another process reclaimed the entry after the plan was made:
                // nothing is left to do for this part.
                Err(error) if error.code() == ErrorCode::LogNoop => continue,
                Err(error) => return Err(error),
            }
            store.hit(FailPoint::ReclaimMoved)?;
        }
        for part in moved {
            finish(store, part, expired.reason)?;
            bytes = bytes.saturating_add(part.bytes_held);
            touched.insert(&part.volume);
        }
        drop(locks);
    }
    for volume in touched {
        tomb::prune(store, volume, history_keep)?;
    }
    Ok(Reclaimed { bytes, skipped })
}

/// Removes what entries rolled back before their commit left behind. They
/// are not entries, so no tombstone is written and nothing is reported as
/// expired.
fn discard_rolled_back(
    store: &dyn RetentionStore,
    entries: &[EntryFacts],
    history_keep: u32,
) -> Result<()> {
    let plan: Vec<ExpiredEntry> = grouped(entries.iter())
        .into_iter()
        .filter(|(_, parts)| parts.iter().all(|part| part.rolled_back))
        .map(|(op, _)| ExpiredEntry {
            op,
            reason: ExpiryReason::Space,
        })
        .collect();
    if plan.is_empty() {
        return Ok(());
    }
    execute(store, entries, &plan, history_keep, Busy::Skip)?;
    Ok(())
}

fn finish(store: &dyn RetentionStore, part: &EntryFacts, reason: ExpiryReason) -> Result<()> {
    if !part.rolled_back {
        tomb::write(store, &part.volume, &Tombstone::of(part, reason))?;
    }
    store.remove_reaped(&part.volume, part.op)
}

/// Number of lock files per volume that an expiry pass examines for removal,
/// so that the time of a pass does not grow with the number of orphans.
pub(crate) const ORPHAN_LOCKS_PER_PASS: usize = 512;

/// Removes the lock files that belong to no entry from the journals of
/// `volumes`, examining at most `limit` files in each. The removal is housekeeping: a
/// journal that cannot be listed is left for a later pass and never fails the
/// call. Returns the number of files removed.
fn discard_orphan_locks<'a>(
    store: &dyn RetentionStore,
    volumes: impl IntoIterator<Item = &'a VolumeFacts>,
    limit: usize,
) -> usize {
    volumes
        .into_iter()
        .filter_map(|volume| store.discard_orphan_locks(&volume.mount, limit).ok())
        .sum()
}

/// Expires entries over any limit (steps, age, size) and removes the lock
/// files that belong to no entry, at most [`ORPHAN_LOCKS_PER_PASS`] per volume.
///
/// # Errors
///
/// Returns `E_CONFIG` for an invalid configuration and `E_IO` when the
/// store cannot be read or an entry cannot be reclaimed.
pub(crate) fn sweep_store(store: &dyn RetentionStore) -> Result<SweepReport> {
    let mut snapshot = Snapshot::load_for_review(store)?;
    let limits = snapshot.limits();
    let mut expired = snapshot.plan(&limits);
    let reclaimed = snapshot.execute_free(store, &expired)?;
    discard_orphan_locks(store, &snapshot.volumes, ORPHAN_LOCKS_PER_PASS);
    expired.retain(|entry| !reclaimed.skipped.contains(&entry.op));
    Ok(SweepReport {
        expired,
        bytes: reclaimed.bytes,
    })
}

/// Entries a purge releases, in ascending order: the committed, partial and
/// undone entries of the selected volumes that the selector names.
fn purge_selection(snapshot: &Snapshot, request: &PurgeRequest) -> Result<Vec<OpId>> {
    let selected: BTreeSet<AbsPath> = select_volumes(&snapshot.volumes, request.volume.as_ref())?
        .into_iter()
        .map(|volume| volume.mount.clone())
        .collect();
    let chosen = |op: OpId| match &request.selector {
        PurgeSelector::All => true,
        PurgeSelector::UpTo(last) => op <= *last,
        PurgeSelector::Ids(ids) => ids.contains(&op),
    };
    // The scope is decided for the whole entry, on every volume it spans, and
    // before the selector: a number that another account or session holds
    // never matches. The preview and the release share this function, so the
    // preview shows what the release takes and no more.
    let groups = grouped(snapshot.entries.iter());
    let account = snapshot.account.as_deref();
    let in_scope = |parts: &[&EntryFacts]| {
        in_log_scope(request.scope, request.session.as_ref(), parts, account)
    };
    Ok(snapshot
        .entries
        .iter()
        .filter(|part| {
            selected.contains(&part.volume)
                && !part.rolled_back
                && expirable(part.state)
                && chosen(part.op)
                && groups.get(&part.op).is_some_and(|parts| in_scope(parts))
        })
        .map(|part| part.op)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect())
}

/// Facts of an entry that a purge would release.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PurgeFacts {
    /// Operation number.
    pub(crate) op: OpId,
    /// Account that made the operation.
    pub(crate) account: Option<String>,
    /// The entry belongs to the account that runs the call.
    pub(crate) own: bool,
    /// Commit time.
    pub(crate) time: WallTime,
    /// Number of items.
    pub(crate) files: u64,
    /// Logical bytes the release frees, as [`purge_store`] reports them.
    pub(crate) bytes: u64,
    /// Some part of the entry is pinned.
    pub(crate) pinned: bool,
}

/// The entries [`purge_store`] would release for the request, with the bytes
/// it would free, without releasing anything.
///
/// # Errors
///
/// Returns `E_NOT_FOUND` when no volume contains the requested path and
/// `E_IO` when the journal cannot be read.
pub(crate) fn purge_plan_store(
    store: &dyn RetentionStore,
    request: &PurgeRequest,
) -> Result<Vec<PurgeFacts>> {
    let snapshot = Snapshot::load(store)?;
    let released = purge_selection(&snapshot, request)?;
    let groups = grouped(snapshot.entries.iter());
    Ok(released
        .into_iter()
        .filter_map(|op| {
            let parts = groups.get(&op)?;
            let first = parts.first()?;
            Some(PurgeFacts {
                op,
                account: parts.iter().find_map(|part| part.account.clone()),
                own: is_own(parts, snapshot.account.as_deref()),
                time: first.time,
                files: parts.iter().map(|part| part.files).max().unwrap_or(0),
                bytes: parts
                    .iter()
                    .fold(0_u64, |sum, part| sum.saturating_add(part.bytes_held)),
                pinned: parts.iter().any(|part| part.pinned),
            })
        })
        .collect())
}

/// Releases the selected entries immediately, pinned entries included.
///
/// An entry spanning several volumes is released on all of them. The
/// release is recorded in the operation index; it creates no entry and
/// consumes no step.
///
/// # Errors
///
/// Returns `E_NOT_FOUND` when no volume contains the requested path and
/// `E_IO` when an entry cannot be reclaimed.
pub(crate) fn purge_store(
    store: &dyn RetentionStore,
    request: &PurgeRequest,
) -> Result<PurgeOutcome> {
    let mut snapshot = Snapshot::load(store)?;
    let released = purge_selection(&snapshot, request)?;
    let plan: Vec<ExpiredEntry> = released
        .iter()
        .map(|op| ExpiredEntry {
            op: *op,
            reason: ExpiryReason::Purge,
        })
        .collect();
    let bytes = snapshot.execute(store, &plan)?;
    let selected = select_volumes(&snapshot.volumes, request.volume.as_ref())?;
    discard_orphan_locks(store, selected, usize::MAX);
    store.audit(&serde_json::json!({
        "event": "trash.purge",
        "time": snapshot.now.wall,
        "released": released,
        "bytes": bytes,
    }))?;
    Ok(PurgeOutcome { released, bytes })
}

/// Completes the reclaim of an entry moved to `reap/<N>`: writes its
/// tombstones and removes its data on every volume, each part under the lock
/// of the entry. Idempotent: an entry
/// whose reclaim is complete yields the reason of its tombstone.
///
/// A part moved without a recorded reason is reported as reclaimed for
/// space, the only reclaim that does not go through retention.
///
/// # Errors
///
/// Returns `E_LOG_NOOP` when the entry is neither being reclaimed nor
/// expired, and `E_IO` when it cannot be completed.
pub(crate) fn complete_reap_store(store: &dyn RetentionStore, op: OpId) -> Result<ExpiredEntry> {
    let volumes = store.volumes()?;
    let history_keep = resolve_config(store)?.config.nurt_log.history_keep;
    let mut reason = None;
    for volume in &volumes {
        for part in store.entries(&volume.mount)? {
            if part.op == op && part.state == EntryState::Expiring {
                let _lock = store.lock_entry(&volume.mount, op)?;
                let part_reason = part.reason.unwrap_or(ExpiryReason::Space);
                finish(store, &part, part_reason)?;
                tomb::prune(store, &volume.mount, history_keep)?;
                reason = Some(part_reason);
            }
        }
    }
    if reason.is_none() {
        for volume in &volumes {
            if let Some(tombstone) = tomb::read(store, &volume.mount, op)? {
                reason = Some(tombstone.reason);
                break;
            }
        }
    }
    reason
        .map(|reason| ExpiredEntry { op, reason })
        .ok_or_else(|| {
            Error::new(
                ErrorCode::LogNoop,
                format!(
                    "entry {} is not being reclaimed; list entries with history",
                    op.0
                ),
            )
        })
}

/// Expires the entries of the journal store over any limit (steps, age,
/// size); the expiry pass of `LogStore::sweep` and the step of
/// `LogStore::recover` that follows recovery. The recovery before the
/// first transaction of a process does not run it.
///
/// # Errors
///
/// Returns `E_CONFIG` for an invalid configuration, `E_IN_USE` or `E_IO`
/// when an entry lock cannot be taken, and `E_IO` when a journal directory
/// cannot be read or an entry cannot be reclaimed.
pub(crate) fn sweep(ctx: &LogCtx) -> Result<SweepReport> {
    sweep_store(&CtxStore(ctx))
}

/// The expiry review of the start of a program: as [`sweep`], unless a review
/// ended less than the review interval of the journal (`LogBuilder::review_interval`)
/// ago and nothing it depended on changed (see [`review`]), in which case
/// nothing is read and nothing expires. A zero interval always reviews. A
/// review that ran is recorded.
///
/// # Errors
///
/// As [`sweep`].
pub(crate) fn sweep_if_due(ctx: &LogCtx) -> Result<SweepReport> {
    let store = CtxStore(ctx);
    let interval = ctx.settings.review_interval;
    if review::is_fresh(&store, interval) {
        return Ok(SweepReport::default());
    }
    let report = sweep_store(&store)?;
    if !interval.is_zero() {
        // A record that cannot be written only makes the next start review.
        review::record(&store).ok();
    }
    Ok(report)
}

/// The expiry review after a commit: as [`sweep`] when the review interval
/// has passed since the last review, otherwise nothing. Unlike
/// [`sweep_if_due`] it does not compare the operation index, which the commit
/// itself changes. A zero interval never reviews. A review that ran
/// is recorded.
///
/// # Errors
///
/// As [`sweep`].
pub(crate) fn sweep_after_commit(ctx: &LogCtx) -> Result<SweepReport> {
    let store = CtxStore(ctx);
    let interval = ctx.settings.review_interval;
    if interval.is_zero() || review::is_recent(&store, interval) {
        return Ok(SweepReport::default());
    }
    let report = sweep_store(&store)?;
    // A record that cannot be written only makes the next commit review.
    review::record(&store).ok();
    Ok(report)
}

/// Completes the reclaim of an entry of the journal store moved to
/// `reap/<N>`, under the lock of the entry; idempotent. Used by recovery and
/// by reclaim for space.
///
/// # Errors
///
/// Returns `E_LOG_NOOP` when the entry is neither being reclaimed nor
/// expired, `E_IN_USE` when another process holds the entry lock and `E_IO`
/// when the reclaim cannot be completed.
pub(crate) fn complete_reap(ctx: &LogCtx, op: OpId) -> Result<ExpiredEntry> {
    complete_reap_store(&CtxStore(ctx), op)
}

/// Releases entries of the journal store immediately (`trash.purge`).
///
/// # Errors
///
/// Returns `E_NOT_FOUND` when no journal volume contains the requested path
/// and `E_IO` when an entry cannot be reclaimed or the audit record cannot be
/// written.
pub(crate) fn purge(ctx: &LogCtx, request: &PurgeRequest) -> Result<PurgeOutcome> {
    purge_store(&CtxStore(ctx), request)
}

/// The entries `trash.purge` would release, without releasing them.
///
/// # Errors
///
/// Returns `E_NOT_FOUND` when no journal volume contains the requested path
/// and `E_IO` when the journal cannot be read.
pub(crate) fn purge_plan(ctx: &LogCtx, request: &PurgeRequest) -> Result<Vec<PurgeFacts>> {
    purge_plan_store(&CtxStore(ctx), request)
}

/// Decision of the size budget for new journal data on one volume.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum BudgetAdmission {
    /// The data fits after the listed entries expire, oldest first.
    Fits {
        /// Entries to expire for size before the data is kept.
        victims: Vec<OpId>,
    },
    /// The operation exceeds the budget or the single-operation limit and
    /// `oversize = skip`: it runs without preservation, marked
    /// `too_large_for_trash`, and no entry expires.
    TooLarge {
        /// Logical size of the operation.
        size: u64,
        /// Limit it exceeds.
        limit: u64,
    },
}

/// Checks new journal data of an operation against the size limits of a
/// volume.
///
/// `entries` are the entry parts of the volume, `extra` the bytes the
/// journal will additionally hold and `op_size` the logical size of the
/// operation. The data fits when `bytes_held + extra` stays within the
/// budget after the oldest removable entries expire. With `oversize =
/// keep` an operation larger than the budget is kept and every other
/// removable entry expires first.
pub(crate) fn budget_admission(
    entries: &[EntryFacts],
    extra: u64,
    op_size: u64,
    limits: &EffectiveRetention,
) -> BudgetAdmission {
    budget_admission_for(entries, extra, op_size, limits, None, &[])
}

/// As [`budget_admission`], expiring only the entries of `account` and the
/// entries without an account, as the passes of retention do: the journal
/// directory of a volume is shared by every account, and the bytes of all of
/// them count against the budget. The entries `protected` are never expired:
/// they are the sources of the undo that asks, which still reads them.
pub(crate) fn budget_admission_for(
    entries: &[EntryFacts],
    extra: u64,
    op_size: u64,
    limits: &EffectiveRetention,
    account: Option<&str>,
    protected: &[OpId],
) -> BudgetAdmission {
    if let ByteLimit::Bytes(limit) = limits.max_op_size.value
        && op_size > limit.bytes()
    {
        return BudgetAdmission::TooLarge {
            size: op_size,
            limit: limit.bytes(),
        };
    }
    let Some(budget) = limits.max_size_bytes else {
        return BudgetAdmission::Fits {
            victims: Vec::new(),
        };
    };
    if op_size > budget && limits.oversize.value == Oversize::Skip {
        return BudgetAdmission::TooLarge {
            size: op_size,
            limit: budget,
        };
    }
    let groups = groups(entries);
    let mut held: u64 = entries
        .iter()
        .filter(|part| !part.rolled_back && holds_space(part.state))
        .map(|part| part.bytes_held)
        .sum();
    let mut victims = Vec::new();
    for (op, parts) in &groups {
        if held.saturating_add(extra) <= budget {
            break;
        }
        if removable(parts) && is_own(parts, account) && !protected.contains(op) {
            held = held.saturating_sub(parts.iter().map(|part| part.bytes_held).sum());
            victims.push(*op);
        }
    }
    BudgetAdmission::Fits { victims }
}

/// Note `trash_oversize` shown by a preview when the operation exceeds
/// the size budget or the single-operation limit; the smaller exceeded
/// limit is reported.
pub(crate) fn oversize_note(op_size: u64, limits: &EffectiveRetention) -> Option<LogNotable> {
    let single = match limits.max_op_size.value {
        ByteLimit::Bytes(limit) => Some(limit.bytes()),
        ByteLimit::Unlimited => None,
    };
    [limits.max_size_bytes, single]
        .into_iter()
        .flatten()
        .filter(|limit| op_size > *limit)
        .min()
        .map(|limit| LogNotable::TrashOversize {
            size: op_size,
            limit,
        })
}

/// Reserves room in the size budget of the volume mounted at `mount` for an
/// operation that will keep `extra` bytes of previous content, expiring the
/// oldest removable entries first.
///
/// The entries of the volume are read only when a size budget is set and the
/// operation does not already exceed a limit, so a journal without a budget
/// pays nothing at admission. Entries are expired in the same way as by
/// [`sweep`], with the reason `size`.
///
/// # Errors
///
/// Returns `E_CONFIG` for an invalid configuration, `E_IN_USE` or `E_IO` when
/// an entry lock cannot be taken, and `E_IO` when the entries cannot be read
/// or reclaimed.
pub(crate) fn admit_size(
    ctx: &LogCtx,
    mount: &AbsPath,
    extra: u64,
    op_size: u64,
    limits: &EffectiveRetention,
    protected: &[OpId],
) -> Result<BudgetAdmission> {
    let limits_only = budget_admission(&[], extra, op_size, limits);
    if limits.max_size_bytes.is_none() || matches!(limits_only, BudgetAdmission::TooLarge { .. }) {
        return Ok(limits_only);
    }
    let store = CtxStore(ctx);
    let entries = store.entries(mount)?;
    let account = store.account_id();
    let admission = budget_admission_for(
        &entries,
        extra,
        op_size,
        limits,
        account.as_deref(),
        protected,
    );
    if let BudgetAdmission::Fits { victims } = &admission
        && !victims.is_empty()
    {
        let plan: Vec<ExpiredEntry> = victims
            .iter()
            .map(|op| ExpiredEntry {
                op: *op,
                reason: ExpiryReason::Size,
            })
            .collect();
        let history_keep = resolve_config(&store)?.config.nurt_log.history_keep;
        execute(&store, &entries, &plan, history_keep, Busy::Fail)?;
    }
    Ok(admission)
}

#[cfg(test)]
mod tests {
    use nurt_contracts::config::{ConfigLayer, ConfigLevel};
    use serde_json::{Value, json};

    use super::super::age::EntryTimeBasis;
    use super::super::testing::{GIB, MIB, MemStore, entry, mount, stamp_at};
    use super::*;

    /// Store with the volume `/home` of 500 GiB, 200 GiB free.
    fn store() -> MemStore {
        let store = MemStore::new();
        store.volume("/home", 500 * GIB, 200 * GIB);
        store
    }

    fn sized(op: u64, volume: &str, bytes: u64) -> EntryFacts {
        let mut facts = entry(op, volume);
        facts.bytes_held = bytes;
        facts.bytes_physical = bytes;
        facts
    }

    fn expired(report: &SweepReport) -> Vec<(u64, ExpiryReason)> {
        report
            .expired
            .iter()
            .map(|entry| (entry.op.0, entry.reason))
            .collect()
    }

    /// Effective retention of the volume `/home` for the limits `journal`
    /// given in the user configuration layer.
    fn effective(log: Value) -> EffectiveRetention {
        let values = crate::retention::resolve::config_sections(log);
        let layer = ConfigLayer::new(
            ConfigLevel::User,
            "user.toml",
            values.as_object().cloned().unwrap_or_default(),
        );
        let resolved = resolve(&[layer], false).unwrap();
        RetentionResolver::new(&resolved, None).resolve(&ResolutionInput {
            mount: "/home",
            capacity: 500 * GIB,
            free_with_log: 200 * GIB,
        })
    }

    /// Entry of `session` committed `secs` seconds after the start.
    fn of_session(op: u64, session: Option<&str>, secs: u64) -> EntryFacts {
        let stamp = stamp_at(secs);
        let mut facts = entry(op, "/home");
        facts.session = session.map(str::to_owned);
        facts.time = stamp.wall;
        facts.basis = EntryTimeBasis {
            effective_wall: stamp.wall,
            active_at_commit: stamp.since_boot_active,
            committed: stamp,
        };
        facts
    }

    const HOUR: u64 = 3600;

    #[test]
    fn entries_of_a_session_that_has_not_ended_ignore_the_step_and_age_limits() {
        let store = store();
        for op in 1..=40 {
            store.add(of_session(op, Some("s1"), op), StepKind::Operation);
        }
        store.set_clock(2 * HOUR);
        assert!(
            sweep_store(&store).unwrap().expired.is_empty(),
            "the session made an operation two hours ago and may be undone"
        );
        store.set_clock(5 * HOUR);
        let report = sweep_store(&store).unwrap();
        assert_eq!(report.expired.len(), 40, "the session ended after 4 hours");
    }

    #[test]
    fn only_the_session_that_has_not_ended_is_exempt() {
        let store = store();
        for op in 1..=3 {
            store.add(of_session(op, Some("old"), op * 10), StepKind::Operation);
        }
        store.add(of_session(4, Some("now"), 3 * HOUR), StepKind::Operation);
        store.add(of_session(5, Some("now"), 4 * HOUR), StepKind::Operation);
        store.add(of_session(6, None, 3 * HOUR), StepKind::Operation);
        store.set_clock(5 * HOUR);
        let report = sweep_store(&store).unwrap();
        assert_eq!(
            expired(&report),
            [
                (1, ExpiryReason::Time),
                (2, ExpiryReason::Time),
                (3, ExpiryReason::Time),
                (6, ExpiryReason::Time)
            ]
        );
    }

    /// Checks that the idle time of a session is configurable and zero ends it at once.
    #[test]
    fn the_idle_time_of_a_session_is_configurable_and_zero_ends_it_at_once() {
        let store = store();
        store.add(of_session(1, Some("s1"), HOUR), StepKind::Operation);
        store.set_clock(2 * HOUR);
        store.layer(
            ConfigLevel::User,
            json!({ "nurt-log": { "session_idle": "0s" } }),
        );
        assert_eq!(
            expired(&sweep_store(&store).unwrap()),
            [(1, ExpiryReason::Time)]
        );

        let kept = self::store();
        kept.add(of_session(1, Some("s1"), HOUR), StepKind::Operation);
        kept.set_clock(2 * HOUR);
        kept.layer(
            ConfigLevel::User,
            json!({ "nurt-log": { "session_idle": "90m" } }),
        );
        assert!(sweep_store(&kept).unwrap().expired.is_empty());
    }

    /// Checks that the size budget still applies to a session that has not ended.
    #[test]
    fn the_size_budget_still_applies_to_a_session_that_has_not_ended() {
        let store = store();
        store.layer(
            ConfigLevel::User,
            json!({ "nurt-trash": { "max_size": "2gib" } }),
        );
        for op in 1..=3 {
            let mut facts = of_session(op, Some("s1"), op);
            facts.bytes_held = GIB;
            facts.bytes_physical = GIB;
            store.add(facts, StepKind::Operation);
        }
        store.set_clock(HOUR);
        let report = sweep_store(&store).unwrap();
        assert_eq!(expired(&report), [(1, ExpiryReason::Size)]);
    }

    #[test]
    fn expires_the_oldest_entry_at_the_thirty_first_operation() {
        let store = store();
        store.commit("/home", 1..=31);
        store.set_clock(40);
        let report = sweep_store(&store).unwrap();
        assert_eq!(expired(&report), [(1, ExpiryReason::Ops)]);
        assert_eq!(report.bytes, MIB);
        assert_eq!(store.live("/home"), (2..=31).collect::<Vec<_>>());
        let tombstone = tomb::read(&store, &mount("/home"), OpId(1))
            .unwrap()
            .unwrap();
        assert_eq!(tombstone.reason, ExpiryReason::Ops);
        assert_eq!(tombstone.state, EntryState::Expired);
        assert!(store.locks_taken() >= 1);
        assert!(
            store
                .read_file(Area::State, AGE_STATE_FILE)
                .unwrap()
                .is_some()
        );
        assert!(sweep_store(&store).unwrap().expired.is_empty());
    }

    #[test]
    fn the_sweep_leaves_an_entry_whose_lock_another_process_holds() {
        let store = store();
        store.commit("/home", 1..=32);
        store.set_clock(40);
        store.hold_lock(OpId(1));
        let report = sweep_store(&store).unwrap();
        assert_eq!(expired(&report), [(2, ExpiryReason::Ops)]);
        assert_eq!(report.bytes, MIB);
        assert_eq!(store.live("/home")[0], 1);
        assert!(
            tomb::read(&store, &mount("/home"), OpId(1))
                .unwrap()
                .is_none()
        );
    }

    /// Checks that a purge of an entry whose lock is held ends with in use.
    #[test]
    fn a_purge_of_an_entry_whose_lock_is_held_ends_with_in_use() {
        let store = store();
        store.commit("/home", 1..=3);
        store.hold_lock(OpId(2));
        let request = PurgeRequest {
            volume: None,
            selector: PurgeSelector::Ids(vec![OpId(2)]),
            scope: nurt_contracts::log::LogScope::AllAccounts,
            session: None,
        };
        let error = purge_store(&store, &request).unwrap_err();
        assert_eq!(error.code(), ErrorCode::InUse);
        assert!(store.live("/home").contains(&2));
    }

    #[test]
    fn bulk_and_external_operations_count_one_step_each() {
        let store = store();
        let mut bulk = entry(1, "/home");
        bulk.files = 1000;
        store.add(bulk, StepKind::Operation);
        let mut external = entry(2, "/home");
        external.bytes_held = 0;
        store.add(external, StepKind::Operation);
        store.commit("/home", 3..=30);
        assert!(sweep_store(&store).unwrap().expired.is_empty());
        store.commit("/home", [31]);
        assert_eq!(
            expired(&sweep_store(&store).unwrap()),
            [(1, ExpiryReason::Ops)]
        );
    }

    /// Checks that undo counts as a step unless disabled.
    #[test]
    fn undo_counts_as_a_step_unless_disabled() {
        let build = || {
            let store = store();
            store.commit("/home", 1..=29);
            let mut undo = entry(30, "/home");
            undo.kind = nurt_contracts::log::OpKind::undo();
            store.add(undo, StepKind::Undo);
            store.commit("/home", [31]);
            store
        };
        let counted = build();
        assert_eq!(
            expired(&sweep_store(&counted).unwrap()),
            [(1, ExpiryReason::Ops)]
        );

        let uncounted = build();
        uncounted.layer(
            ConfigLevel::User,
            json!({ "nurt-log": { "count_undo_as_op": false } }),
        );
        assert!(sweep_store(&uncounted).unwrap().expired.is_empty());
    }

    #[test]
    fn entries_that_count_no_step_do_not_age_others() {
        let store = store();
        store.commit("/home", 1..=29);
        store.add(entry(30, "/home"), StepKind::NotCounted);
        store.commit("/home", [32]);
        assert!(sweep_store(&store).unwrap().expired.is_empty());
        store.commit("/home", [33]);
        assert_eq!(
            expired(&sweep_store(&store).unwrap()),
            [(1, ExpiryReason::Ops)]
        );
    }

    #[test]
    fn expires_entries_that_reach_the_age_limit() {
        let store = store();
        store.commit("/home", [1, 2]);
        store.set_clock(1801);
        assert_eq!(
            expired(&sweep_store(&store).unwrap()),
            [(1, ExpiryReason::Time)]
        );
        assert_eq!(store.live("/home"), [2]);
    }

    /// Checks that size budget expires the oldest entries first.
    #[test]
    fn size_budget_expires_the_oldest_entries_first() {
        let store = store();
        store.layer(
            ConfigLevel::User,
            json!({ "nurt-trash": { "max_size": "20gib" } }),
        );
        for op in 1..=3 {
            store.add(sized(op, "/home", 8 * GIB), StepKind::Operation);
        }
        let report = sweep_store(&store).unwrap();
        assert_eq!(expired(&report), [(1, ExpiryReason::Size)]);
        assert_eq!(report.bytes, 8 * GIB);
    }

    /// Checks that oversize keep protects an entry above the budget.
    #[test]
    fn oversize_keep_protects_an_entry_above_the_budget() {
        let keep = store();
        keep.layer(
            ConfigLevel::User,
            json!({ "nurt-trash": { "max_size": "20gib", "oversize": "keep" } }),
        );
        keep.add(sized(1, "/home", 5 * GIB), StepKind::Operation);
        keep.add(sized(2, "/home", 25 * GIB), StepKind::Operation);
        assert_eq!(
            expired(&sweep_store(&keep).unwrap()),
            [(1, ExpiryReason::Size)]
        );
        assert_eq!(keep.live("/home"), [2]);

        let skip = store();
        skip.layer(
            ConfigLevel::User,
            json!({ "nurt-trash": { "max_size": "20gib" } }),
        );
        skip.add(sized(1, "/home", 5 * GIB), StepKind::Operation);
        skip.add(sized(2, "/home", 25 * GIB), StepKind::Operation);
        assert_eq!(
            expired(&sweep_store(&skip).unwrap()),
            [(1, ExpiryReason::Size), (2, ExpiryReason::Size)]
        );
    }

    /// Checks that volumes have independent budgets.
    #[test]
    fn volumes_have_independent_budgets() {
        let store = store();
        store.volume("/mnt/data", 500 * GIB, 200 * GIB);
        store.layer(
            ConfigLevel::User,
            json!({ "nurt-trash": { "max_size": "10gib" } }),
        );
        store.add(sized(1, "/home", 6 * GIB), StepKind::Operation);
        store.add(sized(2, "/mnt/data", 6 * GIB), StepKind::Operation);
        store.add(sized(3, "/home", 6 * GIB), StepKind::Operation);
        assert_eq!(
            expired(&sweep_store(&store).unwrap()),
            [(1, ExpiryReason::Size)]
        );
        assert_eq!(store.live("/mnt/data"), [2]);
    }

    /// Checks that total budget expires the oldest entry of any volume.
    #[test]
    fn total_budget_expires_the_oldest_entry_of_any_volume() {
        let store = store();
        store.volume("/mnt/data", 500 * GIB, 200 * GIB);
        store.layer(
            ConfigLevel::User,
            json!({ "nurt-trash": { "max_size_total": "10gib" } }),
        );
        store.add(sized(1, "/mnt/data", 6 * GIB), StepKind::Operation);
        store.add(sized(2, "/home", 6 * GIB), StepKind::Operation);
        assert_eq!(
            expired(&sweep_store(&store).unwrap()),
            [(1, ExpiryReason::Size)]
        );
        assert_eq!(store.live("/home"), [2]);
    }

    /// Checks that overdue entries expire before the size budget in a stable order.
    #[test]
    fn overdue_entries_expire_before_the_size_budget_in_a_stable_order() {
        let store = store();
        store.layer(
            ConfigLevel::User,
            json!({ "nurt-log": { "max_ops": 2 }, "nurt-trash": { "max_size": "2gib" } }),
        );
        store.add(sized(1, "/home", GIB), StepKind::Operation);
        store.add(sized(2, "/home", GIB), StepKind::Operation);
        store.add(sized(3, "/home", GIB + GIB / 2), StepKind::Operation);
        let snapshot = Snapshot::load(&store).unwrap();
        let limits = snapshot.limits();
        let first = snapshot.plan(&limits);
        assert_eq!(first, snapshot.plan(&limits));
        assert_eq!(
            first,
            [
                ExpiredEntry {
                    op: OpId(1),
                    reason: ExpiryReason::Ops
                },
                ExpiredEntry {
                    op: OpId(2),
                    reason: ExpiryReason::Size
                },
            ]
        );
    }

    fn owned(op: u64, account: &str) -> EntryFacts {
        let mut facts = entry(op, "/home");
        facts.account = Some(account.to_owned());
        facts
    }

    /// Checks that the step limit of one account does not expire the entries of another.
    #[test]
    fn the_step_limit_of_one_account_does_not_expire_the_entries_of_another() {
        let store = store();
        store.set_account("a");
        store.layer(ConfigLevel::User, json!({ "nurt-log": { "max_ops": 1 } }));
        store.add(owned(1, "b"), StepKind::Operation);
        store.add(owned(2, "a"), StepKind::Operation);
        store.add(owned(3, "a"), StepKind::Operation);
        store.add(entry(4, "/home"), StepKind::Operation);
        store.add(owned(5, "a"), StepKind::Operation);
        let report = sweep_store(&store).unwrap();
        assert_eq!(
            expired(&report),
            [
                (2, ExpiryReason::Ops),
                (3, ExpiryReason::Ops),
                (4, ExpiryReason::Ops)
            ]
        );
        assert_eq!(store.live("/home"), [1, 5]);
    }

    /// Checks that the age limit of one account does not expire the entries of another.
    #[test]
    fn the_age_limit_of_one_account_does_not_expire_the_entries_of_another() {
        let store = store();
        store.set_account("a");
        store.layer(
            ConfigLevel::User,
            json!({ "nurt-log": { "max_ops": "unlimited" }, "nurt-trash": { "max_age": "1h" } }),
        );
        store.add(owned(1, "b"), StepKind::Operation);
        store.add(owned(2, "a"), StepKind::Operation);
        store.set_clock(7200);
        let report = sweep_store(&store).unwrap();
        assert_eq!(expired(&report), [(2, ExpiryReason::Time)]);
        assert_eq!(store.live("/home"), [1]);
    }

    /// Checks that the shared size budget evicts only entries of the account.
    #[test]
    fn the_shared_size_budget_evicts_only_entries_of_the_account() {
        let store = store();
        store.set_account("a");
        store.layer(
            ConfigLevel::User,
            json!({ "nurt-log": { "max_ops": "unlimited" }, "nurt-trash": { "max_size": "1gib" } }),
        );
        let mut foreign = sized(1, "/home", GIB);
        foreign.account = Some("b".to_owned());
        store.add(foreign, StepKind::Operation);
        let mut own = sized(2, "/home", GIB);
        own.account = Some("a".to_owned());
        store.add(own, StepKind::Operation);
        let report = sweep_store(&store).unwrap();
        assert_eq!(expired(&report), [(2, ExpiryReason::Size)]);
        assert_eq!(store.live("/home"), [1]);
    }

    /// Checks that pinned entries survive the step, age and size limits.
    #[test]
    fn pinned_entries_survive_steps_age_and_size() {
        let store = store();
        store.layer(
            ConfigLevel::User,
            json!({ "nurt-trash": { "max_size": "1mib" } }),
        );
        let mut pinned = entry(1, "/home");
        pinned.pinned = true;
        store.add(pinned, StepKind::Operation);
        store.commit("/home", 2..=32);
        store.set_clock(7200);
        let report = sweep_store(&store).unwrap();
        assert!(report.expired.iter().all(|entry| entry.op != OpId(1)));
        assert_eq!(store.live("/home"), [1]);
    }

    /// Checks that an entry on several volumes expires as a whole.
    #[test]
    fn entry_on_several_volumes_expires_as_a_whole() {
        let store = store();
        store.volume("/mnt/data", 500 * GIB, 200 * GIB);
        store.layer(
            ConfigLevel::User,
            json!({ "nurt-trash": { "max_size": "4gib" } }),
        );
        store.add(sized(1, "/home", 5 * GIB), StepKind::Operation);
        store.add(sized(1, "/mnt/data", MIB), StepKind::Operation);
        store.add(sized(2, "/mnt/data", MIB), StepKind::Operation);
        let report = sweep_store(&store).unwrap();
        assert_eq!(expired(&report), [(1, ExpiryReason::Size)]);
        assert_eq!(report.bytes, 5 * GIB + MIB);
        assert_eq!(store.live("/mnt/data"), [2]);
        for volume in ["/home", "/mnt/data"] {
            assert!(
                tomb::read(&store, &mount(volume), OpId(1))
                    .unwrap()
                    .is_some()
            );
        }
    }

    /// Checks that purge releases all entries of a volume.
    #[test]
    fn purge_releases_all_entries_of_a_volume() {
        let store = store();
        store.volume("/mnt/data", 500 * GIB, 200 * GIB);
        store.commit("/home", [1, 3]);
        store.commit("/mnt/data", [2]);
        let mut pinned = entry(4, "/home");
        pinned.pinned = true;
        store.add(pinned, StepKind::Operation);
        let outcome = purge_store(
            &store,
            &PurgeRequest {
                volume: Some(mount("/home/user/project")),
                selector: PurgeSelector::All,
                scope: nurt_contracts::log::LogScope::AllAccounts,
                session: None,
            },
        )
        .unwrap();
        assert_eq!(outcome.released, [OpId(1), OpId(3), OpId(4)]);
        assert_eq!(outcome.bytes, 3 * MIB);
        assert!(store.live("/home").is_empty());
        assert_eq!(store.live("/mnt/data"), [2]);
        let tombstone = tomb::read(&store, &mount("/home"), OpId(4))
            .unwrap()
            .unwrap();
        assert_eq!(tombstone.reason, ExpiryReason::Purge);
        let audit = store.audit_records();
        assert_eq!(audit.len(), 1);
        assert_eq!(audit[0]["event"], "trash.purge");
        assert_eq!(audit[0]["released"], json!([1, 3, 4]));
    }

    /// Checks that purge up to includes the given entry.
    #[test]
    fn purge_up_to_includes_the_given_entry() {
        let store = store();
        store.commit("/home", 1..=5);
        let outcome = purge_store(
            &store,
            &PurgeRequest {
                volume: None,
                selector: PurgeSelector::UpTo(OpId(3)),
                scope: nurt_contracts::log::LogScope::AllAccounts,
                session: None,
            },
        )
        .unwrap();
        assert_eq!(outcome.released, [OpId(1), OpId(2), OpId(3)]);
        assert_eq!(store.live("/home"), [4, 5]);
    }

    /// Checks that purge by id keeps older entries.
    #[test]
    fn purge_by_id_keeps_older_entries() {
        let store = store();
        store.commit("/home", 1..=5);
        let outcome = purge_store(
            &store,
            &PurgeRequest {
                volume: None,
                selector: PurgeSelector::Ids(vec![OpId(4), OpId(9)]),
                scope: nurt_contracts::log::LogScope::AllAccounts,
                session: None,
            },
        )
        .unwrap();
        assert_eq!(outcome.released, [OpId(4)]);
        assert_eq!(store.live("/home"), [1, 2, 3, 5]);
        assert!(store.steps().unwrap().len() == 5);
    }

    /// Entries 1, 2 and 3 of the account `a` (1 and 2 of the session `s1`, 3 of
    /// `s2`) and entries 2 and 4 of the account `b`, for a call of `a`.
    fn two_accounts_and_two_sessions() -> MemStore {
        let store = store();
        store.set_account("a");
        for (op, session) in [(1, "s1"), (2, "s1"), (3, "s2")] {
            let mut facts = owned(op, "a");
            facts.session = Some(session.to_owned());
            store.add(facts, StepKind::Operation);
        }
        for op in [2, 4] {
            let mut facts = owned(op, "b");
            facts.session = Some("other".to_owned());
            store.add(facts, StepKind::Operation);
        }
        store
    }

    /// Builds a purge request for `scope` with `selector`, for `session` when one is given, and for every volume.
    fn scoped(scope: LogScope, session: Option<&str>, selector: PurgeSelector) -> PurgeRequest {
        PurgeRequest {
            volume: None,
            selector,
            scope,
            session: session.map(|id| nurt_contracts::log::SessionId(id.to_owned())),
        }
    }

    /// Checks that the default scope of a purge is the session of the call.
    #[test]
    fn the_default_scope_of_a_purge_is_the_session_of_the_call() {
        let store = two_accounts_and_two_sessions();
        let request = scoped(LogScope::Session, Some("s1"), PurgeSelector::All);
        let plan = purge_plan_store(&store, &request).unwrap();
        assert_eq!(
            plan.iter().map(|facts| facts.op).collect::<Vec<_>>(),
            [OpId(1)],
            "entry 2 belongs to both accounts and to no single session"
        );
        let outcome = purge_store(&store, &request).unwrap();
        assert_eq!(outcome.released, [OpId(1)]);
    }

    /// Checks that the scope account leaves the entries of other accounts and the preview agrees.
    #[test]
    fn the_scope_account_leaves_the_entries_of_other_accounts_and_the_preview_agrees() {
        let store = two_accounts_and_two_sessions();
        let request = scoped(LogScope::Account, Some("s1"), PurgeSelector::All);
        let plan = purge_plan_store(&store, &request).unwrap();
        let outcome = purge_store(&store, &request).unwrap();
        assert_eq!(
            plan.iter().map(|facts| facts.op).collect::<Vec<_>>(),
            outcome.released,
            "the preview shows what the release takes, and no more"
        );
        assert!(
            outcome.released.iter().all(|op| *op != OpId(4)),
            "the entry of the account `b` stays: {:?}",
            outcome.released
        );
    }

    /// Checks that a number that another account holds is never released by an account scope.
    #[test]
    fn a_number_that_another_account_holds_is_never_released_by_an_account_scope() {
        let store = two_accounts_and_two_sessions();
        let request = scoped(
            LogScope::Account,
            None,
            PurgeSelector::Ids(vec![OpId(4)]),
        );
        assert!(purge_plan_store(&store, &request).unwrap().is_empty());
        assert!(purge_store(&store, &request).unwrap().released.is_empty());
    }

    /// Checks that the scope all accounts reaches every entry.
    #[test]
    fn the_scope_all_accounts_reaches_every_entry() {
        let store = two_accounts_and_two_sessions();
        let request = scoped(LogScope::AllAccounts, None, PurgeSelector::All);
        let plan = purge_plan_store(&store, &request).unwrap();
        assert!(plan.iter().any(|facts| facts.op == OpId(4)));
        assert!(
            purge_store(&store, &request)
                .unwrap()
                .released
                .contains(&OpId(4))
        );
    }

    /// Checks that the plan of a purge names the entries and bytes that the purge releases.
    #[test]
    fn the_plan_of_a_purge_names_the_entries_and_bytes_that_the_purge_releases() {
        let store = store();
        store.commit("/home", 1..=5);
        let request = PurgeRequest {
            volume: None,
            selector: PurgeSelector::UpTo(OpId(3)),
            scope: nurt_contracts::log::LogScope::AllAccounts,
            session: None,
        };
        let plan = purge_plan_store(&store, &request).unwrap();
        assert_eq!(
            plan.iter().map(|facts| facts.op).collect::<Vec<_>>(),
            [OpId(1), OpId(2), OpId(3)]
        );
        assert_eq!(
            store.live("/home"),
            [1, 2, 3, 4, 5],
            "the plan releases nothing"
        );
        let outcome = purge_store(&store, &request).unwrap();
        assert_eq!(
            plan.iter().map(|facts| facts.op).collect::<Vec<_>>(),
            outcome.released
        );
        assert_eq!(
            plan.iter().map(|facts| facts.bytes).sum::<u64>(),
            outcome.bytes
        );
        let error = purge_plan_store(
            &store,
            &PurgeRequest {
                volume: Some(mount("/srv")),
                selector: PurgeSelector::All,
                scope: nurt_contracts::log::LogScope::AllAccounts,
                session: None,
            },
        )
        .unwrap_err();
        assert_eq!(error.code(), ErrorCode::NotFound);
    }

    /// Checks that purge of an unknown volume is not found.
    #[test]
    fn purge_of_an_unknown_volume_is_not_found() {
        let store = store();
        let error = purge_store(
            &store,
            &PurgeRequest {
                volume: Some(mount("/srv")),
                selector: PurgeSelector::All,
                scope: nurt_contracts::log::LogScope::AllAccounts,
                session: None,
            },
        )
        .unwrap_err();
        assert_eq!(error.code(), ErrorCode::NotFound);
    }

    /// Checks that interrupted reclaim is completed once.
    #[test]
    fn interrupted_reclaim_is_completed_once() {
        let store = store();
        store.commit("/home", [1, 2]);
        store.set_clock(1801);
        store.fail_at(FailPoint::ReclaimMoved);
        assert!(sweep_store(&store).is_err());
        assert_eq!(store.state("/home", 1), Some(EntryState::Expiring));

        let first = complete_reap_store(&store, OpId(1)).unwrap();
        assert_eq!(
            first,
            ExpiredEntry {
                op: OpId(1),
                reason: ExpiryReason::Time
            }
        );
        assert_eq!(store.state("/home", 1), None);
        assert_eq!(complete_reap_store(&store, OpId(1)).unwrap(), first);
        let error = complete_reap_store(&store, OpId(2)).unwrap_err();
        assert_eq!(error.code(), ErrorCode::LogNoop);
    }

    #[test]
    fn reclaim_without_a_recorded_reason_is_reported_as_space() {
        let store = store();
        let mut moved = entry(7, "/home");
        moved.state = EntryState::Expiring;
        store.add(moved, StepKind::Operation);
        assert_eq!(
            complete_reap_store(&store, OpId(7)).unwrap().reason,
            ExpiryReason::Space
        );
    }

    #[test]
    fn budget_admission_lists_the_oldest_entries_to_expire() {
        let limits = effective(json!({ "max_size": "4gib" }));
        let mut pinned = sized(1, "/home", GIB);
        pinned.pinned = true;
        let entries = [
            pinned,
            sized(2, "/home", GIB),
            sized(3, "/home", GIB),
            sized(4, "/home", GIB),
        ];
        assert_eq!(
            budget_admission(&entries, 2 * GIB, 2 * GIB, &limits),
            BudgetAdmission::Fits {
                victims: vec![OpId(2), OpId(3)]
            }
        );
        assert_eq!(
            budget_admission(&entries, 0, MIB, &limits),
            BudgetAdmission::Fits {
                victims: Vec::new()
            }
        );
    }

    #[test]
    fn budget_admission_skips_an_operation_larger_than_the_budget() {
        let entries = [sized(1, "/home", GIB)];
        let skip = effective(json!({ "max_size": "4gib" }));
        assert_eq!(
            budget_admission(&entries, 5 * GIB, 5 * GIB, &skip),
            BudgetAdmission::TooLarge {
                size: 5 * GIB,
                limit: 4 * GIB
            }
        );
        let keep = effective(json!({ "max_size": "4gib", "oversize": "keep" }));
        assert_eq!(
            budget_admission(&entries, 5 * GIB, 5 * GIB, &keep),
            BudgetAdmission::Fits {
                victims: vec![OpId(1)]
            }
        );
        let single = effective(json!({ "max_op_size": "1gib" }));
        assert_eq!(
            budget_admission(&entries, 2 * GIB, 2 * GIB, &single),
            BudgetAdmission::TooLarge {
                size: 2 * GIB,
                limit: GIB
            }
        );
        let unlimited = effective(json!({}));
        assert_eq!(
            budget_admission(&entries, 900 * GIB, 900 * GIB, &unlimited),
            BudgetAdmission::Fits {
                victims: Vec::new()
            }
        );
    }

    /// Checks that oversize note reports the smaller exceeded limit.
    #[test]
    fn oversize_note_reports_the_smaller_exceeded_limit() {
        let limits = effective(json!({ "max_size": "4gib", "max_op_size": "2gib" }));
        assert_eq!(
            oversize_note(3 * GIB, &limits),
            Some(LogNotable::TrashOversize {
                size: 3 * GIB,
                limit: 2 * GIB
            })
        );
        assert_eq!(oversize_note(GIB, &limits), None);
        assert_eq!(oversize_note(GIB, &effective(json!({}))), None);
    }

    #[test]
    fn step_distance_counts_only_newer_counted_entries() {
        let marks = [
            StepMark {
                op: OpId(1),
                kind: StepKind::Operation,
            },
            StepMark {
                op: OpId(2),
                kind: StepKind::Operation,
            },
            StepMark {
                op: OpId(3),
                kind: StepKind::NotCounted,
            },
            StepMark {
                op: OpId(4),
                kind: StepKind::Undo,
            },
            StepMark {
                op: OpId(4),
                kind: StepKind::Undo,
            },
        ];
        let counted = Distances::new(&marks, true);
        assert_eq!(counted.after(OpId(0)), 3);
        assert_eq!(counted.after(OpId(1)), 2);
        assert_eq!(counted.after(OpId(3)), 1);
        assert_eq!(counted.after(OpId(4)), 0);
        assert_eq!(counted.after(OpId(u64::MAX)), 0);
        let uncounted = Distances::new(&marks, false);
        assert_eq!(uncounted.after(OpId(0)), 2);
        assert_eq!(Distances::new(&[], true).after(OpId(0)), 0);
    }

    /// Checks that sweep of an empty log expires nothing.
    #[test]
    fn sweep_of_an_empty_log_expires_nothing() {
        let store = store();
        let report = sweep_store(&store).unwrap();
        assert!(report.expired.is_empty());
        assert_eq!(report.bytes, 0);
        let empty = MemStore::new();
        assert!(sweep_store(&empty).unwrap().expired.is_empty());
    }

    #[test]
    fn entry_expires_exactly_when_its_age_reaches_the_limit() {
        let store = store();
        store.commit("/home", [1]);
        store.set_clock(1800);
        assert!(sweep_store(&store).unwrap().expired.is_empty());
        store.set_clock(1801);
        assert_eq!(
            expired(&sweep_store(&store).unwrap()),
            [(1, ExpiryReason::Time)]
        );
    }

    /// Checks that size budget is exceeded only by a byte above it.
    #[test]
    fn size_budget_is_exceeded_only_by_a_byte_above_it() {
        let store = store();
        store.layer(
            ConfigLevel::User,
            json!({ "nurt-trash": { "max_size": "20gib" } }),
        );
        store.add(sized(1, "/home", 10 * GIB), StepKind::Operation);
        store.add(sized(2, "/home", 10 * GIB), StepKind::Operation);
        assert!(sweep_store(&store).unwrap().expired.is_empty());
        store.add(sized(3, "/home", 1), StepKind::Operation);
        assert_eq!(
            expired(&sweep_store(&store).unwrap()),
            [(1, ExpiryReason::Size)]
        );
        assert_eq!(store.live("/home"), [2, 3]);
    }

    /// Checks that total budget is exceeded only by a byte above it.
    #[test]
    fn total_budget_is_exceeded_only_by_a_byte_above_it() {
        let store = store();
        store.layer(
            ConfigLevel::User,
            json!({ "nurt-trash": { "max_size_total": "10gib" } }),
        );
        store.add(sized(1, "/home", 5 * GIB), StepKind::Operation);
        store.add(sized(2, "/home", 5 * GIB), StepKind::Operation);
        assert!(sweep_store(&store).unwrap().expired.is_empty());
        store.add(sized(3, "/home", 1), StepKind::Operation);
        assert_eq!(
            expired(&sweep_store(&store).unwrap()),
            [(1, ExpiryReason::Size)]
        );
    }

    /// Checks that unlimited steps and age never expire entries.
    #[test]
    fn unlimited_steps_and_age_never_expire_entries() {
        let store = store();
        store.layer(
            ConfigLevel::User,
            json!({ "nurt-log": { "max_ops": "unlimited" }, "nurt-trash": { "max_age": "unlimited" } }),
        );
        store.commit("/home", 1..=100);
        store.set_clock(10 * 365 * 24 * 3600);
        assert!(sweep_store(&store).unwrap().expired.is_empty());
        assert_eq!(store.live("/home").len(), 100);
    }

    #[test]
    fn entries_in_transient_or_corrupt_states_are_never_expired_by_limits() {
        let store = store();
        let mut prepared = entry(1, "/home");
        prepared.state = EntryState::Prepared;
        store.add(prepared, StepKind::Operation);
        let mut corrupt = entry(2, "/home");
        corrupt.state = EntryState::Corrupt;
        store.add(corrupt, StepKind::Operation);
        store.commit("/home", 3..=33);
        assert_eq!(
            expired(&sweep_store(&store).unwrap()),
            [(3, ExpiryReason::Ops)]
        );
        let mut live = vec![1, 2];
        live.extend(4..=33);
        assert_eq!(store.live("/home"), live);
    }

    #[test]
    fn undone_entries_expire_like_available_ones() {
        let store = store();
        let mut undone = entry(1, "/home");
        undone.state = EntryState::Undone;
        store.add(undone, StepKind::Operation);
        store.commit("/home", 2..=31);
        assert_eq!(
            expired(&sweep_store(&store).unwrap()),
            [(1, ExpiryReason::Ops)]
        );
    }

    #[test]
    fn entries_rolled_back_before_commit_leave_no_tombstone_and_no_report() {
        let store = store();
        let mut rolled_back = entry(1, "/home");
        rolled_back.state = EntryState::Undone;
        rolled_back.rolled_back = true;
        store.add(rolled_back, StepKind::Operation);
        let report = sweep_store(&store).unwrap();
        assert!(report.expired.is_empty());
        assert_eq!(report.bytes, 0);
        assert!(store.live("/home").is_empty());
        assert!(tomb::list(&store, &mount("/home")).unwrap().is_empty());
    }

    /// Checks that purge of nothing selected releases nothing but is audited.
    #[test]
    fn purge_of_nothing_selected_releases_nothing_but_is_audited() {
        let store = store();
        store.commit("/home", 1..=3);
        for selector in [PurgeSelector::UpTo(OpId(0)), PurgeSelector::Ids(Vec::new())] {
            let outcome = purge_store(
                &store,
                &PurgeRequest {
                    volume: None,
                    selector,
                    scope: nurt_contracts::log::LogScope::AllAccounts,
                    session: None,
                },
            )
            .unwrap();
            assert!(outcome.released.is_empty());
            assert_eq!(outcome.bytes, 0);
        }
        assert_eq!(store.live("/home"), [1, 2, 3]);
        assert_eq!(store.audit_records().len(), 2);
    }

    #[test]
    fn select_volumes_takes_the_longest_mount_that_contains_the_path() {
        let facts = |path: &str| VolumeFacts {
            mount: mount(path),
            capacity: GIB,
            free: GIB,
            inactive: None,
        };
        let volumes = [facts("/"), facts("/mnt/data"), facts("/mnt/data/archive")];
        let selected = |path: &str| {
            select_volumes(&volumes, Some(&mount(path)))
                .map(|found| found.iter().map(|v| v.mount.clone()).collect::<Vec<_>>())
        };
        assert_eq!(
            selected("/mnt/data/archive/2026").unwrap(),
            [mount("/mnt/data/archive")]
        );
        assert_eq!(selected("/mnt/data").unwrap(), [mount("/mnt/data")]);
        assert_eq!(selected("/mnt/data2/x").unwrap(), [mount("/")]);
        assert_eq!(select_volumes(&volumes, None).unwrap().len(), 3);
        let without_root = &volumes[1..];
        let error = select_volumes(without_root, Some(&mount("/srv"))).unwrap_err();
        assert_eq!(error.code(), ErrorCode::NotFound);
        assert!(select_volumes(&[], None).unwrap().is_empty());
    }

    #[test]
    fn admission_at_the_budget_expires_nothing_and_one_byte_more_expires_the_oldest() {
        let limits = effective(json!({ "max_size": "4gib" }));
        let entries = [sized(1, "/home", GIB), sized(2, "/home", GIB)];
        assert_eq!(
            budget_admission(&entries, 2 * GIB, 2 * GIB, &limits),
            BudgetAdmission::Fits {
                victims: Vec::new()
            }
        );
        assert_eq!(
            budget_admission(&entries, 2 * GIB + 1, 2 * GIB + 1, &limits),
            BudgetAdmission::Fits {
                victims: vec![OpId(1)]
            }
        );
        assert_eq!(
            budget_admission(&[], 4 * GIB, 4 * GIB, &limits),
            BudgetAdmission::Fits {
                victims: Vec::new()
            }
        );
    }

    /// Checks that single operation limit is exceeded only by a byte above it.
    #[test]
    fn single_operation_limit_is_exceeded_only_by_a_byte_above_it() {
        let limits = effective(json!({ "max_op_size": "1gib" }));
        assert_eq!(
            budget_admission(&[], GIB, GIB, &limits),
            BudgetAdmission::Fits {
                victims: Vec::new()
            }
        );
        assert_eq!(
            budget_admission(&[], GIB + 1, GIB + 1, &limits),
            BudgetAdmission::TooLarge {
                size: GIB + 1,
                limit: GIB
            }
        );
        assert_eq!(oversize_note(GIB, &limits), None);
        assert_eq!(
            oversize_note(GIB + 1, &limits),
            Some(LogNotable::TrashOversize {
                size: GIB + 1,
                limit: GIB
            })
        );
    }

    #[test]
    fn admission_never_expires_the_entries_of_another_account() {
        let limits = effective(json!({ "max_size": "4gib" }));
        let mut foreign = sized(1, "/home", GIB);
        foreign.account = Some("b".to_owned());
        let mut own = sized(2, "/home", GIB);
        own.account = Some("a".to_owned());
        let entries = [foreign, own, sized(3, "/home", GIB), sized(4, "/home", GIB)];
        assert_eq!(
            budget_admission_for(&entries, 2 * GIB, 2 * GIB, &limits, Some("a"), &[]),
            BudgetAdmission::Fits {
                victims: vec![OpId(2), OpId(3)]
            }
        );
    }

    /// An undo restores from its source entries after admission: they are never
    /// expired to make room for the entry of the undo, even when they are the
    /// oldest.
    #[test]
    fn admission_never_expires_the_sources_of_an_undo() {
        let limits = effective(json!({ "max_size": "4gib" }));
        let entries = [sized(1, "/home", 2 * GIB), sized(2, "/home", 2 * GIB)];
        assert_eq!(
            budget_admission_for(&entries, 2 * GIB, 2 * GIB, &limits, None, &[]),
            BudgetAdmission::Fits {
                victims: vec![OpId(1)]
            }
        );
        assert_eq!(
            budget_admission_for(&entries, 2 * GIB, 2 * GIB, &limits, None, &[OpId(1)]),
            BudgetAdmission::Fits {
                victims: vec![OpId(2)]
            }
        );
    }

    #[test]
    fn rolled_back_entries_do_not_count_against_the_admission_budget() {
        let limits = effective(json!({ "max_size": "4gib" }));
        let mut rolled_back = sized(1, "/home", 4 * GIB);
        rolled_back.rolled_back = true;
        let entries = [rolled_back, sized(2, "/home", GIB)];
        assert_eq!(
            budget_admission(&entries, 2 * GIB, 2 * GIB, &limits),
            BudgetAdmission::Fits {
                victims: Vec::new()
            }
        );
    }

    /// Checks that invalid configuration is reported.
    #[test]
    fn invalid_configuration_is_reported() {
        let store = store();
        store.layer(ConfigLevel::User, json!({ "nurt-log": { "max_ops": 0 } }));
        assert_eq!(sweep_store(&store).unwrap_err().code(), ErrorCode::Config);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
