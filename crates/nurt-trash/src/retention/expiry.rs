// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-trash::retention::expiry
// Responsibility:   Expiry passes and removal order.
// Dependencies:     nurt_contracts, nurt_fs, serde_json
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-18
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
use std::time::{Duration, Instant};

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
    /// Creates the distances from the step marks.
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

/// Groups the parts by the operation.
pub(crate) fn grouped<'a>(parts: impl Iterator<Item = &'a EntryFacts>) -> Groups<'a> {
    let mut groups: Groups<'a> = BTreeMap::new();
    for part in parts {
        groups.entry(part.op).or_default().push(part);
    }
    groups
}

/// Parts of the entries of the log. Entries rolled back before their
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

/// Returns the reason why the part is overdue, when it is.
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

/// Returns the bytes that the groups hold on each volume, without the taken operations.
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

/// The entries that a [`Snapshot`] reads.
#[derive(Debug, Clone, Copy)]
enum Entries {
    /// Every entry of every volume.
    All,
    /// Every entry, as an expiry review reads them.
    Review,
    /// The parts of one entry.
    One(OpId),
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
    /// Volumes of the log.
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
        Self::read(store, Entries::All)
    }

    /// Reads the state of the store for an expiry review, which expires only
    /// the entries of the account: the entries of other accounts are read as
    /// [`RetentionStore::review_entries`] gives them.
    ///
    /// # Errors
    ///
    /// As [`Snapshot::load`].
    pub(crate) fn load_for_review(store: &dyn RetentionStore) -> Result<Self> {
        Self::read(store, Entries::Review)
    }

    /// Reads the state of the store with the parts of the entry `op` alone,
    /// for the expiry of that one entry: its cost does not grow with the
    /// number of entries of the log, which every account on the volume shares.
    ///
    /// # Errors
    ///
    /// As [`Snapshot::load`].
    pub(crate) fn load_entry(store: &dyn RetentionStore, op: OpId) -> Result<Self> {
        Self::read(store, Entries::One(op))
    }

    /// Reads the input of the expiry from the store.
    fn read(store: &dyn RetentionStore, selection: Entries) -> Result<Self> {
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
            entries.extend(match selection {
                Entries::All => store.entries(&volume.mount)?,
                Entries::Review => store.review_entries(&volume.mount)?,
                Entries::One(op) => store.entry_parts(&volume.mount, op)?,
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
    /// bytes of the volume plus the bytes held by the log there (`F + J`),
    /// so that the log does not shrink its own budget by growing.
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
        self.resolved
            .config
            .nurt_log
            .session_idle
            .as_std()
            .as_secs()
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
        Ok(self.reclaim(store, plan, Busy::Fail, None)?.bytes)
    }

    /// Expires the planned entries that no other holder keeps locked and
    /// records the clock observation. An entry whose lock is held is left
    /// for a later pass and named in the result. With a `budget`, the entries
    /// still planned when the budget has passed are left for a later pass
    /// and named in `deferred`; at least one entry is reclaimed.
    ///
    /// # Errors
    ///
    /// Returns `E_IO` when an entry cannot be reclaimed.
    pub(crate) fn execute_free(
        &mut self,
        store: &dyn RetentionStore,
        plan: &[ExpiredEntry],
        budget: Option<Duration>,
    ) -> Result<Reclaimed> {
        self.reclaim(store, plan, Busy::Skip, budget)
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
        budget: Option<Duration>,
    ) -> Result<Reclaimed> {
        let history_keep = self.resolved.config.nurt_log.history_keep;
        discard_rolled_back(store, &self.entries, history_keep)?;
        let reclaimed = execute(store, &self.entries, plan, history_keep, busy, budget)?;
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
    /// Entries left for a later pass because the time budget had passed.
    pub(crate) deferred: BTreeSet<OpId>,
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
/// bytes released, the entries skipped under [`Busy::Skip`] and, with a
/// `budget`, the entries left once the budget has passed after at least one
/// entry was reclaimed.
fn execute(
    store: &dyn RetentionStore,
    entries: &[EntryFacts],
    plan: &[ExpiredEntry],
    history_keep: u32,
    busy: Busy,
    budget: Option<Duration>,
) -> Result<Reclaimed> {
    let groups = grouped(entries.iter());
    let started = Instant::now();
    let mut bytes: u64 = 0;
    let mut skipped = BTreeSet::new();
    let mut deferred = BTreeSet::new();
    let mut touched = BTreeSet::new();
    let mut reclaimed_any = false;
    for expired in plan {
        if reclaimed_any && budget.is_some_and(|budget| started.elapsed() >= budget) {
            deferred.insert(expired.op);
            continue;
        }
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
        reclaimed_any = true;
        drop(locks);
    }
    for volume in touched {
        tomb::prune(store, volume, history_keep)?;
    }
    Ok(Reclaimed {
        bytes,
        skipped,
        deferred,
    })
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
    execute(store, entries, &plan, history_keep, Busy::Skip, None)?;
    Ok(())
}

/// Finishes the expiry of the part for the reason.
fn finish(store: &dyn RetentionStore, part: &EntryFacts, reason: ExpiryReason) -> Result<()> {
    if !part.rolled_back {
        tomb::write(store, &part.volume, &Tombstone::of(part, reason))?;
    }
    store.remove_reaped(&part.volume, part.op)
}

/// Number of lock files per volume that an expiry pass examines for removal,
/// so that the time of a pass does not grow with the number of orphans.
pub(crate) const ORPHAN_LOCKS_PER_PASS: usize = 512;

/// Removes the lock files that belong to no entry from the logs of
/// `volumes`, examining at most `limit` files in each. The removal is housekeeping: a
/// log that cannot be listed is left for a later pass and never fails the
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

/// Number of temporary files of atomic writes per directory that an expiry
/// pass examines for removal.
pub(crate) const TEMPORARIES_PER_PASS: usize = 512;

/// Removes the temporary files of atomic writes that a stopped process left in
/// the state directory and in the logs of `volumes`, examining at most `limit`
/// files in each directory. The removal is housekeeping: a directory that
/// cannot be listed is left for a later pass and never fails the call. Returns
/// the number of files removed.
fn discard_stale_temporaries<'a>(
    store: &dyn RetentionStore,
    volumes: impl IntoIterator<Item = &'a VolumeFacts>,
    limit: usize,
) -> usize {
    let state = store
        .discard_stale_temporaries(Area::State, limit)
        .unwrap_or(0);
    let logs: usize = volumes
        .into_iter()
        .filter_map(|volume| {
            store
                .discard_stale_temporaries(Area::Log(&volume.mount), limit)
                .ok()
        })
        .sum();
    state + logs
}

/// Expires entries over any limit (steps, age, size) and removes the lock
/// files that belong to no entry, at most [`ORPHAN_LOCKS_PER_PASS`] per volume,
/// and the stale temporary files of atomic writes, at most
/// [`TEMPORARIES_PER_PASS`] per directory.
///
/// # Errors
///
/// Returns `E_CONFIG` for an invalid configuration and `E_IO` when the
/// store cannot be read or an entry cannot be reclaimed.
pub(crate) fn sweep_store(store: &dyn RetentionStore) -> Result<SweepReport> {
    Ok(sweep_store_within(store, None)?.report)
}

/// Longest time that the expiry review at the start of a program or after a
/// commit spends on reclaiming entries. When a session ends, all its entries
/// expire at once; reclaiming hundreds of them in the call that happens to
/// review would delay that call by seconds, so the rest is left to the
/// following reviews.
pub(crate) const REVIEW_RECLAIM_BUDGET: Duration = Duration::from_millis(300);

/// Result of an expiry pass with a time budget.
pub(crate) struct BudgetedSweep {
    /// Entries expired by this pass.
    pub(crate) report: SweepReport,
    /// Every planned entry was handled; `false` when some were left for a
    /// later pass because the budget had passed.
    pub(crate) complete: bool,
}

/// As [`sweep_store`], but with a `budget` the entries still planned when the
/// budget has passed are left for a later pass; at least one entry is
/// reclaimed, so repeated passes always make progress.
///
/// # Errors
///
/// As [`sweep_store`].
pub(crate) fn sweep_store_within(
    store: &dyn RetentionStore,
    budget: Option<Duration>,
) -> Result<BudgetedSweep> {
    let mut snapshot = Snapshot::load_for_review(store)?;
    let limits = snapshot.limits();
    let mut expired = snapshot.plan(&limits);
    let reclaimed = snapshot.execute_free(store, &expired, budget)?;
    discard_orphan_locks(store, &snapshot.volumes, ORPHAN_LOCKS_PER_PASS);
    discard_stale_temporaries(store, &snapshot.volumes, TEMPORARIES_PER_PASS);
    expired.retain(|entry| {
        !reclaimed.skipped.contains(&entry.op) && !reclaimed.deferred.contains(&entry.op)
    });
    Ok(BudgetedSweep {
        report: SweepReport {
            expired,
            bytes: reclaimed.bytes,
        },
        complete: reclaimed.deferred.is_empty(),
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
/// `E_IO` when the log cannot be read.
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
    discard_orphan_locks(store, selected.iter().copied(), usize::MAX);
    discard_stale_temporaries(store, selected, usize::MAX);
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

/// Expires the entries of the log store over any limit (steps, age,
/// size); the expiry pass of `LogStore::sweep` and the step of
/// `LogStore::recover` that follows recovery. The recovery before the
/// first transaction of a process does not run it.
///
/// # Errors
///
/// Returns `E_CONFIG` for an invalid configuration, `E_IN_USE` or `E_IO`
/// when an entry lock cannot be taken, and `E_IO` when a trash directory
/// cannot be read or an entry cannot be reclaimed.
pub(crate) fn sweep(ctx: &LogCtx) -> Result<SweepReport> {
    sweep_store(&CtxStore(ctx))
}

/// The expiry review of the start of a program: as [`sweep`], unless a review
/// ended less than the review interval of the log (`LogBuilder::review_interval`)
/// ago and nothing it depended on changed (see [`review`]), in which case
/// nothing is read and nothing expires. A zero interval always reviews. The
/// reclaim stops after [`REVIEW_RECLAIM_BUDGET`]; a review that handled every
/// planned entry is recorded, one that left entries is not, so the next
/// start or commit continues it.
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
    let started = review::ReviewStamp::observe(&store).ok();
    let swept = sweep_store_within(&store, Some(REVIEW_RECLAIM_BUDGET))?;
    if !interval.is_zero()
        && swept.complete
        && let Some(started) = &started
    {
        // A record that cannot be written only makes the next start review.
        review::record(&store, started).ok();
    }
    Ok(swept.report)
}

/// The expiry review after a commit: as [`sweep`] when the review interval
/// has passed since the last review, otherwise nothing. Unlike
/// [`sweep_if_due`] it does not compare the operation index, which the commit
/// itself changes. A zero interval never reviews. The reclaim stops after
/// [`REVIEW_RECLAIM_BUDGET`]; a review that handled every planned entry is
/// recorded, one that left entries is not, so the next commit continues it.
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
    let started = review::ReviewStamp::observe(&store).ok();
    let swept = sweep_store_within(&store, Some(REVIEW_RECLAIM_BUDGET))?;
    if swept.complete
        && let Some(started) = &started
    {
        // A record that cannot be written only makes the next commit review.
        review::record(&store, started).ok();
    }
    Ok(swept.report)
}

/// A review after a commit is running on a thread of its own in this process.
static REVIEW_RUNNING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Runs [`sweep_after_commit`] for the commit that has ended: on a thread of
/// its own when the log was built with `review_in_background`, one at a time
/// in the process, otherwise before returning. A failure of the review does
/// not concern the commit and is not reported.
pub(crate) fn review_after_commit(ctx: &LogCtx) {
    use std::sync::atomic::Ordering;
    if !ctx.settings.review_in_background {
        sweep_after_commit(ctx).ok();
        return;
    }
    let store = CtxStore(ctx);
    if review::is_recent(&store, ctx.settings.review_interval)
        || REVIEW_RUNNING.swap(true, Ordering::AcqRel)
    {
        return;
    }
    let detached = ctx.detached();
    let spawned = std::thread::Builder::new()
        .name("nurt-trash-review".to_owned())
        .spawn(move || {
            sweep_after_commit(&detached).ok();
            REVIEW_RUNNING.store(false, Ordering::Release);
        });
    if spawned.is_err() {
        REVIEW_RUNNING.store(false, Ordering::Release);
        sweep_after_commit(ctx).ok();
    }
}

/// Completes the reclaim of an entry of the log store moved to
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

/// Releases entries of the log store immediately (`trash.purge`).
///
/// # Errors
///
/// Returns `E_NOT_FOUND` when no log volume contains the requested path
/// and `E_IO` when an entry cannot be reclaimed or the audit record cannot be
/// written.
pub(crate) fn purge(ctx: &LogCtx, request: &PurgeRequest) -> Result<PurgeOutcome> {
    purge_store(&CtxStore(ctx), request)
}

/// The entries `trash.purge` would release, without releasing them.
///
/// # Errors
///
/// Returns `E_NOT_FOUND` when no log volume contains the requested path
/// and `E_IO` when the log cannot be read.
pub(crate) fn purge_plan(ctx: &LogCtx, request: &PurgeRequest) -> Result<Vec<PurgeFacts>> {
    purge_plan_store(&CtxStore(ctx), request)
}

/// Decision of the size budget for new log data on one volume.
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

/// Checks new log data of an operation against the size limits of a
/// volume.
///
/// `entries` are the entry parts of the volume, `extra` the bytes the
/// log will additionally hold and `op_size` the logical size of the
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
/// entries without an account, as the passes of retention do: the log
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
/// operation does not already exceed a limit, so a log without a budget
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
        execute(&store, &entries, &plan, history_keep, Busy::Fail, None)?;
    }
    Ok(admission)
}

#[cfg(test)]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
