// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-trash::recovery
// Responsibility:   Recovery of the log entries that a crash interrupted, so that each ends fully applied or fully reverted.
// Dependencies:     nurt_contracts, nurt_fs, nurt_testkit, sha2
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Crash recovery.
//!
//! Recovery runs once per process before the first transaction and at start
//! of the space service. Each interrupted operation ends fully applied or
//! fully reverted, and previous content is never discarded.
//!
//! Interrupted entries are found through the markers in `pending/`; the cost
//! grows with the number of non-terminal entries, not with the log size.
//! An entry is touched only under its lock; a held lock means a live
//! transaction. When the markers cannot be listed, every entry is scanned,
//! reading only state files; that scan completes rollbacks and leaves
//! prepared entries unchanged.
//!
//! Actions: an unfinished entry directory is removed; a prepared entry is
//! rolled back target by target in reverse order and becomes `undone`; a
//! started rollback is completed; a committed entry gets its missing index
//! row and its released items are reconciled. An unreadable manifest or
//! state, a digest mismatch or previous content that cannot be found makes
//! the entry `corrupt` without any other change. A multi-volume entry is
//! completed on every volume when any part is committed. The state
//! `rolling_back` is durable before the first change, so an interrupted
//! recovery is completed by the next one.
//!
//! The previous content of a target is under the target name, in the block
//! of the entry, or under the staged name after an interrupted exchange of
//! names. It is identified by file identity, size and modification time for
//! strategies that keep the original file, by size for clones and copies
//! (whose blocks get their final name only when complete), and by content
//! hash whenever both sides have one. Current content replaced by recovery is
//! moved into the entry, never deleted.

use std::io::{Read, Seek, SeekFrom};
use std::num::NonZeroUsize;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::Duration;

use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::fs::{
    AbsPath, ContentHash, Durability, ExtendedMeta, FileId, FileKind, FileLock, FileMeta, Follow,
    Fs, FsError, FsErrorKind, FsWrite, ProviderSnapshot, RenameMode, ScopePurpose, TxScope,
};
use nurt_contracts::log::{
    EntryState, OpId, PreserveMode, RecoveryReport, TargetAction, TargetIndex, TargetPath,
    UndoneCause,
};
use nurt_fs::failpoint::FailPoint;
use sha2::{Digest, Sha256};

use crate::blob;
use crate::integrity::{self, ManifestVerdict};
use crate::layout::{self, EntryLayout, TrashLayout};
use crate::manifest::{
    self, BeforeRecord, IndexPart, IndexRow, ItemState, Items, Manifest, ReadError, StateRecord,
    TargetRecord,
};
use crate::store::{self, Fault, LogCtx};
use crate::undo;

/// Facts about a file system entry, recorded before the change or observed
/// during recovery. Unknown facts are `None`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Facts {
    /// Entry kind.
    pub(crate) kind: Option<FileKind>,
    /// Logical size in bytes.
    pub(crate) size: Option<u64>,
    /// Modification time, nanoseconds since the Unix epoch.
    pub(crate) modified_ns: Option<i64>,
    /// File identity.
    pub(crate) file_id: Option<FileId>,
    /// Content hash.
    pub(crate) hash: Option<ContentHash>,
}

/// Whether observed facts denote the recorded previous state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Likeness {
    Same,
    Different,
    /// Only a content hash can decide.
    Undecided,
}

/// How a holder of content relates to the original file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Identity {
    /// The holder is expected to be the original file itself.
    Original,
    /// The holder is a complete copy of the original content.
    Copy,
}

/// Returns how closely the current facts resemble the recorded facts.
fn likeness(before: &Facts, now: &Facts, identity: Identity) -> Likeness {
    if let (Some(recorded), Some(observed)) = (before.hash, now.hash) {
        return if recorded == observed {
            Likeness::Same
        } else {
            Likeness::Different
        };
    }
    if let (Some(recorded), Some(observed)) = (before.kind, now.kind)
        && recorded != observed
    {
        return Likeness::Different;
    }
    let is_directory = before.kind == Some(FileKind::Directory);
    let sizes_differ =
        !is_directory && matches!((before.size, now.size), (Some(a), Some(b)) if a != b);
    match identity {
        Identity::Original => original_likeness(before, now, is_directory, sizes_differ),
        Identity::Copy if sizes_differ => Likeness::Different,
        Identity::Copy if is_directory || before.size.is_some() => Likeness::Same,
        Identity::Copy if before.hash.is_some() => Likeness::Undecided,
        Identity::Copy => Likeness::Different,
    }
}

/// Likeness of a holder expected to be the original file: the file identity
/// decides first, then the size and the modification time.
fn original_likeness(
    before: &Facts,
    now: &Facts,
    is_directory: bool,
    sizes_differ: bool,
) -> Likeness {
    match (before.file_id, now.file_id) {
        (Some(recorded), Some(observed)) if recorded != observed => Likeness::Different,
        (Some(_), Some(_)) if is_directory => Likeness::Same,
        (Some(_), Some(_)) => {
            let times_differ = matches!(
                (before.modified_ns, now.modified_ns),
                (Some(a), Some(b)) if a != b
            );
            if sizes_differ || times_differ {
                Likeness::Different
            } else {
                Likeness::Same
            }
        }
        _ if sizes_differ => Likeness::Different,
        _ if before.hash.is_some() => Likeness::Undecided,
        _ => Likeness::Different,
    }
}

/// Likeness of the current target. A target preserved as a copy can be the
/// copy itself, put back by an interrupted rollback: a new file with another
/// identity. When the recorded hash exists, only the content hash can tell it
/// from changed content of the same size.
fn target_likeness(before: &Facts, now: &Facts, identity: Identity) -> Likeness {
    let decided = likeness(before, now, Identity::Original);
    let may_be_the_copy = identity == Identity::Copy
        && before.hash.is_some()
        && now.hash.is_none()
        && before.kind == Some(FileKind::File)
        && now.kind == Some(FileKind::File)
        && !matches!((before.size, now.size), (Some(a), Some(b)) if a != b);
    if decided == Likeness::Different && may_be_the_copy {
        Likeness::Undecided
    } else {
        decided
    }
}

/// Place that holds the previous content of a target.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Holder {
    /// The block of the entry.
    Blob,
    /// The staged name of the target (exchange interrupted before the old
    /// file was moved into the block).
    Staged,
}

/// Action of recovery for one target whose content was preserved by name,
/// clone or copy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ContentAction {
    /// The target holds the previous state.
    Keep,
    /// Move the previous content from the holder back to the target name;
    /// when `displace` is set, the current target is first moved into the
    /// entry.
    Restore {
        /// Place of the previous content.
        from: Holder,
        /// The target name is occupied.
        displace: bool,
    },
    /// The target did not exist before; move the current target into the
    /// entry.
    DisplaceCreated,
    /// Content hashes of the observed entries are needed to decide.
    NeedHashes,
    /// The previous content cannot be located; change nothing.
    Lost,
}

/// Observations of one target, its block and its staged name.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct TargetScene {
    /// The target existed before the change.
    pub(crate) existed: bool,
    /// Facts recorded before the change.
    pub(crate) before: Facts,
    /// Current target, when present.
    pub(crate) target: Option<Facts>,
    /// Block of the entry, when present.
    pub(crate) blob: Option<Facts>,
    /// Staged file of the target, when present.
    pub(crate) staged: Option<Facts>,
}

/// Decides how to roll back one target preserved by `mode`.
///
/// Only content-holding strategies are decided here: [`PreserveMode::Moved`],
/// [`PreserveMode::Exchange`], [`PreserveMode::ReplaceBackup`],
/// [`PreserveMode::Hardlink`], [`PreserveMode::Clone`],
/// [`PreserveMode::Copy`] and [`PreserveMode::Created`]. Other strategies
/// yield [`ContentAction::Lost`], so that a caller that routes them here by
/// mistake changes nothing.
pub(crate) fn decide_content(mode: PreserveMode, scene: &TargetScene) -> ContentAction {
    let block_identity = match mode {
        PreserveMode::Moved
        | PreserveMode::Exchange
        | PreserveMode::ReplaceBackup
        | PreserveMode::Hardlink => Identity::Original,
        PreserveMode::Clone | PreserveMode::Copy => Identity::Copy,
        PreserveMode::Created => {
            return if scene.target.is_some() {
                ContentAction::DisplaceCreated
            } else {
                ContentAction::Keep
            };
        }
        _ => return ContentAction::Lost,
    };
    if !scene.existed {
        return if scene.target.is_some() {
            ContentAction::DisplaceCreated
        } else {
            ContentAction::Keep
        };
    }
    let target = scene
        .target
        .map(|facts| target_likeness(&scene.before, &facts, block_identity));
    if target == Some(Likeness::Same) {
        return ContentAction::Keep;
    }
    // A target that may still hold the previous content is decided by its
    // hash first: restoring a holder would displace an untouched target.
    if target == Some(Likeness::Undecided)
        && scene
            .target
            .is_some_and(|facts| facts.kind == Some(FileKind::File) && facts.hash.is_none())
    {
        return ContentAction::NeedHashes;
    }
    let candidates = [
        (Holder::Blob, scene.blob, block_identity),
        (Holder::Staged, scene.staged, Identity::Original),
    ];
    let mut undecided = target == Some(Likeness::Undecided);
    for (holder, facts, identity) in candidates {
        let Some(facts) = facts else { continue };
        match likeness(&scene.before, &facts, identity) {
            Likeness::Same => {
                return ContentAction::Restore {
                    from: holder,
                    displace: scene.target.is_some(),
                };
            }
            Likeness::Undecided => undecided = true,
            Likeness::Different => {}
        }
    }
    if undecided {
        ContentAction::NeedHashes
    } else {
        ContentAction::Lost
    }
}

/// Wait for the lock of an entry: none. A held lock belongs to a live
/// transaction, which recovery leaves alone.
const LIVE_LOCK_WAIT: Duration = Duration::ZERO;
/// Upper bound of worker threads per pass.
const MAX_WORKERS: usize = 8;
/// Workers removing an unfinished entry directory.
const REMOVE_WORKERS: usize = 1;
/// Permission bits of the directory of displaced content.
const DISPLACED_MODE: u32 = 0o700;
/// Permission bits of a trash directory created again by recovery.
const TRASH_DIR_MODE: u32 = 0o700;
/// Buffer size for hashing the kept prefix of an appended file.
const HASH_BUFFER: usize = 64 * 1024;
/// Commands whose entries restore items of other entries.
const UNDO_COMMANDS: [&str; 2] = ["undo", "redo"];

/// Full scan of `ops/` made because the marker directory could not be
/// listed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FullScan {
    /// Trash directory.
    pub(crate) log: AbsPath,
    /// Entries whose state was read.
    pub(crate) entries: u64,
    /// Time spent.
    pub(crate) elapsed: Duration,
}

/// Detailed result of a recovery pass; [`recover`] reports its contract
/// part.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct RecoveryOutcome {
    /// Result in the form of the log interface.
    pub(crate) report: RecoveryReport,
    /// Parts of multi-volume entries completed to `committed`.
    pub(crate) rolled_forward: Vec<OpId>,
    /// Committed entries whose missing index row was appended.
    pub(crate) index_appended: Vec<OpId>,
    /// Entries whose item state file is damaged; their items are treated as
    /// unavailable and the entries are left for salvage.
    pub(crate) items_damaged: Vec<OpId>,
    /// Committed undo entries whose source entries still await their update;
    /// their markers are kept.
    pub(crate) sources_pending: Vec<OpId>,
    /// Entries skipped because a live transaction holds their lock.
    pub(crate) live: Vec<OpId>,
    /// Entries left unchanged because their outcome cannot be decided yet: a
    /// prepared entry without marker, or a multi-volume entry with a part
    /// that cannot be read.
    pub(crate) unresolved: Vec<OpId>,
    /// Entries left non-terminal after an error; retried by the next pass.
    pub(crate) deferred: Vec<(OpId, String)>,
    /// Log directories with an unknown format version, left untouched.
    pub(crate) foreign: Vec<AbsPath>,
    /// Full scans made.
    pub(crate) full_scans: Vec<FullScan>,
    /// State files read.
    pub(crate) states_read: u64,
}

impl RecoveryOutcome {
    /// Merges the other result into this one.
    fn merge(&mut self, other: Self) {
        let report = other.report;
        self.report.rolled_back.extend(report.rolled_back);
        self.report
            .completed_rollbacks
            .extend(report.completed_rollbacks);
        self.report
            .completed_reclaims
            .extend(report.completed_reclaims);
        self.report.corrupt.extend(report.corrupt);
        self.report.expired.extend(report.expired);
        self.rolled_forward.extend(other.rolled_forward);
        self.index_appended.extend(other.index_appended);
        self.items_damaged.extend(other.items_damaged);
        self.sources_pending.extend(other.sources_pending);
        self.live.extend(other.live);
        self.unresolved.extend(other.unresolved);
        self.deferred.extend(other.deferred);
        self.foreign.extend(other.foreign);
        self.full_scans.extend(other.full_scans);
        self.states_read += other.states_read;
    }

    /// Sorts the lists of the report.
    fn sort(&mut self) {
        for list in [
            &mut self.report.rolled_back,
            &mut self.report.completed_rollbacks,
            &mut self.report.completed_reclaims,
            &mut self.report.corrupt,
            &mut self.report.expired,
            &mut self.rolled_forward,
            &mut self.index_appended,
            &mut self.items_damaged,
            &mut self.sources_pending,
            &mut self.live,
            &mut self.unresolved,
        ] {
            list.sort_unstable();
            list.dedup();
        }
        self.deferred.sort();
    }

    /// Records the result of the operation in the matching list.
    fn record(&mut self, op: OpId, result: EntryResult) {
        let list = match result {
            EntryResult::Discarded | EntryResult::RolledBack => &mut self.report.rolled_back,
            EntryResult::CompletedRollback => &mut self.report.completed_rollbacks,
            EntryResult::Corrupt => &mut self.report.corrupt,
            EntryResult::RolledForward => &mut self.rolled_forward,
            EntryResult::Settled {
                appended,
                items_damaged,
            } => {
                if items_damaged {
                    self.items_damaged.push(op);
                }
                if !appended {
                    return;
                }
                &mut self.index_appended
            }
            EntryResult::SourcesPending => &mut self.sources_pending,
            EntryResult::Live => &mut self.live,
            EntryResult::Unresolved => &mut self.unresolved,
            EntryResult::MarkerOnly => return,
        };
        list.push(op);
    }
}

/// What recovery did with one entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EntryResult {
    /// An unfinished entry directory was removed.
    Discarded,
    /// A prepared entry was rolled back.
    RolledBack,
    /// A started rollback was completed.
    CompletedRollback,
    /// A part of a multi-volume entry was completed to `committed`.
    RolledForward,
    /// The entry was marked corrupt.
    Corrupt,
    /// A committed or partial entry was checked.
    Settled { appended: bool, items_damaged: bool },
    /// A committed undo entry still awaits the update of its sources.
    SourcesPending,
    /// Only a superfluous marker was removed.
    MarkerOnly,
    /// A live transaction holds the entry.
    Live,
    /// The entry was left unchanged.
    Unresolved,
}

/// Completes or reverts the interrupted entries of all active logs.
///
/// Expiry of overdue entries and completion of reclaims are made by the
/// retention module and are not part of this pass.
///
/// # Errors
///
/// Fails with `E_IO` when a trash directory cannot be read and when the
/// pass was interrupted. It also fails when an entry could not be recovered.
/// Such an entry stays non-terminal, is listed in the details and is retried
/// by the next pass.
pub(crate) fn recover(ctx: &LogCtx) -> Result<RecoveryReport> {
    let outcome = recover_detailed(ctx)?;
    if outcome.deferred.is_empty() {
        return Ok(outcome.report);
    }
    let ops: Vec<u64> = outcome.deferred.iter().map(|(op, _)| op.0).collect();
    let causes: Vec<&str> = outcome
        .deferred
        .iter()
        .map(|(_, cause)| cause.as_str())
        .collect();
    Err(Error::new(
        ErrorCode::Io,
        format!(
            "{} trash entries could not be recovered; they are retried at the next start",
            ops.len()
        ),
    )
    .with_detail("deferred", serde_json::json!(ops))
    .with_detail("causes", serde_json::json!(causes)))
}

/// Runs recovery once per process and shares the result with every caller.
///
/// Concurrent callers wait for the single pass.
///
/// # Errors
///
/// Returns the error of the first pass. The caller then keeps no previous
/// content (reason `trash_error`) and proceeds with the operation.
pub(crate) fn ensure_recovered(ctx: &LogCtx) -> Result<()> {
    ctx.startup
        .get_or_init(|| recover(ctx))
        .as_ref()
        .map(|_| ())
        .map_err(Clone::clone)
}

/// Recovery pass with the detailed outcome.
///
/// # Errors
///
/// Fails as [`recover`]. Entries left after an error do not fail this pass;
/// they are listed in the outcome as deferred.
pub(crate) fn recover_detailed(ctx: &LogCtx) -> Result<RecoveryOutcome> {
    let started = ctx.clock.monotonic();
    ctx.hit(FailPoint::RecoveryStarted, None)
        .map_err(fault_error)?;
    let logs = ctx.active_logs();
    let mut outcome = RecoveryOutcome::default();
    let mut failure = None;
    for result in parallel_map(&logs, |log| recover_volume(ctx, log)) {
        match result {
            Ok(volume) => outcome.merge(volume),
            Err(Fault::Halt) => return Err(fault_error(Fault::Halt)),
            Err(fault) => {
                failure.get_or_insert(fault);
            }
        }
    }
    if let Some(fault) = failure {
        return Err(fault_error(fault));
    }
    outcome.sort();
    outcome
        .report
        .needs_salvage
        .clone_from(&outcome.items_damaged);
    outcome.report.skipped_live.clone_from(&outcome.live);
    outcome.report.unresolved.clone_from(&outcome.unresolved);
    let elapsed = ctx.clock.monotonic().saturating_sub(started);
    outcome.report.elapsed_ms = u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX);
    Ok(outcome)
}

/// Converts the fault into an error.
fn fault_error(fault: Fault) -> Error {
    match fault {
        Fault::Fs(error) => error.into(),
        Fault::Halt => Error::new(
            ErrorCode::Io,
            "log recovery was interrupted; it resumes at the next start",
        ),
    }
}

/// Applies `work` to every item on up to [`MAX_WORKERS`] threads, keeping
/// the order of items.
fn parallel_map<T: Sync, R: Send>(items: &[T], work: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let workers = thread::available_parallelism()
        .map_or(1, NonZeroUsize::get)
        .min(MAX_WORKERS)
        .min(items.len());
    if workers <= 1 {
        return items.iter().map(&work).collect();
    }
    let chunk = items.len().div_ceil(workers);
    let work = &work;
    thread::scope(|scope| {
        let handles: Vec<_> = items
            .chunks(chunk)
            .map(|part| scope.spawn(move || part.iter().map(work).collect::<Vec<R>>()))
            .collect();
        handles
            .into_iter()
            .flat_map(|handle| match handle.join() {
                Ok(results) => results,
                Err(payload) => std::panic::resume_unwind(payload),
            })
            .collect()
    })
}

/// Returns the file system of the context as a reader.
fn reader(ctx: &LogCtx) -> &dyn Fs {
    &*ctx.fs
}

/// Recovers the entries of the log `log`: skips a log of an unsupported format, finds the entries to examine from the pending markers or by scanning, recovers each in parallel and returns the combined outcome.
///
/// # Errors
///
/// Returns a halt fault when a fail point halts the run or when the format of the log cannot be read.
fn recover_volume(
    ctx: &LogCtx,
    log: &TrashLayout,
) -> std::result::Result<RecoveryOutcome, Fault> {
    let mut outcome = RecoveryOutcome::default();
    if !version_supported(reader(ctx), log)? {
        outcome.foreign.push(log.root().clone());
        return Ok(outcome);
    }
    let states_read = AtomicU64::new(0);
    let (ops, marked) = if let Ok(ops) = layout::pending_entries(reader(ctx), log) {
        (ops, true)
    } else {
        let started = ctx.clock.monotonic();
        let ops = scan_candidates(ctx, log, &states_read)?;
        outcome.full_scans.push(FullScan {
            log: log.root().clone(),
            entries: states_read.load(Ordering::Relaxed),
            elapsed: ctx.clock.monotonic().saturating_sub(started),
        });
        (ops, false)
    };
    let results = parallel_map(&ops, |&op| {
        let result = recover_entry(ctx, log, op, marked, &states_read);
        let index = u32::try_from(op.0).unwrap_or(u32::MAX);
        let passed = ctx.hit(FailPoint::RecoveryEntry, Some(index));
        (op, result.and_then(|result| passed.map(|()| result)))
    });
    for (op, result) in results {
        match result {
            Ok(result) => outcome.record(op, result),
            Err(Fault::Halt) => return Err(Fault::Halt),
            Err(Fault::Fs(error)) => outcome.deferred.push((op, error.to_string())),
        }
    }
    outcome.states_read += states_read.load(Ordering::Relaxed);
    Ok(outcome)
}

/// Whether the trash directory has a format this implementation writes;
/// a log without a version file is taken as current.
fn version_supported(fs: &dyn Fs, log: &TrashLayout) -> std::result::Result<bool, Fault> {
    match manifest::read_bytes(fs, &log.version()?) {
        Ok(bytes) => Ok(String::from_utf8_lossy(&bytes).trim() == layout::VERSION_TEXT),
        Err(error) if error.kind == FsErrorKind::NotFound => Ok(true),
        Err(error) => Err(error.into()),
    }
}

/// Entries to examine when the markers cannot be listed: unfinished entry
/// directories and entries whose state is `rolling_back` or `prepared`. The
/// scan reads one state file per entry, in parallel.
fn scan_candidates(
    ctx: &LogCtx,
    log: &TrashLayout,
    states_read: &AtomicU64,
) -> std::result::Result<Vec<OpId>, Fault> {
    let fs = reader(ctx);
    let ops_dir = log.ops_dir()?;
    let listing = match fs.read_dir(&ops_dir) {
        Ok(listing) => listing,
        Err(error) if error.kind == FsErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error.into()),
    };
    let mut unfinished = Vec::new();
    for entry in listing {
        let name = entry?.name;
        let stem = name
            .to_str()
            .and_then(|name| name.strip_suffix(layout::TMP_SUFFIX));
        if let Some(op) = stem.and_then(layout::parse_entry_name) {
            unfinished.push(op);
        }
    }
    let entries = layout::entries(fs, log)?;
    let states = parallel_map(&entries, |&op| {
        states_read.fetch_add(1, Ordering::Relaxed);
        let state = log
            .entry(op)
            .ok()
            .and_then(|entry| entry.state().ok())
            .and_then(|path| manifest::read_state(fs, &path).ok());
        (op, state)
    });
    let mut candidates = unfinished;
    candidates.extend(states.into_iter().filter_map(|(op, state)| {
        state
            .filter(|record| matches!(record.state, EntryState::Prepared | EntryState::RollingBack))
            .map(|_| op)
    }));
    candidates.sort_unstable();
    candidates.dedup();
    Ok(candidates)
}

/// Recovers one entry under its lock.
fn recover_entry(
    ctx: &LogCtx,
    log: &TrashLayout,
    op: OpId,
    marked: bool,
    states_read: &AtomicU64,
) -> std::result::Result<EntryResult, Fault> {
    let lock_path = log.entry_lock(op)?;
    let scope = store::scope(op, ScopePurpose::Recovery);
    let Some(lock) = lock_entry(ctx, log, &scope, &lock_path)? else {
        return Ok(EntryResult::Live);
    };
    let entry = Entry {
        ctx,
        log,
        op,
        marked,
        layout: log.entry(op)?,
        scope,
    };
    let result = entry.recover(states_read);
    drop(lock);
    if matches!(
        result,
        Ok(EntryResult::Discarded
            | EntryResult::RolledBack
            | EntryResult::CompletedRollback
            | EntryResult::RolledForward
            | EntryResult::Corrupt
            | EntryResult::Settled { .. }
            | EntryResult::MarkerOnly)
    ) {
        // A lock file left behind is harmless: the next transaction or
        // recovery pass locks it again.
        ctx.fs.remove_file(&entry.scope, &lock_path).ok();
    }
    result
}

/// Takes the lock of an entry; `None` when a live transaction holds it.
///
/// A crash can leave a log whose lock directory never became durable
/// while its marker did; the directory is then created again, so that the
/// entry is decided instead of being retried forever.
fn lock_entry(
    ctx: &LogCtx,
    log: &TrashLayout,
    scope: &TxScope,
    lock_path: &AbsPath,
) -> std::result::Result<Option<Box<dyn FileLock>>, Fault> {
    // A held lock is the answer, not an error to report: the processes that
    // hold the file are not listed, which would read the descriptors of every
    // process of the machine for each entry recovery leaves alone.
    let lock = |ctx: &LogCtx| match ctx
        .fs
        .lock_exclusive_without_holders(lock_path, LIVE_LOCK_WAIT)
    {
        Ok(lock) => Ok(Some(lock)),
        Err(error) if error.kind == FsErrorKind::InUse => Ok(None),
        Err(error) => Err(error),
    };
    match lock(ctx) {
        Err(error) if error.kind == FsErrorKind::NotFound => {}
        other => return Ok(other?),
    }
    match ctx
        .fs
        .create_dir(scope, &log.lock_dir()?, TRASH_DIR_MODE)
    {
        Ok(()) => ctx.fs.sync_dir(scope, log.root())?,
        Err(error) if error.kind == FsErrorKind::Exists => {}
        Err(error) => return Err(error.into()),
    }
    Ok(lock(ctx)?)
}

/// One entry being recovered, with its lock held.
struct Entry<'a> {
    ctx: &'a LogCtx,
    log: &'a TrashLayout,
    op: OpId,
    /// The entry has a marker in `pending/`.
    marked: bool,
    layout: EntryLayout,
    scope: TxScope,
}

type Step<T> = std::result::Result<T, Fault>;

impl Entry<'_> {
    /// Returns the write access to the file system.
    fn fs(&self) -> &dyn FsWrite {
        &*self.ctx.fs
    }

    /// Returns the read access to the file system.
    fn read(&self) -> &dyn Fs {
        reader(self.ctx)
    }

    /// Recovers the entry and returns the result.
    fn recover(&self, states_read: &AtomicU64) -> Step<EntryResult> {
        if !exists(self.read(), self.layout.dir())? {
            return self.discard_unfinished();
        }
        states_read.fetch_add(1, Ordering::Relaxed);
        let record = match manifest::read_state(self.read(), &self.layout.state()?) {
            Ok(record) => Some(record),
            Err(ReadError::Format(_)) => None,
            Err(ReadError::Fs(error)) if error.kind == FsErrorKind::NotFound => None,
            Err(ReadError::Fs(error)) => return Err(error.into()),
        };
        let Some(record) = record else {
            return self.corrupt_if_marked();
        };
        match record.state {
            EntryState::Prepared if self.marked => self.prepared(),
            EntryState::Prepared => Ok(EntryResult::Unresolved),
            EntryState::RollingBack => {
                let cause = record.cause.unwrap_or(UndoneCause::Crash);
                match self.manifest()? {
                    Some((manifest, _)) => self.roll_back(&manifest, cause, true),
                    None => self.mark_corrupt(),
                }
            }
            EntryState::Committed | EntryState::Partial if self.marked => self.settle(record.state),
            _ => self.finish(EntryResult::MarkerOnly),
        }
    }

    /// Removes the directory of an entry that never became prepared.
    fn discard_unfinished(&self) -> Step<EntryResult> {
        let unfinished = self.log.entry_tmp(self.op)?;
        let discarded = exists(self.read(), unfinished.dir())?;
        if discarded {
            self.fs()
                .remove_tree(&self.scope, unfinished.dir(), REMOVE_WORKERS)?;
            self.fs().sync_dir(&self.scope, &self.log.ops_dir()?)?;
        }
        self.finish(if discarded {
            EntryResult::Discarded
        } else {
            EntryResult::MarkerOnly
        })
    }

    /// Removes the marker of the entry, when it has one, and returns
    /// `result`.
    fn finish(&self, result: EntryResult) -> Step<EntryResult> {
        if self.marked {
            match self
                .fs()
                .remove_file(&self.scope, &self.log.pending(self.op)?)
            {
                Ok(()) => {}
                Err(error) if error.kind == FsErrorKind::NotFound => {}
                Err(error) => return Err(error.into()),
            }
            self.fs()
                .sync_dir(&self.scope, &self.log.pending_dir()?)?;
        }
        Ok(result)
    }

    /// Marks the entry as corrupt when it was marked before.
    fn corrupt_if_marked(&self) -> Step<EntryResult> {
        if self.marked {
            self.mark_corrupt()
        } else {
            Ok(EntryResult::Unresolved)
        }
    }

    /// Marks the entry as corrupt.
    fn mark_corrupt(&self) -> Step<EntryResult> {
        self.write_state(StateRecord::new(EntryState::Corrupt))?;
        self.finish(EntryResult::Corrupt)
    }

    /// Writes the state record of the entry.
    fn write_state(&self, record: StateRecord) -> Step<()> {
        manifest::write_state(
            self.fs(),
            &self.scope,
            self.layout.dir(),
            &self.layout.state()?,
            record,
        )?;
        Ok(())
    }

    /// Verified manifest of this part with its digest; `None` when it is
    /// missing, unreadable or fails its digest.
    fn manifest(&self) -> Step<Option<(Manifest, ContentHash)>> {
        load_manifest(self.read(), &self.layout)
    }

    /// Recovers the entry that was prepared.
    fn prepared(&self) -> Step<EntryResult> {
        let Some((manifest, _)) = self.manifest()? else {
            return self.mark_corrupt();
        };
        if manifest.parts.len() > 1 {
            match self.part_decision(&manifest) {
                PartDecision::Forward => return self.roll_forward(&manifest),
                PartDecision::Unknown => return Ok(EntryResult::Unresolved),
                PartDecision::Back => {}
            }
        }
        self.roll_back(&manifest, UndoneCause::Crash, false)
    }

    /// Restores every target, in reverse order, after deciding all of them;
    /// when the previous content of any target cannot be located, or the
    /// directory that held a target no longer exists, nothing is changed and
    /// the entry becomes corrupt. No later pass could restore such a target,
    /// so the entry is not left to be retried at every start.
    fn roll_back(
        &self,
        manifest: &Manifest,
        cause: UndoneCause,
        started: bool,
    ) -> Step<EntryResult> {
        let mut plan: Vec<Action> = Vec::new();
        let mut vacated: Vec<AbsPath> = Vec::new();
        let mut restored: Vec<AbsPath> = Vec::new();
        for record in manifest.targets.iter().rev() {
            match self.plan_target(record, &vacated)? {
                Some(steps) => {
                    if !self.places_exist(&steps, &restored)? {
                        return self.mark_corrupt();
                    }
                    vacated.extend(steps.iter().filter_map(Action::vacates).cloned());
                    restored.extend(steps.iter().filter_map(Action::restores).cloned());
                    plan.extend(steps);
                }
                None if Self::superseded(manifest, record) => {}
                None => return self.mark_corrupt(),
            }
        }
        if !started {
            self.write_state(StateRecord::rolling_back(cause))?;
        }
        for action in &plan {
            self.execute(action)?;
        }
        for record in &manifest.targets {
            self.remove_staged(record)?;
        }
        if is_undo_entry(manifest) {
            self.release_item_marks(manifest)?;
        }
        self.write_state(StateRecord::undone(cause))?;
        self.finish(if started {
            EntryResult::CompletedRollback
        } else {
            EntryResult::RolledBack
        })
    }

    /// Whether the directory of every target that `steps` restore exists, or
    /// lies in a directory that an action planned before them restores
    /// (`restored`).
    fn places_exist(&self, steps: &[Action], restored: &[AbsPath]) -> Step<bool> {
        for target in steps.iter().filter_map(Action::restores) {
            let Some(directory) = target.parent() else {
                continue;
            };
            let planned = restored
                .iter()
                .any(|made| directory.as_path().starts_with(made.as_path()));
            if !planned && !exists(self.read(), &directory)? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Whether `record` repeats the path of an earlier target. The facts it
    /// recorded describe the content before the earlier target changed the
    /// path, so they cannot locate its previous content once the earlier
    /// target applied; the earlier target restores that content.
    fn superseded(manifest: &Manifest, record: &TargetRecord) -> bool {
        matches!(record.path, TargetPath::Fs(_))
            && manifest
                .targets
                .iter()
                .any(|other| other.index < record.index && other.path == record.path)
    }

    /// Actions that restore one target. `vacated` lists the names that the
    /// actions planned for later targets of the entry move away before the
    /// actions of this target run.
    fn plan_target(&self, record: &TargetRecord, vacated: &[AbsPath]) -> Step<Option<Vec<Action>>> {
        let before = &record.before;
        match (&record.path, before.store) {
            (
                TargetPath::Fs(path),
                PreserveMode::Moved
                | PreserveMode::Exchange
                | PreserveMode::ReplaceBackup
                | PreserveMode::Hardlink
                | PreserveMode::Clone
                | PreserveMode::Copy
                | PreserveMode::Created,
            ) => self.plan_content(record, path),
            (TargetPath::Fs(path), PreserveMode::Meta) => self.plan_meta(before, path),
            (TargetPath::Fs(path), PreserveMode::Append) => self.plan_append(record, path),
            (TargetPath::Fs(path), PreserveMode::Rename) => self.plan_rename(record, path, vacated),
            (TargetPath::Provider(_), PreserveMode::Value | PreserveMode::Ref) => {
                self.plan_provider(before)
            }
            (_, PreserveMode::None | PreserveMode::External) => Ok(Some(Vec::new())),
            _ => Ok(None),
        }
    }

    /// Returns the path of the blob recorded for the entry.
    fn blob_path(&self, recorded: Option<&str>) -> Option<AbsPath> {
        recorded.and_then(|recorded| self.layout.resolve(recorded).ok())
    }

    /// Block of the previous content of a record that keeps it in the
    /// manifest, written when missing, so that the restoring actions work on
    /// a file like for any other copy. The block stays in the entry, which is
    /// removed as a whole when it expires.
    fn materialize_inline(&self, record: &TargetRecord, bytes: &[u8]) -> Step<AbsPath> {
        let blob = self.layout.blob(layout::BlobId::new(
            record.index,
            layout::BlobRole::Previous,
        ))?;
        if observe(self.read(), &blob)?.is_none() {
            manifest::write_atomic(self.fs(), &self.scope, &self.layout.tmp()?, &blob, bytes)?;
        }
        Ok(blob)
    }

    /// Plans the actions that restore the content of the target.
    fn plan_content(&self, record: &TargetRecord, target: &AbsPath) -> Step<Option<Vec<Action>>> {
        let fs = self.read();
        let before = &record.before;
        let blob = match &before.inline {
            Some(bytes) => Some(self.materialize_inline(record, bytes)?),
            None => self.blob_path(before.blob.as_deref()),
        };
        let staged = staged_path(target, self.op, record.index);
        let mut scene = TargetScene {
            existed: before.exists,
            before: before_facts(before),
            target: observe(fs, target)?,
            blob: observe_optional(fs, blob.as_ref())?,
            staged: observe_optional(fs, staged.as_ref())?,
        };
        let mut decision = decide_content(before.store, &scene);
        if decision == ContentAction::NeedHashes {
            scene.target = with_hash(fs, Some(target), scene.target)?;
            scene.blob = with_hash(fs, blob.as_ref(), scene.blob)?;
            scene.staged = with_hash(fs, staged.as_ref(), scene.staged)?;
            decision = decide_content(before.store, &scene);
        }
        let copies = matches!(before.store, PreserveMode::Clone | PreserveMode::Copy);
        let action = match decision {
            ContentAction::Keep => return Ok(Some(Vec::new())),
            ContentAction::Lost | ContentAction::NeedHashes => return Ok(None),
            ContentAction::DisplaceCreated => Action::Displace {
                index: record.index,
                target: target.clone(),
            },
            ContentAction::Restore { from, displace } => {
                let source = match from {
                    Holder::Blob => blob,
                    Holder::Staged => staged,
                };
                let Some(source) = source else {
                    return Ok(None);
                };
                let meta = if copies {
                    self.blob_path(before.meta.as_deref())
                        .and_then(|path| manifest::read_meta(fs, &path).ok())
                        .or_else(|| before.plain_meta())
                        .map(Box::new)
                } else {
                    None
                };
                Action::Restore {
                    index: record.index,
                    from: source,
                    target: target.clone(),
                    displace,
                    in_place: record.in_place && copies,
                    meta,
                }
            }
        };
        Ok(Some(vec![action]))
    }

    /// Plans the actions that restore the metadata of the target.
    fn plan_meta(&self, before: &BeforeRecord, target: &AbsPath) -> Step<Option<Vec<Action>>> {
        let Some(meta) = self.blob_path(before.meta.as_deref()) else {
            return Ok(None);
        };
        if observe(self.read(), target)?.is_none() {
            return Ok(None);
        }
        match manifest::read_meta(self.read(), &meta) {
            Ok(meta) => Ok(Some(vec![Action::RestoreMeta {
                target: target.clone(),
                meta: Box::new(meta),
            }])),
            Err(ReadError::Fs(error)) if error.kind != FsErrorKind::NotFound => Err(error.into()),
            Err(_) => Ok(None),
        }
    }

    /// Plans the actions that restore the appended content of the target.
    fn plan_append(&self, record: &TargetRecord, target: &AbsPath) -> Step<Option<Vec<Action>>> {
        let before = &record.before;
        let (Some(current), Some(length)) = (observe(self.read(), target)?, before.size) else {
            return Ok(None);
        };
        let identity_changed = matches!(
            (before.file_id, current.file_id),
            (Some(recorded), Some(observed)) if recorded != observed
        );
        let size = current.size.unwrap_or_default();
        if identity_changed || size < length {
            return Ok(None);
        }
        if size == length {
            return Ok(Some(Vec::new()));
        }
        if let Some(expected) = before.hash
            && prefix_hash(self.read(), target, length)? != expected
        {
            return Ok(None);
        }
        Ok(Some(vec![Action::Truncate {
            index: record.index,
            target: target.clone(),
            length,
        }]))
    }

    /// Actions that undo a rename: the renamed entry returns to the source
    /// name, then the replaced destination returns from its block.
    ///
    /// Every state a crash can leave is decided: neither step made, the
    /// destination displaced, the rename made, and the destination already
    /// back. Content that another action of the entry is about to move away
    /// (`vacated`) does not hold the source name.
    fn plan_rename(
        &self,
        record: &TargetRecord,
        from: &AbsPath,
        vacated: &[AbsPath],
    ) -> Step<Option<Vec<Action>>> {
        let TargetAction::Rename { to, .. } = &record.action else {
            return Ok(None);
        };
        let fs = self.read();
        let before = before_facts(&record.before);
        let is_source = |facts: &Option<Facts>| {
            facts.is_some_and(|facts| {
                likeness(&before, &facts, Identity::Original) == Likeness::Same
            })
        };
        let at_source = observe(fs, from)?;
        let at_destination = observe(fs, to)?;
        let mut actions = Vec::new();
        let mut destination_free = at_destination.is_none();
        if !is_source(&at_source) {
            let name_taken = at_source.is_some() && !vacated.contains(from);
            if name_taken || !is_source(&at_destination) {
                return Ok(None);
            }
            actions.push(Action::Restore {
                index: record.index,
                from: to.clone(),
                target: from.clone(),
                displace: false,
                in_place: false,
                meta: None,
            });
            destination_free = true;
        }
        if let Some(replaced) = &record.replaced
            && let Some(blob) = self.blob_path(replaced.blob.as_deref())
            && let Some(kept) = observe(fs, &blob)?
        {
            let recorded = before_facts(replaced);
            if likeness(&recorded, &kept, Identity::Original) != Likeness::Same {
                return Ok(None);
            }
            let restored = !destination_free
                && at_destination.is_some_and(|facts| {
                    likeness(&recorded, &facts, Identity::Original) == Likeness::Same
                });
            if !restored {
                actions.push(Action::Restore {
                    index: record.index,
                    from: blob,
                    target: to.clone(),
                    displace: !destination_free,
                    in_place: false,
                    meta: None,
                });
            }
        }
        Ok(Some(actions))
    }

    /// Plans the actions that restore the target through its provider.
    fn plan_provider(&self, before: &BeforeRecord) -> Step<Option<Vec<Action>>> {
        let Some(blob) = self.blob_path(before.blob.as_deref()) else {
            return Ok(None);
        };
        match manifest::read_bytes(self.read(), &blob) {
            Ok(bytes) => Ok(serde_json::from_slice::<ProviderSnapshot>(&bytes)
                .ok()
                .map(|snapshot| vec![Action::Provider(Box::new(snapshot))])),
            Err(error) if error.kind == FsErrorKind::NotFound => Ok(Some(Vec::new())),
            Err(error) => Err(error.into()),
        }
    }

    /// Executes the recovery action.
    fn execute(&self, action: &Action) -> Step<()> {
        let fs = self.fs();
        match action {
            Action::Restore {
                index,
                from,
                target,
                displace,
                in_place,
                meta,
            } => {
                if *in_place {
                    if *displace {
                        self.displace_copy(*index, target)?;
                    }
                    write_in_place(fs, &self.scope, from, target)?;
                } else {
                    if *displace {
                        self.displace(*index, target)?;
                    }
                    move_back(fs, &self.scope, from, target)?;
                }
                if let Some(meta) = meta {
                    fs.restore_meta(&self.scope, target, meta)?;
                    blob::sync_entry(fs, &self.scope, target)?;
                }
                Ok(())
            }
            Action::Displace { index, target } => self.displace(*index, target),
            Action::RestoreMeta { target, meta } => {
                fs.restore_meta(&self.scope, target, meta)?;
                blob::sync_entry(fs, &self.scope, target)?;
                Ok(())
            }
            Action::Truncate {
                index,
                target,
                length,
            } => {
                self.displace_copy(*index, target)?;
                fs.truncate(&self.scope, target, *length)?;
                blob::sync_entry(fs, &self.scope, target)?;
                Ok(())
            }
            Action::Provider(snapshot) => {
                let provider = self.ctx.provider(&snapshot.key.scheme).ok_or_else(|| {
                    FsError::new(FsErrorKind::Unsupported, "provider_restore", None)
                })?;
                provider.restore(&self.scope, snapshot)?;
                Ok(())
            }
        }
    }

    /// Free name for displaced content of target `index`.
    fn displaced_name(&self, index: TargetIndex) -> Step<AbsPath> {
        let dir = self.layout.displaced_dir()?;
        match self.fs().create_dir(&self.scope, &dir, DISPLACED_MODE) {
            Ok(()) => self.fs().sync_dir(&self.scope, self.layout.dir())?,
            Err(error) if error.kind == FsErrorKind::Exists => {}
            Err(error) => return Err(error.into()),
        }
        let first = self.layout.displaced(index)?;
        if observe(self.read(), &first)?.is_none() {
            return Ok(first);
        }
        let mut attempt: u64 = 1;
        loop {
            let candidate = dir.join_name(&format!("{}.{attempt}", index.0))?;
            if observe(self.read(), &candidate)?.is_none() {
                return Ok(candidate);
            }
            attempt += 1;
        }
    }

    /// Moves the current target into the entry.
    fn displace(&self, index: TargetIndex, target: &AbsPath) -> Step<()> {
        let destination = self.displaced_name(index)?;
        match self
            .fs()
            .rename(&self.scope, target, &destination, RenameMode::NoReplace)
        {
            Ok(()) => {}
            Err(error) if error.kind == FsErrorKind::CrossDevice => {
                blob::copy_entry(self.fs(), &self.scope, target, &destination)?;
                blob::sync_tree(self.fs(), &self.scope, &destination)?;
                blob::remove_entry(self.fs(), &self.scope, target)?;
            }
            Err(error) => return Err(error.into()),
        }
        blob::sync_parents(self.fs(), &self.scope, &[target, &destination])?;
        Ok(())
    }

    /// Copies the current target into the entry, keeping the target itself
    /// (files written in place keep their other hard links).
    fn displace_copy(&self, index: TargetIndex, target: &AbsPath) -> Step<()> {
        let destination = self.displaced_name(index)?;
        self.fs().copy_file(&self.scope, target, &destination)?;
        blob::sync_entry(self.fs(), &self.scope, &destination)?;
        blob::sync_parents(self.fs(), &self.scope, &[&destination])?;
        Ok(())
    }

    /// Removes the staged file of a target; a staged file that still is the
    /// previous file is moved into the entry instead.
    fn remove_staged(&self, record: &TargetRecord) -> Step<()> {
        let TargetPath::Fs(target) = &record.path else {
            return Ok(());
        };
        let Some(staged) = staged_path(target, self.op, record.index) else {
            return Ok(());
        };
        let Some(found) = observe(self.read(), &staged)? else {
            return Ok(());
        };
        let before = before_facts(&record.before);
        if record.before.exists
            && before.file_id.is_some()
            && likeness(&before, &found, Identity::Original) == Likeness::Same
        {
            return self.displace(record.index, &staged);
        }
        if found.kind == Some(FileKind::Directory) {
            self.fs()
                .remove_tree(&self.scope, &staged, REMOVE_WORKERS)?;
        } else {
            self.fs().remove_file(&self.scope, &staged)?;
        }
        sync_parent(self.fs(), &self.scope, &staged)
    }

    /// Clears item marks that a rolled-back undo entry set on its sources.
    fn release_item_marks(&self, manifest: &Manifest) -> Step<()> {
        let mut sources: Vec<OpId> = manifest.undo_of.clone();
        sources.extend(manifest.redo_of);
        sources.extend(manifest.items.iter().map(|item| item.op));
        sources.sort_unstable();
        sources.dedup();
        for source in sources {
            let entry = self.log.entry(source)?;
            let mut items = match manifest::read_items(self.read(), &entry.items()?) {
                Ok(items) => items,
                Err(ReadError::Fs(error)) if error.kind != FsErrorKind::NotFound => {
                    return Err(error.into());
                }
                Err(_) => continue,
            };
            let mut changed = false;
            for item in &mut items.items {
                if item.undone_by == Some(self.op) {
                    item.undone_by = None;
                    changed = true;
                }
            }
            if changed {
                write_items(self.fs(), &self.scope, &entry, &items)?;
            }
        }
        Ok(())
    }

    /// Decision for a part of a multi-volume entry from the states of the
    /// other parts.
    fn part_decision(&self, manifest: &Manifest) -> PartDecision {
        let mut unknown = false;
        for part in &manifest.parts {
            let dir = self.ctx.logs.current_dir(&part.dir);
            if &dir == self.log.root() {
                continue;
            }
            match part_state(self.read(), &TrashLayout::new(dir), self.op) {
                PartState::Committed => return PartDecision::Forward,
                PartState::Unknown => unknown = true,
                PartState::NotCommitted => {}
            }
        }
        if unknown {
            PartDecision::Unknown
        } else {
            PartDecision::Back
        }
    }

    /// Completes a part whose operation is committed on another volume.
    fn roll_forward(&self, manifest: &Manifest) -> Step<EntryResult> {
        let is_final = manifest.targets.is_empty()
            || manifest.targets.iter().any(|target| target.after.is_some());
        if !is_final {
            return self.mark_corrupt();
        }
        self.write_state(StateRecord::new(EntryState::Committed))?;
        if self.made_by_another_account(manifest) {
            return Ok(EntryResult::Unresolved);
        }
        self.ensure_index_row(manifest)?;
        self.finish(EntryResult::RolledForward)
    }

    /// Whether another account than the one of this process made the entry.
    /// The row of such an entry belongs to the index of that account, whose
    /// recovery appends it; the marker stays until then.
    fn made_by_another_account(&self, manifest: &Manifest) -> bool {
        manifest
            .account
            .as_deref()
            .is_some_and(|recorded| recorded != self.ctx.state.account_id())
    }

    /// Checks a committed or partial entry with a marker: reconciles item
    /// states with the preserved data, appends a missing index row and
    /// removes the marker.
    fn settle(&self, state: EntryState) -> Step<EntryResult> {
        let Some((manifest, _)) = self.manifest()? else {
            return self.mark_corrupt();
        };
        let items_damaged = !self.reconcile_items(&manifest, state)?;
        // The source update is idempotent; when it fails the marker stays and
        // the next pass repeats it.
        if is_undo_entry(&manifest) && undo::apply_source_updates(self.ctx, &manifest).is_err() {
            return Ok(EntryResult::SourcesPending);
        }
        if self.made_by_another_account(&manifest) {
            return Ok(EntryResult::Unresolved);
        }
        let appended = self.ensure_index_row(&manifest)?;
        self.finish(EntryResult::Settled {
            appended,
            items_damaged,
        })
    }

    /// Finishes an interrupted release of items: data of released items is
    /// removed, and items whose data is gone are marked released. Returns
    /// `false` when the item state file is damaged; its items are then
    /// treated as unavailable and nothing is changed.
    fn reconcile_items(&self, manifest: &Manifest, state: EntryState) -> Step<bool> {
        let mut items = match manifest::read_items(self.read(), &self.layout.items()?) {
            Ok(items) => items,
            Err(ReadError::Fs(error)) => return Err(error.into()),
            Err(ReadError::Format(_)) => return Ok(false),
        };
        let reclaim = store::scope(self.op, ScopePurpose::Reclaim);
        let mut changed = false;
        for record in &manifest.targets {
            if !holds_data(record.before.store) {
                continue;
            }
            let Some(blob) = self.blob_path(record.before.blob.as_deref()) else {
                continue;
            };
            let kept = observe(self.read(), &blob)?;
            let position = items
                .items
                .iter()
                .position(|item| item.index == record.index);
            let item = position.and_then(|position| items.items.get(position));
            let released = item.is_some_and(|item| item.released);
            let undone = item.is_some_and(|item| item.undone_by.is_some());
            match kept {
                Some(found) if released => {
                    remove_entry(self.fs(), &reclaim, &blob, found.kind)?;
                }
                None if !released && !undone => {
                    match position.and_then(|position| items.items.get_mut(position)) {
                        Some(item) => item.released = true,
                        None => items.items.push(ItemState {
                            index: record.index,
                            released: true,
                            undone_by: None,
                        }),
                    }
                    changed = true;
                }
                _ => {}
            }
        }
        if changed {
            write_items(self.fs(), &reclaim, &self.layout, &items)?;
        }
        let any_released = items.items.iter().any(|item| item.released);
        if any_released && state == EntryState::Committed {
            self.write_state(StateRecord::new(EntryState::Partial))?;
        }
        Ok(true)
    }

    /// Appends the index row of a committed operation when it is missing.
    /// Returns whether a row was appended.
    fn ensure_index_row(&self, manifest: &Manifest) -> Step<bool> {
        let index = self.ctx.state.index()?;
        if index_has_row(self.read(), &index, self.op)? {
            return Ok(false);
        }
        let row = self.index_row(manifest)?;
        let _account = self.ctx.lock_account()?;
        if index_has_row(self.read(), &index, self.op)? {
            return Ok(false);
        }
        let maintenance = store::scope(self.op, ScopePurpose::Maintenance);
        manifest::append_index_row(self.fs(), &maintenance, &index, &row).map_err(read_fault)?;
        Ok(true)
    }

    /// Builds the index row of the entry from the digests of the manifests of its parts, with the parts sorted by volume.
    ///
    /// # Errors
    ///
    /// Returns a fault when the manifest of a part is missing or cannot be loaded.
    fn index_row(&self, manifest: &Manifest) -> Step<IndexRow> {
        let mut parts = Vec::with_capacity(manifest.parts.len());
        for part in &manifest.parts {
            let current = self.ctx.logs.current_dir(&part.dir);
            let entry = TrashLayout::new(current).entry(self.op)?;
            let Some((_, digest)) = load_manifest(self.read(), &entry)? else {
                return Err(FsError::new(
                    FsErrorKind::Io,
                    "verify_manifest",
                    Some(entry.dir().as_path()),
                )
                .into());
            };
            parts.push(IndexPart {
                vol: part.vol.clone(),
                dir: part.dir.clone(),
                manifest_sha256: digest,
            });
        }
        parts.sort_by(|left, right| left.vol.cmp(&right.vol));
        Ok(IndexRow {
            op: self.op,
            time: manifest.time,
            kind: manifest.kind.clone(),
            session: manifest.session.clone(),
            bulk: manifest.bulk,
            counts_as_step: manifest.counts_as_step,
            parts,
        })
    }
}

/// One change made by a rollback.
#[derive(Debug, Clone, PartialEq)]
enum Action {
    /// Moves (or, for files written in place, copies) previous content back
    /// to the target; the current target is first moved or copied into the
    /// entry when `displace` is set.
    Restore {
        index: TargetIndex,
        from: AbsPath,
        target: AbsPath,
        displace: bool,
        in_place: bool,
        meta: Option<Box<ExtendedMeta>>,
    },
    /// Moves a target created by the operation into the entry.
    Displace { index: TargetIndex, target: AbsPath },
    /// Restores recorded metadata.
    RestoreMeta {
        target: AbsPath,
        meta: Box<ExtendedMeta>,
    },
    /// Copies an appended file into the entry and cuts it to its previous
    /// length.
    Truncate {
        index: TargetIndex,
        target: AbsPath,
        length: u64,
    },
    /// Restores a provider value.
    Provider(Box<ProviderSnapshot>),
}

impl Action {
    /// Name whose entry the action moves away, when it does.
    fn vacates(&self) -> Option<&AbsPath> {
        match self {
            Self::Restore {
                from,
                in_place: false,
                ..
            } => Some(from),
            Self::Displace { target, .. } => Some(target),
            _ => None,
        }
    }

    /// Name to which the action brings previous content back, when it does.
    fn restores(&self) -> Option<&AbsPath> {
        match self {
            Self::Restore { target, .. } => Some(target),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PartDecision {
    Forward,
    Back,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PartState {
    Committed,
    NotCommitted,
    Unknown,
}

/// Whether the part of operation `op` in `log` was committed. Entries
/// undone after their commit (the state file says so; files of an explicit
/// undo written before that word existed name the cause `undo`) were
/// committed before; entries undone by a rollback were not.
fn part_state(fs: &dyn Fs, log: &TrashLayout, op: OpId) -> PartState {
    let Ok(entry) = log.entry(op) else {
        return PartState::Unknown;
    };
    let Ok(state_path) = entry.state() else {
        return PartState::Unknown;
    };
    match manifest::read_state(fs, &state_path) {
        Ok(record) => match (record.state, record.cause) {
            (
                EntryState::Committed
                | EntryState::Partial
                | EntryState::Expiring
                | EntryState::Expired,
                _,
            )
            | (EntryState::Undone, Some(UndoneCause::Undo)) => PartState::Committed,
            (EntryState::Undone, _) if record.after_commit => PartState::Committed,
            (EntryState::Prepared | EntryState::RollingBack | EntryState::Undone, _) => {
                PartState::NotCommitted
            }
            _ => PartState::Unknown,
        },
        Err(ReadError::Fs(error)) if error.kind == FsErrorKind::NotFound => {
            let reaped = log
                .reaped(op)
                .is_ok_and(|reaped| exists(fs, reaped.dir()).unwrap_or(false));
            let tomb = log
                .tomb(op)
                .is_ok_and(|tomb| exists(fs, &tomb).unwrap_or(false));
            if reaped || tomb {
                PartState::Committed
            } else if exists(fs, log.root()).unwrap_or(false) {
                PartState::NotCommitted
            } else {
                PartState::Unknown
            }
        }
        Err(_) => PartState::Unknown,
    }
}

/// Reads and verifies the manifest of an entry part.
fn load_manifest(
    fs: &dyn Fs,
    entry: &EntryLayout,
) -> std::result::Result<Option<(Manifest, ContentHash)>, Fault> {
    let bytes = match manifest::read_bytes(fs, &entry.manifest()?) {
        Ok(bytes) => bytes,
        Err(error) if error.kind == FsErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.into()),
    };
    let ManifestVerdict::Intact { digest, .. } = integrity::verify_manifest(&bytes) else {
        return Ok(None);
    };
    Ok(Manifest::decode(&bytes)
        .ok()
        .map(|manifest| (manifest, digest)))
}

/// Returns whether the manifest describes an undo entry.
fn is_undo_entry(manifest: &Manifest) -> bool {
    UNDO_COMMANDS.contains(&manifest.kind.command.as_str())
}

/// Strategies whose items keep data in the entry.
fn holds_data(mode: PreserveMode) -> bool {
    matches!(
        mode,
        PreserveMode::Moved
            | PreserveMode::Exchange
            | PreserveMode::ReplaceBackup
            | PreserveMode::Hardlink
            | PreserveMode::Clone
            | PreserveMode::Copy
    )
}

/// Converts the read error into a fault.
fn read_fault(error: ReadError) -> Fault {
    match error {
        ReadError::Fs(error) => error.into(),
        ReadError::Format(error) => {
            FsError::new(FsErrorKind::Io, &format!("trash_format: {error}"), None).into()
        }
    }
}

/// Writes the items of the entry.
fn write_items(
    fs: &dyn FsWrite,
    scope: &TxScope,
    entry: &EntryLayout,
    items: &Items,
) -> std::result::Result<(), Fault> {
    manifest::write_items(fs, scope, entry.dir(), &entry.items()?, items).map_err(read_fault)
}

/// Whether the account index has a row for `op`; the tail is checked first.
fn index_has_row(fs: &dyn Fs, index: &AbsPath, op: OpId) -> std::result::Result<bool, Fault> {
    if manifest::last_index_row(fs, index)
        .map_err(read_fault)?
        .is_some_and(|row| row.op == op)
    {
        return Ok(true);
    }
    Ok(manifest::read_index(fs, index)
        .map_err(read_fault)?
        .iter()
        .any(|row| row.op == op))
}

/// Returns whether the path exists.
fn exists(fs: &dyn Fs, path: &AbsPath) -> std::result::Result<bool, Fault> {
    Ok(observe(fs, path)?.is_some())
}

/// Builds the facts that the file metadata describes.
fn facts_of(meta: &FileMeta) -> Facts {
    Facts {
        kind: Some(meta.kind),
        size: Some(meta.size),
        modified_ns: Some(meta.modified_ns),
        file_id: Some(meta.file_id),
        hash: None,
    }
}

/// Builds the facts that the record of the state before describes.
fn before_facts(before: &BeforeRecord) -> Facts {
    Facts {
        kind: before.kind,
        size: before.size,
        modified_ns: before.modified_ns,
        file_id: before.file_id,
        hash: before.hash,
    }
}

/// Facts of the entry at `path` itself (links are not followed); `None`
/// when it does not exist.
fn observe(fs: &dyn Fs, path: &AbsPath) -> std::result::Result<Option<Facts>, Fault> {
    match fs.metadata(path, Follow::NoFollow) {
        Ok(meta) => Ok(Some(facts_of(&meta))),
        Err(error)
            if matches!(
                error.kind,
                FsErrorKind::NotFound | FsErrorKind::NotADirectory
            ) =>
        {
            Ok(None)
        }
        Err(error) => Err(error.into()),
    }
}

/// Observes the facts of the optional path.
fn observe_optional(
    fs: &dyn Fs,
    path: Option<&AbsPath>,
) -> std::result::Result<Option<Facts>, Fault> {
    path.map_or(Ok(None), |path| observe(fs, path))
}

/// Adds the content hash to the facts of a regular file.
fn with_hash(
    fs: &dyn Fs,
    path: Option<&AbsPath>,
    facts: Option<Facts>,
) -> std::result::Result<Option<Facts>, Fault> {
    match (path, facts) {
        (Some(path), Some(facts)) if facts.kind == Some(FileKind::File) && facts.hash.is_none() => {
            Ok(Some(Facts {
                hash: Some(fs.content_hash(path)?),
                ..facts
            }))
        }
        (_, facts) => Ok(facts),
    }
}

/// Staged name of target `index` next to the target.
fn staged_path(target: &AbsPath, op: OpId, index: TargetIndex) -> Option<AbsPath> {
    target
        .parent()
        .and_then(|dir| dir.join_name(&layout::staged_name(op, index)).ok())
}

/// SHA-256 of the first `length` bytes of a file.
fn prefix_hash(
    fs: &dyn Fs,
    path: &AbsPath,
    length: u64,
) -> std::result::Result<ContentHash, Fault> {
    let io_error = || FsError::new(FsErrorKind::Io, "read", Some(path.as_path()));
    let mut handle = fs.open_read(path)?;
    let mut hasher = Sha256::new();
    let mut remaining = length;
    let mut buffer = vec![0_u8; HASH_BUFFER];
    while remaining > 0 {
        let want = usize::try_from(remaining).map_or(HASH_BUFFER, |left| left.min(HASH_BUFFER));
        let read = handle
            .read(buffer.get_mut(..want).unwrap_or_default())
            .map_err(|_| io_error())?;
        if read == 0 {
            return Err(io_error().into());
        }
        hasher.update(buffer.get(..read).unwrap_or_default());
        remaining -= u64::try_from(read).unwrap_or(remaining);
    }
    Ok(ContentHash(hasher.finalize().into()))
}

/// Moves preserved content back; content preserved across layers or volumes
/// is copied. The result is durable when the function returns: a rename
/// changes the directories of both names, and both are flushed.
fn move_back(
    fs: &dyn FsWrite,
    scope: &TxScope,
    from: &AbsPath,
    to: &AbsPath,
) -> std::result::Result<(), Fault> {
    match fs.rename(scope, from, to, RenameMode::NoReplace) {
        Ok(()) => blob::sync_parents(fs, scope, &[from, to])?,
        Err(error) if error.kind == FsErrorKind::CrossDevice => {
            fs.copy_file(scope, from, to)?;
            blob::sync_entry(fs, scope, to)?;
            blob::sync_parents(fs, scope, &[to])?;
        }
        Err(error) => return Err(error.into()),
    }
    Ok(())
}

/// Writes the content of `from` into the existing file `target`, so that
/// every hard link of the target sees it.
fn write_in_place(
    fs: &dyn FsWrite,
    scope: &TxScope,
    from: &AbsPath,
    target: &AbsPath,
) -> std::result::Result<(), Fault> {
    let io_error = || FsError::new(FsErrorKind::Io, "write_in_place", Some(target.as_path()));
    let mut source = fs.open_read(from)?;
    let mut handle = fs.open_in_place(scope, target)?;
    handle.set_length(0)?;
    handle.seek(SeekFrom::Start(0)).map_err(|_| io_error())?;
    std::io::copy(&mut source, &mut handle).map_err(|_| io_error())?;
    handle.sync(Durability::Full)?;
    Ok(())
}

/// Removes the entry at the path.
fn remove_entry(
    fs: &dyn FsWrite,
    scope: &TxScope,
    path: &AbsPath,
    kind: Option<FileKind>,
) -> std::result::Result<(), Fault> {
    if kind == Some(FileKind::Directory) {
        fs.remove_tree(scope, path, REMOVE_WORKERS)?;
    } else {
        fs.remove_file(scope, path)?;
    }
    sync_parent(fs, scope, path)
}

/// Synchronizes the parent directory of the path.
fn sync_parent(
    fs: &dyn FsWrite,
    scope: &TxScope,
    path: &AbsPath,
) -> std::result::Result<(), Fault> {
    if let Some(parent) = path.parent() {
        fs.sync_dir(scope, &parent)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod pass_tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
