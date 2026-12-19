// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-contracts::log::store
// Responsibility:   Requests and outcomes of the log, the LogStore interface and the admission of operations.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

/// A reason that the program of an operation states: a label, a description
/// or a commit message. The log reports only what the recorded program
/// says; it never infers a reason.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SessionReason {
    /// Operation whose program states the reason.
    pub op: OpId,
    /// Kind.
    pub kind: SessionReasonKind,
    /// Text as given in the program.
    pub text: String,
}

/// Why an item of an undo cannot be restored.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Unrestorable {
    /// The preserved content was released to free disk space.
    ReleasedForSpace,
    /// The log did not keep the previous state of the item.
    NotKept,
}

/// Item that an undo would not restore.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct UnrestorableItem {
    /// Operation of the item.
    pub op: OpId,
    /// Address.
    pub path: TargetPath,
    /// Reason.
    pub reason: Unrestorable,
    /// Reason the log recorded for an item that was not kept.
    pub irreversible: Option<Irreversible>,
}

/// File that an undo would return to an earlier state.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PreviewItem {
    /// Address.
    pub path: TargetPath,
    /// Operations whose changes of the item the undo reverses, newest first.
    pub ops: Vec<OpId>,
    /// Action of the newest of those operations on the item.
    pub action: TargetAction,
    /// State of the item found now.
    pub now: Option<AfterState>,
    /// State the item returns to: the one recorded before the oldest of them.
    pub restored: BeforeState,
}

/// Effects of an undo, computed without changing anything.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct UndoPreview {
    /// Scope of the undo.
    pub scope: UndoScope,
    /// Entries the undo would undo, newest first.
    pub sources: Vec<OpId>,
    /// Items that would be restored, ordered by address.
    pub items: Vec<PreviewItem>,
    /// Items that would stay as they are, and why.
    pub unrestorable: Vec<UnrestorableItem>,
    /// Differences between the current state and the log; a call of the
    /// undo with `on_conflict: report` would fail with them.
    pub conflicts: Vec<Conflict>,
    /// Entries of other sessions that the undo leaves alone.
    pub skipped: Vec<SkippedEntry>,
    /// Entries of the selection that expired; a call of the undo would fail.
    pub expired: Vec<OpId>,
    /// Consequences of the requested `on_conflict` that the caller should see
    /// before the undo: lines of later changes that a whole restore removes
    /// and later changes that a merge cannot separate.
    pub warnings: Vec<String>,
    /// Files whose changes the undo would merge into their current content,
    /// with the hunks undone and kept.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub merges: Vec<MergedItem>,
}

/// Point of a session set by `session.mark`: the operations after it form a
/// task.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SessionMark {
    /// Name of the mark, unique in the session.
    pub name: String,
    /// Newest operation number when the mark was set; the operations with a
    /// greater number follow the mark.
    pub op: OpId,
    /// Time the mark was set.
    pub time: WallTime,
}

/// Parameters of `session.mark`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct MarkRequest {
    /// Session that owns the mark.
    pub session: SessionId,
    /// Name of the mark.
    pub name: String,
    /// Remove the mark instead of setting it.
    pub remove: bool,
}

/// Result of `session.mark`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct MarkOutcome {
    /// The mark that is set now; `None` after a removal.
    pub mark: Option<SessionMark>,
    /// The mark of the same name that was replaced or removed.
    pub previous: Option<SessionMark>,
}

/// The state of an entry that the log lists as available but that only the
/// host can tell: an entry whose changes outside the file system were undone
/// by inverse programs, or one that left nothing to restore. The host records
/// these states in the log ([`LogStore::mark_undone`],
/// [`LogStore::mark_expired`]); this source answers for the entries that were
/// written before those records existed.
pub trait EntryStanding: Send + Sync {
    /// The states of the available `entries`, each given as its number, its
    /// number of items and whether it carries reasons of irreversibility; one
    /// answer per entry, in the same order. An answer is the state with the
    /// reason of the expiry when the state is `expired`; `None` keeps
    /// `available`. The entries of one listing are asked at once, so that the
    /// source is read once.
    fn states_of(
        &self,
        entries: &[(OpId, u64, bool)],
    ) -> Vec<Option<(OpState, Option<ExpiryReason>)>>;
}

/// Filter of `history`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct HistoryQuery {
    /// Single entry.
    pub id: Option<OpId>,
    /// Maximum number of entries, newest first.
    pub limit: Option<u32>,
    /// State filter; `None` means any.
    pub state: Option<OpState>,
    /// Entries older than this one.
    pub before: Option<OpId>,
    /// Entries newer than this one.
    pub since: Option<OpId>,
    /// Entries touching this path.
    pub path: Option<AbsPath>,
    /// Entries containing deletions only.
    #[serde(default)]
    pub deleted_only: bool,
    /// Operations of this session; `None` lists every session.
    #[serde(default)]
    pub session: Option<SessionId>,
}

/// One item of `history details: true`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ItemDetail {
    /// Address.
    pub path: TargetPath,
    /// Action.
    pub action: TargetAction,
    /// Strategy.
    pub mode: PreserveMode,
    /// Hash before.
    pub before_hash: Option<ContentHash>,
    /// Hash after.
    pub after_hash: Option<ContentHash>,
    /// Item already undone individually.
    pub undone: bool,
    /// Item released for space.
    pub released: bool,
}

/// Result of `history details: true` for one entry.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct OperationDetails {
    /// Entry.
    pub record: OperationRecord,
    /// Items.
    pub items: Vec<ItemDetail>,
}

/// Parameters of `trash.pin`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PinRequest {
    /// Entries.
    pub ids: Vec<OpId>,
    /// Release instead of pin.
    pub release: bool,
    /// Pin duration; `None` uses the configured default.
    pub until: Option<Duration>,
}

/// Result of `trash.pin`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PinOutcome {
    /// Entries pinned or released.
    pub changed: Vec<OpId>,
    /// Entries that were not available.
    pub not_available: Vec<OpId>,
    /// Entries that expired at once because a release brought them over the
    /// limits; the report marks them `trash_entries_expired`.
    #[serde(default)]
    pub expired: Vec<OpId>,
}

/// Selection of `trash.purge`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PurgeSelector {
    /// All entries of the volumes.
    All,
    /// Entries up to and including this number.
    UpTo(OpId),
    /// Exactly these entries, without releasing older ones.
    Ids(Vec<OpId>),
}

/// Whose entries a log command reads or releases (`scope`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LogScope {
    /// The entries of the session of the call (every entry of the account when
    /// the call has no session). This is the default.
    #[default]
    Session,
    /// The entries of the account of the call, of every session.
    Account,
    /// The entries of every account that shares the log of the volume;
    /// needs the privilege `elevated`.
    AllAccounts,
}

impl LogScope {
    /// The word that names the scope in a call.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Session => "session",
            Self::Account => "account",
            Self::AllAccounts => "all_accounts",
        }
    }

    /// The scope that a word names.
    #[must_use]
    pub fn from_word(word: &str) -> Option<Self> {
        match word {
            "session" => Some(Self::Session),
            "account" => Some(Self::Account),
            "all_accounts" => Some(Self::AllAccounts),
            _ => None,
        }
    }
}

/// Parameters of `trash.purge`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PurgeRequest {
    /// Volume; `None` means all volumes.
    pub volume: Option<AbsPath>,
    /// Selection.
    pub selector: PurgeSelector,
    /// Whose entries the selection reaches; the preview and the release use
    /// the same scope.
    #[serde(default)]
    pub scope: LogScope,
    /// Session of the call, which the scope `session` keeps the entries of.
    #[serde(default)]
    pub session: Option<SessionId>,
}

impl PurgeRequest {
    /// A request for the entries of every account, with no session.
    #[must_use]
    pub fn all_accounts(volume: Option<AbsPath>, selector: PurgeSelector) -> Self {
        Self {
            volume,
            selector,
            scope: LogScope::AllAccounts,
            session: None,
        }
    }
}

/// Result of `trash.purge`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PurgeOutcome {
    /// Entries released.
    pub released: Vec<OpId>,
    /// Logical bytes released.
    pub bytes: u64,
}

/// One entry that `trash.purge` would release.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PurgeCandidate {
    /// Operation number.
    pub op: OpId,
    /// Session of the call that made the operation; `None` when the entry
    /// does not record one.
    pub session: Option<SessionId>,
    /// Account that made the operation; `None` for an entry written before
    /// the account was recorded.
    pub account: Option<String>,
    /// The entry belongs to the account that runs the purge: it was made by
    /// that account or before accounts were recorded.
    pub own: bool,
    /// Commit time.
    pub time: WallTime,
    /// Number of items of the entry.
    pub files: u64,
    /// Logical bytes the release frees.
    pub bytes: u64,
    /// The entry is pinned; a purge releases pinned entries as well.
    pub pinned: bool,
}

/// What `trash.purge` would release, in ascending order of operation
/// number, without releasing anything.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PurgePlan {
    /// The entries of the selection.
    pub candidates: Vec<PurgeCandidate>,
}

/// Why the log holds no data on a volume.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum InactiveReason {
    /// The space service is not running.
    ServiceDown,
    /// Network volume.
    NetworkVolume,
    /// Removable volume.
    RemovableVolume,
    /// Memory-backed volume.
    MemoryVolume,
    /// Free space below the reserve.
    BelowReserve,
    /// No writable anchor directory on the volume.
    NoAnchor,
    /// Disabled by configuration.
    Disabled,
    /// File system without durable metadata.
    NotDurable,
}

impl InactiveReason {
    /// Stable name used in `log.status` and `trash.space`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ServiceDown => "service_down",
            Self::NetworkVolume => "network_volume",
            Self::RemovableVolume => "removable_volume",
            Self::MemoryVolume => "memory_volume",
            Self::BelowReserve => "below_reserve",
            Self::NoAnchor => "no_anchor",
            Self::Disabled => "disabled",
            Self::NotDurable => "not_durable",
        }
    }

    /// Reason reported as irreversible for a change on a volume where the
    /// log holds no data for this reason.
    ///
    /// ```
    /// use nurt_contracts::log::InactiveReason;
    /// use nurt_contracts::report::Irreversible;
    ///
    /// assert_eq!(InactiveReason::BelowReserve.irreversible(), Irreversible::NoSpaceForCopy);
    /// assert_eq!(InactiveReason::Disabled.irreversible(), Irreversible::TrashInactive);
    /// ```
    /// The example shows the use of `irreversible`.
    #[must_use]
    pub const fn irreversible(self) -> Irreversible {
        match self {
            Self::NetworkVolume => Irreversible::NetworkVolume,
            Self::RemovableVolume => Irreversible::RemovableVolume,
            Self::BelowReserve => Irreversible::NoSpaceForCopy,
            Self::ServiceDown
            | Self::MemoryVolume
            | Self::NoAnchor
            | Self::Disabled
            | Self::NotDurable => Irreversible::TrashInactive,
        }
    }
}

/// A value with the configuration level that determined it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Sourced<T> {
    /// Effective value.
    pub value: T,
    /// Level that set it.
    pub source: ConfigLevel,
    /// The value was raised to the protection floor.
    pub raised_to_floor: bool,
}

/// Effective limits of a volume with their sources.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct EffectiveRetention {
    /// Step limit.
    pub max_ops: Sourced<StepLimit>,
    /// Age limit.
    pub max_age: Sourced<AgeLimit>,
    /// Size budget as configured.
    pub max_size: Sourced<SizeLimit>,
    /// Size budget in bytes for this volume after percentage resolution and
    /// clamping; `None` when unlimited.
    pub max_size_bytes: Option<u64>,
    /// Oversize handling.
    pub oversize: Sourced<Oversize>,
    /// Age clock.
    pub age_clock: Sourced<AgeClock>,
    /// Single-operation limit.
    pub max_op_size: Sourced<ByteLimit>,
}

/// Oldest available entry of a volume.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct OldestEntry {
    /// Entry.
    pub op: OpId,
    /// Commit time.
    pub time: WallTime,
}

/// Parameters of `log.status`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct StatusRequest {
    /// Volume; `None` means all volumes.
    pub volume: Option<AbsPath>,
    /// Whose entries the counts include; the limits are those of the volume
    /// whatever the scope is.
    #[serde(default)]
    pub scope: LogScope,
    /// Session of the call, which the scope `session` keeps the entries of.
    #[serde(default)]
    pub session: Option<SessionId>,
}

impl StatusRequest {
    /// A request for the entries of the account of the call, of every session.
    #[must_use]
    pub fn account(volume: Option<AbsPath>) -> Self {
        Self {
            volume,
            scope: LogScope::Account,
            session: None,
        }
    }

    /// A request for the entries of every account that shares the log.
    #[must_use]
    pub fn all_accounts(volume: Option<AbsPath>) -> Self {
        Self {
            volume,
            scope: LogScope::AllAccounts,
            session: None,
        }
    }
}

/// Log state of one volume (`log_state` record of `log.status`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct LogState {
    /// Volume mount point.
    pub volume: AbsPath,
    /// Entries, total.
    pub entries_total: u64,
    /// Entries available or partial.
    pub entries_available: u64,
    /// Tombstones of expired entries kept for `history`.
    pub entries_expired: u64,
    /// Logical bytes held; the entries that are being released are not
    /// counted (see `bytes_expiring`).
    pub bytes_held: u64,
    /// Estimated physical bytes, block sharing taken into account; the entries
    /// that are being released are not counted.
    pub bytes_physical: u64,
    /// Logical bytes of the entries that are being released. `trash.space`
    /// reports `bytes_held + bytes_expiring` of every account as `trash_bytes`.
    pub bytes_expiring: u64,
    /// Logical bytes that reclaim may release now: the entries that are
    /// available, partial or undone. `trash.space` reports the same measure of
    /// every account as `reclaimable`.
    pub bytes_reclaimable: u64,
    /// Entries that the step and age limits do not expire yet, because the
    /// session that made them has not ended.
    pub entries_in_active_sessions: u64,
    /// Seconds without an operation after which a session has ended
    /// (`nurt-log.session_idle`).
    pub session_idle_secs: u64,
    /// Oldest available entry.
    pub oldest: Option<OldestEntry>,
    /// Effective limits with their sources.
    pub limits: EffectiveRetention,
    /// Protection floor in force and the level that set it; `None` when no
    /// floor beyond the project minimum applies.
    pub floor: Option<Sourced<LogFloor>>,
    /// Why the log is off; `None` when it is on.
    pub inactive: Option<InactiveReason>,
    /// Entries currently over a limit and awaiting reclaim.
    pub over_limit: u64,
    /// Configuration notes (for example an untrusted project file ignored).
    pub notes: Vec<LogNotable>,
}

/// Space report of one volume (`volume` record of `trash.space`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct VolumeSpace {
    /// Mount point.
    pub mount: AbsPath,
    /// File system type.
    pub filesystem: String,
    /// Capacity.
    pub total: u64,
    /// Free bytes as seen by other programs.
    pub free: u64,
    /// Free bytes if the log were empty.
    pub free_without_trash: u64,
    /// Bytes the trash could release now: the `bytes_reclaimable` of
    /// `log.status` for every account.
    pub reclaimable: u64,
    /// Reserve.
    pub reserve: u64,
    /// Soft threshold.
    pub soft: u64,
    /// Logical bytes held by the log, the entries that are being released
    /// included: `bytes_held + bytes_expiring` of `log.status` for every
    /// account.
    pub trash_bytes: u64,
    /// The part of `trash_bytes` that belongs to the entries that are being
    /// released.
    pub bytes_expiring: u64,
    /// Why the log is off; `None` when it is on.
    pub inactive: Option<InactiveReason>,
}

/// Scope of a run-time limit change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LimitsScope {
    /// Until the end of the session of the request envelope.
    Session(SessionId),
    /// Written to the user configuration file.
    User,
}

/// Parameters of `trash.limits`; without any value the call only reports.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct LimitsRequest {
    /// New step limit.
    pub steps: Option<StepLimit>,
    /// New age limit.
    pub age: Option<AgeLimit>,
    /// New size budget.
    pub size: Option<SizeLimit>,
    /// Scope of the change.
    pub scope: LimitsScope,
    /// Volume; `None` means all volumes.
    pub volume: Option<AbsPath>,
    /// Report the effect without changing anything.
    pub preview: bool,
}

/// Effective limits of one volume.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct VolumeRetention {
    /// Volume mount point.
    pub volume: AbsPath,
    /// Effective limits.
    pub limits: EffectiveRetention,
}

/// Result of `trash.limits`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct LimitsOutcome {
    /// Effective limits per volume after the change (or current, when only
    /// reporting).
    pub effective: Vec<VolumeRetention>,
    /// Entries that expire (or would expire, with preview) because of the
    /// change.
    pub expiring: Vec<OpId>,
    /// Logical bytes of those entries.
    pub expiring_bytes: u64,
    /// The change was applied.
    pub applied: bool,
}

/// Result of crash recovery.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RecoveryReport {
    /// Prepared entries rolled back.
    pub rolled_back: Vec<OpId>,
    /// Rollbacks completed.
    pub completed_rollbacks: Vec<OpId>,
    /// Reclaims completed.
    pub completed_reclaims: Vec<OpId>,
    /// Entries marked corrupt.
    pub corrupt: Vec<OpId>,
    /// Entries expired by the synchronous review.
    pub expired: Vec<OpId>,
    /// Wall time spent, milliseconds.
    pub elapsed_ms: u64,
    /// Entries left unchanged because their item list cannot be read; they
    /// are repaired by `trash salvage`.
    #[serde(default)]
    pub needs_salvage: Vec<OpId>,
    /// Entries left unchanged because another live process holds their lock.
    #[serde(default)]
    pub skipped_live: Vec<OpId>,
    /// Entries left unchanged because their state cannot be decided, for
    /// example a prepared entry without its marker or an unreadable part of
    /// an entry stored in several parts.
    #[serde(default)]
    pub unresolved: Vec<OpId>,
}

/// Entry expired by a sweep.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ExpiredEntry {
    /// Entry.
    pub op: OpId,
    /// Reason.
    pub reason: ExpiryReason,
}

/// Result of an expiry pass.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SweepReport {
    /// Entries expired, with reasons.
    pub expired: Vec<ExpiredEntry>,
    /// Logical bytes released.
    pub bytes: u64,
}

/// One target of a planned effect, as seen by [`LogStore::forecast`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ForecastTarget {
    /// File system path of the target.
    pub path: AbsPath,
    /// Logical bytes of the previous content that the effect replaces or
    /// removes; zero for a target that does not exist yet.
    pub bytes: u64,
    /// The previous content must be kept for undo: the target exists and the
    /// effect changes or removes it.
    pub keeps_previous: bool,
}

/// Result of [`LogStore::forecast`]: the targets whose previous content the
/// log would not keep, so that the change could not be undone.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Forecast {
    /// One entry per target or group of targets that would not be kept, with
    /// the reason and a description of what to change to keep them.
    pub not_kept: Vec<IrreversibleEntry>,
}

impl Forecast {
    /// Whether every target would be kept.
    #[must_use]
    pub fn is_clean(&self) -> bool {
        self.not_kept.is_empty()
    }
}

/// Operation log of an account.
///
/// One instance per process; implementations coordinate across processes with
/// a lock file per volume log and an account-wide sequence file. All
/// methods may be called concurrently from several threads.
pub trait LogStore: Send + Sync {
    /// Completes or reverts interrupted entries and expires overdue ones.
    ///
    /// Called automatically before the first transaction of a process; the
    /// space service calls it at start. Idempotent: a crash during recovery is
    /// repaired by the next recovery.
    ///
    /// # Errors
    ///
    /// Fails with `E_IO` when a log directory cannot be read; affected
    /// volumes are then treated as inactive and user operations proceed.
    fn recover(&self) -> Result<RecoveryReport>;

    /// Opens a mutation transaction.
    ///
    /// Infallible by design: log problems degrade preservation, never the
    /// operation. No number is consumed until the first preserve or commit.
    fn begin(&self, request: BeginRequest) -> Box<dyn MutationTx + '_>;

    /// Undoes a committed entry because a check after the commit (`verify`)
    /// failed; creates an entry of kind `undo` and marks the source entry
    /// undone with [`UndoneCause::VerifyFailed`]. Failures detected before
    /// commit (validation, entity tag mismatch) use [`MutationTx::rollback`]
    /// instead and create no new entry.
    ///
    /// # Errors
    ///
    /// Fails with `E_LOG_NOOP` when the entry does not exist or is not
    /// committed, and with `E_ROLLBACK_FAILED` listing the items not restored.
    fn rollback_committed(&self, op: OpId, reason: RollbackReason) -> Result<UndoOutcome>;

    /// Tells before an effect which targets the log would not keep, from
    /// the same rules that [`LogStore::begin`] applies: the class and the
    /// state of the volume, the size limits and the space service. It changes
    /// nothing and releases no entry. The executor asks the caller to approve
    /// an effect with a target that would not be kept.
    ///
    /// The default forecast is clean.
    fn forecast(&self, targets: &[ForecastTarget]) -> Forecast {
        let _ = targets;
        Forecast::default()
    }

    /// Lists entries, newest first.
    ///
    /// # Errors
    ///
    /// Fails with `E_IO` when the log index cannot be read.
    fn history(&self, query: &HistoryQuery) -> Result<Vec<OperationRecord>>;

    /// Lists entries, newest first, as `history` shows them: with the states
    /// of [`LogStore::set_standing`] applied before the filter of the state.
    /// [`LogStore::history`] lists the states of the log itself, which the
    /// choice of an entry for `undo` follows. The default lists the states of
    /// the log.
    ///
    /// # Errors
    ///
    /// Fails as [`LogStore::history`].
    fn listing(&self, query: &HistoryQuery) -> Result<Vec<OperationRecord>> {
        self.history(query)
    }

    /// Gives the log the source of the states that it does not know itself,
    /// such as an entry undone by inverse programs; [`LogStore::listing`]
    /// applies them before its filters. The default ignores the source.
    ///
    /// The host records such a state in the log with
    /// [`LogStore::mark_undone`] and [`LogStore::mark_expired`]; the source
    /// answers only for the entries written before these records existed and
    /// for an entry whose record could not be written.
    fn set_standing(&self, standing: std::sync::Arc<dyn EntryStanding>) {
        let _ = standing;
    }

    /// Records that the committed entry `op` was undone outside the log: its
    /// changes outside the file system were reverted by inverse programs and
    /// it holds no item that the log restores. The entry becomes `undone`, as
    /// after an `undo` of the log, so the filters of `history`, its limit and
    /// the choice of the entry of an `undo` without a number read the state
    /// from the log. No entry is created and no number is consumed. The
    /// default records nothing.
    ///
    /// # Errors
    ///
    /// Fails with `E_LOG_NOOP` when the entry does not exist, is not
    /// committed or holds an item that the log restores, and with the error
    /// of the file system when the state cannot be written.
    fn mark_undone(&self, op: OpId) -> Result<()> {
        let _ = op;
        Ok(())
    }

    /// Expires at once the committed entry `op` that holds nothing to restore
    /// and carries reasons of irreversibility, as an immediate `restart` or
    /// `disks.format`: `history` lists it as `expired` with `expired_by`
    /// `reason`. No entry is created and no number is consumed. The default
    /// records nothing.
    ///
    /// # Errors
    ///
    /// Fails with `E_LOG_NOOP` when the entry does not exist, is not
    /// committed or holds an item that the log restores, and with the error
    /// of the expiry otherwise.
    fn mark_expired(&self, op: OpId, reason: ExpiryReason) -> Result<()> {
        let _ = (op, reason);
        Ok(())
    }

    /// Number of the newest entry of the log, `None` for an empty
    /// log. A store answers from the numbers of its entries, without
    /// reading them; the default reads one entry of the history.
    ///
    /// # Errors
    ///
    /// Fails with `E_IO` when the log index cannot be read.
    fn newest_op(&self) -> Result<Option<OpId>> {
        let query = HistoryQuery {
            limit: Some(1),
            ..HistoryQuery::default()
        };
        Ok(self.history(&query)?.first().map(|entry| OpId(entry.id)))
    }

    /// Details of one entry.
    ///
    /// # Errors
    ///
    /// Fails with `E_LOG_NOOP` for an unknown entry and with
    /// `E_TRASH_CORRUPT` for an entry that failed its integrity check.
    fn details(&self, op: OpId) -> Result<OperationDetails>;

    /// Undoes entries.
    ///
    /// The conflict check covers the whole selection before the first write;
    /// on any failure nothing is changed. The undo is itself a transaction:
    /// the current state of every restored item is preserved in the undo
    /// entry, so it can be redone.
    ///
    /// # Errors
    ///
    /// Fails with `E_LOG_NOOP` (nothing to undo, already undone),
    /// `E_TRASH_EXPIRED` (an entry in the selection expired; details list
    /// the entries), `E_LOG_CONFLICT` (details list [`Conflict`] values),
    /// `E_LOG_PARTIAL` (details list available and unavailable items),
    /// `E_TRASH_CORRUPT` and `E_ROLLBACK_FAILED`.
    fn undo(&self, request: &UndoRequest) -> Result<UndoOutcome>;

    /// Redoes an undo entry, with the same check and errors as
    /// [`LogStore::undo`].
    fn redo(&self, request: &RedoRequest) -> Result<UndoOutcome>;

    /// Pins or releases entries.
    ///
    /// # Errors
    ///
    /// Fails with `E_IO` when an entry cannot be updated; entries that are
    /// not available are reported, not failed.
    fn pin(&self, request: &PinRequest) -> Result<PinOutcome>;

    /// Releases entries immediately; irreversible.
    ///
    /// # Errors
    ///
    /// Fails with `E_IO` when a log directory cannot be changed.
    fn purge(&self, request: &PurgeRequest) -> Result<PurgeOutcome>;

    /// Lists what [`LogStore::purge`] would release for the same request,
    /// without releasing anything; the bytes are those the release returns.
    ///
    /// # Errors
    ///
    /// Fails with `E_NOT_FOUND` when no log volume contains the requested
    /// path and with `E_IO` when a log directory cannot be read.
    fn purge_plan(&self, request: &PurgeRequest) -> Result<PurgePlan>;

    /// Retention state per volume, counted over the entries of the scope of
    /// the request; the only place where it is reported.
    ///
    /// # Errors
    ///
    /// Fails with `E_NOT_FOUND` for an unknown volume.
    fn status_for(&self, request: &StatusRequest) -> Result<Vec<LogState>>;

    /// Retention state per volume, counted over the entries of the account of
    /// the call.
    ///
    /// # Errors
    ///
    /// As [`LogStore::status_for`].
    fn status(&self, volume: Option<&AbsPath>) -> Result<Vec<LogState>> {
        self.status_for(&StatusRequest::account(volume.cloned()))
    }

    /// Shows or changes limits.
    ///
    /// Lowering a limit expires entries immediately; raising it never
    /// restores expired entries.
    ///
    /// # Errors
    ///
    /// Fails with `E_IO` when the user configuration file cannot be
    /// written.
    fn limits(&self, request: &LimitsRequest) -> Result<LimitsOutcome>;

    /// Space report per volume.
    ///
    /// # Errors
    ///
    /// Fails with `E_NOT_FOUND` for an unknown volume.
    fn space(&self, volume: Option<&AbsPath>) -> Result<Vec<VolumeSpace>>;

    /// Expires entries over any limit (steps, age, size); reclaim for space is
    /// driven by the space service through [`Admission`].
    ///
    /// # Errors
    ///
    /// Fails with `E_IO` when a log directory cannot be changed.
    fn sweep(&self) -> Result<SweepReport>;

    /// Net changes of the files of a session, computed from its entries.
    ///
    /// The first state of a file in the range is the state recorded before
    /// the oldest entry that touched it; the last state is the current one.
    /// Nothing is changed and no number is consumed.
    ///
    /// The default implementation fails with `E_STAGE_FAILED`: a store that
    /// keeps no content cannot summarize it.
    ///
    /// # Errors
    ///
    /// Fails with `E_IO` when an entry or a file cannot be read.
    fn session_changes(&self, query: &SessionChangesQuery) -> Result<SessionChanges> {
        let _ = query;
        Err(unsupported("session reports"))
    }

    /// [`session_changes`](Self::session_changes) that calls `check` before
    /// the files of each path are read, so that the time limit or the
    /// cancellation of the call ends the reading of a long session.
    ///
    /// The default implementation calls `check` once and then
    /// [`session_changes`](Self::session_changes).
    ///
    /// # Errors
    ///
    /// Fails with the first error of `check` and as
    /// [`session_changes`](Self::session_changes).
    fn session_changes_checked(
        &self,
        query: &SessionChangesQuery,
        check: &mut dyn FnMut() -> Result<()>,
    ) -> Result<SessionChanges> {
        check()?;
        self.session_changes(query)
    }

    /// Net changes of the files of one entry, whatever its session, with the
    /// content before the entry and the content now when `with_content` is
    /// true. `undo` and `redo` use it to show the difference of the content
    /// that they restored.
    ///
    /// The default implementation fails with `E_STAGE_FAILED`: a store that
    /// keeps no content cannot summarize it.
    ///
    /// # Errors
    ///
    /// Fails with `E_IO` when the entry or a file cannot be read.
    fn entry_changes(&self, op: OpId, with_content: bool) -> Result<SessionChanges> {
        let _ = (op, with_content);
        Err(unsupported("entry reports"))
    }

    /// Reasons that the programs of the operations of a session state, oldest
    /// operation first: the `label` and `description` of `run` and the message
    /// of `git.commit`. Only operations with a number greater than `after` are
    /// read.
    ///
    /// The default implementation reports no reasons.
    ///
    /// # Errors
    ///
    /// Fails with `E_IO` when an entry cannot be read.
    fn session_reasons(
        &self,
        session: &SessionId,
        after: Option<OpId>,
    ) -> Result<Vec<SessionReason>> {
        let _ = (session, after);
        Ok(Vec::new())
    }

    /// Effects of an undo, without changing anything: the files that return
    /// to an earlier state, the items that cannot be restored and the
    /// differences that a call with `on_conflict: report` would fail with.
    ///
    /// The default implementation fails with `E_STAGE_FAILED`.
    ///
    /// # Errors
    ///
    /// Fails with `E_LOG_NOOP` when nothing is selected and with
    /// `E_TRASH_CORRUPT` for a corrupt entry of the selection.
    fn undo_preview(&self, request: &UndoRequest) -> Result<UndoPreview> {
        let _ = request;
        Err(unsupported("undo previews"))
    }

    /// Sets, moves or removes a mark of a session.
    ///
    /// The default implementation fails with `E_STAGE_FAILED`.
    ///
    /// # Errors
    ///
    /// Fails with `E_NOT_FOUND` when a mark to remove does not exist, with
    /// `E_INVALID_VALUE` for a name that is empty, too long or has control
    /// characters, and with `E_IO` when the marks cannot be written.
    fn mark_session(&self, request: &MarkRequest) -> Result<MarkOutcome> {
        let _ = request;
        Err(unsupported("session marks"))
    }

    /// Marks of a session, ordered by name.
    ///
    /// The default implementation fails with `E_STAGE_FAILED`.
    ///
    /// # Errors
    ///
    /// Fails with `E_IO` when the marks cannot be read.
    fn session_marks(&self, session: &SessionId) -> Result<Vec<SessionMark>> {
        let _ = session;
        Err(unsupported("session marks"))
    }
}

/// Error of a log store that does not offer an optional service.
pub(super) fn unsupported(service: &str) -> Error {
    Error::new(
        ErrorCode::StageFailed,
        format!("this operation store does not provide {service}"),
    )
}

/// State of a volume with respect to the space thresholds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum VolumeState {
    /// Free space at or above the soft threshold: the log accepts data
    /// and entries expire by limits only.
    Normal,
    /// Free space between reserve and soft threshold: data is accepted only
    /// when free space after the write stays at or above reserve plus margin;
    /// background reclaim runs.
    Soft,
    /// Free space below the reserve: no data is accepted and reclaim runs
    /// immediately.
    Hard,
    /// Free space below half the reserve: as hard, with reclaim on all cores;
    /// callers do not wait for the service.
    Emergency,
}

/// Thresholds of one volume in bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Thresholds {
    /// Reserve; for quota-limited accounts no more than 15 % of the quota.
    pub reserve: u64,
    /// Soft threshold, above the reserve.
    pub soft: u64,
    /// Margin.
    pub margin: u64,
    /// Hysteresis.
    pub hysteresis: u64,
}

/// State and thresholds of a volume.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct VolumeStatus {
    /// State.
    pub state: VolumeState,
    /// Thresholds.
    pub thresholds: Thresholds,
}

/// Liveness of the space service.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ServiceLiveness {
    /// Heartbeat fresh and probe answered.
    Alive,
    /// Heartbeat stale, process missing or probe not answered in time.
    Down,
}

/// Whether the log is active on a volume.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Eligibility {
    /// The log may keep data on the volume.
    Eligible,
    /// The log is inactive on the volume.
    Inactive(InactiveReason),
}

/// Request of log data for one target.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AdmissionRequest {
    /// Volume.
    pub volume: VolumeId,
    /// Bytes the log will additionally occupy: previous content that
    /// would otherwise be released, or copied bytes.
    pub extra: u64,
    /// Logical size of the whole operation, for the single-operation limit and
    /// the size budget.
    pub op_size: u64,
    /// Logical bytes currently held on the volume.
    pub bytes_held: u64,
    /// Size budget in bytes, when set.
    pub size_budget: Option<u64>,
    /// Keep entries above the budget (oversize handling `keep`).
    pub oversize_keep: bool,
    /// Single-operation limit in bytes, when set.
    pub op_size_limit: Option<u64>,
    /// Entries that admission must not release: the sources of the undo or
    /// redo that asks, whose content the restore still has to read.
    #[serde(default)]
    pub protected: Vec<OpId>,
}

/// Decision of admission for one target.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AdmissionDecision {
    /// Keep the previous content.
    Keep,
    /// Keep after synchronously releasing the listed entries.
    KeepAfterReclaim {
        /// Released entries.
        released: Vec<OpId>,
    },
    /// Change without preservation.
    Skip {
        /// Reason reported to the user as the irreversible marker of the
        /// target: `trash_inactive`, `no_space_for_copy`,
        /// `too_large_for_trash`, `network_volume` or `removable_volume`.
        reason: Irreversible,
    },
}

/// Admission control, called by the log before preserving targets.
///
/// User space always has priority: admission keeps data only when, after the
/// write, free space stays at or above reserve plus margin and the size
/// budget holds, the space service is alive and the volume is eligible.
/// Otherwise it releases the oldest entries within the synchronous time
/// budget; if that is not enough, it returns [`AdmissionDecision::Skip`].
/// Admission never fails and never blocks longer than the synchronous budget.
pub trait Admission: Send + Sync {
    /// Whether the log is active on a volume, and why not.
    fn eligibility(&self, volume: &VolumeInfo) -> Eligibility;

    /// Decides for one target; may release old entries within the
    /// synchronous budget.
    fn admit(&self, request: &AdmissionRequest) -> AdmissionDecision;

    /// Notifies the service after an operation (for example when free space
    /// fell below the reserve).
    fn after_operation(&self, volume: &VolumeId);

    /// Current state and thresholds of a volume.
    fn volume_status(&self, volume: &VolumeId) -> VolumeStatus;

    /// Liveness of the space service.
    fn liveness(&self) -> ServiceLiveness;
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
