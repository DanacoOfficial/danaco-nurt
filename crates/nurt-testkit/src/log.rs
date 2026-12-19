// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-testkit::log
// Responsibility:   Pass-through and restoring logs and test admission.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Pass-through and restoring logs and test admission.
//!
//! [`NoopLog`] implements [`LogStore`] and [`MutationTx`] with the
//! reference semantics of the pass-through log in the log
//! specification of the repository: mutations are applied directly to the
//! underlying [`FsWrite`] with a scope of purpose
//! [`ScopePurpose::Operation`], nothing is preserved, and every target is
//! reported with [`PreserveMode::None`] and the irreversible reason
//! [`Irreversible::TrashInactive`]. [`RecordingLog`] behaves the same,
//! keeps the list of calls in order and a register of transactions
//! ([`TxRecord`]).
//!
//! [`RecordingLog::keeping`] creates a recording log that keeps an
//! in-memory copy of the previous state of every file system target. It
//! restores that state when the transaction is rolled back, when a call of
//! the transaction fails and when a committed operation is rolled back with
//! [`LogStore::rollback_committed`]. Restoring chosen targets can be made
//! to fail ([`RecordingLog::fail_rollback_of`]), which yields
//! `E_ROLLBACK_FAILED` with the targets not restored.
//!
//! | Situation | Pass-through | Keeping |
//! |---|---|---|
//! | mode of an existing target | [`PreserveMode::None`] | [`PreserveMode::Copy`] (also `meta`, `rename`, `append` by action) |
//! | mode of an absent target | [`PreserveMode::None`] | [`PreserveMode::Created`] |
//! | rollback | lists changed targets as failed | restores them in reverse order |
//! | failed call | rolls back, returns the error | restores; `E_ROLLBACK_FAILED` when incomplete |
//! | [`LogStore::rollback_committed`] | `E_LOG_NOOP` | restores the committed operation |
//!
//! [`TestAdmission`] implements [`Admission`] with fixed answers.
//!
//! Misuse of the transaction protocol (preserve after the first change, an
//! undeclared target, a mutation that does not match the declared action)
//! fails with `E_STAGE_FAILED` and rolls the transaction back, so that the
//! defect is visible in the result of the stage under test.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::fs::{
    AbsPath, Durability, ExtendedMeta, FileKind, FileMeta, Follow, FsError, FsErrorKind, FsResult,
    FsWrite, LinkKind, MetaChange, RenameMode, ScopePurpose, TxScope, VolumeId, WriteHandle,
};
use nurt_contracts::log::{
    Admission, AdmissionDecision, AdmissionRequest, AfterState, Applied, BeforeState, BeginRequest,
    CloneMode, Eligibility, ExemptWrite, Expect, ExternalChange, HistoryQuery, LimitsOutcome,
    LimitsRequest, LogState, LogStore, Mutation, MutationTx, OpHandle, OpId, OpKind,
    OperationDetails, OperationRecord, PinOutcome, PinRequest, PreserveMode, Preserved,
    PurgeOutcome, PurgePlan, PurgeRequest, RecoveryReport, RedoRequest, RollbackReason,
    RollbackReport, ServiceLiveness, StatusRequest, SweepReport, TargetAction, TargetIndex,
    TargetOutcome, TargetPath, TargetSpec, Thresholds, UndoOutcome, UndoRequest, UndoScope,
    VolumeSpace, VolumeState, VolumeStatus,
};
use nurt_contracts::report::{Irreversible, IrreversibleEntry};

/// Parallelism passed to [`FsWrite::remove_tree`] by the logs of this
/// module.
const REMOVE_PARALLELISM: usize = 1;

/// Permission bits of a mode, including the set-id and sticky bits.
const PERMISSION_BITS: u32 = 0o7777;

/// Read, write and search permission bits of the account of an entry.
const OWNER_RWX: u32 = 0o700;

/// Converts a file system error into the language error with the code given
/// by [`FsError::code_id`]; the kind and the path become error details.
///
/// ```
/// use nurt_contracts::error::ErrorCode;
/// use nurt_contracts::fs::{FsError, FsErrorKind};
/// use nurt_testkit::log::fs_error_to_error;
///
/// let error = fs_error_to_error(&FsError::new(FsErrorKind::NotEmpty, "remove_dir", None));
/// assert_eq!(error.code(), ErrorCode::Io);
/// ```
/// The example shows the use of `fs_error_to_error`.
#[must_use]
pub fn fs_error_to_error(error: &FsError) -> Error {
    let code = error.code_id().parse().unwrap_or(ErrorCode::Io);
    let mut out = Error::new(code, error.to_string())
        .with_detail("kind", serde_json::Value::from(error.kind.as_str()));
    if let Some(path) = &error.path {
        out = out.with_detail(
            "path",
            serde_json::Value::from(path.to_string_lossy().into_owned()),
        );
    }
    out
}

/// Converts the input and output error into an error of the path.
fn io_error_to_error(error: &io::Error, path: &AbsPath) -> Error {
    let kind = if error.kind() == io::ErrorKind::StorageFull {
        FsErrorKind::NoSpace
    } else {
        FsErrorKind::Io
    };
    fs_error_to_error(&FsError::new(kind, "write", Some(path.as_path())))
}

/// Converts the file system error into an error.
fn convert(error: FsError) -> Error {
    fs_error_to_error(&error)
}

/// One call made to a [`RecordingLog`] or to one of its transactions.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum LogCall {
    /// [`LogStore::recover`].
    Recover,
    /// [`LogStore::begin`].
    Begin {
        /// Kind of the operation.
        kind: OpKind,
    },
    /// [`MutationTx::preserve`].
    Preserve {
        /// Operation number after the call.
        op: Option<OpId>,
        /// Declared targets.
        targets: Vec<TargetPath>,
    },
    /// [`MutationTx::stage`].
    Stage {
        /// Operation number.
        op: Option<OpId>,
        /// Target.
        index: TargetIndex,
    },
    /// [`MutationTx::apply`].
    Apply {
        /// Operation number.
        op: Option<OpId>,
        /// Target.
        index: TargetIndex,
        /// Snake-case name of the mutation (`write_bytes`, `remove`, ...).
        mutation: &'static str,
        /// The call succeeded.
        ok: bool,
    },
    /// [`MutationTx::observe_external`].
    ObserveExternal {
        /// Operation number.
        op: Option<OpId>,
        /// Reported entries.
        paths: Vec<AbsPath>,
    },
    /// [`MutationTx::mark_irreversible`].
    MarkIrreversible {
        /// Operation number.
        op: Option<OpId>,
        /// Reason of the marker.
        reason: Irreversible,
    },
    /// [`MutationTx::record_exempt`].
    RecordExempt {
        /// Operation number.
        op: Option<OpId>,
    },
    /// [`MutationTx::commit`].
    Commit {
        /// Operation number of the handle.
        op: Option<OpId>,
    },
    /// [`MutationTx::rollback`], also when caused by a failed call.
    Rollback {
        /// Operation number.
        op: Option<OpId>,
        /// Reason; `None` for the rollback after a failed call.
        reason: Option<RollbackReason>,
    },
    /// Any other method of [`LogStore`], by name (`history`, `undo`,
    /// `status`, ...).
    Store {
        /// Method name.
        method: &'static str,
    },
}

/// State of a transaction in the register of a log.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum TxState {
    /// Neither committed nor rolled back; also a transaction dropped
    /// without either.
    Open,
    /// Committed.
    Committed,
    /// Rolled back before commit (explicitly or after a failed call), or
    /// rolled back after commit by [`LogStore::rollback_committed`].
    RolledBack,
}

/// One transaction of a log, for assertions: what was preserved,
/// applied, committed and rolled back.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct TxRecord {
    /// Kind of the operation.
    pub kind: OpKind,
    /// Operation number; `None` while none is assigned.
    pub op: Option<OpId>,
    /// Targets declared by [`MutationTx::preserve`] and by
    /// [`MutationTx::observe_external`] without an index, in declaration
    /// order.
    pub preserved: Vec<TargetPath>,
    /// Targets changed by a successful [`MutationTx::apply`] or reported by
    /// [`MutationTx::observe_external`], in order of their first change.
    pub applied: Vec<TargetPath>,
    /// State.
    pub state: TxState,
    /// Reason of the rollback; `None` for a rollback after a failed call and
    /// for transactions not rolled back.
    pub reason: Option<RollbackReason>,
    /// Targets restored by the rollback.
    pub restored: Vec<TargetPath>,
    /// Changed targets the rollback did not restore.
    pub not_restored: Vec<TargetPath>,
}

impl TxRecord {
    /// Opens the record of an operation of the kind.
    fn open(kind: OpKind) -> Self {
        Self {
            kind,
            op: None,
            preserved: Vec::new(),
            applied: Vec::new(),
            state: TxState::Open,
            reason: None,
            restored: Vec::new(),
            not_restored: Vec::new(),
        }
    }
}

/// Previous state of one entry, kept by a keeping log.
#[derive(Debug, Clone)]
enum PreImage {
    Absent,
    File {
        content: Vec<u8>,
        meta: Box<ExtendedMeta>,
    },
    Directory {
        meta: Box<ExtendedMeta>,
        children: Vec<(OsString, PreImage)>,
    },
    Link {
        target: PathBuf,
        kind: LinkKind,
    },
    Special,
}

/// Returns the path of the child with the name.
fn child_path(path: &AbsPath, name: &OsString) -> FsResult<AbsPath> {
    AbsPath::new(path.as_path().join(name))
}

impl PreImage {
    /// Captures the state of the path for a later restore.
    fn capture(fs: &dyn FsWrite, path: &AbsPath) -> FsResult<Self> {
        let meta = match fs.extended_metadata(path, Follow::NoFollow) {
            Ok(meta) => meta,
            Err(error) if error.kind == FsErrorKind::NotFound => return Ok(Self::Absent),
            Err(error) => return Err(error),
        };
        match meta.basic.kind {
            FileKind::File => {
                let mut handle = fs.open_read(path)?;
                let mut content = Vec::new();
                handle
                    .read_to_end(&mut content)
                    .map_err(|_| FsError::new(FsErrorKind::Io, "read", Some(path.as_path())))?;
                Ok(Self::File {
                    content,
                    meta: Box::new(meta),
                })
            }
            FileKind::Directory => {
                let mut children = Vec::new();
                for entry in fs.read_dir(path)? {
                    let entry = entry?;
                    let child = Self::capture(fs, &child_path(path, &entry.name)?)?;
                    children.push((entry.name, child));
                }
                Ok(Self::Directory {
                    meta: Box::new(meta),
                    children,
                })
            }
            FileKind::Symlink | FileKind::Junction => {
                let target = fs.read_link(path)?;
                let kind = if meta.basic.kind == FileKind::Junction {
                    LinkKind::Junction
                } else if fs
                    .metadata(path, Follow::Follow)
                    .is_ok_and(|resolved| resolved.kind == FileKind::Directory)
                {
                    LinkKind::SymlinkDirectory
                } else {
                    LinkKind::SymlinkFile
                };
                Ok(Self::Link { target, kind })
            }
            _ => Ok(Self::Special),
        }
    }

    /// Reports whether the captured state can be restored.
    fn restorable(&self) -> bool {
        match self {
            Self::Special => false,
            Self::Directory { children, .. } => {
                children.iter().all(|(_, child)| child.restorable())
            }
            _ => true,
        }
    }

    /// Returns the number of bytes held by the captured state.
    fn bytes(&self) -> u64 {
        match self {
            Self::File { content, .. } => u64::try_from(content.len()).unwrap_or(u64::MAX),
            Self::Directory { children, .. } => children
                .iter()
                .map(|(_, child)| child.bytes())
                .fold(0, u64::saturating_add),
            _ => 0,
        }
    }

    /// Restores the captured state at the path.
    fn restore(&self, fs: &dyn FsWrite, scope: &TxScope, path: &AbsPath) -> FsResult<()> {
        match fs.metadata(path, Follow::NoFollow) {
            Err(error) if error.kind == FsErrorKind::NotFound => {}
            Err(error) => return Err(error),
            Ok(meta) if meta.kind == FileKind::Directory => {
                fs.remove_tree(scope, path, REMOVE_PARALLELISM)?;
            }
            Ok(_) => fs.remove_file(scope, path)?,
        }
        self.create(fs, scope, path)
    }

    /// Creates the captured state at the path.
    fn create(&self, fs: &dyn FsWrite, scope: &TxScope, path: &AbsPath) -> FsResult<()> {
        match self {
            Self::Absent => Ok(()),
            Self::File { content, meta } => {
                let mut handle = fs.create_new(scope, path)?;
                handle
                    .write_all(content)
                    .map_err(|_| FsError::new(FsErrorKind::Io, "write", Some(path.as_path())))?;
                handle.sync(Durability::Full)?;
                drop(handle);
                fs.restore_meta(scope, path, meta).map(|_| ())
            }
            Self::Directory { meta, children } => {
                // The recorded mode is applied by `restore_meta` after the
                // children exist; a directory without write permission would
                // refuse them.
                fs.create_dir(scope, path, meta.basic.mode | OWNER_RWX)?;
                for (name, child) in children {
                    child.create(fs, scope, &child_path(path, name)?)?;
                }
                fs.restore_meta(scope, path, meta).map(|_| ())
            }
            Self::Link { target, kind } => fs.create_link(scope, target, path, *kind),
            Self::Special => Err(FsError::new(
                FsErrorKind::Unsupported,
                "restore",
                Some(path.as_path()),
            )),
        }
    }
}

/// Previous state of one changed target of a committed operation.
#[derive(Debug, Clone)]
struct KeptTarget {
    outcome: TargetOutcome,
    images: Vec<(AbsPath, PreImage)>,
}

#[derive(Debug, Default)]
struct Register {
    transactions: Vec<TxRecord>,
    kept: BTreeMap<OpId, Vec<KeptTarget>>,
    failing: Vec<TargetPath>,
}

/// Pass-through log over a mutating file system.
///
/// Operation numbers are assigned from 1 upwards per instance, at the first
/// [`MutationTx::preserve`] or, for transactions consisting of irreversible
/// markers only, at commit.
///
/// ```
/// use std::sync::Arc;
///
/// use nurt_contracts::log::{
///     LogStore, Mutation, PreserveMode, TargetAction, TargetIndex, TargetPath, TargetSpec,
/// };
/// use nurt_testkit::log::NoopLog;
/// use nurt_testkit::vfs::{VirtualFs, test_path};
/// use nurt_testkit::fixtures::begin_request;
///
/// let fs = Arc::new(VirtualFs::default());
/// let path = test_path("/data/a.txt").unwrap();
/// fs.write_file(&path, b"old").unwrap();
///
/// let log = NoopLog::new(fs.clone());
/// let mut tx = log.begin(begin_request("write"));
/// let preserved = tx
///     .preserve(&[TargetSpec {
///         path: TargetPath::Fs(path.clone()),
///         action: TargetAction::Modify,
///         expect: Default::default(),
///         size_hint: None,
///     }])
///     .unwrap();
/// assert_eq!(preserved[0].mode, PreserveMode::None);
/// tx.apply(TargetIndex(0), Mutation::WriteBytes(b"new".to_vec())).unwrap();
/// let handle = tx.commit().unwrap();
/// assert_eq!(handle.op.map(|op| op.0), Some(1));
/// assert_eq!(fs.read_file(&path).unwrap(), b"new");
/// ```
pub struct NoopLog {
    fs: Arc<dyn FsWrite>,
    next_op: AtomicU64,
    calls: Option<Mutex<Vec<LogCall>>>,
    keep: bool,
    register: Mutex<Register>,
}

impl NoopLog {
    /// Log applying mutations to `fs`.
    #[must_use]
    pub fn new(fs: Arc<dyn FsWrite>) -> Self {
        Self {
            fs,
            next_op: AtomicU64::new(1),
            calls: None,
            keep: false,
            register: Mutex::new(Register::default()),
        }
    }

    /// Creates the log that wraps the file system and keeps the calls when asked.
    fn recording(fs: Arc<dyn FsWrite>, keep: bool) -> Self {
        Self {
            calls: Some(Mutex::new(Vec::new())),
            keep,
            ..Self::new(fs)
        }
    }

    /// Appends `call` to the list of recorded calls when the log records.
    fn record(&self, call: LogCall) {
        if let Some(calls) = &self.calls {
            lock(calls).push(call);
        }
    }

    /// Allocates the identifier of the next operation.
    fn allocate(&self) -> OpId {
        OpId(self.next_op.fetch_add(1, Ordering::Relaxed))
    }

    /// Locks the register of the transactions.
    fn register(&self) -> MutexGuard<'_, Register> {
        lock(&self.register)
    }

    /// Changes the record of the transaction.
    fn update(&self, tx: usize, change: impl FnOnce(&mut TxRecord)) {
        if let Some(record) = self.register().transactions.get_mut(tx) {
            change(record);
        }
    }

    // A log implementation is the only holder of scopes, which the
    // constructor is reserved for.
    #[allow(clippy::disallowed_methods)]
    fn scope_for(op: Option<OpId>) -> TxScope {
        TxScope::new_for_log(op.unwrap_or(OpId(0)), ScopePurpose::Operation)
    }

    /// Restores one target from its previous state; `false` when the target
    /// was not kept, restoring it is set to fail, or a file system call
    /// failed.
    fn restore_target(
        &self,
        op: Option<OpId>,
        path: &TargetPath,
        mode: PreserveMode,
        images: &[(AbsPath, PreImage)],
    ) -> bool {
        if !mode.is_preserved() || self.register().failing.contains(path) {
            return false;
        }
        let scope = Self::scope_for(op);
        images
            .iter()
            .rev()
            .all(|(entry, image)| image.restore(self.fs.as_ref(), &scope, entry).is_ok())
    }
}

impl std::fmt::Debug for NoopLog {
    /// Writes the debug description of the no-op log.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NoopLog")
            .field("next_op", &self.next_op.load(Ordering::Relaxed))
            .field("recording", &self.calls.is_some())
            .field("keep", &self.keep)
            .finish_non_exhaustive()
    }
}

/// Locks the mutex and recovers from poisoning.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Builds the error that the pass-through log returns for `what`, which keeps no entries to act on.
fn log_noop(what: &str) -> Error {
    Error::new(
        ErrorCode::LogNoop,
        format!("the pass-through trash keeps no entries: {what} has nothing to act on"),
    )
}

/// Builds the error of a failed rollback.
fn rollback_failed(cause: Option<ErrorCode>, failed: &[TargetPath]) -> Error {
    let mut error = Error::new(
        ErrorCode::RollbackFailed,
        format!(
            "{} target(s) could not be restored; inspect them before retrying",
            failed.len()
        ),
    )
    .with_detail(
        "failed",
        serde_json::Value::from(failed.iter().map(path_text).collect::<Vec<_>>()),
    );
    if let Some(code) = cause {
        error = error.with_detail("cause", serde_json::Value::from(code.to_string()));
    }
    error
}

impl LogStore for NoopLog {
    /// Records the call and returns an empty recovery report, because the pass-through log keeps nothing to recover.
    fn recover(&self) -> Result<RecoveryReport> {
        self.record(LogCall::Recover);
        Ok(RecoveryReport::default())
    }

    /// Records the call, registers an open transaction for the request and returns a pass-through transaction.
    fn begin(&self, request: BeginRequest) -> Box<dyn MutationTx + '_> {
        self.record(LogCall::Begin {
            kind: request.kind.clone(),
        });
        let tx = {
            let mut register = self.register();
            register
                .transactions
                .push(TxRecord::open(request.kind.clone()));
            register.transactions.len() - 1
        };
        Box::new(NoopTx {
            log: self,
            tx,
            request,
            op: None,
            targets: Vec::new(),
            markers: Vec::new(),
            exempt: Vec::new(),
            applied: false,
            rolled_back: false,
            incremental: false,
            savepoints: Vec::new(),
        })
    }

    /// Restores the targets of the committed operation `op` from the kept images and marks its transaction as rolled back for `reason`.
    ///
    /// # Errors
    ///
    /// Returns a no-op error when the log keeps no entries, a not-found error when the operation has no committed entry, and a rollback error when a target could not be restored.
    fn rollback_committed(&self, op: OpId, reason: RollbackReason) -> Result<UndoOutcome> {
        self.record(LogCall::Store {
            method: "rollback_committed",
        });
        if !self.keep {
            return Err(log_noop("rollback_committed"));
        }
        let Some(kept) = self.register().kept.remove(&op) else {
            return Err(Error::new(
                ErrorCode::NotFound,
                format!("operation {} has no committed entry to roll back", op.0),
            ));
        };
        let mut restored = Vec::new();
        let mut failed = Vec::new();
        for target in kept.iter().rev() {
            let outcome = &target.outcome;
            if self.restore_target(Some(op), &outcome.path, outcome.mode, &target.images) {
                restored.push(outcome.clone());
            } else {
                failed.push(outcome.path.clone());
            }
        }
        restored.reverse();
        failed.reverse();
        let restored_paths: Vec<TargetPath> = restored.iter().map(|t| t.path.clone()).collect();
        {
            let mut register = self.register();
            if let Some(record) = register
                .transactions
                .iter_mut()
                .find(|record| record.op == Some(op))
            {
                record.state = TxState::RolledBack;
                record.reason = Some(reason);
                record.restored = restored_paths;
                record.not_restored.clone_from(&failed);
            }
        }
        if !failed.is_empty() {
            return Err(rollback_failed(None, &failed));
        }
        Ok(UndoOutcome {
            entry: self.allocate(),
            scope: UndoScope::Op,
            sources: vec![op],
            restored,
            unavailable: Vec::new(),
            skipped: Vec::new(),
            forced: Vec::new(),
            merged: Vec::new(),
            irreversible: Vec::new(),
        })
    }

    /// Records the call and returns an empty history.
    fn history(&self, _query: &HistoryQuery) -> Result<Vec<OperationRecord>> {
        self.record(LogCall::Store { method: "history" });
        Ok(Vec::new())
    }

    /// Records the call and returns a no-op error, because the pass-through log keeps no entries.
    ///
    /// # Errors
    ///
    /// Always returns the no-op error.
    fn details(&self, _op: OpId) -> Result<OperationDetails> {
        self.record(LogCall::Store { method: "details" });
        Err(log_noop("details"))
    }

    /// Records the call and returns a no-op error, because the pass-through log keeps nothing to undo.
    ///
    /// # Errors
    ///
    /// Always returns the no-op error.
    fn undo(&self, _request: &UndoRequest) -> Result<UndoOutcome> {
        self.record(LogCall::Store { method: "undo" });
        Err(log_noop("undo"))
    }

    /// Records the call and returns a no-op error, because the pass-through log keeps nothing to redo.
    ///
    /// # Errors
    ///
    /// Always returns the no-op error.
    fn redo(&self, _request: &RedoRequest) -> Result<UndoOutcome> {
        self.record(LogCall::Store { method: "redo" });
        Err(log_noop("redo"))
    }

    /// Records the call and reports every requested entry as not available for pinning.
    fn pin(&self, request: &PinRequest) -> Result<PinOutcome> {
        self.record(LogCall::Store { method: "pin" });
        Ok(PinOutcome {
            not_available: request.ids.clone(),
            ..PinOutcome::default()
        })
    }

    /// Records the call and releases nothing.
    fn purge(&self, _request: &PurgeRequest) -> Result<PurgeOutcome> {
        self.record(LogCall::Store { method: "purge" });
        Ok(PurgeOutcome {
            released: Vec::new(),
            bytes: 0,
        })
    }

    /// Records the call and returns an empty purge plan.
    fn purge_plan(&self, _request: &PurgeRequest) -> Result<PurgePlan> {
        self.record(LogCall::Store {
            method: "purge_plan",
        });
        Ok(PurgePlan::default())
    }

    /// Records the call and returns no states.
    fn status_for(&self, _request: &StatusRequest) -> Result<Vec<LogState>> {
        self.record(LogCall::Store { method: "status" });
        Ok(Vec::new())
    }

    /// Records the call and returns empty limits that were not applied.
    fn limits(&self, _request: &LimitsRequest) -> Result<LimitsOutcome> {
        self.record(LogCall::Store { method: "limits" });
        Ok(LimitsOutcome {
            effective: Vec::new(),
            expiring: Vec::new(),
            expiring_bytes: 0,
            applied: false,
        })
    }

    /// Records the call and returns no volume space.
    fn space(&self, _volume: Option<&AbsPath>) -> Result<Vec<VolumeSpace>> {
        self.record(LogCall::Store { method: "space" });
        Ok(Vec::new())
    }

    /// Records the call and returns an empty sweep report.
    fn sweep(&self) -> Result<SweepReport> {
        self.record(LogCall::Store { method: "sweep" });
        Ok(SweepReport::default())
    }
}

/// [`NoopLog`] that keeps every call in order and a register of
/// transactions; [`RecordingLog::keeping`] also restores previous
/// states.
///
/// ```
/// use std::sync::Arc;
///
/// use nurt_contracts::log::LogStore;
/// use nurt_testkit::fixtures::begin_request;
/// use nurt_testkit::log::{LogCall, RecordingLog, TxState};
/// use nurt_testkit::vfs::VirtualFs;
///
/// let log = RecordingLog::new(Arc::new(VirtualFs::default()));
/// let handle = log.begin(begin_request("write")).commit().unwrap();
/// assert_eq!(handle.op, None);
/// assert_eq!(log.calls().len(), 2);
/// assert!(matches!(log.calls()[1], LogCall::Commit { op: None }));
/// assert_eq!(log.transactions()[0].state, TxState::Committed);
/// ```
#[derive(Debug)]
pub struct RecordingLog {
    inner: NoopLog,
}

impl RecordingLog {
    /// Recording pass-through log applying mutations to `fs`.
    #[must_use]
    pub fn new(fs: Arc<dyn FsWrite>) -> Self {
        Self {
            inner: NoopLog::recording(fs, false),
        }
    }

    /// Recording log applying mutations to `fs` that keeps an in-memory
    /// copy of the previous state of every file system target and restores
    /// it on rollback and on [`LogStore::rollback_committed`].
    ///
    /// Files, directory trees and links are kept with their metadata;
    /// special files are not kept and get [`PreserveMode::None`] with
    /// [`Irreversible::PreviousContentNotKept`].
    ///
    /// ```
    /// use std::sync::Arc;
    ///
    /// use nurt_contracts::log::{FileOp, LogStore, PreserveMode, RollbackReason, apply_ops};
    /// use nurt_testkit::fixtures::begin_request;
    /// use nurt_testkit::log::RecordingLog;
    /// use nurt_testkit::vfs::{VirtualFs, test_path};
    ///
    /// let fs = Arc::new(VirtualFs::default());
    /// let path = test_path("/data/a.txt").unwrap();
    /// fs.write_file(&path, b"old").unwrap();
    ///
    /// let log = RecordingLog::keeping(fs.clone());
    /// let mut tx = log.begin(begin_request("write"));
    /// let ops = vec![FileOp::write(path.clone(), b"new".to_vec())];
    /// let done = apply_ops(tx.as_mut(), ops).unwrap();
    /// assert_eq!(done[0].preserved.mode, PreserveMode::Copy);
    /// let report = tx.rollback(RollbackReason::VerifyFailed).unwrap();
    /// assert!(report.failed.is_empty());
    /// assert_eq!(fs.read_file(&path).unwrap(), b"old");
    /// ```
    /// The example shows the use of `keeping`.
    #[must_use]
    pub fn keeping(fs: Arc<dyn FsWrite>) -> Self {
        Self {
            inner: NoopLog::recording(fs, true),
        }
    }

    /// Calls made so far, in order.
    #[must_use]
    pub fn calls(&self) -> Vec<LogCall> {
        self.inner
            .calls
            .as_ref()
            .map(|calls| lock(calls).clone())
            .unwrap_or_default()
    }

    /// Numbers of the operations committed so far, in commit order.
    #[must_use]
    pub fn committed(&self) -> Vec<OpId> {
        self.calls()
            .into_iter()
            .filter_map(|call| match call {
                LogCall::Commit { op } => op,
                _ => None,
            })
            .collect()
    }

    /// Transactions begun so far, in order of [`LogStore::begin`].
    #[must_use]
    pub fn transactions(&self) -> Vec<TxRecord> {
        self.inner.register().transactions.clone()
    }

    /// Makes every later attempt to restore `path` fail, in rollbacks and in
    /// [`LogStore::rollback_committed`]; the target is then listed in
    /// [`RollbackReport::failed`] and failed calls report
    /// `E_ROLLBACK_FAILED`.
    pub fn fail_rollback_of(&self, path: TargetPath) {
        let mut register = self.inner.register();
        if !register.failing.contains(&path) {
            register.failing.push(path);
        }
    }

    /// Forgets the calls and transactions recorded so far. Kept previous
    /// states of committed operations and rollback failures stay.
    pub fn clear(&self) {
        if let Some(calls) = &self.inner.calls {
            lock(calls).clear();
        }
        self.inner.register().transactions.clear();
    }
}

impl LogStore for RecordingLog {
    /// Recovers the operations of the inner log.
    fn recover(&self) -> Result<RecoveryReport> {
        self.inner.recover()
    }

    /// Begins a transaction in the inner log.
    fn begin(&self, request: BeginRequest) -> Box<dyn MutationTx + '_> {
        self.inner.begin(request)
    }

    /// Rolls the committed operation back through the inner log.
    fn rollback_committed(&self, op: OpId, reason: RollbackReason) -> Result<UndoOutcome> {
        self.inner.rollback_committed(op, reason)
    }

    /// Returns the history from the inner log.
    fn history(&self, query: &HistoryQuery) -> Result<Vec<OperationRecord>> {
        self.inner.history(query)
    }

    /// Returns the details of the operation from the inner log.
    fn details(&self, op: OpId) -> Result<OperationDetails> {
        self.inner.details(op)
    }

    /// Undoes the operation through the inner log.
    fn undo(&self, request: &UndoRequest) -> Result<UndoOutcome> {
        self.inner.undo(request)
    }

    /// Redoes the operation through the inner log.
    fn redo(&self, request: &RedoRequest) -> Result<UndoOutcome> {
        self.inner.redo(request)
    }

    /// Pins the operation through the inner log.
    fn pin(&self, request: &PinRequest) -> Result<PinOutcome> {
        self.inner.pin(request)
    }

    /// Purges the operations through the inner log.
    fn purge(&self, request: &PurgeRequest) -> Result<PurgeOutcome> {
        self.inner.purge(request)
    }

    /// Plans the purge through the inner log.
    fn purge_plan(&self, request: &PurgeRequest) -> Result<PurgePlan> {
        self.inner.purge_plan(request)
    }

    /// Returns the states of the log by delegating to the wrapped log.
    fn status_for(&self, request: &StatusRequest) -> Result<Vec<LogState>> {
        self.inner.status_for(request)
    }

    /// Applies the limits through the inner log.
    fn limits(&self, request: &LimitsRequest) -> Result<LimitsOutcome> {
        self.inner.limits(request)
    }

    /// Returns the space of the volume from the inner log.
    fn space(&self, volume: Option<&AbsPath>) -> Result<Vec<VolumeSpace>> {
        self.inner.space(volume)
    }

    /// Sweeps the inner log.
    fn sweep(&self) -> Result<SweepReport> {
        self.inner.sweep()
    }
}

#[derive(Debug)]
struct Target {
    spec: TargetSpec,
    before: BeforeState,
    after: Option<AfterState>,
    changed: bool,
    staged: Option<AbsPath>,
    undeclared: bool,
    mode: PreserveMode,
    reason: Option<Irreversible>,
    images: Vec<(AbsPath, PreImage)>,
}

impl Target {
    /// Returns the number of bytes held by the images.
    fn bytes_held(&self) -> u64 {
        if self.mode.is_preserved() {
            self.images
                .iter()
                .map(|(_, image)| image.bytes())
                .fold(0, u64::saturating_add)
        } else {
            0
        }
    }
}

struct NoopTx<'a> {
    log: &'a NoopLog,
    tx: usize,
    request: BeginRequest,
    op: Option<OpId>,
    targets: Vec<Target>,
    markers: Vec<IrreversibleEntry>,
    exempt: Vec<ExemptWrite>,
    applied: bool,
    rolled_back: bool,
    /// `preserve` is allowed after the first change.
    incremental: bool,
    /// Numbers of the targets declared when each open savepoint was set.
    savepoints: Vec<usize>,
}

/// Returns the name of the mutation.
fn mutation_name(mutation: &Mutation) -> &'static str {
    match mutation {
        Mutation::CommitStaged => "commit_staged",
        Mutation::WriteBytes(_) => "write_bytes",
        Mutation::AppendBytes(_) => "append_bytes",
        Mutation::WriteAt { .. } => "write_at",
        Mutation::SetLength(_) => "set_length",
        Mutation::CopyFrom { .. } => "copy_from",
        Mutation::Remove => "remove",
        Mutation::Rename => "rename",
        Mutation::CreateDir { .. } => "create_dir",
        Mutation::CreateNode { .. } => "create_node",
        Mutation::CreateLink { .. } => "create_link",
        Mutation::CreateHardLink { .. } => "create_hard_link",
        Mutation::SetMeta(_) => "set_meta",
        Mutation::ProviderSet(_) => "provider_set",
        Mutation::ProviderRemove => "provider_remove",
        Mutation::ProviderCopy(_) => "provider_copy",
        Mutation::ProviderRestore(_) => "provider_restore",
        _ => "other",
    }
}

/// Whether `mutation` is allowed for a target declared with `action`, by the
/// table of common operations of the log specification.
fn allowed(action: &TargetAction, mutation: &Mutation) -> bool {
    let writes_content = matches!(
        mutation,
        Mutation::WriteBytes(_) | Mutation::CommitStaged | Mutation::CopyFrom { .. }
    );
    let creates_entry = matches!(
        mutation,
        Mutation::CreateDir { .. }
            | Mutation::CreateNode { .. }
            | Mutation::CreateLink { .. }
            | Mutation::CreateHardLink { .. }
    );
    match action {
        TargetAction::Create => {
            writes_content || creates_entry || matches!(mutation, Mutation::ProviderCopy(_))
        }
        TargetAction::CreateTree => matches!(mutation, Mutation::CreateDir { .. }),
        TargetAction::Modify => {
            writes_content
                || matches!(
                    mutation,
                    Mutation::WriteAt { .. }
                        | Mutation::SetLength(_)
                        | Mutation::ProviderSet(_)
                        | Mutation::ProviderRestore(_)
                )
        }
        TargetAction::Append => matches!(mutation, Mutation::AppendBytes(_)),
        TargetAction::Delete => matches!(mutation, Mutation::Remove | Mutation::ProviderRemove),
        TargetAction::Replace => {
            writes_content || creates_entry || matches!(mutation, Mutation::Remove)
        }
        TargetAction::Rename { .. } => matches!(mutation, Mutation::Rename),
        TargetAction::Attributes => matches!(mutation, Mutation::SetMeta(_)),
        TargetAction::Link => matches!(
            mutation,
            Mutation::CreateLink { .. } | Mutation::CreateHardLink { .. }
        ),
        TargetAction::Truncate => matches!(mutation, Mutation::SetLength(_)),
        _ => false,
    }
}

/// Reports whether the action stages content.
fn stages_content(action: &TargetAction) -> bool {
    matches!(
        action,
        TargetAction::Create | TargetAction::Modify | TargetAction::Replace
    )
}

/// Preserve mode of a target kept by a keeping log.
fn kept_mode(action: &TargetAction, images: &[(AbsPath, PreImage)]) -> PreserveMode {
    if images.is_empty() || !images.iter().all(|(_, image)| image.restorable()) {
        return PreserveMode::None;
    }
    match (action, images.first()) {
        (_, Some((_, PreImage::Absent))) => PreserveMode::Created,
        (TargetAction::Attributes, _) => PreserveMode::Meta,
        (TargetAction::Rename { .. }, _) => PreserveMode::Rename,
        (TargetAction::Append, _) => PreserveMode::Append,
        _ => PreserveMode::Copy,
    }
}

/// Builds the error of a path that changed since it was read.
fn stale(path: &AbsPath) -> Error {
    Error::new(
        ErrorCode::Stale,
        format!("{path} changed since it was read; read it again"),
    )
    .with_detail("path", serde_json::Value::from(path.to_language_string()))
}

/// Builds the error of a target that has no provider.
fn no_provider(key: &TargetPath) -> Error {
    let scheme = match key {
        TargetPath::Provider(key) => key.scheme.0.clone(),
        TargetPath::Fs(_) => String::new(),
    };
    Error::new(
        ErrorCode::Unsupported,
        format!("the pass-through trash has no provider for scheme `{scheme}`"),
    )
}

mod transaction_and_admission;
pub use self::transaction_and_admission::*;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
