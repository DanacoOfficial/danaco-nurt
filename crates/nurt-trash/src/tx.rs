// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-trash::tx
// Responsibility:   Mutation transaction implementation.
// Dependencies:     nurt_contracts, nurt_fs, sha2
// Author:           Danaco Official
// Version:          0.1.12, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Mutation transaction implementation.
//!
//! Protocol of one operation:
//!
//! 1. The number is assigned at the first `preserve` (or at commit for a
//!    transaction of markers only), under the account lock.
//! 2. Every declared target is inspected and a preserve mode is chosen:
//!    volume eligibility, liveness of the space service, admission with the
//!    bytes the log would additionally hold, and the overwrite plan.
//! 3. For every volume part: the entry lock is taken, the marker
//!    `pending/<N>` is made durable, the entry is written in `ops/<N>.tmp/`
//!    (manifest and `STATE = prepared`), flushed and renamed to `ops/<N>/`.
//! 4. The previous content of every target that is cloned or copied, and the
//!    previous metadata, are preserved before `preserve` returns. Content
//!    kept by moving or exchanging names is preserved atomically with its
//!    change. In a `preserve` call with many targets the content of small
//!    files is kept in the manifest, which is then written again durably.
//! 5. New content is written to `.nurt-tmp-<op>-<n>` in the directory of the
//!    target, receives the previous metadata, is flushed, the expected state
//!    is checked and the file is switched in. In a transaction with many
//!    targets the flush of the new content and of the directories is deferred
//!    to one `sync_paths` call that precedes every other kind of change and the
//!    commit; see [`Unsynced`] for why this is safe. When the volume has no
//!    room for the staged file of an existing file and the new content does
//!    not make the file larger, the content is written into the file itself,
//!    after the previous content was kept (see [`Tx::write_without_room`]).
//! 6. At commit, under the account lock: the final manifests of all parts
//!    are written, then `STATE = committed` of every part, then the index
//!    row; then the markers are removed and the entry locks released.
//! 7. A failure in steps 4 and 5 writes `STATE = rolling_back`, restores the
//!    changed targets in reverse order, removes staged files and writes
//!    `STATE = undone (rolled_back)`; no new entry is created.
//!
//! A failure of the log itself never fails the operation: the affected
//! targets are changed without preservation and carry the irreversible
//! reason `trash_error`. The same holds for the lack of room for the
//! log (`no_space_for_copy`) at every step that keeps previous content:
//! the copy, the move into the entry and the move of a replaced destination.

use std::collections::{HashMap, HashSet};
use std::io::{Read as _, Seek, SeekFrom};

use nurt_contracts::config::{AgeLimit, ByteLimit, Oversize, StepLimit};
use nurt_contracts::env::{ClockStamp, WallTime};
use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::fs::{
    AbsPath, ContentHash, Durability, ExtendedMeta, FileKind, FileLock, Follow, FsError,
    FsErrorKind, FsResult, FsWrite, MetaChange, ProviderSnapshot, RenameMode, ScopePurpose,
    TxScope, VolumeInfo, WriteHandle,
};
use nurt_contracts::log::{
    AdmissionDecision, AdmissionRequest, Applied, BeginRequest, CloneMode, EffectiveRetention,
    Eligibility, ExemptWrite, Expect, ExpiryReason, ExternalChange, InactiveReason, LogNotable,
    Mutation, MutationTx, OpHandle, OpId, PreserveMode, Preserved, RollbackReason, RollbackReport,
    ServiceLiveness, TargetAction, TargetIndex, TargetOutcome, TargetPath, TargetSpec, UndoScope,
    UndoneCause,
};
use nurt_contracts::report::{Irreversible, IrreversibleEntry};
use nurt_fs::failpoint::FailPoint;
use sha2::{Digest, Sha256};

use crate::blob::{self, HeldBytes};
use crate::conflict;
use crate::layout::{self, BlobId, BlobRole, EntryLayout, TrashLayout};
use crate::manifest::{
    self, AfterRecord, BeforeRecord, Expires, IndexPart, IndexRow, Integrity, ItemRef, Manifest,
    PartRef, StateRecord, TargetRecord, TargetRole,
};
use crate::overwrite::{self, Exchange, Plan, Switch};
use crate::rescue;
use crate::retention::expiry::{self, BudgetAdmission};
use crate::seq;
use crate::staging;
use crate::store::{self, Fault, LogCtx, TrashLocation};

/// Permission bits of directories created inside a log.
const TRASH_DIR_MODE: u32 = 0o700;

/// Attempts of one operation to take a number that another process has
/// already claimed in a shared log before the log is given up.
const MAX_NUMBER_RACES: u32 = 8;

/// Workers removing the directory of an entry that could not be written.
const REMOVE_WORKERS: usize = 1;

/// Number of targets of a transaction from which its changes are made
/// durable together: the flushes of the new content and of the directories
/// run once before the commit instead of once per target.
const BATCH_MIN_TARGETS: usize = 64;

/// Rounds in which the prepared manifests of the parts of a `preserve` call are
/// written: the cascade of preservation paths can open a part in a round.
const MAX_PREPARE_ROUNDS: usize = 4;

/// Number of targets of one `preserve` call from which the previous content of
/// small files is kept in the manifest instead of in a block per file.
const INLINE_MIN_TARGETS: usize = 64;

/// Largest previous content kept in the manifest.
const INLINE_MAX_BYTES: u64 = 4096;

/// Largest file whose content after a change is kept in the manifest for the
/// merge of `undo` with `on_conflict: force`.
const AFTER_CONTENT_LIMIT: u64 = 64 * 1024;

/// Largest total of the content after the change kept for one operation.
const AFTER_CONTENT_BUDGET: u64 = 256 * 1024;

/// Write permission bit of the account of a file; a file without it cannot be
/// reopened for writing to flush it.
const ACCOUNT_WRITE: u32 = 0o200;

/// File flags that the kernel sets on its own (`FS_EXTENT_FL`) and that
/// restoring a file does not need to bring back.
const KERNEL_FILE_FLAGS: u64 = 0x0008_0000;

/// Highest bit of the number that names the staged files of a transaction
/// without an operation number.
const UNLOGGED_STAGING_BIT: u64 = 1 << 63;

/// Opens a transaction of a user operation.
pub(crate) fn begin(ctx: &LogCtx, request: BeginRequest) -> Box<dyn MutationTx + '_> {
    Box::new(Tx::new(ctx, request, Link::default()))
}

/// Opens a transaction that records an undo or redo.
pub(crate) fn begin_linked(ctx: &LogCtx, request: BeginRequest, link: Link) -> Tx<'_> {
    Tx::new(ctx, request, link)
}

/// Entries that an undo or a redo restores from, sorted and without
/// repetition.
fn link_sources(link: &Link) -> Vec<OpId> {
    let mut sources: Vec<OpId> = link.items.iter().map(|item| item.op).collect();
    sources.extend(link.undo_of.iter().copied());
    sources.extend(link.redo_of);
    sources.sort_unstable();
    sources.dedup();
    sources
}

/// Relation of an undo or redo entry to its source entries.
#[derive(Default)]
pub(crate) struct Link {
    /// Entries undone.
    pub(crate) undo_of: Vec<OpId>,
    /// Undo entry redone.
    pub(crate) redo_of: Option<OpId>,
    /// Scope of the undo.
    pub(crate) scope: Option<UndoScope>,
    /// Items restored.
    pub(crate) items: Vec<ItemRef>,
    /// Metadata of the state restored by each target of the transaction, in
    /// the order of the targets; shorter than the targets when unknown.
    pub(crate) recorded: Vec<RecordedMeta>,
    /// Update of the source entries, run after the entry is durably committed
    /// and indexed and before its marker is removed; recovery repeats it
    /// idempotently when the marker remains.
    pub(crate) after_commit: Option<AfterCommit>,
}

/// Metadata recorded with the previous state of a target that an undo or
/// redo brings back.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct RecordedMeta {
    /// Block with the extended metadata kept with the previous content.
    pub(crate) blob: Option<AbsPath>,
    /// Metadata rebuilt from the record of a previous state kept inline.
    pub(crate) inline: Option<Box<ExtendedMeta>>,
    /// Modification time of the previous state, nanoseconds since the Unix
    /// epoch.
    pub(crate) modified_ns: Option<i64>,
}

/// Update of source entries after an undo entry is committed.
pub(crate) type AfterCommit = Box<dyn FnOnce(&LogCtx, OpId) -> Result<()> + Send + Sync>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Open,
    Applying,
    Failed,
    Halted,
    Done,
}

/// The fault of a lookup in the tables of the transaction that finds no
/// element: the bookkeeping of the transaction is inconsistent.
fn inconsistent() -> FsError {
    FsError::new(FsErrorKind::Io, "tx_table", None)
}

/// The element `index` of a table of the transaction.
fn table_at<T>(items: &[T], index: usize) -> FsResult<&T> {
    items.get(index).ok_or_else(inconsistent)
}

/// The element `index` of a table of the transaction, mutable.
fn table_at_mut<T>(items: &mut [T], index: usize) -> FsResult<&mut T> {
    items.get_mut(index).ok_or_else(inconsistent)
}

/// One volume part of the entry.
struct Part {
    volume: VolumeInfo,
    layout: TrashLayout,
    entry: EntryLayout,
    lock: Option<Box<dyn FileLock>>,
    prepared: bool,
    broken: bool,
    digest: Option<ContentHash>,
}

/// Existing destination of a rename.
struct Dest {
    path: AbsPath,
    part: Option<usize>,
    record: TargetRecord,
    cross: bool,
    moved: bool,
    created: bool,
    /// Previous content of the destination kept by the cascade of
    /// preservation paths before the destination was replaced.
    rescued: Option<rescue::Kept>,
    /// Paths of the cascade that did not accept the destination.
    attempts: Vec<rescue::Attempt>,
}

/// One declared target.
struct Target {
    spec: TargetSpec,
    record: TargetRecord,
    path: Option<AbsPath>,
    part: Option<usize>,
    old_meta: Option<ExtendedMeta>,
    plan: Option<Plan>,
    snapshot: Option<ProviderSnapshot>,
    staged: Option<AbsPath>,
    prefix: Option<Sha256>,
    dest: Option<Dest>,
    changed: bool,
    created: bool,
    copied_on_move: bool,
    observed: bool,
    /// Restored by a rollback to a savepoint: the entry does not record it.
    restored: bool,
    /// The previous content is kept in the manifest.
    inline: bool,
    /// Previous content kept by the cascade of preservation paths, after the
    /// log of the volume of the target could not keep it.
    rescued: Option<rescue::Kept>,
    /// The manifest of the entry names the rescued content, so that undo
    /// brings it back.
    adopted: bool,
    /// Paths of the cascade that did not accept the content.
    attempts: Vec<rescue::Attempt>,
    /// The target is a directory that a build recreates, removed without a
    /// copy in the trash (see [`nurt_contracts::reproducible`]).
    reproducible: bool,
}

impl Target {
    /// Returns the index of the target.
    fn index(&self) -> TargetIndex {
        self.record.index
    }

    /// Returns the preserve mode of the target.
    fn mode(&self) -> PreserveMode {
        self.record.before.store
    }

    /// Degrades the preservation of the target for the reason.
    fn degrade(&mut self, reason: Irreversible) {
        self.adopted = false;
        self.record.before.store = PreserveMode::None;
        self.record.before.blob = None;
        self.record.before.inline = None;
        self.inline = false;
        self.record.irreversible = Some(reason);
        self.record.bytes_held = 0;
    }

    /// Returns the file system path of the target.
    fn fs_path(&self) -> Result<&AbsPath> {
        self.path
            .as_ref()
            .ok_or_else(|| misuse("the mutation needs a file system target"))
    }

    /// Complete message of the alert of the irreversible marker `reason` of
    /// the target.
    fn alert(&self, reason: Irreversible) -> String {
        alert_text(
            &record_path(&self.spec.path),
            reason,
            self.rescued.as_ref(),
            &self.attempts,
        )
    }

    /// Irreversible reason of the target, or else of the existing
    /// destination it replaces.
    fn irreversible(&self) -> Option<Irreversible> {
        self.record
            .irreversible
            .or_else(|| self.dest.as_ref().and_then(|dest| dest.record.irreversible))
    }
}

/// Content of a write.
enum Content {
    Bytes(Vec<u8>),
    Staged,
    Copy { source: AbsPath, clone: CloneMode },
    At { offset: u64, bytes: Vec<u8> },
    Length(u64),
}

/// A staged file filled with the new content of a target.
struct Staging {
    /// Handle of the staged file.
    handle: Box<dyn WriteHandle>,
    /// Hash of the content written through the handle, when `hashed`.
    hasher: Sha256,
    /// Whether `hasher` saw the whole content.
    hashed: bool,
    /// Permission bits of the staged file that refused writing, which are set
    /// again on the handle before the file is switched in.
    restore_mode: Option<u32>,
}

/// Mutation transaction.
pub(crate) struct Tx<'a> {
    ctx: &'a LogCtx,
    request: BeginRequest,
    link: Link,
    /// Entries that an undo or a redo restores from, sorted and without
    /// repetition; computed once, because admission asks for them per target.
    sources: Vec<OpId>,
    phase: Phase,
    op: Option<OpId>,
    unavailable: Option<Irreversible>,
    parts: Vec<Part>,
    failed_volumes: Vec<(nurt_contracts::fs::VolumeId, Irreversible)>,
    /// Mount points of the volumes of a class that holds no trash and that no
    /// other volume serves; the previous content of their targets goes to the
    /// cascade of preservation paths.
    class_inactive: Vec<AbsPath>,
    /// Volumes without a trash of their own and the part that keeps their
    /// previous content: the part of the volume of the account state.
    diverted: Vec<(nurt_contracts::fs::VolumeId, usize)>,
    targets: Vec<Target>,
    irreversible: Vec<IrreversibleEntry>,
    notable: Vec<LogNotable>,
    exempt: Vec<ExemptWrite>,
    uuid: uuid::Uuid,
    stamp: ClockStamp,
    /// The real wall time of the commit, which the entry shows as its time.
    /// `stamp` holds the effective wall time of the retention clock, which
    /// never runs backwards and so can stay ahead of the real time for good
    /// after the clock of the host was set forward; it ages the entry and
    /// does not date it.
    real_time: WallTime,
    ast: serde_json::Value,
    ast_hash: ContentHash,
    external_since: Option<std::time::Duration>,
    /// Volumes for which entries were expired to make room for this
    /// operation.
    budgeted: Vec<nurt_contracts::fs::VolumeId>,
    /// Volumes of the directories of the targets seen so far.
    volumes: HashMap<AbsPath, VolumeInfo>,
    /// The targets declared by the running `preserve` call keep small
    /// previous content in the manifest.
    inline_batch: bool,
    /// Targets of the running `preserve` call that keep their previous
    /// content in the manifest and wait for one admission, with the bytes
    /// they add.
    inline_admission: Vec<(usize, u64)>,
    /// New content and directory changes not yet flushed.
    unsynced: Unsynced,
    /// Whether `preserve` is allowed after the first change.
    incremental: bool,
    /// Numbers of targets declared when each open savepoint was set, the
    /// innermost last.
    savepoints: Vec<usize>,
    /// Bytes of the content after the change that the records of the targets
    /// keep, summed over the targets; `finish` keeps it up to date, so the
    /// budget of the kept content is checked without a pass over the targets.
    kept_after_bytes: u64,
    /// A crash was injected while the cascade of preservation paths opened a
    /// part; the transaction stops at the next check.
    halt_pending: bool,
}

/// Changes of a transaction whose flush is deferred to one flush of all of
/// them before the commit.
///
/// A deferred change is safe because the previous state of its target is
/// durable before the change is made (the blob, the inline content or the
/// recorded file identity) and the entry is `prepared`: a crash before the
/// flush rolls the entry back, and recovery restores every target whose
/// state is not the recorded previous state, whatever part of the new content
/// reached the disk. Nothing is committed before the flush returned.
#[derive(Default)]
struct Unsynced {
    files: Vec<AbsPath>,
    dirs: Vec<AbsPath>,
    known_dirs: HashSet<AbsPath>,
}

impl Unsynced {
    /// Adds the file to the list.
    fn file(&mut self, path: AbsPath) {
        self.files.push(path);
    }

    /// Adds the directory to the list when it is not known yet.
    fn dir(&mut self, path: AbsPath) {
        if self.known_dirs.insert(path.clone()) {
            self.dirs.push(path);
        }
    }

    /// Returns whether no file and no directory is listed.
    fn is_empty(&self) -> bool {
        self.files.is_empty() && self.dirs.is_empty()
    }
}

/// Builds the error that reports a violation of the protocol.
fn misuse(problem: &str) -> Error {
    Error::new(
        ErrorCode::StageFailed,
        format!("log protocol violated: {problem}"),
    )
    .with_problem(problem)
}

/// Failure of the log while it moves a target it had agreed to keep: the
/// operation stops before anything is removed, so no data is lost.
fn log_kept_nothing(index: TargetIndex, error: FsError) -> Error {
    target_error(index, error)
        .with_problem("the trash could not keep the previous content; nothing was removed")
}

/// Builds the error that reports that the transaction was rolled back.
fn rolled_back() -> Error {
    Error::new(
        ErrorCode::RolledBack,
        "the transaction was rolled back; start a new operation",
    )
}

/// Builds the error that reports that the transaction stopped at an injected crash.
fn halted() -> Error {
    Error::new(
        ErrorCode::Internal,
        "the transaction stopped at an injected crash",
    )
    .with_problem("injected_crash")
}

/// Builds the error that reports that the path changed after it was observed.
fn stale(path: &AbsPath) -> Error {
    Error::new(
        ErrorCode::Stale,
        format!("{path} changed after it was read; read it again"),
    )
    .with_detail("path", serde_json::Value::from(path.to_string()))
}

/// Builds the error of the target from the file system error.
fn target_error(index: TargetIndex, error: FsError) -> Error {
    Error::from(error).with_detail("target", serde_json::Value::from(index.0))
}

/// Number of released operations that the detail of a marker names one by
/// one, the newest first; the older ones are counted.
const NAMED_OPS_MAX: usize = 12;

/// Marker of the operations whose trash entries an operation released to make
/// room for its own, with their numbers in the detail.
fn released_entry(ops: &[OpId], reason: ExpiryReason) -> IrreversibleEntry {
    let mut newest: Vec<OpId> = ops.to_vec();
    newest.sort_unstable_by(|left, right| right.cmp(left));
    let mut list: Vec<String> = newest
        .iter()
        .take(NAMED_OPS_MAX)
        .map(|op| op.0.to_string())
        .collect();
    if newest.len() > NAMED_OPS_MAX {
        list.push(format!("and {} older", newest.len() - NAMED_OPS_MAX));
    }
    let cause = match reason {
        ExpiryReason::Size => "the size budget of the trash",
        ExpiryReason::Space => "free space on the volume",
        _ => "the limits of the trash",
    };
    IrreversibleEntry {
        count: Some(u64::try_from(ops.len()).unwrap_or(u64::MAX)),
        detail: Some(format!(
            "operations {} can no longer be undone: this operation needed room in the trash ({cause}) and released their entries",
            list.join(", ")
        )),
        ..IrreversibleEntry::new(Irreversible::TrashEntriesExpired)
    }
}

/// Writes `content` into the open file `handle` without making the file
/// larger than the caller established: new bytes are written first and the
/// length is set afterwards, so that the file is never empty in between.
fn overwrite_in_place(
    fs: &dyn FsWrite,
    handle: &mut dyn WriteHandle,
    content: &Content,
) -> FsResult<()> {
    /// Moves the position of the handle to the offset.
    fn seek(handle: &mut dyn WriteHandle, offset: u64) -> FsResult<()> {
        handle
            .seek(SeekFrom::Start(offset))
            .map(|_| ())
            .map_err(|_| FsError::new(FsErrorKind::Io, "seek", None))
    }
    match content {
        Content::Bytes(bytes) => {
            seek(handle, 0)?;
            manifest::write_all(handle, bytes)?;
            handle.set_length(u64::try_from(bytes.len()).unwrap_or(u64::MAX))
        }
        Content::At { offset, bytes } => {
            seek(handle, *offset)?;
            manifest::write_all(handle, bytes)
        }
        Content::Length(length) => handle.set_length(*length),
        Content::Copy { source, .. } => {
            seek(handle, 0)?;
            let copied = blob::stream_copy(fs, source, handle, None)?;
            handle.set_length(copied)
        }
        Content::Staged => Ok(()),
    }
}

/// Complete message of the alert of an irreversible marker: where the
/// previous content was kept when the cascade of preservation paths kept it,
/// otherwise why nothing could keep it.
fn alert_text(
    path: &str,
    reason: Irreversible,
    rescued: Option<&rescue::Kept>,
    attempts: &[rescue::Attempt],
) -> String {
    match rescued {
        Some(kept) => rescue::alert_kept(path, reason, kept),
        None => rescue::alert_lost(path, reason, attempts),
    }
}

/// Returns the text of the target path for the record.
fn record_path(path: &TargetPath) -> String {
    match path {
        TargetPath::Fs(path) => path.to_string(),
        TargetPath::Provider(key) => {
            let mut text = format!("{}:{}", key.scheme.0, key.segments.join("/"));
            if let Some(value) = &key.value {
                text.push('/');
                text.push_str(value);
            }
            text
        }
    }
}

/// Returns the content hash of the syntax tree without its volatile parts.
fn ast_hash(ast: &serde_json::Value) -> ContentHash {
    let stripped = nurt_contracts::ast::strip_for_hash(ast);
    let canonical = serde_json_canonicalizer::to_vec(&stripped).unwrap_or_default();
    manifest::hash_bytes(&canonical)
}

/// Whether the metadata of a file is fully described by the record of its
/// state before the change: no extended attributes, ACL, streams or
/// attributes beyond the ones the kernel sets itself. Only such a file keeps
/// its previous content in the manifest.
fn plain_meta(meta: &ExtendedMeta) -> bool {
    meta.xattrs.is_empty()
        && meta.acl.is_none()
        && meta.account_sid.is_none()
        && meta.streams.is_empty()
        && meta.link_target.is_none()
        && meta
            .flags
            .is_none_or(|flags| flags & !KERNEL_FILE_FLAGS == 0)
}

/// Returns whether the action writes content.
fn writes_content(action: &TargetAction) -> bool {
    matches!(
        action,
        TargetAction::Create
            | TargetAction::Modify
            | TargetAction::Truncate
            | TargetAction::Replace
            | TargetAction::Append
    )
}

/// Returns whether the action requires the target to exist.
fn must_exist(action: &TargetAction) -> bool {
    matches!(
        action,
        TargetAction::Delete
            | TargetAction::Attributes
            | TargetAction::Truncate
            | TargetAction::Replace
            | TargetAction::Rename { .. }
    )
}

/// Returns whether the action requires the target to be absent.
fn must_be_absent(action: &TargetAction) -> bool {
    matches!(
        action,
        TargetAction::Create | TargetAction::CreateTree | TargetAction::Link
    )
}

/// Change applied to a provider target.
enum ProviderChange {
    Set(nurt_contracts::fs::ProviderValue),
    Remove,
    Copy(nurt_contracts::fs::ProviderKey),
    Restore(nurt_contracts::fs::ProviderSnapshot),
}

/// Whether a mutation of a provider target matches the declared action.
fn provider_accepts(action: &TargetAction, mutation: &Mutation) -> bool {
    match mutation {
        Mutation::ProviderSet(_) => matches!(action, TargetAction::Modify | TargetAction::Create),
        Mutation::ProviderRemove => matches!(action, TargetAction::Delete),
        Mutation::ProviderCopy(_) => matches!(action, TargetAction::Create),
        Mutation::ProviderRestore(_) => matches!(action, TargetAction::Modify),
        _ => false,
    }
}

/// Returns whether the action accepts the mutation.
fn accepts(action: &TargetAction, mutation: &Mutation, provider: bool) -> bool {
    if provider {
        return provider_accepts(action, mutation);
    }
    match mutation {
        Mutation::CommitStaged | Mutation::WriteBytes(_) | Mutation::CopyFrom { .. } => matches!(
            action,
            TargetAction::Create | TargetAction::Modify | TargetAction::Replace
        ),
        Mutation::AppendBytes(_) => matches!(action, TargetAction::Append),
        Mutation::WriteAt { .. } | Mutation::SetLength(_) => {
            matches!(action, TargetAction::Modify | TargetAction::Truncate)
        }
        Mutation::Remove => matches!(action, TargetAction::Delete | TargetAction::Replace),
        Mutation::Rename => matches!(action, TargetAction::Rename { .. }),
        Mutation::CreateDir { .. } => matches!(
            action,
            TargetAction::Create | TargetAction::CreateTree | TargetAction::Replace
        ),
        Mutation::CreateNode { .. } => {
            matches!(action, TargetAction::Create | TargetAction::Replace)
        }
        Mutation::CreateLink { .. } | Mutation::CreateHardLink { .. } => matches!(
            action,
            TargetAction::Create | TargetAction::Link | TargetAction::Replace
        ),
        Mutation::SetMeta(_) => matches!(action, TargetAction::Attributes),
        _ => false,
    }
}

/// Builds the record of the state after a change of `path` from its metadata and `hash`; a missing path gives an empty record.
///
/// # Errors
///
/// Returns the error of reading the metadata, other than a missing path.
fn after_record(ctx: &LogCtx, path: &AbsPath, hash: Option<ContentHash>) -> FsResult<AfterRecord> {
    match ctx.fs.metadata(path, Follow::NoFollow) {
        Ok(meta) => Ok(AfterRecord {
            exists: true,
            kind: Some(meta.kind),
            size: Some(meta.size),
            mode: Some(meta.mode),
            hash,
            modified_ns: Some(meta.modified_ns),
            content: None,
        }),
        Err(error) if error.kind == FsErrorKind::NotFound => Ok(AfterRecord::default()),
        Err(error) => Err(error),
    }
}

impl<'a> Tx<'a> {
    /// Creates a transaction over `ctx` for `request`, in the open phase, with the program hash, a new uuid and the current time stamp.
    fn new(ctx: &'a LogCtx, request: BeginRequest, link: Link) -> Self {
        let ast = serde_json::to_value(&request.program).unwrap_or(serde_json::Value::Null);
        let unavailable = match ctx.startup.get() {
            Some(Err(_)) => Some(Irreversible::TrashError),
            _ => None,
        };
        Self {
            ctx,
            ast_hash: ast_hash(&ast),
            ast,
            request,
            sources: link_sources(&link),
            link,
            phase: Phase::Open,
            op: None,
            unavailable,
            parts: Vec::new(),
            failed_volumes: Vec::new(),
            class_inactive: Vec::new(),
            diverted: Vec::new(),
            targets: Vec::new(),
            irreversible: Vec::new(),
            notable: Vec::new(),
            exempt: Vec::new(),
            uuid: uuid::Uuid::new_v4(),
            stamp: ctx.clock.stamp(),
            real_time: ctx.clock.now(),
            external_since: None,
            budgeted: Vec::new(),
            volumes: HashMap::new(),
            inline_batch: false,
            inline_admission: Vec::new(),
            unsynced: Unsynced::default(),
            incremental: false,
            savepoints: Vec::new(),
            kept_after_bytes: 0,
            halt_pending: false,
        }
    }

    /// Returns the scope of the operation.
    fn scope(&self) -> TxScope {
        store::scope(self.op.unwrap_or(OpId(0)), ScopePurpose::Operation)
    }

    /// Returns the transaction scope of maintenance work for the operation of this transaction.
    fn log_scope(&self) -> TxScope {
        store::scope(self.op.unwrap_or(OpId(0)), ScopePurpose::Maintenance)
    }

    /// Returns an error when the transaction can no longer be used.
    fn usable(&self) -> Result<()> {
        match self.phase {
            Phase::Open | Phase::Applying => Ok(()),
            Phase::Halted => Err(halted()),
            Phase::Failed | Phase::Done => Err(rolled_back()),
        }
    }

    /// Halts the transaction and returns the error that reports it.
    fn halt(&mut self) -> Error {
        self.phase = Phase::Halted;
        halted()
    }

    /// Marks the transaction as failed and returns the error.
    fn fail(&mut self, error: Error) -> Error {
        if self.phase == Phase::Halted {
            return error;
        }
        if let Some(mark) = self.savepoints.last().copied() {
            return match self.restore_from(mark) {
                Ok(failed) if failed.is_empty() => error,
                Ok(failed) => {
                    self.savepoints.clear();
                    self.phase = Phase::Failed;
                    rollback_failed(&failed, error)
                }
                Err(_) => self.halt(),
            };
        }
        let outcome = self.restore_all(UndoneCause::RolledBack);
        self.phase = Phase::Failed;
        match outcome {
            Err(_) => self.halt(),
            Ok(report) if !report.failed.is_empty() => rollback_failed(&report.failed, error),
            Ok(_) => error,
        }
    }

    /// Assigns the operation number; `None` when the log is unavailable
    /// for this operation.
    fn number(&mut self) -> std::result::Result<Option<OpId>, Fault> {
        if self.op.is_some() || self.unavailable.is_some() {
            return Ok(self.op);
        }
        let lock = match self.ctx.lock_account() {
            Ok(lock) => lock,
            Err(_) => {
                self.unavailable = Some(Irreversible::TrashError);
                return Ok(None);
            }
        };
        match self.allocate_unused() {
            Ok(op) => self.op = Some(op),
            Err(Fault::Halt) => return Err(Fault::Halt),
            Err(Fault::Fs(_)) => self.unavailable = Some(Irreversible::TrashError),
        }
        drop(lock);
        Ok(self.op)
    }

    /// Assigns a number that no active log names yet.
    ///
    /// A trash directory can be shared by accounts that keep separate
    /// sequences. A number already named there is dropped and the sequence is
    /// rebuilt from the logs, so that an entry of another account is never
    /// overwritten or shadowed.
    fn allocate_unused(&self) -> std::result::Result<OpId, Fault> {
        let op = seq::allocate(self.ctx)?;
        if !self.named_in_trashes(op) {
            return Ok(op);
        }
        let scope = store::scope(op, ScopePurpose::Maintenance);
        self.ctx.fs.remove_file(&scope, &self.ctx.state.seq()?)?;
        seq::allocate(self.ctx)
    }

    /// Whether an entry, a temporary entry, a marker, a reclaimed entry or a
    /// tombstone of `op` exists in an active log.
    fn named_in_trashes(&self, op: OpId) -> bool {
        self.ctx
            .active_logs()
            .iter()
            .any(|log| self.named_in(log, op))
    }

    /// Whether an entry, a temporary entry, a marker, a reclaimed entry or a
    /// tombstone of `op` exists in `log`.
    fn named_in(&self, log: &TrashLayout, op: OpId) -> bool {
        let fs = self.ctx.fs.as_ref();
        let names = [
            log.entry(op).map(|entry| entry.dir().clone()),
            log.entry_tmp(op).map(|entry| entry.dir().clone()),
            log.reaped(op).map(|entry| entry.dir().clone()),
            log.pending(op),
            log.tomb(op),
        ];
        names
            .into_iter()
            .flatten()
            .any(|name| fs.metadata(&name, Follow::NoFollow).is_ok())
    }

    /// Replaces the number of an operation that has no open part yet with a
    /// number no active log names; `None` when the account lock cannot be
    /// taken.
    fn renumber(&mut self) -> std::result::Result<Option<OpId>, Fault> {
        let Ok(lock) = self.ctx.lock_account() else {
            return Ok(None);
        };
        let op = self.allocate_unused()?;
        drop(lock);
        self.op = Some(op);
        Ok(Some(op))
    }

    /// Part of `volume`, opened on first use; `Err` names the reason why the
    /// log cannot be used there.
    ///
    /// `near` is the path the operation changes on the volume. A volume whose
    /// mount point the account cannot write gets its log in the highest
    /// writable ancestor of that path.
    fn part_for(
        &mut self,
        volume: &VolumeInfo,
        near: Option<&AbsPath>,
    ) -> std::result::Result<usize, Located> {
        if let Some(known) = self.known_part(volume) {
            return known;
        }
        match self.place_volume(volume, near) {
            Placement::Done(result) => result,
            Placement::Open { trash_volume, dir } => self.open_new_part(volume, trash_volume, dir),
        }
    }

    /// The answer of `part_for` for a volume that it has met already: the position of its part
    /// or of the part that holds its diverted trash, or the reason why its log cannot be used.
    /// `None` when the volume is new.
    fn known_part(&self, volume: &VolumeInfo) -> Option<std::result::Result<usize, Located>> {
        let position = self
            .parts
            .iter()
            .position(|p| p.volume.id == volume.id)
            .or_else(|| {
                self.diverted
                    .iter()
                    .find(|(id, _)| *id == volume.id)
                    .map(|&(_, position)| position)
            });
        if let Some(position) = position {
            return Some(self.usable_part(position));
        }
        self.failed_volumes
            .iter()
            .find(|(id, _)| *id == volume.id)
            .map(|(_, reason)| Err(Located::Skip(*reason)))
    }

    /// The position of the part at `position`, or the skip that a broken part causes.
    fn usable_part(&self, position: usize) -> std::result::Result<usize, Located> {
        if self.parts.get(position).is_none_or(|part| part.broken) {
            Err(Located::Skip(Irreversible::TrashError))
        } else {
            Ok(position)
        }
    }

    /// Remembers that the log of `volume` cannot be used for `reason` and returns the skip.
    fn mark_failed(&mut self, volume: &VolumeInfo, reason: Irreversible) -> Located {
        self.failed_volumes.push((volume.id.clone(), reason));
        Located::Skip(reason)
    }

    /// Remembers that the log of `volume` cannot be used for `reason` and gives the failure
    /// of `part_for`.
    fn skip_volume(
        &mut self,
        volume: &VolumeInfo,
        reason: Irreversible,
    ) -> std::result::Result<usize, Located> {
        Err(self.mark_failed(volume, reason))
    }

    /// Decides where the log of a new `volume` lives: on the volume itself, on the volume of
    /// the account state when the class of the volume holds no trash, or nowhere.
    fn place_volume(&mut self, volume: &VolumeInfo, near: Option<&AbsPath>) -> Placement {
        let inactive = match self.ctx.admission.eligibility(volume) {
            Eligibility::Inactive(reason) => Some(reason),
            Eligibility::Eligible => None,
        };
        if let Some(reason) = inactive {
            return self.divert(volume, reason);
        }
        if self.ctx.admission.liveness() == ServiceLiveness::Down {
            return Placement::Done(self.skip_volume(volume, Irreversible::TrashInactive));
        }
        let location = match near {
            Some(path) => self.ctx.logs.locate_near(volume, path),
            None => self.ctx.logs.locate(volume),
        };
        match location {
            TrashLocation::Active(dir) => Placement::Open {
                trash_volume: volume.clone(),
                dir,
            },
            TrashLocation::Inactive(reason) => self.divert(volume, reason),
        }
    }

    /// Places the trash of a `volume` that holds none for `reason`. A volume of a class that
    /// holds no trash keeps the previous content in the trash of the volume of the account
    /// state, so that `undo` works there too. The service, the space reserve and the
    /// configuration still decide for the whole trash.
    fn divert(&mut self, volume: &VolumeInfo, reason: InactiveReason) -> Placement {
        let diverts = matches!(
            reason,
            InactiveReason::MemoryVolume
                | InactiveReason::NetworkVolume
                | InactiveReason::RemovableVolume
                | InactiveReason::NotDurable
                | InactiveReason::NoAnchor
        );
        let candidates = if diverts {
            self.ctx.logs.fallbacks(volume)
        } else {
            Vec::new()
        };
        let Some((home, home_dir)) = candidates.into_iter().find(|(home, _)| {
            !matches!(
                self.ctx.admission.eligibility(home),
                Eligibility::Inactive(_)
            )
        }) else {
            if diverts {
                // No other volume takes the trash of this one: the
                // cascade of preservation paths keeps the content.
                self.class_inactive.push(volume.mount.clone());
            }
            return Placement::Done(self.skip_volume(volume, reason.irreversible()));
        };
        if let Some(position) = self.parts.iter().position(|p| p.volume.id == home.id) {
            if self.parts.get(position).is_none_or(|part| part.broken) {
                return Placement::Done(self.skip_volume(volume, Irreversible::TrashError));
            }
            self.diverted.push((volume.id.clone(), position));
            return Placement::Done(Ok(position));
        }
        if self.ctx.admission.liveness() == ServiceLiveness::Down {
            return Placement::Done(self.skip_volume(volume, Irreversible::TrashInactive));
        }
        Placement::Open {
            trash_volume: home,
            dir: home_dir,
        }
    }

    /// Opens a part for `volume` in the trash directory `dir` of `trash_volume` and returns its
    /// position.
    ///
    /// The number of the operation was checked against the logs known to the account. A volume
    /// met for the first time registers its log only now, so a number another account already
    /// used there is replaced while no part is open.
    ///
    /// Another process can still take the number between that check and the creation of the
    /// marker, because accounts with separate state directories share the log of a volume and
    /// the marker is the only exclusive claim. The loser takes a new number and tries again: it
    /// finds the marker, or it cannot take the lock of the entry, which the winner holds for
    /// the whole operation.
    fn open_new_part(
        &mut self,
        volume: &VolumeInfo,
        trash_volume: VolumeInfo,
        dir: AbsPath,
    ) -> std::result::Result<usize, Located> {
        let Some(mut op) = self.op else {
            let reason = self.unavailable.unwrap_or(Irreversible::TrashError);
            return self.skip_volume(volume, reason);
        };
        let mut lost_races = 0;
        loop {
            if self.parts.is_empty() && self.named_in(&TrashLayout::new(dir.clone()), op) {
                op = self.renumbered(volume)?;
            }
            match self.open_part(op, trash_volume.clone(), dir.clone()) {
                Ok(part) => return Ok(self.add_part(volume, &trash_volume, part)),
                Err(Fault::Halt) => return Err(Located::Halt),
                Err(Fault::Fs(error))
                    if lost_number_race(&error)
                        && self.parts.is_empty()
                        && lost_races < MAX_NUMBER_RACES =>
                {
                    lost_races += 1;
                    op = self.renumbered(volume)?;
                }
                Err(Fault::Fs(_)) => return self.skip_volume(volume, Irreversible::TrashError),
            }
        }
    }

    /// Takes a new number for the operation of `volume`; the volume is skipped when no number
    /// is free, and the transaction halts when it must.
    fn renumbered(&mut self, volume: &VolumeInfo) -> std::result::Result<OpId, Located> {
        match self.renumber() {
            Ok(Some(renumbered)) => Ok(renumbered),
            Ok(None) | Err(Fault::Fs(_)) => Err(self.mark_failed(volume, Irreversible::TrashError)),
            Err(Fault::Halt) => Err(Located::Halt),
        }
    }

    /// Adds the opened `part` to the transaction and returns its position; the trash of
    /// `volume` is diverted to it when the part lies on another volume.
    fn add_part(&mut self, volume: &VolumeInfo, trash_volume: &VolumeInfo, part: Part) -> usize {
        self.parts.push(part);
        let position = self.parts.len() - 1;
        if trash_volume.id != volume.id {
            self.diverted.push((volume.id.clone(), position));
        }
        position
    }

    /// Opens the part of the transaction that lies in the trash directory `dir` of `volume`: checks its version, creates its directories, takes the lock of the entry `op` and writes the pending marker.
    ///
    /// # Errors
    ///
    /// Returns a fault when the version is not supported, when a directory, the lock or the marker cannot be created, or when the number of the entry is already used.
    fn open_part(
        &self,
        op: OpId,
        volume: VolumeInfo,
        dir: AbsPath,
    ) -> std::result::Result<Part, Fault> {
        let ctx = self.ctx;
        let fs = ctx.fs.as_ref();
        let scope = self.log_scope();
        let layout = TrashLayout::new(dir);
        check_version(ctx, &scope, &layout)?;
        let mut created = false;
        for path in layout.structure()? {
            match fs.create_dir(&scope, &path, TRASH_DIR_MODE) {
                Ok(()) => created = true,
                Err(error) if error.kind == FsErrorKind::Exists => {}
                Err(error) => return Err(error.into()),
            }
        }
        // The marker directory must be durable before the marker: a marker
        // in a directory lost by a crash leaves its entry unrecovered.
        if created {
            fs.sync_dir(&scope, layout.root())?;
        }
        let lock = self.lock_number(&layout, op)?;
        // A holder of the lock that finished meanwhile has left its entry but
        // no marker, so the marker alone does not show that the number is gone.
        if self.named_in(&layout, op) {
            return Err(Fault::Fs(FsError::new(
                FsErrorKind::Exists,
                "create_new",
                None,
            )));
        }
        drop(fs.create_new(&scope, &layout.pending(op)?)?);
        fs.sync_dir(&scope, &layout.pending_dir()?)?;
        Ok(Part {
            entry: layout.entry(op)?,
            volume,
            layout,
            lock: Some(lock),
            prepared: false,
            broken: false,
            digest: None,
        })
    }

    /// Takes the lock of the entry `op` in `layout` for a new part.
    ///
    /// A transaction names its number with the marker right after it takes the
    /// lock, and it holds the lock for its whole operation. The held lock of a
    /// number that the log names is a lost race and is not waited for: while
    /// this process waited for the holder to finish, the holder took the next
    /// number as well, so a second state directory of a shared trash could lose
    /// every number in turn. The held lock of a number that the log does not
    /// name belongs to a transaction that has not written its marker yet, or to
    /// a holder that does not use the number: on Windows another program can
    /// hold a new lock file for a moment, so that a single try fails for every
    /// new number. It is waited for in short waits, with a look for the name
    /// after each, until the lock timeout is spent.
    ///
    /// # Errors
    ///
    /// Returns `InUse` when the lock stays held, at once for a named number, and
    /// the error of the lock file otherwise.
    fn lock_number(
        &self,
        layout: &TrashLayout,
        op: OpId,
    ) -> std::result::Result<Box<dyn FileLock>, Fault> {
        let fs = self.ctx.fs.as_ref();
        let path = layout.entry_lock(op)?;
        let mut remaining = self.ctx.settings.lock_timeout;
        let mut wait = std::time::Duration::ZERO;
        loop {
            match fs.lock_exclusive_without_holders(&path, wait) {
                Err(error)
                    if error.kind == FsErrorKind::InUse
                        && !remaining.is_zero()
                        && !self.named_in(layout, op) =>
                {
                    remaining = remaining.saturating_sub(wait);
                    wait = wait
                        .saturating_mul(2)
                        .clamp(UNNAMED_LOCK_FIRST_WAIT, UNNAMED_LOCK_LONGEST_WAIT)
                        .min(remaining);
                }
                result => return result.map_err(Fault::from),
            }
        }
    }

    /// The volumes and the directories of the parts of the operation, ordered by volume.
    fn part_refs(&self) -> Vec<PartRef> {
        let mut parts: Vec<PartRef> = self
            .parts
            .iter()
            .map(|p| PartRef {
                vol: p.volume.id.clone(),
                dir: p.layout.root().clone(),
            })
            .collect();
        parts.sort_by(|a, b| a.vol.cmp(&b.vol));
        parts
    }

    /// The manifest of a part of the operation: the records of its targets and of the destinations that cross to it, the parts, the expiry and the links to the operations that it undoes or redoes; `final_form` is set when the manifest is the last one written.
    fn manifest(&self, part: usize, final_form: bool, chain: Option<ContentHash>) -> Manifest {
        let records = self
            .targets
            .iter()
            .flat_map(|target| {
                let own = (target.part == Some(part)).then_some(&target.record);
                let dest = target
                    .dest
                    .as_ref()
                    .filter(|dest| dest.cross && dest.part == Some(part))
                    .map(|dest| &dest.record);
                own.into_iter().chain(dest)
            })
            .cloned()
            .collect::<Vec<_>>();
        let parts = self.part_refs();
        let expires = self
            .parts
            .get(part)
            .filter(|_| final_form)
            .map(|entry| self.expires(&entry.volume));
        Manifest {
            v: if records.len() >= manifest::PACKED_MIN_TARGETS {
                manifest::PACKED_FORMAT_VERSION
            } else {
                manifest::FORMAT_VERSION
            },
            op: self.op.unwrap_or(OpId(0)),
            uuid: self.uuid,
            time: self.real_time,
            time_basis: self.stamp.clone(),
            kind: self.request.kind.clone(),
            session: self.request.session.clone(),
            account: Some(self.ctx.state.account_id()),
            ast_hash: self.ast_hash,
            ast: self.ast.clone(),
            corrections: self.request.corrections.clone(),
            bulk: self.request.bulk,
            counts_as_step: self.request.counts_as_step,
            bytes_held: records.iter().map(|r| r.bytes_held).sum(),
            targets: records,
            parts,
            irreversible: self.irreversible.clone(),
            notable: self.notable.clone(),
            exempt: self.exempt.clone(),
            expires,
            undo_of: self.link.undo_of.clone(),
            redo_of: self.link.redo_of,
            scope: self.link.scope,
            items: self.link.items.clone(),
            integrity: Integrity {
                chain,
                ..Integrity::default()
            },
        }
    }

    /// Returns the expiry settings of the volume.
    fn expires(&self, volume: &VolumeInfo) -> Expires {
        let limits = self.ctx.limits.effective(volume);
        let after_seconds = match limits.max_age.value {
            AgeLimit::Limited(age) => Some(age.as_std().as_secs()),
            AgeLimit::Unlimited => None,
        };
        Expires {
            after_ops: match limits.max_ops.value {
                StepLimit::Limited(steps) => Some(steps),
                StepLimit::Unlimited => None,
            },
            after_seconds,
            deadline: after_seconds.map(|secs| {
                self.stamp
                    .wall
                    .saturating_add(std::time::Duration::from_secs(secs))
            }),
        }
    }

    /// Writes or rewrites the prepared manifest of `part`.
    fn write_prepared(&mut self, part: usize) -> std::result::Result<(), Fault> {
        let ctx = self.ctx;
        let fs = ctx.fs.as_ref();
        let scope = self.log_scope();
        let mut manifest = self.manifest(part, false, None);
        manifest
            .seal()
            .map_err(|_| FsError::new(FsErrorKind::Io, "seal", None))?;
        let bytes = manifest
            .encode()
            .map_err(|_| FsError::new(FsErrorKind::Io, "encode", None))?;
        let op = manifest.op;
        let target = table_at(&self.parts, part)?;
        if target.prepared {
            let entry = target.entry.clone();
            manifest::write_atomic(fs, &scope, entry.dir(), &entry.manifest()?, &bytes)?;
            ctx.hit(FailPoint::ManifestSynced, None)?;
            return Ok(());
        }
        let tmp = target.layout.entry_tmp(op)?;
        let ops_dir = target.layout.ops_dir()?;
        let entry_dir = target.entry.dir().clone();
        // A directory that exists already is not this entry's: it is left as
        // found. A directory created here is removed when it cannot be
        // completed, because no marker leads recovery to it afterwards.
        fs.create_dir(&scope, tmp.dir(), TRASH_DIR_MODE)?;
        let filled = fill_entry_tmp(ctx, &scope, &tmp, &bytes, (&entry_dir, &ops_dir));
        if matches!(filled, Err(Fault::Fs(_))) {
            fs.remove_tree(&scope, tmp.dir(), REMOVE_WORKERS).ok();
        }
        filled?;
        table_at_mut(&mut self.parts, part)?.prepared = true;
        Ok(())
    }

    /// Writes the prepared manifest of every part touched by the targets in
    /// `range`; a part that cannot be written degrades its new targets.
    fn prepare_parts(&mut self, range: std::ops::Range<usize>) -> std::result::Result<(), Fault> {
        for _ in 0..MAX_PREPARE_ROUNDS {
            let mut touched: Vec<usize> = self
                .targets
                .get(range.clone())
                .unwrap_or_default()
                .iter()
                .flat_map(|t| [t.part, t.dest.as_ref().and_then(|d| d.part)])
                .flatten()
                .collect();
            if !touched.is_empty() {
                touched.extend(0..self.parts.len());
            }
            touched.sort_unstable();
            touched.dedup();
            for part in touched {
                if table_at(&self.parts, part)?.broken {
                    continue;
                }
                match self.write_prepared(part) {
                    Ok(()) => {}
                    Err(Fault::Halt) => return Err(Fault::Halt),
                    Err(Fault::Fs(_)) => self.break_part(part, range.clone()),
                }
            }
            // The cascade of preservation paths can open a part for a target
            // whose own part failed; that part is prepared in another round.
            let unprepared = self.parts.iter().enumerate().any(|(part, entry)| {
                !entry.broken
                    && !entry.prepared
                    && self
                        .targets
                        .get(range.clone())
                        .unwrap_or_default()
                        .iter()
                        .any(|target| target.part == Some(part))
            });
            if !unprepared {
                break;
            }
        }
        Ok(())
    }

    /// Marks the range of the part as broken.
    fn break_part(&mut self, part: usize, range: std::ops::Range<usize>) {
        if let Some(entry) = self.parts.get_mut(part) {
            entry.broken = true;
        }
        for position in range {
            let Some(target) = self.targets.get(position) else {
                continue;
            };
            if target.part == Some(part) && target.mode().is_preserved() {
                if target.adopted {
                    // The part that was to name the rescued content failed;
                    // another part may name it.
                    self.disown(position);
                    self.adopt(position);
                } else {
                    self.lose(position, Irreversible::TrashError);
                }
            }
            if let Some(dest) = self
                .targets
                .get_mut(position)
                .and_then(|target| target.dest.as_mut())
                .filter(|d| d.part == Some(part))
            {
                dest.record.before.store = PreserveMode::None;
                dest.record.irreversible = Some(Irreversible::TrashError);
            }
        }
    }

    /// Checks that the target matches its expectation.
    fn check_expect(&self, target: &Target) -> Result<()> {
        let Some(path) = &target.path else {
            return Ok(());
        };
        let current = match self.ctx.fs.metadata(path, Follow::NoFollow) {
            Ok(meta) => Some(meta),
            Err(error) if error.kind == FsErrorKind::NotFound => None,
            Err(error) => return Err(target_error(target.index(), error)),
        };
        let matches = match (&target.spec.expect, &current) {
            (Expect::Unchecked, _) => true,
            (Expect::Absent, current) => current.is_none(),
            (Expect::Etag(_) | Expect::Hash(_), None) => false,
            (Expect::Etag(expected), Some(meta)) => {
                if !expected.matches(&meta.etag()) {
                    false
                } else if let Some(hash) = expected.hash {
                    self.ctx
                        .fs
                        .content_hash(path)
                        .map_err(|error| target_error(target.index(), error))?
                        == hash
                } else {
                    true
                }
            }
            (Expect::Hash(expected), Some(_)) => {
                let hash = self
                    .ctx
                    .fs
                    .content_hash(path)
                    .map_err(|error| target_error(target.index(), error))?;
                hash == *expected
            }
        };
        if matches { Ok(()) } else { Err(stale(path)) }
    }
}

/// Fills the new directory `tmp` of an entry with its manifest and its
/// prepared state, flushes it and renames it to the name of the entry.
fn fill_entry_tmp(
    ctx: &LogCtx,
    scope: &TxScope,
    tmp: &EntryLayout,
    manifest_bytes: &[u8],
    (entry_dir, ops_dir): (&AbsPath, &AbsPath),
) -> std::result::Result<(), Fault> {
    let fs = ctx.fs.as_ref();
    for dir in [tmp.blobs()?, tmp.tmp()?] {
        fs.create_dir(scope, &dir, TRASH_DIR_MODE)?;
    }
    let mut handle = fs.create_new(scope, &tmp.manifest()?)?;
    manifest::write_all(handle.as_mut(), manifest_bytes)?;
    ctx.hit(FailPoint::ManifestWritten, None)?;
    handle.sync(Durability::Full)?;
    drop(handle);
    let mut state = fs.create_new(scope, &tmp.state()?)?;
    manifest::write_all(
        state.as_mut(),
        &StateRecord::new(nurt_contracts::log::EntryState::Prepared).encode(),
    )?;
    state.sync(Durability::Full)?;
    drop(state);
    fs.sync_dir(scope, tmp.dir())?;
    ctx.hit(FailPoint::ManifestSynced, None)?;
    fs.rename(scope, tmp.dir(), entry_dir, RenameMode::NoReplace)?;
    ctx.hit(FailPoint::PreparedRenamed, None)?;
    fs.sync_dir(scope, ops_dir)?;
    ctx.hit(FailPoint::PreparedDurable, None)?;
    Ok(())
}

/// Result of trying the variants of the exchange of a staged file with its target.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Exchanged {
    /// The switch is complete or the previous content is lost; nothing more is to be done.
    Done,
    /// The content goes into the existing file.
    Fallback,
}

/// Outcome of locating the log part of a target.
enum Located {
    Skip(Irreversible),
    Halt,
}

/// Where the log of a volume lives: a directory of a volume to open a part in, or the answer of
/// `part_for` when no part has to be opened.
enum Placement {
    Open {
        trash_volume: VolumeInfo,
        dir: AbsPath,
    },
    Done(std::result::Result<usize, Located>),
}

/// First of the short waits for the held lock of a number that the log does
/// not name.
const UNNAMED_LOCK_FIRST_WAIT: std::time::Duration = std::time::Duration::from_millis(1);

/// Longest of the short waits for the held lock of a number that the log does
/// not name.
const UNNAMED_LOCK_LONGEST_WAIT: std::time::Duration = std::time::Duration::from_millis(50);

/// Whether opening a part failed because another process already claimed the
/// number in a shared log: the marker of the number exists, or the lock of
/// its entry is held while the log names the number or longer than the lock
/// timeout.
fn lost_number_race(error: &FsError) -> bool {
    error.kind == FsErrorKind::Exists
        || (error.kind == FsErrorKind::InUse && error.op == "lock_exclusive")
}

/// Builds the error that reports the targets that failed to roll back.
fn rollback_failed(failed: &[TargetPath], cause: Error) -> Error {
    let paths: Vec<String> = failed.iter().map(record_path).collect();
    Error::new(
        ErrorCode::RollbackFailed,
        format!(
            "{} target(s) could not be restored; recovery completes the rollback",
            paths.len()
        ),
    )
    .with_detail(
        "failed",
        serde_json::to_value(failed).unwrap_or(serde_json::Value::Null),
    )
    .with_cause(cause)
}

/// Checks the format version of the log: accepts the current version, writes the version file when it is missing and rejects any other version.
///
/// # Errors
///
/// Returns an unsupported fault for another version, or the fault of reading or writing the version file.
fn check_version(
    ctx: &LogCtx,
    scope: &TxScope,
    layout: &TrashLayout,
) -> std::result::Result<(), Fault> {
    let path = layout.version()?;
    match manifest::read_bytes(ctx.fs.as_ref(), &path) {
        Ok(bytes) if bytes.trim_ascii() == layout::VERSION_TEXT.as_bytes() => Ok(()),
        Ok(_) => Err(Fault::Fs(FsError::new(
            FsErrorKind::Unsupported,
            "trash_version",
            Some(path.as_path()),
        ))),
        Err(error) if error.kind == FsErrorKind::NotFound => {
            let text = format!("{}\n", layout::VERSION_TEXT);
            manifest::write_atomic(
                ctx.fs.as_ref(),
                scope,
                layout.root(),
                &path,
                text.as_bytes(),
            )?;
            Ok(())
        }
        Err(error) => Err(error.into()),
    }
}

mod plan;

mod stage;

mod write;

mod cascade;

mod restore;

/// Modes whose previous content lives in a block of the entry.
fn blob_holding(mode: PreserveMode) -> bool {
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

mod commit;

mod observe;

/// Writes `content` into the staged file behind `handle` and feeds `hasher`
/// with what is written when the whole content passes through it. Returns
/// whether `hasher` saw the whole content. `path` is the path of the target and
/// `cloned` tells whether the staged file already holds its previous content.
/// Fails with the error of the file system.
fn write_staged_content(
    fs: &dyn FsWrite,
    handle: &mut dyn WriteHandle,
    content: &Content,
    (path, cloned): (&AbsPath, bool),
    hasher: &mut Sha256,
) -> FsResult<bool> {
    match content {
        Content::Bytes(bytes) => {
            hasher.update(bytes);
            manifest::write_all(handle, bytes)?;
            Ok(true)
        }
        Content::Staged | Content::Copy { .. } => Ok(false),
        Content::At { offset, bytes } => {
            if !cloned {
                blob::stream_copy(fs, path, handle, None)?;
            }
            handle
                .seek(SeekFrom::Start(*offset))
                .map_err(|_| FsError::new(FsErrorKind::Io, "seek", None))?;
            manifest::write_all(handle, bytes)?;
            Ok(false)
        }
        Content::Length(length) => {
            handle.set_length(*length)?;
            Ok(false)
        }
    }
}

/// Target of an entry that a program created: nothing existed at the path
/// before the change, so the previous state is absent and nothing is kept.
fn absent_target(index: TargetIndex, path: &AbsPath) -> Target {
    let spec = TargetSpec {
        path: TargetPath::Fs(path.clone()),
        action: TargetAction::ExternalWrite,
        expect: Expect::Unchecked,
        size_hint: None,
    };
    Target {
        record: TargetRecord {
            index,
            path: spec.path.clone(),
            action: spec.action.clone(),
            role: TargetRole::Whole,
            before: BeforeRecord {
                exists: false,
                kind: None,
                size: None,
                mode: None,
                uid: None,
                gid: None,
                modified_ns: None,
                hash: None,
                links: None,
                file_id: None,
                store: PreserveMode::None,
                blob: None,
                meta: None,
                inline: None,
            },
            replaced: None,
            after: None,
            in_place: false,
            bytes_held: 0,
            irreversible: None,
            notable: Vec::new(),
        },
        spec,
        path: Some(path.clone()),
        part: None,
        old_meta: None,
        plan: None,
        snapshot: None,
        staged: None,
        prefix: None,
        dest: None,
        changed: true,
        created: false,
        copied_on_move: false,
        observed: false,
        restored: false,
        inline: false,
        rescued: None,
        adopted: false,
        attempts: Vec::new(),
        reproducible: false,
    }
}

impl MutationTx for Tx<'_> {
    /// Returns the operation identifier.
    fn op(&self) -> Option<OpId> {
        self.op
    }

    /// Allows the incremental application of the mutations.
    fn allow_incremental(&mut self) {
        self.incremental = true;
    }

    /// Records a savepoint at the current number of targets.
    fn savepoint(&mut self) {
        self.savepoints.push(self.targets.len());
    }

    /// Releases the last savepoint.
    fn release_savepoint(&mut self) {
        self.savepoints.pop();
    }

    /// Rolls back to the last savepoint.
    fn rollback_to_savepoint(&mut self) -> Result<()> {
        let Some(mark) = self.savepoints.pop() else {
            return Ok(());
        };
        match self.restore_from(mark) {
            Ok(failed) if failed.is_empty() => Ok(()),
            Ok(failed) => {
                self.phase = Phase::Failed;
                Err(rollback_failed(
                    &failed,
                    Error::new(ErrorCode::RolledBack, "an iteration was rolled back"),
                ))
            }
            Err(_) => Err(self.halt()),
        }
    }

    /// Preserves the content of the targets.
    fn preserve(&mut self, targets: &[TargetSpec]) -> Result<Vec<Preserved>> {
        self.usable()?;
        if self.phase == Phase::Applying && !self.incremental {
            let error = misuse("preserve was called after the first change");
            return Err(self.fail(error));
        }
        match self.do_preserve(targets) {
            Ok(preserved) => Ok(preserved),
            Err(error) if self.phase == Phase::Halted => Err(error),
            Err(error) => Err(self.fail(error)),
        }
    }

    /// Stages the write of the target and returns its handle.
    fn stage(&mut self, target: TargetIndex) -> Result<Box<dyn WriteHandle>> {
        self.usable()?;
        match self.do_stage(target) {
            Ok(handle) => Ok(handle),
            Err(error) => Err(self.fail(error)),
        }
    }

    /// Applies the mutation to the target.
    fn apply(&mut self, target: TargetIndex, mutation: Mutation) -> Result<Applied> {
        self.usable()?;
        match self.do_apply(target, mutation) {
            Ok(applied) => Ok(applied),
            Err(error) if self.phase == Phase::Halted => Err(error),
            Err(error) => Err(self.fail(error)),
        }
    }

    /// Records the external changes.
    fn observe_external(&mut self, changes: &[ExternalChange]) -> Result<Vec<Applied>> {
        self.usable()?;
        match self.do_observe(changes) {
            Ok(applied) => Ok(applied),
            Err(error) => Err(self.fail(error)),
        }
    }

    /// Marks the entry as irreversible.
    fn mark_irreversible(&mut self, marker: IrreversibleEntry) {
        self.irreversible.push(marker);
    }

    /// Records the exempt write.
    fn record_exempt(&mut self, write: ExemptWrite) {
        self.exempt.push(write);
    }

    /// Commits the transaction.
    fn commit(mut self: Box<Self>) -> Result<OpHandle> {
        self.usable()?;
        let result = self.do_commit();
        if self.phase != Phase::Halted {
            self.phase = Phase::Done;
        }
        if result.is_ok() && !self.ctx.settings.review_interval.is_zero() {
            // The limits are also applied after a commit, once the review
            // interval has passed, so that a long-running process does not
            // keep entries over the limits until its next start. A failure
            // of the review does not fail the change that was committed.
            crate::retention::expiry::review_after_commit(self.ctx);
        }
        result
    }

    /// Rolls back the transaction for the reason.
    fn rollback(mut self: Box<Self>, reason: RollbackReason) -> Result<RollbackReport> {
        match self.phase {
            Phase::Halted => return Err(halted()),
            Phase::Failed | Phase::Done => {
                self.phase = Phase::Done;
                return Ok(RollbackReport {
                    op: self.op,
                    restored: Vec::new(),
                    failed: Vec::new(),
                });
            }
            Phase::Open | Phase::Applying => {}
        }
        let cause = match reason {
            RollbackReason::VerifyFailed => UndoneCause::VerifyFailed,
            RollbackReason::ValidateFailed => UndoneCause::ValidateFailed,
            _ => UndoneCause::RolledBack,
        };
        let outcome = self.restore_all(cause);
        match outcome {
            Ok(report) => {
                self.phase = Phase::Done;
                Ok(report)
            }
            Err(_) => Err(self.halt()),
        }
    }
}

impl Drop for Tx<'_> {
    /// Restores the targets when the transaction is dropped while still open.
    fn drop(&mut self) {
        if matches!(self.phase, Phase::Open | Phase::Applying) {
            self.restore_all(UndoneCause::RolledBack).ok();
            self.phase = Phase::Done;
        }
    }
}

impl std::fmt::Debug for Tx<'_> {
    /// Formats the transaction for debug output.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Tx")
            .field("op", &self.op)
            .field("phase", &self.phase)
            .field("targets", &self.targets.len())
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
