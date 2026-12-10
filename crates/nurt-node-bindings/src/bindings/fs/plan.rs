// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/fs/plan.rs
// Responsibility:   Execution of file system changes through nurt-fs, with or without the Nurt log.
// Dependencies:     std, nurt_contracts, nurt_fs, crate::bindings::fs::{errmap, fdio}
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Execution of the changes that `fs` makes.
//!
//! Every function of the binding that changes a file (`writeFile`, `mkdir`,
//! `rename`, `unlink`, `copyFile`, `symlink`, `chmod`, `truncate`, `cp` and
//! the others) describes the change as a list of [`Step`] values and hands it
//! to [`execute`]. The list is the unit of one log entry.
//!
//! * With `NURT_NODE_UNDO=on` and a log store installed with
//!   [`install_log_store`], the steps become one transaction of the
//!   log: the previous state of every target is kept, the changes are
//!   applied by `nurt-fs` and the entry is committed, so `nurt undo` can
//!   revert the call.
//! * Otherwise (the default) the steps run directly on `nurt-fs`, without a
//!   log.
//!
//! A log never refuses an operation. When the log is requested but
//! no store was installed, or the log reports a failure of its own before
//! the first change, the steps run directly.
//!
//! A change through an open descriptor (`fs.open` for writing followed by
//! `fs.write` and `fs.close`) cannot be described before it happens. The
//! log keeps such a file as a target written outside the file system
//! layer: [`begin_open_write`] preserves the previous content when the file
//! is opened and [`finish_open_write`] records the result when the
//! descriptor is closed. The host calls [`finish_all_open_writes`] before the
//! process ends so that no entry stays open.

use std::collections::HashMap;
#[allow(
    unused_imports,
    reason = "the traits provide the methods of the boxed write handles"
)]
use std::io::{Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

use nurt_contracts::bound::{
    BoundArg, BoundDocument, BoundExpr, BoundHead, BoundPipeline, BoundProgram, BoundStage,
    BoundStatement, Phase,
};
use nurt_contracts::fs::{
    AbsPath, FileKind, FileMeta, Follow, FsError, FsErrorKind, FsWrite, LinkKind, MetaChange,
    RenameMode, ScopePurpose, TxScope,
};
use nurt_contracts::log::{
    BeginRequest, CloneMode, Expect, ExternalChange, ExternalChangeKind, FileOp, LogStore,
    MutationTx, OpId, OpKind, RollbackReason, TargetAction, TargetIndex, TargetPath, TargetSpec,
    apply_ops,
};
use nurt_contracts::kinds::EffectKind;

use super::errmap::{contract_errno, fs_errno, is_log_failure, named};
use super::fdio::{self, flags};
use crate::uv;

/// Name of the variable that turns the log on for the file system
/// binding: `on` (or `1`, `true`, `yes`) records every change in the log.
pub const LOG_VARIABLE: &str = "NURT_NODE_UNDO";

/// Command name under which the entries of the binding appear in the log.
pub const LOG_COMMAND: &str = "node";

/// State of the log as the binding sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogState {
    /// The log is not requested: changes run directly on `nurt-fs`.
    Off,
    /// The log is requested and a store is installed: changes are
    /// recorded.
    Active,
    /// The log is requested but the host installed no store: changes run
    /// directly, as the invariant that a missing log never refuses an
    /// operation demands.
    Unavailable,
}

static STORE: OnceLock<&'static dyn LogStore> = OnceLock::new();
static OVERRIDE: AtomicU8 = AtomicU8::new(0);

/// Installs the log store of the process. Returns `false` when a store was
/// installed before; the first store stays.
///
/// The store lives as long as the process: the binding keeps transactions of
/// files that stay open, and they borrow the store.
pub fn install_log_store(store: Arc<dyn LogStore>) -> bool {
    let leaked: &'static Arc<dyn LogStore> = Box::leak(Box::new(store));
    let reference: &'static dyn LogStore = &**leaked;
    STORE.set(reference).is_ok()
}

/// Overrides the value of `NURT_NODE_UNDO`: `Some(true)` requests the
/// log, `Some(false)` turns it off, `None` returns to the variable.
pub fn override_log_request(request: Option<bool>) {
    let value = match request {
        None => 0,
        Some(false) => 1,
        Some(true) => 2,
    };
    OVERRIDE.store(value, Ordering::SeqCst);
}

/// `true` for the values of `NURT_NODE_UNDO` that request the log.
pub fn parse_log_request(value: &str) -> bool {
    matches!(
        value.trim().to_ascii_lowercase().as_str(),
        "on" | "1" | "true" | "yes"
    )
}

/// Tells whether the log is requested, by the override when one is set and otherwise by the environment variable.
fn log_requested() -> bool {
    match OVERRIDE.load(Ordering::SeqCst) {
        1 => false,
        2 => true,
        _ => std::env::var(LOG_VARIABLE).is_ok_and(|value| parse_log_request(&value)),
    }
}

/// State of the log for the next change.
pub fn log_state() -> LogState {
    if !log_requested() {
        LogState::Off
    } else if STORE.get().is_some() {
        LogState::Active
    } else {
        LogState::Unavailable
    }
}

/// Returns the log store when the log is requested and one is installed, and none otherwise.
fn active_store() -> Option<&'static dyn LogStore> {
    if log_requested() {
        STORE.get().copied()
    } else {
        None
    }
}

/// Locks the mutex, ignoring poisoning.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// One change of the file system.
#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    /// Opens `path` with `flags` and `mode`, writes `bytes` and closes it.
    WriteFile {
        /// File to write.
        path: PathBuf,
        /// Content.
        bytes: Vec<u8>,
        /// Flags of `open(2)` in the numbering of `fs.constants`.
        flags: i32,
        /// Permission bits of a file that the call creates.
        mode: u32,
    },
    /// Creates one directory.
    Mkdir {
        /// Directory to create.
        path: PathBuf,
        /// Permission bits before the mask of the process applies.
        mode: u32,
    },
    /// Removes a file or a symbolic link.
    RemoveFile {
        /// Entry to remove.
        path: PathBuf,
    },
    /// Removes an empty directory.
    RemoveDir {
        /// Directory to remove.
        path: PathBuf,
    },
    /// Removes an entry and everything below it.
    RemoveTree {
        /// Entry to remove.
        path: PathBuf,
    },
    /// Renames an entry; an existing destination is replaced.
    Rename {
        /// Old name.
        from: PathBuf,
        /// New name.
        to: PathBuf,
    },
    /// Copies the content of a file.
    CopyFile {
        /// Source file.
        src: PathBuf,
        /// Destination file.
        dst: PathBuf,
        /// `COPYFILE_*` flags of `fs.constants`.
        mode: i32,
    },
    /// Creates a symbolic link or a junction.
    Symlink {
        /// Text stored in the link.
        target: PathBuf,
        /// Path of the link.
        link: PathBuf,
        /// Kind of the link.
        kind: LinkKind,
    },
    /// Creates a hard link.
    HardLink {
        /// Existing file.
        existing: PathBuf,
        /// New name.
        new: PathBuf,
    },
    /// Changes the permission bits.
    Chmod {
        /// Entry to change.
        path: PathBuf,
        /// New permission bits.
        mode: u32,
    },
    /// Changes the owner.
    Chown {
        /// Entry to change.
        path: PathBuf,
        /// User id.
        uid: u32,
        /// Group id.
        gid: u32,
    },
    /// Changes the access and modification times, in seconds since the epoch.
    Utimes {
        /// Entry to change.
        path: PathBuf,
        /// Access time.
        atime: f64,
        /// Modification time.
        mtime: f64,
    },
    /// Sets the length of a file.
    Truncate {
        /// File to change.
        path: PathBuf,
        /// New length.
        length: u64,
    },
}

/// Strips the prefix of a long path (`\\?\`, `\\?\UNC\`) that Node adds on
/// Windows, and makes the path absolute against the working directory of the
/// process.
pub fn absolute_path(path: &Path) -> Result<PathBuf, i32> {
    let text = path.to_string_lossy();
    let plain: PathBuf = if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
        PathBuf::from(format!(r"\\{rest}"))
    } else if let Some(rest) = text.strip_prefix(r"\\?\") {
        PathBuf::from(rest)
    } else {
        path.to_path_buf()
    };
    if plain.is_absolute() {
        return Ok(plain);
    }
    match std::env::current_dir() {
        Ok(cwd) => Ok(cwd.join(plain)),
        Err(error) => Err(uv::from_io_error(&error)),
    }
}

/// Converts the path to an absolute path.
fn abs(path: &Path) -> Result<AbsPath, i32> {
    let absolute = absolute_path(path)?;
    AbsPath::new(absolute).map_err(|_| named("EINVAL"))
}

/// Probes the path.
fn probe(fs: &dyn FsWrite, path: &AbsPath, follow: Follow) -> Result<Option<FileMeta>, i32> {
    match fs.metadata(path, follow) {
        Ok(meta) => Ok(Some(meta)),
        Err(error) if error.kind == FsErrorKind::NotFound => Ok(None),
        Err(error) => Err(fs_errno(&error)),
    }
}

/// Path through which a file is written: a symbolic link is followed to its
/// final target, as `open(2)` does.
fn write_target(fs: &dyn FsWrite, path: &AbsPath) -> Result<AbsPath, i32> {
    match probe(fs, path, Follow::NoFollow)? {
        Some(meta) if matches!(meta.kind, FileKind::Symlink | FileKind::Junction) => {
            match fs.real_path(path) {
                Ok(real) => Ok(real),
                Err(error) if error.kind == FsErrorKind::NotFound => Ok(path.clone()),
                Err(error) => Err(fs_errno(&error)),
            }
        }
        _ => Ok(path.clone()),
    }
}

/// Returns the mode after the mask of the process.
fn effective_mode(mode: u32) -> u32 {
    (mode & 0o7777) & !fdio::process_umask()
}

/// Returns the transaction scope for the direct changes that need no transaction, with operation 0 and the operation purpose.
#[allow(
    clippy::disallowed_methods,
    reason = "without a trash the binding changes files directly through nurt-fs, which needs a scope that no transaction supplies"
)]
/// Builds the scope of a direct operation.
fn direct_scope() -> TxScope {
    TxScope::new_for_log(OpId(0), ScopePurpose::Operation)
}

/// Returns the error number of the error.
fn io_errno(error: &std::io::Error) -> i32 {
    uv::from_io_error(error)
}

/// Returns the error number of the failure of the file system.
fn fs_fail(error: FsError) -> i32 {
    fs_errno(&error)
}

/// Returns the clone mode of the flags.
fn clone_mode(mode: i32) -> CloneMode {
    if mode & 4 != 0 {
        CloneMode::Always
    } else if mode & 2 != 0 {
        CloneMode::Auto
    } else {
        CloneMode::Never
    }
}

/// Runs the steps as one change. The error is the libuv code of the first
/// failure.
pub fn execute(action: &str, steps: Vec<Step>) -> Result<(), i32> {
    if steps.is_empty() {
        return Ok(());
    }
    let created = files_to_create(&steps);
    if let Some(store) = active_store() {
        match run_logged(store, action, &steps) {
            Ok(()) => {
                apply_created_modes(&created);
                return Ok(());
            }
            Err(Outcome::Target(errno)) => return Err(errno),
            Err(Outcome::LogUnavailable) => {}
        }
    }
    run_direct(&steps)?;
    apply_created_modes(&created);
    Ok(())
}

enum Outcome {
    Target(i32),
    LogUnavailable,
}

/// Builds the bound program that stands for the action `action` in the history of the log.
fn bound_program(action: &str) -> BoundDocument {
    let words = [LOG_COMMAND.to_owned(), format!("fs.{action}")];
    let command = BoundExpr::List {
        items: words
            .iter()
            .map(|word| BoundExpr::Text { v: word.clone() })
            .collect(),
    };
    let stage = BoundStage {
        name: LOG_COMMAND.to_owned(),
        effect: EffectKind::Local,
        phase: Phase::Run,
        waits: true,
        args: vec![BoundArg::given("command", command)],
        span: None,
    };
    let pipeline = BoundPipeline {
        head: BoundHead::Stage(stage),
        stages: Vec::new(),
        span: None,
    };
    BoundDocument::new(
        String::new(),
        String::new(),
        BoundProgram {
            statements: vec![BoundStatement::Pipeline(pipeline)],
        },
    )
}

/// Builds the request that opens the transaction of the action `action`, marking it as bulk when `bulk` is set.
fn begin_request(action: &str, bulk: bool) -> BeginRequest {
    BeginRequest {
        kind: OpKind::with_action(LOG_COMMAND, action),
        session: None,
        program: bound_program(action),
        corrections: Vec::new(),
        bulk,
        counts_as_step: true,
        preserve_budget: None,
    }
}

/// Runs the steps as one transaction of `store` and returns nothing on success.
///
/// # Errors
///
/// Returns the libuv code of the first failing step as the target error, or `LogUnavailable` when the log cannot take the change.
fn run_logged(
    store: &'static dyn LogStore,
    action: &str,
    steps: &[Step],
) -> Result<(), Outcome> {
    let fs = nurt_fs::system_fs();
    let mut ops = Vec::new();
    for step in steps {
        ops.extend(step_ops(&*fs, step).map_err(Outcome::Target)?);
    }
    if ops.is_empty() {
        return Ok(());
    }
    let mut tx = store.begin(begin_request(action, ops.len() > 1));
    match apply_ops(&mut *tx, ops) {
        Ok(_) => match tx.commit() {
            Ok(_) => Ok(()),
            Err(error) => Err(Outcome::Target(contract_errno(&error))),
        },
        Err(error) if is_log_failure(&error) => Err(Outcome::LogUnavailable),
        Err(error) => Err(Outcome::Target(contract_errno(&error))),
    }
}

/// Returns the operations of the step.
fn step_ops(fs: &dyn FsWrite, step: &Step) -> Result<Vec<FileOp>, i32> {
    let op = match step {
        Step::WriteFile {
            path,
            bytes,
            flags: open_flags,
            ..
        } => {
            let target = write_target(fs, &abs(path)?)?;
            let existing = probe(fs, &target, Follow::Follow)?;
            let creat = open_flags & flags::O_CREAT != 0;
            let excl = open_flags & flags::O_EXCL != 0;
            match existing {
                Some(meta) if meta.kind == FileKind::Directory => return Err(named("EISDIR")),
                Some(_) if creat && excl => return Err(named("EEXIST")),
                None if !creat => return Err(named("ENOENT")),
                None => FileOp::create(target, bytes.clone()),
                Some(_) if open_flags & flags::O_APPEND != 0 => {
                    FileOp::append(target, bytes.clone())
                }
                Some(_) if open_flags & flags::O_TRUNC != 0 => FileOp::write(target, bytes.clone()),
                Some(_) => FileOp::write_at(target, 0, bytes.clone()),
            }
        }
        Step::Mkdir { path, mode } => FileOp::create_dir(abs(path)?, effective_mode(*mode)),
        Step::RemoveFile { path } => {
            let target = abs(path)?;
            if let Some(meta) = probe(fs, &target, Follow::NoFollow)?
                && meta.kind == FileKind::Directory
            {
                return Err(named("EISDIR"));
            }
            FileOp::remove(target)
        }
        Step::RemoveDir { path } => {
            let target = abs(path)?;
            match probe(fs, &target, Follow::NoFollow)? {
                None => return Err(named("ENOENT")),
                Some(meta) if meta.kind != FileKind::Directory => return Err(named("ENOTDIR")),
                Some(_) => {}
            }
            if directory_has_entries(fs, &target)? {
                return Err(named("ENOTEMPTY"));
            }
            FileOp::remove(target)
        }
        Step::RemoveTree { path } => FileOp::remove(abs(path)?),
        Step::Rename { from, to } => FileOp::rename(abs(from)?, abs(to)?, true),
        Step::CopyFile { src, dst, mode } => {
            let source = abs(src)?;
            let destination = abs(dst)?;
            match probe(fs, &source, Follow::Follow)? {
                None => return Err(named("ENOENT")),
                Some(meta) if meta.kind == FileKind::Directory => return Err(named("EISDIR")),
                Some(_) => {}
            }
            if mode & 1 != 0 {
                FileOp::copy(source, destination, clone_mode(*mode))
            } else {
                FileOp::copy_over(source, destination, clone_mode(*mode))
            }
        }
        Step::Symlink { target, link, kind } => {
            FileOp::create_link(abs(link)?, target.clone(), *kind).expecting(Expect::Absent)
        }
        Step::HardLink { existing, new } => {
            FileOp::create_hard_link(abs(new)?, abs(existing)?).expecting(Expect::Absent)
        }
        Step::Chmod { path, mode } => FileOp::set_meta(
            abs(path)?,
            MetaChange {
                mode: Some(*mode & 0o7777),
                ..MetaChange::default()
            },
        ),
        Step::Chown { path, uid, gid } => FileOp::set_meta(
            abs(path)?,
            MetaChange {
                uid: Some(*uid),
                gid: Some(*gid),
                ..MetaChange::default()
            },
        ),
        Step::Utimes { path, atime, mtime } => FileOp::set_meta(
            abs(path)?,
            MetaChange {
                accessed_ns: Some(seconds_to_ns(*atime)),
                modified_ns: Some(seconds_to_ns(*mtime)),
                ..MetaChange::default()
            },
        ),
        Step::Truncate { path, length } => FileOp::set_length(abs(path)?, *length),
    };
    Ok(vec![op])
}

/// Converts the seconds to nanoseconds.
fn seconds_to_ns(seconds: f64) -> i64 {
    num_traits::AsPrimitive::<i64>::as_((seconds * 1e9).round())
}

/// Reports whether the directory has entries.
fn directory_has_entries(fs: &dyn FsWrite, path: &AbsPath) -> Result<bool, i32> {
    let mut entries = fs.read_dir(path).map_err(fs_fail)?;
    match entries.next() {
        None => Ok(false),
        Some(Ok(_)) => Ok(true),
        Some(Err(error)) => Err(fs_fail(error)),
    }
}

/// Runs the steps directly.
fn run_direct(steps: &[Step]) -> Result<(), i32> {
    let fs = nurt_fs::system_fs();
    let scope = direct_scope();
    for step in steps {
        run_direct_step(&*fs, &scope, step)?;
    }
    Ok(())
}

/// Runs one step directly.
fn run_direct_step(fs: &dyn FsWrite, scope: &TxScope, step: &Step) -> Result<(), i32> {
    match step {
        Step::WriteFile {
            path,
            bytes,
            flags: open_flags,
            ..
        } => direct_write(fs, scope, path, bytes, *open_flags),
        Step::Mkdir { path, mode } => fs
            .create_dir(scope, &abs(path)?, effective_mode(*mode))
            .map_err(fs_fail),
        Step::RemoveFile { path } => {
            let target = abs(path)?;
            if let Some(meta) = probe(fs, &target, Follow::NoFollow)?
                && meta.kind == FileKind::Directory
            {
                return Err(named("EISDIR"));
            }
            fs.remove_file(scope, &target).map_err(fs_fail)
        }
        Step::RemoveDir { path } => {
            let target = abs(path)?;
            match probe(fs, &target, Follow::NoFollow)? {
                None => return Err(named("ENOENT")),
                Some(meta) if meta.kind != FileKind::Directory => return Err(named("ENOTDIR")),
                Some(_) => {}
            }
            fs.remove_dir(scope, &target).map_err(fs_fail)
        }
        Step::RemoveTree { path } => {
            let target = abs(path)?;
            match probe(fs, &target, Follow::NoFollow)? {
                None => Ok(()),
                Some(meta) if meta.kind == FileKind::Directory => fs
                    .remove_tree(scope, &target, 1)
                    .map(|_| ())
                    .map_err(fs_fail),
                Some(_) => fs.remove_file(scope, &target).map_err(fs_fail),
            }
        }
        Step::Rename { from, to } => fs
            .rename(scope, &abs(from)?, &abs(to)?, RenameMode::Replace)
            .map_err(fs_fail),
        Step::CopyFile { src, dst, mode } => direct_copy(fs, scope, &abs(src)?, &abs(dst)?, *mode),
        Step::Symlink { target, link, kind } => fs
            .create_link(scope, target, &abs(link)?, *kind)
            .map_err(fs_fail),
        Step::HardLink { existing, new } => fs
            .hard_link(scope, &abs(existing)?, &abs(new)?)
            .map_err(fs_fail),
        Step::Chmod { path, mode } => fs
            .set_meta(
                scope,
                &abs(path)?,
                &MetaChange {
                    mode: Some(*mode & 0o7777),
                    ..MetaChange::default()
                },
            )
            .map_err(fs_fail),
        Step::Chown { path, uid, gid } => fs
            .set_meta(
                scope,
                &abs(path)?,
                &MetaChange {
                    uid: Some(*uid),
                    gid: Some(*gid),
                    ..MetaChange::default()
                },
            )
            .map_err(fs_fail),
        Step::Utimes { path, atime, mtime } => fs
            .set_meta(
                scope,
                &abs(path)?,
                &MetaChange {
                    accessed_ns: Some(seconds_to_ns(*atime)),
                    modified_ns: Some(seconds_to_ns(*mtime)),
                    ..MetaChange::default()
                },
            )
            .map_err(fs_fail),
        Step::Truncate { path, length } => fs
            .truncate(scope, &write_target(fs, &abs(path)?)?, *length)
            .map_err(fs_fail),
    }
}

/// Writes the file directly.
fn direct_write(
    fs: &dyn FsWrite,
    scope: &TxScope,
    path: &Path,
    bytes: &[u8],
    open_flags: i32,
) -> Result<(), i32> {
    let target = write_target(fs, &abs(path)?)?;
    let existing = probe(fs, &target, Follow::Follow)?;
    let creat = open_flags & flags::O_CREAT != 0;
    let excl = open_flags & flags::O_EXCL != 0;
    let mut handle = match existing {
        Some(meta) if meta.kind == FileKind::Directory => return Err(named("EISDIR")),
        Some(_) if creat && excl => return Err(named("EEXIST")),
        None if !creat => return Err(named("ENOENT")),
        None => fs.create_new(scope, &target).map_err(fs_fail)?,
        Some(_) => {
            let mut handle = fs.open_in_place(scope, &target).map_err(fs_fail)?;
            if open_flags & flags::O_TRUNC != 0 {
                handle.set_length(0).map_err(fs_fail)?;
            }
            let start = if open_flags & flags::O_APPEND != 0 {
                SeekFrom::End(0)
            } else {
                SeekFrom::Start(0)
            };
            handle.seek(start).map_err(|error| io_errno(&error))?;
            handle
        }
    };
    handle
        .write_all(bytes)
        .and_then(|()| handle.flush())
        .map_err(|error| io_errno(&error))
}

/// Copies the file directly.
fn direct_copy(
    fs: &dyn FsWrite,
    scope: &TxScope,
    src: &AbsPath,
    dst: &AbsPath,
    mode: i32,
) -> Result<(), i32> {
    let meta = match probe(fs, src, Follow::Follow)? {
        None => return Err(named("ENOENT")),
        Some(meta) if meta.kind == FileKind::Directory => return Err(named("EISDIR")),
        Some(meta) => meta,
    };
    let destination = probe(fs, dst, Follow::Follow)?;
    if mode & 1 != 0 || destination.is_none() {
        if destination.is_some() {
            return Err(named("EEXIST"));
        }
        if mode & 4 != 0 {
            return fs.clone_file(scope, src, dst).map_err(fs_fail);
        }
        if mode & 2 != 0 && fs.clone_file(scope, src, dst).is_ok() {
            return Ok(());
        }
        fs.copy_file(scope, src, dst).map_err(fs_fail)?;
        return fs
            .set_meta(
                scope,
                dst,
                &MetaChange {
                    mode: Some(meta.mode & 0o7777),
                    ..MetaChange::default()
                },
            )
            .map_err(fs_fail);
    }
    if let Some(existing) = destination
        && existing.kind == FileKind::Directory
    {
        return Err(named("EISDIR"));
    }
    let directory = dst.parent().ok_or_else(|| named("EINVAL"))?;
    let temporary = unique_name(dst);
    let staged = directory
        .join_name(&temporary)
        .map_err(|error| fs_errno(&error))?;
    fs.copy_file(scope, src, &staged).map_err(fs_fail)?;
    let replace = fs
        .set_meta(
            scope,
            &staged,
            &MetaChange {
                mode: Some(meta.mode & 0o7777),
                ..MetaChange::default()
            },
        )
        .and_then(|()| fs.rename(scope, &staged, dst, RenameMode::Replace));
    if let Err(error) = replace {
        fs.remove_file(scope, &staged).ok();
        return Err(fs_errno(&error));
    }
    Ok(())
}

/// Returns a unique name near the path.
fn unique_name(near: &AbsPath) -> String {
    use std::sync::atomic::AtomicU64;
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let base = near
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    format!(
        ".{base}.nurt-{}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    )
}

/// Files that write steps are going to create with permission bits other
/// than the default `0o666`: the path and the bits the call asked for.
fn files_to_create(steps: &[Step]) -> Vec<(PathBuf, u32)> {
    let mut created = Vec::new();
    for step in steps {
        if let Step::WriteFile {
            path,
            flags: open_flags,
            mode,
            ..
        } = step
        {
            let wanted = *mode & 0o7777;
            if open_flags & flags::O_CREAT != 0
                && wanted != 0o666
                && let Ok(absolute) = absolute_path(path)
                && std::fs::symlink_metadata(&absolute).is_err()
            {
                created.push((absolute, wanted));
            }
        }
    }
    created
}

/// Gives the files that a write step has created the permission bits
/// that the call asked for. The creation is already recorded, so undoing it
/// removes the file; the later change of the bits needs no entry.
fn apply_created_modes(created: &[(PathBuf, u32)]) {
    #[cfg(unix)]
    for (path, mode) in created {
        use std::os::unix::fs::PermissionsExt;
        let wanted = effective_mode(*mode);
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(wanted)).ok();
    }
    #[cfg(not(unix))]
    let _ = created;
}

/// A transaction of a file that was opened for writing and is not closed yet.
pub struct PendingWrite {
    tx: Box<dyn MutationTx + 'static>,
    path: AbsPath,
    existed: bool,
}

impl std::fmt::Debug for PendingWrite {
    /// Writes the description of the table.
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("PendingWrite")
            .field("path", &self.path)
            .field("existed", &self.existed)
            .finish()
    }
}

type OpenWrites = Mutex<HashMap<i32, PendingWrite>>;

/// Returns the table of the open writes.
fn open_writes() -> &'static OpenWrites {
    static TABLE: OnceLock<OpenWrites> = OnceLock::new();
    TABLE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Starts the log entry of a file that is about to be opened for
/// writing: the previous content is preserved as for a target written
/// outside the file system layer. Returns `None` when no log is active,
/// when the flags do not change the file, or when the log cannot take the
/// entry; the open then proceeds without a record.
pub fn begin_open_write(path: &Path, open_flags: i32) -> Option<PendingWrite> {
    if !fdio::flags_change_file(open_flags) {
        return None;
    }
    let store = active_store()?;
    let fs = nurt_fs::system_fs();
    let target = write_target(&*fs, &abs(path).ok()?).ok()?;
    let existing = probe(&*fs, &target, Follow::Follow).ok()?;
    if matches!(&existing, Some(meta) if meta.kind == FileKind::Directory) {
        return None;
    }
    let mut tx = store.begin(begin_request("open", false));
    let spec = TargetSpec {
        path: TargetPath::Fs(target.clone()),
        action: TargetAction::ExternalWrite,
        expect: Expect::Unchecked,
        size_hint: existing.as_ref().map(|meta| meta.size),
    };
    match tx.preserve(&[spec]) {
        Ok(_) => Some(PendingWrite {
            tx,
            path: target,
            existed: existing.is_some(),
        }),
        Err(_) => None,
    }
}

/// Gives up the entry of an open that failed; nothing was changed.
pub fn abort_open_write(pending: PendingWrite) {
    pending.tx.rollback(RollbackReason::TargetFailed).ok();
}

/// Keeps the entry of an open file until its descriptor is closed.
pub fn attach_open_write(fd: i32, pending: PendingWrite) {
    lock(open_writes()).insert(fd, pending);
}

/// Finishes the pending write.
fn finish_pending(mut pending: PendingWrite) {
    let kind = if pending.existed {
        ExternalChangeKind::Modified
    } else {
        ExternalChangeKind::Created
    };
    let change = ExternalChange {
        path: pending.path.clone(),
        kind,
        declared: Some(TargetIndex(0)),
    };
    if pending.tx.observe_external(&[change]).is_ok() {
        pending.tx.commit().ok();
    }
}

/// Records the result of the writes to a descriptor and commits its entry;
/// call it after the descriptor was closed. Does nothing for a descriptor
/// without an entry.
pub fn finish_open_write(fd: i32) {
    let pending = lock(open_writes()).remove(&fd);
    if let Some(pending) = pending {
        finish_pending(pending);
    }
}

/// Commits the entries of every file that is still open. The host calls it
/// before the process ends, so that an interrupted entry does not make the
/// recovery of the next start revert the writes.
pub fn finish_all_open_writes() {
    let pending: Vec<PendingWrite> = lock(open_writes())
        .drain()
        .map(|(_, entry)| entry)
        .collect();
    for entry in pending {
        finish_pending(entry);
    }
}

/// Number of descriptors whose entry is still open.
pub fn open_write_count() -> usize {
    lock(open_writes()).len()
}

#[cfg(test)]
mod tests {
    use super::{LogState, parse_log_request};

    /// Checks that the variable accepts the usual spellings of on.
    #[test]
    fn the_variable_accepts_the_usual_spellings_of_on() {
        for value in ["on", "ON", " 1 ", "true", "Yes"] {
            assert!(parse_log_request(value), "{value}");
        }
        for value in ["", "off", "0", "maybe"] {
            assert!(!parse_log_request(value), "{value}");
        }
    }

    /// Checks that states are distinct.
    #[test]
    fn states_are_distinct() {
        assert_ne!(LogState::Off, LogState::Active);
        assert_ne!(LogState::Active, LogState::Unavailable);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
