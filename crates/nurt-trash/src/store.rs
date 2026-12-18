// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-trash::store
// Responsibility:   Log store: construction, shared context and services.
// Dependencies:     nurt_contracts, nurt_fs, sha2
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Log store: construction, shared context and services.
//!
//! [`Log`] is assembled by [`LogBuilder`] from the file system, the
//! admission control of the space service, the clock, the volume log
//! locator and the retention limits. Every module of the crate works on the
//! shared context held by the log; [`Log`] implements
//! [`LogStore`] by delegating to them, and [`EntryCatalog`] for reclaim
//! by the space service.

use std::sync::{Arc, OnceLock};
use std::time::Duration;

use nurt_contracts::config::OverwriteStrategy;
use nurt_contracts::env::Clock;
use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::fs::{
    AbsPath, FileKind, FileLock, Follow, FsError, FsResult, FsWrite, ProviderScheme, ProviderWrite,
    ScopePurpose, TxScope, VolumeId, VolumeInfo,
};
use nurt_contracts::log::{
    Admission, BeginRequest, EffectiveRetention, EntryState, ExpiredEntry, ExpiryReason, Forecast,
    ForecastTarget, HistoryQuery, InactiveReason, LimitsOutcome, LimitsRequest, LogState, LogStore,
    MarkOutcome, MarkRequest, MutationTx, OpId, OperationDetails, OperationRecord, PinOutcome,
    PinRequest, PurgeCandidate, PurgeOutcome, PurgePlan, PurgeRequest, RecoveryReport, RedoRequest,
    RollbackReason, SessionChanges, SessionChangesQuery, SessionId, SessionMark, SessionReason,
    StatusRequest, SweepReport, UndoOutcome, UndoPreview, UndoRequest, VolumeSpace,
};
use nurt_fs::failpoint::{FailAction, FailPoint, Failpoints, NoFailpoints};

use crate::layout::{StateLayout, TrashLayout};
use crate::{catalog, history, pin, recovery, retention, session, tx, undo};

/// Time to wait for a log or account lock before the log is treated
/// as failing for the operation.
pub const DEFAULT_LOCK_TIMEOUT: Duration = Duration::from_secs(5);

/// Where the log of a volume lives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrashLocation {
    /// The log is active in this directory.
    Active(AbsPath),
    /// The log is inactive on the volume.
    Inactive(InactiveReason),
}

/// Locates the trash directory of each volume.
///
/// Implemented by the volume registry, which chooses the anchor directory,
/// creates the trash directory and records it in the account state.
pub trait VolumeTrashes: Send + Sync {
    /// Trash directory of `volume`, or the reason the trash is inactive
    /// there.
    fn locate(&self, volume: &VolumeInfo) -> TrashLocation;

    /// Trash directory of `volume` for an operation that changes `path`
    /// there. An implementation that chooses the anchor of a volume met for
    /// the first time also searches the ancestors of `path`, so a volume
    /// whose mount point the account cannot write still gets a log.
    fn locate_near(&self, volume: &VolumeInfo, path: &AbsPath) -> TrashLocation {
        let _ = path;
        self.locate(volume)
    }

    /// Trash that keeps the previous content of changes on `volume` when
    /// `volume` holds no trash itself (memory, network and removable volumes,
    /// volumes without an anchor): the volume where the account keeps its
    /// state and the trash directory there. `None` leaves such a volume
    /// without undo.
    fn fallback(&self, volume: &VolumeInfo) -> Option<(VolumeInfo, AbsPath)> {
        let _ = volume;
        None
    }

    /// Every trash that can keep the previous content of changes on `volume`,
    /// in the order of preference: [`VolumeTrashes::fallback`] first, then the
    /// trash of every other volume of the account. The transaction takes the
    /// first one that is eligible, so a state volume that is full or read-only
    /// does not leave the volume without undo.
    fn fallbacks(&self, volume: &VolumeInfo) -> Vec<(VolumeInfo, AbsPath)> {
        self.fallback(volume).into_iter().collect()
    }

    /// Log directories of all volumes known to the account with an
    /// active log.
    fn active(&self) -> Vec<AbsPath>;

    /// Current trash directory of a directory recorded in a manifest or in
    /// the index. A trash directory whose entries were moved into the trash
    /// of the account is translated to that trash; any other directory is
    /// returned as it is.
    fn current_dir(&self, recorded: &AbsPath) -> AbsPath {
        recorded.clone()
    }
}

/// Effective retention limits of each volume.
///
/// Implemented by the retention resolver from the configuration layers.
pub trait RetentionLimits: Send + Sync {
    /// Effective limits of `volume`.
    fn effective(&self, volume: &VolumeInfo) -> EffectiveRetention;

    /// Configuration layers the limits are resolved from, weakest first.
    ///
    /// Expiry passes and `trash.limits` resolve the limits again from these
    /// layers. The default implementation has no layers, so the built-in
    /// limits apply.
    fn layers(&self) -> Vec<nurt_contracts::config::ConfigLayer> {
        Vec::new()
    }

    /// Whether the project configuration level is trusted and may set
    /// retention keys.
    ///
    /// The default implementation does not trust the project level.
    fn project_trusted(&self) -> bool {
        false
    }

    /// User configuration file written by `trash.limits` with
    /// `scope: user`; `None` when the log has none.
    ///
    /// The default implementation has no file; [`LogBuilder::user_config`]
    /// sets one for a log.
    fn user_config(&self) -> Option<AbsPath> {
        None
    }
}

/// Retention limits extended with the user configuration file set by
/// [`LogBuilder::user_config`].
struct UserConfigLimits {
    limits: Arc<dyn RetentionLimits>,
    path: AbsPath,
}

impl RetentionLimits for UserConfigLimits {
    /// Returns the effective retention of the volume.
    fn effective(&self, volume: &VolumeInfo) -> EffectiveRetention {
        self.limits.effective(volume)
    }

    /// Returns the configuration layers.
    fn layers(&self) -> Vec<nurt_contracts::config::ConfigLayer> {
        self.limits.layers()
    }

    /// Returns whether the project configuration is trusted.
    fn project_trusted(&self) -> bool {
        self.limits.project_trusted()
    }

    /// Returns the path of the user configuration file.
    fn user_config(&self) -> Option<AbsPath> {
        Some(self.path.clone())
    }
}

/// Space report of the space service, injected because the log does not
/// depend on the service implementation.
pub trait SpaceReporter: Send + Sync {
    /// Space report per volume; all known volumes when `volume` is `None`.
    ///
    /// # Errors
    ///
    /// Fails with `E_NOT_FOUND` for an unknown volume.
    fn space(&self, volume: Option<&AbsPath>) -> Result<Vec<VolumeSpace>>;
}

/// Entry of a volume log as seen by reclaim.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntrySummary {
    /// Entry number.
    pub op: OpId,
    /// Persistent state.
    pub state: EntryState,
    /// Logical bytes of preserved data still held; zero for data shared with
    /// names outside the trash.
    pub bytes: u64,
    /// Files in the entry directory.
    pub files: u64,
    /// Directories in the entry directory.
    pub directories: u64,
    /// The entry is pinned.
    pub pinned: bool,
    /// Limit the entry is already over (steps or age), when any.
    pub overdue: Option<ExpiryReason>,
}

/// Item of an entry whose preserved data is still held.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeldItem {
    /// Index of the item in the entry manifest.
    pub index: u32,
    /// File holding the preserved data.
    pub data: AbsPath,
    /// Logical bytes of the data.
    pub bytes: u64,
}

/// Directories of an entry that is being reclaimed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReclaimPaths {
    /// Directory of the entry (`ops/<N>`).
    pub entry: AbsPath,
    /// Destination in the reclaim area (`reap/<N>`); must not exist.
    pub reap: AbsPath,
}

/// Access to the log entries of a volume for reclaim.
///
/// Reclaim of an entry runs under its entry lock, taken with
/// [`EntryCatalog::lock_entry`]; recovery passes over entries whose lock is
/// held by a live process, so the service and command processes never release
/// the same entry twice.
pub trait EntryCatalog: Send + Sync {
    /// Takes the lock of one entry; the entry stays locked until the returned
    /// lock is dropped.
    ///
    /// # Errors
    ///
    /// Fails with `E_IN_USE` when another process holds the lock.
    fn lock_entry(&self, volume: &VolumeId, op: OpId) -> Result<Box<dyn FileLock>>;

    /// Entries of the volume log that hold data or are being reclaimed,
    /// in any order.
    ///
    /// # Errors
    ///
    /// Fails with `E_IO` when the log index cannot be read.
    fn entries(&self, volume: &VolumeId) -> Result<Vec<EntrySummary>>;

    /// Items of an entry whose preserved data is still held.
    ///
    /// # Errors
    ///
    /// Fails with `E_LOG_NOOP` for an unknown entry and with `E_IO` when
    /// the entry cannot be read.
    fn held_items(&self, volume: &VolumeId, op: OpId) -> Result<Vec<HeldItem>>;

    /// Marks an entry expiring, records the reason for its tombstone and
    /// returns its directories.
    ///
    /// # Errors
    ///
    /// Fails with `E_LOG_NOOP` when the entry is gone and with `E_IO`
    /// when its state cannot be written.
    fn begin_reclaim(
        &self,
        volume: &VolumeId,
        op: OpId,
        reason: ExpiryReason,
    ) -> Result<ReclaimPaths>;

    /// Completes the reclaim of an entry moved into the reclaim area: removes
    /// whatever remains of it and writes its tombstone. Idempotent; recovery
    /// uses the same completion.
    ///
    /// # Errors
    ///
    /// Fails with `E_IO` when the remainder cannot be removed or the
    /// tombstone cannot be written.
    fn complete_reclaim(&self, volume: &VolumeId, op: OpId) -> Result<ExpiredEntry>;

    /// Starts a partial release: sets the pending marker of the entry, then
    /// durably marks the items released for space and the entry partial. The
    /// marks are kept beside the entry state, outside the manifest, which
    /// stays unchanged after commit. Data of the items is removed only after
    /// this call returns.
    ///
    /// # Errors
    ///
    /// Fails with `E_LOG_NOOP` for an unknown entry and with `E_IO` when
    /// the marker or the marks cannot be written.
    fn mark_released(&self, volume: &VolumeId, op: OpId, items: &[u32]) -> Result<()>;

    /// Ends a partial release after the data of the marked items is removed:
    /// clears the pending marker of the entry.
    ///
    /// # Errors
    ///
    /// Fails with `E_IO` when the marker cannot be removed; recovery then
    /// reconciles the entry.
    fn finish_release(&self, volume: &VolumeId, op: OpId) -> Result<()>;
}

/// Settings of the log store that are not retention limits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Settings {
    /// Strategy of keeping overwritten files (`nurt-trash.overwrite`).
    pub(crate) overwrite: OverwriteStrategy,
    /// Longest wait for a lock.
    pub(crate) lock_timeout: Duration,
    /// Provider schemes whose values are repository references and index
    /// (preserve mode `ref`); every other provider uses `value`.
    pub(crate) reference_schemes: Vec<ProviderScheme>,
    /// Time during which the expiry review of [`LogStore::recover`] is
    /// skipped after a review (see [`LogBuilder::review_interval`]); zero
    /// reviews at every call.
    pub(crate) review_interval: Duration,
    /// The expiry review after a commit runs on a thread of its own, so that
    /// the call that committed does not wait for it (see
    /// [`LogBuilder::review_in_background`]).
    pub(crate) review_in_background: bool,
}

/// Context shared by all modules of the log store.
pub(crate) struct LogCtx {
    /// File system holding the targets and the trash directories.
    pub(crate) fs: Arc<dyn FsWrite>,
    /// Writable providers of path-like resources.
    pub(crate) providers: Vec<Arc<dyn ProviderWrite>>,
    /// Admission control of the space service.
    pub(crate) admission: Arc<dyn Admission>,
    /// Retention limits.
    pub(crate) limits: Arc<dyn RetentionLimits>,
    /// Source of time.
    pub(crate) clock: Arc<dyn Clock>,
    /// Volume log locator.
    pub(crate) logs: Arc<dyn VolumeTrashes>,
    /// Account state directory.
    pub(crate) state: StateLayout,
    /// Fault injection registry; disabled in production builds.
    pub(crate) failpoints: Arc<dyn Failpoints>,
    /// Settings.
    pub(crate) settings: Settings,
    /// Space report of the space service.
    pub(crate) space: Option<Arc<dyn SpaceReporter>>,
    /// Result of the recovery that runs once per process before the first
    /// transaction. A failed recovery degrades preservation of every target
    /// to `none` with the reason `trash_error`; it never fails an operation.
    pub(crate) startup: OnceLock<std::result::Result<RecoveryReport, Error>>,
    /// Cascade of preservation paths that keeps previous content the log
    /// of the volume of a target could not keep.
    pub(crate) rescue: crate::rescue::Rescue,
}

impl LogCtx {
    /// A context with the same services and settings for a thread of its
    /// own, such as the expiry review after a commit. The cascade of
    /// preservation paths and the recovery of the process are not shared: a
    /// review keeps no previous content and does not recover.
    pub(crate) fn detached(&self) -> Self {
        Self {
            fs: Arc::clone(&self.fs),
            providers: self.providers.clone(),
            admission: Arc::clone(&self.admission),
            limits: Arc::clone(&self.limits),
            clock: Arc::clone(&self.clock),
            logs: Arc::clone(&self.logs),
            state: self.state.clone(),
            failpoints: Arc::clone(&self.failpoints),
            settings: self.settings.clone(),
            space: self.space.clone(),
            startup: OnceLock::new(),
            rescue: crate::rescue::Rescue::default(),
        }
    }

    /// Layouts of the trash directories of all volumes with an active
    /// log.
    pub(crate) fn active_logs(&self) -> Vec<TrashLayout> {
        self.logs
            .active()
            .into_iter()
            .map(TrashLayout::new)
            .collect()
    }

    /// Provider serving `scheme`.
    pub(crate) fn provider(&self, scheme: &ProviderScheme) -> Option<&Arc<dyn ProviderWrite>> {
        self.providers
            .iter()
            .find(|provider| &provider.scheme() == scheme)
    }

    /// Passes the fault injection point `point`.
    ///
    /// An injected error is reported exactly as the failure of a system call
    /// at this place; an injected crash stops the caller without cleanup.
    pub(crate) fn hit(&self, point: FailPoint, n: Option<u32>) -> std::result::Result<(), Fault> {
        let n = if point.takes_index() { n } else { None };
        match self.failpoints.hit(point, n) {
            FailAction::Continue => Ok(()),
            FailAction::Error(kind) => Err(Fault::Fs(FsError::new(kind, point.as_str(), None))),
            FailAction::Crash => Err(Fault::Halt),
        }
    }

    /// Takes the account lock that serialises the sequence and the account
    /// index across processes.
    pub(crate) fn lock_account(&self) -> FsResult<Box<dyn FileLock>> {
        self.fs
            .lock_exclusive(&self.state.account_lock()?, self.settings.lock_timeout)
    }
}

/// Failure of a log step.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Fault {
    /// A file system call failed, or an error was injected at a fault point.
    Fs(FsError),
    /// A crash was injected; the caller stops without cleanup.
    Halt,
}

impl From<FsError> for Fault {
    /// Converts the file system error into the error of the store.
    fn from(error: FsError) -> Self {
        Self::Fs(error)
    }
}

/// Creates a transaction scope; the log store is the only creator of
/// scopes.
#[expect(
    clippy::disallowed_methods,
    reason = "the operation store is the component entitled to create scopes"
)]
/// Builds the scope of the operation for the purpose.
pub(crate) fn scope(op: OpId, purpose: ScopePurpose) -> TxScope {
    TxScope::new_for_log(op, purpose)
}

/// Builder of a [`Log`].
pub struct LogBuilder {
    ctx: LogCtx,
}

impl LogBuilder {
    /// Builder with the required services.
    ///
    /// `state_dir` is the account state directory (`seq`, `ops.jsonl`); it
    /// must exist. Defaults: overwrite strategy `exchange`, lock timeout
    /// [`DEFAULT_LOCK_TIMEOUT`], no providers, no reference schemes, no space
    /// reporter, no user configuration file.
    #[must_use]
    pub fn new(
        fs: Arc<dyn FsWrite>,
        admission: Arc<dyn Admission>,
        clock: Arc<dyn Clock>,
        logs: Arc<dyn VolumeTrashes>,
        limits: Arc<dyn RetentionLimits>,
        state_dir: AbsPath,
    ) -> Self {
        let clock = Arc::new(retention::age::EffectiveClock::new(
            clock,
            fs.clone(),
            &state_dir,
        ));
        Self {
            ctx: LogCtx {
                fs,
                providers: Vec::new(),
                admission,
                limits,
                clock,
                logs,
                state: StateLayout::new(state_dir),
                failpoints: Arc::new(NoFailpoints),
                settings: Settings {
                    overwrite: OverwriteStrategy::default(),
                    lock_timeout: DEFAULT_LOCK_TIMEOUT,
                    reference_schemes: Vec::new(),
                    review_interval: Duration::ZERO,
                    review_in_background: false,
                },
                space: None,
                startup: OnceLock::new(),
                rescue: crate::rescue::Rescue::default(),
            },
        }
    }

    /// Adds a writable provider.
    #[must_use]
    pub fn provider(mut self, provider: Arc<dyn ProviderWrite>) -> Self {
        self.ctx.providers.push(provider);
        self
    }

    /// Sets the strategy of keeping overwritten files.
    #[must_use]
    pub fn overwrite(mut self, strategy: OverwriteStrategy) -> Self {
        self.ctx.settings.overwrite = strategy;
        self
    }

    /// Keeps the command log of the account (sequence, index, account lock)
    /// in `dir` instead of the state directory. The directory must exist.
    #[must_use]
    pub fn log_dir(mut self, dir: AbsPath) -> Self {
        self.ctx.state = self.ctx.state.clone().with_log(dir);
        self
    }

    /// Sets the longest wait for a lock.
    #[must_use]
    pub fn lock_timeout(mut self, timeout: Duration) -> Self {
        self.ctx.settings.lock_timeout = timeout;
        self
    }

    /// Sets the time during which [`LogStore::recover`] does not repeat
    /// the expiry review after a review ended. The review reads every entry of
    /// every log volume, so a program that starts often sets an interval
    /// to avoid its cost at every start.
    ///
    /// The review is repeated earlier when the boot changed, when the account
    /// made an operation, when the retention settings changed or when the
    /// record of the last review is missing or unreadable. The default is
    /// zero: the review runs at every call. The space service, `sweep`,
    /// `purge` and `limits` do not consult the interval.
    #[must_use]
    pub fn review_interval(mut self, interval: Duration) -> Self {
        self.ctx.settings.review_interval = interval;
        self
    }

    /// Runs the expiry review that follows a commit on a thread of its own.
    /// The review reads every entry of every log volume, which takes seconds
    /// for a log of hundreds of thousands of entries; on its own thread it
    /// does not delay the call that committed. One review runs at a time in a
    /// process; a review stopped by the end of the process is continued by a
    /// later one, because reclaiming an entry can be resumed. The default is
    /// off: the review runs before the commit returns.
    #[must_use]
    pub fn review_in_background(mut self, on: bool) -> Self {
        self.ctx.settings.review_in_background = on;
        self
    }

    /// Names the provider schemes that hold repository references and index;
    /// their targets are preserved with mode `ref`.
    #[must_use]
    pub fn reference_schemes(mut self, schemes: Vec<ProviderScheme>) -> Self {
        self.ctx.settings.reference_schemes = schemes;
        self
    }

    /// Sets the space reporter of the space service.
    #[must_use]
    pub fn space_reporter(mut self, reporter: Arc<dyn SpaceReporter>) -> Self {
        self.ctx.space = Some(reporter);
        self
    }

    /// Sets the user configuration file that `trash.limits` with
    /// `scope: user` writes.
    ///
    /// The file is written through a mutation transaction of kind
    /// `trash.limits` that does not count as a step, so the change can be
    /// undone; missing parent directories are created in the same
    /// transaction. The path is not checked here.
    ///
    /// # Errors
    ///
    /// Setting the path does not fail. Without it, [`LogStore::limits`]
    /// with `scope: user` and new values fails with `E_UNSUPPORTED`; with it,
    /// the call fails with `E_CONFIG` when the file is not valid TOML or
    /// UTF-8 and with `E_IO` when the file cannot be written.
    #[must_use]
    pub fn user_config(mut self, path: AbsPath) -> Self {
        self.ctx.limits = Arc::new(UserConfigLimits {
            limits: self.ctx.limits.clone(),
            path,
        });
        self
    }

    /// Sets the fault injection registry.
    #[cfg(feature = "failpoints")]
    #[must_use]
    pub fn failpoints(mut self, failpoints: Arc<dyn Failpoints>) -> Self {
        self.ctx.failpoints = failpoints;
        self
    }

    /// Sets the directory next to the result of the operations, in which the
    /// cascade of preservation paths keeps previous content that the volume
    /// of the target, the state directory and the other volumes cannot hold.
    /// Without it that path of the cascade is skipped.
    #[must_use]
    pub fn rescue_result_dir(mut self, dir: AbsPath) -> Self {
        self.ctx.rescue.result_dir = Some(dir);
        self
    }

    /// Sets the sizes up to which the last paths of the cascade of
    /// preservation paths take previous content: files up to `inline_max`
    /// bytes travel in the notable effect of the result, files up to
    /// `item_max` bytes, `total_max` bytes together, are held in memory. `0`
    /// disables a path.
    #[must_use]
    pub fn rescue_limits(mut self, inline_max: u64, item_max: u64, total_max: u64) -> Self {
        let result_dir = self.ctx.rescue.result_dir.take();
        self.ctx.rescue = crate::rescue::Rescue::with_limits(inline_max, item_max, total_max);
        self.ctx.rescue.result_dir = result_dir;
        self
    }

    /// Builds the log.
    ///
    /// No log file is read or written here; crash recovery runs before
    /// the first transaction or when [`LogStore::recover`] is called.
    ///
    /// # Errors
    ///
    /// Fails with `E_NOT_FOUND` when the account state directory does not
    /// exist and with `E_IO` when it is not a directory or cannot be
    /// inspected.
    pub fn build(self) -> Result<Log> {
        let state_dir = self.ctx.state.root();
        let meta = self.ctx.fs.metadata(state_dir, Follow::Follow)?;
        if meta.kind != FileKind::Directory {
            return Err(Error::new(
                ErrorCode::Io,
                format!(
                    "the trash state path {state_dir} is not a directory; remove it or choose another state directory"
                ),
            ));
        }
        Ok(Log {
            ctx: self.ctx,
            standing: std::sync::OnceLock::new(),
        })
    }
}

/// Operation log of an account.
///
/// Assembled by [`LogBuilder`] from injected services: the file system
/// ([`FsWrite`]), admission control of the space service ([`Admission`]), the
/// clock, the volume log locator ([`VolumeTrashes`], implemented by
/// [`TrashDirectories`](crate::volumes::TrashDirectories)), the retention
/// limits ([`RetentionLimits`], implemented by
/// [`ConfiguredLimits`](crate::ConfiguredLimits)) and optionally the space
/// report of the space service ([`SpaceReporter`]) and, with the feature
/// `failpoints`, a fault injection registry.
///
/// Crash recovery runs once per process before the first transaction, undo
/// or redo; when it fails, every target of the process is changed without
/// preservation and carries the irreversible reason `trash_error`. That
/// recovery does not expire entries: the expiry pass reads every entry, so
/// overdue entries expire in [`LogStore::recover`], called by the space
/// service at start, and in [`LogStore::sweep`].
pub struct Log {
    ctx: LogCtx,
    /// Source of the states of the entries that the host knows and the log
    /// does not, applied by `history`; set once by the host.
    standing: std::sync::OnceLock<std::sync::Arc<dyn nurt_contracts::log::EntryStanding>>,
}

impl Log {
    /// Removes the session limits set by `trash.limits` with
    /// `scope: session` for `session`.
    ///
    /// The host calls it when the session ends; without the call the limits
    /// are removed after the session time to live passes without calls.
    ///
    /// # Errors
    ///
    /// Fails with `E_IO` when the session file cannot be removed.
    pub fn end_session(&self, session: &SessionId) -> Result<()> {
        retention::limits::end_session(&self.ctx, session)
    }

    /// Previous content of targets that is held in the memory of the process,
    /// the last path of the cascade of preservation paths, oldest first.
    ///
    /// Content lands there only when no file could hold it; the notable effect
    /// `previous_content_relocated` of the operation names it as
    /// `memory:<id>`.
    #[must_use]
    pub fn rescued_in_memory(&self) -> Vec<crate::rescue::RescuedItem> {
        self.ctx.rescue.held()
    }

    /// Takes the content `id` out of the memory of the process, so that the
    /// caller can write it back to the target.
    #[must_use]
    pub fn take_rescued(&self, id: u64) -> Option<crate::rescue::RescuedItem> {
        self.ctx.rescue.take(id)
    }

    /// Runs crash recovery once per process; the result is kept for every
    /// later transaction, which degrades to `trash_error` after a failed
    /// recovery. No expiry pass runs here, so the time before the first
    /// transaction depends only on the entries left by an interruption.
    fn ensure_recovered(&self) {
        // A failed recovery is recorded in the context and reported by every
        // transaction as `trash_error`; the operation itself proceeds.
        recovery::ensure_recovered(&self.ctx).ok();
    }

    /// Expires the entries over the limits before an undo or a redo reads
    /// them, unless the last review still covers the present: the review
    /// after a commit is skipped within the review interval, so an entry that
    /// later operations put over the step limit would otherwise stay undoable
    /// for up to the interval. A failed review leaves the entries as they are;
    /// the undo proceeds and the next review expires them.
    fn review_before_restore(&self) {
        retention::expiry::sweep_if_due(&self.ctx).ok();
    }
}

impl LogStore for Log {
    /// Completes or reverts interrupted entries, then expires entries over
    /// the retention limits.
    ///
    /// Recovery runs first and reads only entries that are not terminal;
    /// `elapsed_ms` covers recovery alone. The expiry pass runs after it as a
    /// separate step, reads every entry and lists the entries it expired in
    /// `expired`; within the review interval of the builder after a review it
    /// reads nothing and `expired` is empty. The first call of the process
    /// also serves as the recovery before the first transaction.
    ///
    /// # Errors
    ///
    /// Fails with the error of recovery (`E_IO`); no entry is then expired.
    /// Fails with the error of the expiry pass (`E_CONFIG`, `E_IN_USE`,
    /// `E_IO`) after a successful recovery; the error then carries the
    /// recovery report in the detail `recovered`.
    fn recover(&self) -> Result<RecoveryReport> {
        let recovered = recovery::recover(&self.ctx);
        // The first pass of the process also serves as the recovery before
        // the first transaction.
        self.ctx.startup.set(recovered.clone()).ok();
        let mut report = recovered?;
        let swept = retention::expiry::sweep_if_due(&self.ctx).map_err(|error| {
            error.with_detail(
                "recovered",
                serde_json::to_value(&report).unwrap_or_default(),
            )
        })?;
        report.expired = swept.expired.into_iter().map(|entry| entry.op).collect();
        Ok(report)
    }

    /// Begins the transaction after recovering the store.
    fn begin(&self, request: BeginRequest) -> Box<dyn MutationTx + '_> {
        self.ensure_recovered();
        tx::begin(&self.ctx, request)
    }

    /// Returns the forecast for the targets.
    fn forecast(&self, targets: &[ForecastTarget]) -> Forecast {
        crate::forecast::forecast(&self.ctx, targets)
    }

    /// Rolls back the committed operation for the reason.
    fn rollback_committed(&self, op: OpId, reason: RollbackReason) -> Result<UndoOutcome> {
        self.ensure_recovered();
        undo::rollback_committed(&self.ctx, op, reason)
    }

    /// Returns the operation records that match the query.
    fn history(&self, query: &HistoryQuery) -> Result<Vec<OperationRecord>> {
        history::history(&self.ctx, query)
    }

    /// Returns the operation records that match the query, with the states
    /// that the host knows applied before the filter of the state.
    fn listing(&self, query: &HistoryQuery) -> Result<Vec<OperationRecord>> {
        match self.standing.get() {
            Some(standing) => history::history_standing(&self.ctx, query, standing.as_ref()),
            None => history::history(&self.ctx, query),
        }
    }

    /// Keeps the source of the states that the host knows; a second source is
    /// ignored.
    fn set_standing(&self, standing: std::sync::Arc<dyn nurt_contracts::log::EntryStanding>) {
        self.standing.set(standing).ok();
    }

    /// Records that inverse programs undid the committed entry.
    fn mark_undone(&self, op: OpId) -> Result<()> {
        crate::standing::mark_undone(&self.ctx, op)
    }

    /// Expires at once the committed entry that holds nothing to restore.
    fn mark_expired(&self, op: OpId, reason: ExpiryReason) -> Result<()> {
        crate::standing::mark_expired(&self.ctx, op, reason)
    }

    /// Returns the newest operation when there is one.
    fn newest_op(&self) -> Result<Option<OpId>> {
        history::newest_op(&self.ctx)
    }

    /// Returns the details of the operation.
    fn details(&self, op: OpId) -> Result<OperationDetails> {
        history::details(&self.ctx, op)
    }

    /// Undoes the operation selected by the request, after the expiry review
    /// that the operations since the last review made due.
    fn undo(&self, request: &UndoRequest) -> Result<UndoOutcome> {
        self.ensure_recovered();
        self.review_before_restore();
        undo::undo(&self.ctx, request)
    }

    /// Redoes the operation selected by the request, after the expiry review
    /// that the operations since the last review made due.
    fn redo(&self, request: &RedoRequest) -> Result<UndoOutcome> {
        self.ensure_recovered();
        self.review_before_restore();
        undo::redo(&self.ctx, request)
    }

    /// Pins the entries selected by the request.
    fn pin(&self, request: &PinRequest) -> Result<PinOutcome> {
        pin::pin(&self.ctx, request)
    }

    /// Purges the entries selected by the request.
    fn purge(&self, request: &PurgeRequest) -> Result<PurgeOutcome> {
        retention::expiry::purge(&self.ctx, request)
    }

    /// Returns the plan of the purge for the request.
    fn purge_plan(&self, request: &PurgeRequest) -> Result<PurgePlan> {
        let facts = retention::expiry::purge_plan(&self.ctx, request)?;
        // The sessions are recorded in the index of the account, so only the
        // entries of the account have one.
        let sessions: std::collections::BTreeMap<OpId, SessionId> = history::history(
            &self.ctx,
            &HistoryQuery {
                limit: Some(u32::MAX),
                ..HistoryQuery::default()
            },
        )?
        .into_iter()
        .filter_map(|record| Some((OpId(record.id), SessionId(record.session?))))
        .collect();
        let candidates = facts
            .into_iter()
            .map(|fact| PurgeCandidate {
                session: fact.own.then(|| sessions.get(&fact.op).cloned()).flatten(),
                op: fact.op,
                account: fact.account,
                own: fact.own,
                time: fact.time,
                files: fact.files,
                bytes: fact.bytes,
                pinned: fact.pinned,
            })
            .collect();
        Ok(PurgePlan { candidates })
    }

    /// Returns the states of the log by delegating to the retention status.
    ///
    /// # Errors
    ///
    /// Returns the error of the status query.
    fn status_for(&self, request: &StatusRequest) -> Result<Vec<LogState>> {
        retention::limits::status(&self.ctx, request)
    }

    /// Applies the limits request and returns its outcome.
    fn limits(&self, request: &LimitsRequest) -> Result<LimitsOutcome> {
        retention::limits::limits(&self.ctx, request)
    }

    /// Space report of the injected [`SpaceReporter`].
    ///
    /// # Errors
    ///
    /// Fails with `E_SERVICE_NOT_RUNNING` when no space reporter is
    /// configured, otherwise with the error of the reporter (`E_NOT_FOUND`
    /// for an unknown volume).
    fn space(&self, volume: Option<&AbsPath>) -> Result<Vec<VolumeSpace>> {
        match &self.ctx.space {
            Some(reporter) => reporter.space(volume),
            None => Err(Error::new(
                ErrorCode::ServiceNotRunning,
                "the space service is not connected to the trash; start the space service",
            )),
        }
    }

    /// Removes the entries that expired and returns the report.
    fn sweep(&self) -> Result<SweepReport> {
        retention::expiry::sweep(&self.ctx)
    }

    /// Returns the changes of the session that match the query.
    fn session_changes(&self, query: &SessionChangesQuery) -> Result<SessionChanges> {
        session::session_changes(&self.ctx, query, &mut || Ok(()))
    }

    /// Returns the changes of the session that match the query, calling
    /// `check` before each path.
    fn session_changes_checked(
        &self,
        query: &SessionChangesQuery,
        check: &mut dyn FnMut() -> Result<()>,
    ) -> Result<SessionChanges> {
        session::session_changes(&self.ctx, query, check)
    }

    /// Returns the changes of the entry, optionally with the content.
    fn entry_changes(&self, op: OpId, with_content: bool) -> Result<SessionChanges> {
        session::entry_changes(&self.ctx, op, with_content)
    }

    /// Returns the reasons recorded for the session after the operation.
    fn session_reasons(
        &self,
        session: &SessionId,
        after: Option<OpId>,
    ) -> Result<Vec<SessionReason>> {
        session::session_reasons(&self.ctx, session, after)
    }

    /// Returns the preview of the undo for the request.
    fn undo_preview(&self, request: &UndoRequest) -> Result<UndoPreview> {
        self.ensure_recovered();
        undo::preview(&self.ctx, request)
    }

    /// Marks the session at the position that the request selects.
    fn mark_session(&self, request: &MarkRequest) -> Result<MarkOutcome> {
        session::mark_session(&self.ctx, request)
    }

    /// Returns the marks of the session.
    fn session_marks(&self, session: &SessionId) -> Result<Vec<SessionMark>> {
        session::session_marks(&self.ctx, session)
    }
}

impl EntryCatalog for Log {
    /// Locks the entry of the operation on the volume.
    fn lock_entry(&self, volume: &VolumeId, op: OpId) -> Result<Box<dyn FileLock>> {
        catalog::lock_entry(&self.ctx, volume, op)
    }

    /// Returns the summaries of the entries of the volume.
    fn entries(&self, volume: &VolumeId) -> Result<Vec<EntrySummary>> {
        catalog::entries(&self.ctx, volume)
    }

    /// Returns the items that the entry of the operation holds.
    fn held_items(&self, volume: &VolumeId, op: OpId) -> Result<Vec<HeldItem>> {
        catalog::held_items(&self.ctx, volume, op)
    }

    /// Begins the reclaim of the entry of the operation.
    fn begin_reclaim(
        &self,
        volume: &VolumeId,
        op: OpId,
        reason: ExpiryReason,
    ) -> Result<ReclaimPaths> {
        catalog::begin_reclaim(&self.ctx, volume, op, reason)
    }

    /// Completes the reclaim of the entry and returns it.
    fn complete_reclaim(&self, volume: &VolumeId, op: OpId) -> Result<ExpiredEntry> {
        catalog::complete_reclaim(&self.ctx, volume, op)
    }

    /// Marks the items of the entry as released.
    fn mark_released(&self, volume: &VolumeId, op: OpId, items: &[u32]) -> Result<()> {
        catalog::mark_released(&self.ctx, volume, op, items)
    }

    /// Finishes the release of the entry.
    fn finish_release(&self, volume: &VolumeId, op: OpId) -> Result<()> {
        catalog::finish_release(&self.ctx, volume, op)
    }
}

#[cfg(test)]
mod tests;

/// File system and services for tests of the log store.
///
/// [`DiskFs`](test_support::DiskFs) implements the file system interface on
/// a temporary directory: two volumes (`vol-a`, `vol-b`) with configurable
/// features, a log of every mutating call, injected faults, counters of
/// copied and cloned bytes, simulated special files, refused metadata
/// elements and account identifiers of files.
#[cfg(test)]
pub(crate) mod test_support;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
