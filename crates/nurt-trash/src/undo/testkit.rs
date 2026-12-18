// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-trash::undo::testkit
// Responsibility:   Tests of undo.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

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
    AbsPath, ContentHash, DirEntry, ExtendedMeta, FileId, FileKind, FileMeta, Follow, Fs, FsError,
    FsErrorKind, FsResult, Holder, PathKey, ProviderKey, ProviderScheme, ReadHandle, SpaceInfo,
    VolumeId, VolumeInfo,
};
use nurt_contracts::log::{
    AfterState, BeforeState, EntryState, Expect, ExpiryReason, OpId, OpKind, PreserveMode,
    RollbackReport, SessionId, TargetAction, TargetIndex, TargetOutcome, TargetPath, UndoneCause,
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

/// Builds the absolute path for the test from the text.
pub(crate) fn abs(path: &str) -> AbsPath {
    AbsPath::for_test(path)
}

/// Builds the file system target path from the text.
pub(crate) fn fs_path(path: &str) -> TargetPath {
    TargetPath::Fs(abs(path))
}

/// Builds the provider target path for the value with the name.
pub(crate) fn value_path(name: &str) -> TargetPath {
    TargetPath::Provider(ProviderKey {
        scheme: ProviderScheme("env".to_owned()),
        segments: vec![name.to_owned()],
        value: None,
    })
}

/// Returns the content hash of the bytes.
pub(crate) fn hash_of(bytes: &[u8]) -> ContentHash {
    ContentHash(Sha256::digest(bytes).into())
}

/// Builds the volume identifier for the device.
pub(crate) fn volume(dev: u64) -> VolumeId {
    VolumeId {
        dev,
        uuid: None,
        subvolume: 0,
    }
}

/// Builds the bound document of the test program.
pub(crate) fn program() -> BoundDocument {
    BoundDocument::new(
        "test",
        "test",
        BoundProgram {
            statements: Vec::new(),
        },
    )
}

/// Builds the session identifier from the name.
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
    /// Builds the file node with the content.
    pub(crate) fn file(content: &[u8]) -> Self {
        Self::File {
            content: content.to_vec(),
            mode: FILE_MODE,
        }
    }

    /// Returns the kind of the node.
    fn kind(&self) -> FileKind {
        match self {
            Self::File { .. } => FileKind::File,
            Self::Dir { .. } => FileKind::Directory,
        }
    }

    /// Returns the content hash of the node when it is a file.
    fn hash(&self) -> Option<ContentHash> {
        match self {
            Self::File { content, .. } => Some(hash_of(content)),
            Self::Dir { .. } => None,
        }
    }

    /// Returns the size of the node when it is a file.
    fn size(&self) -> Option<u64> {
        match self {
            Self::File { content, .. } => Some(content.len() as u64),
            Self::Dir { .. } => None,
        }
    }

    /// Returns the mode of the node.
    fn mode(&self) -> u32 {
        match self {
            Self::File { mode, .. } | Self::Dir { mode } => *mode,
        }
    }

    /// Sets the mode of the node.
    fn set_mode(&mut self, new: u32) {
        match self {
            Self::File { mode, .. } | Self::Dir { mode } => *mode = new,
        }
    }
}

/// Returns the state before the operation for the path and the node.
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

/// Returns the state after the operation for the path and the node.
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
    /// Creates the test store without fail points.
    pub(crate) fn new() -> Self {
        Self::with_failpoints(Box::new(NoFailpoints))
    }

    /// Creates the test store with the fail points.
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

    /// Returns the guard of the state.
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Returns a copy of the state.
    pub(crate) fn snapshot(&self) -> State {
        self.lock().clone()
    }

    /// Returns a copy of the nodes of the simulated file system.
    pub(crate) fn world(&self) -> BTreeMap<TargetPath, Node> {
        self.lock().world.clone()
    }

    /// Puts the file with the content at the path.
    pub(crate) fn put(&self, path: &str, content: &[u8]) {
        self.lock().world.insert(fs_path(path), Node::file(content));
    }

    /// Puts the node at the path.
    pub(crate) fn put_node(&self, path: TargetPath, node: Node) {
        self.lock().world.insert(path, node);
    }

    /// Puts the directory at the path.
    pub(crate) fn put_dir(&self, path: &str) {
        self.lock()
            .world
            .insert(fs_path(path), Node::Dir { mode: DIR_MODE });
    }

    /// Removes the node at the path.
    pub(crate) fn remove(&self, path: &str) {
        self.lock().world.remove(&fs_path(path));
    }

    /// Returns the node at the path when it exists.
    pub(crate) fn get(&self, path: &str) -> Option<Node> {
        self.lock().world.get(&fs_path(path)).cloned()
    }

    /// Returns a copy of the entry `op`; panics when the log has none.
    pub(crate) fn entry(&self, op: OpId) -> LogEntry {
        self.lock().entries[&op].clone()
    }

    /// Returns the current sequence number.
    pub(crate) fn seq(&self) -> u64 {
        self.lock().seq
    }

    /// Returns the current time of the test clock.
    pub(crate) fn now_time(&self) -> WallTime {
        WallTime::from_unix_nanos(self.lock().now)
    }

    /// Advances the test clock by the duration.
    pub(crate) fn advance(&self, duration: Duration) {
        self.lock().now += i128::try_from(duration.as_nanos()).unwrap();
    }

    /// Moves the clock back, so that later entries carry earlier times.
    pub(crate) fn rewind(&self, duration: Duration) {
        self.lock().now -= i128::try_from(duration.as_nanos()).unwrap();
    }

    /// Sets the state of the entry of the operation.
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

    /// Marks the item of the operation as released.
    pub(crate) fn release_item(&self, op: OpId, index: u32) {
        let mut state = self.lock();
        state.blobs.remove(&(op, index));
        let entry = state.entries.get_mut(&op).unwrap();
        entry.items[usize::try_from(index).unwrap()].released = true;
        entry.state = EntryState::Partial;
    }

    /// Marks the item of the operation as undone by the other operation.
    pub(crate) fn mark_undone(&self, op: OpId, index: u32, by: OpId) {
        let mut state = self.lock();
        let entry = state.entries.get_mut(&op).unwrap();
        entry.items[usize::try_from(index).unwrap()].undone_by = Some(by);
        entry.state = EntryState::Partial;
    }

    /// Replaces the content of the blob of the item.
    pub(crate) fn tamper_blob(&self, op: OpId, index: u32, content: &[u8]) {
        self.lock().blobs.insert((op, index), Node::file(content));
    }

    /// Makes the restore fail at the target with the number.
    pub(crate) fn fail_restore_at(&self, n: usize) {
        self.lock().fail_restore_at = Some(n);
    }

    /// Makes the rollback fail.
    pub(crate) fn fail_rollback(&self) {
        self.lock().fail_rollback = true;
    }

    /// Returns whether the last plan counted as a step.
    pub(crate) fn last_plan_counts_as_step(&self) -> Option<bool> {
        self.lock().last_plan_counts_as_step
    }

    /// Returns the pins of the volume.
    pub(crate) fn pins_of(&self, volume: &VolumeId) -> PinSet {
        self.read_pins(volume).unwrap()
    }

    /// Sets the step limit.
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

    /// Runs the function on the simulated file system.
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

    /// Records the operation built by the builder and returns its identifier.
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
    /// Applies the change to the simulated file system and returns the outcome of the target.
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
    /// Adds the change that writes the content to the path.
    pub(crate) fn write(self, path: &str, content: &[u8]) -> Self {
        self.write_with(path, content, PreserveMode::Exchange)
    }

    /// Adds the change that writes the content to the path with the preserve mode.
    pub(crate) fn write_with(mut self, path: &str, content: &[u8], mode: PreserveMode) -> Self {
        self.changes
            .push(Change::Write(fs_path(path), content.to_vec(), mode));
        self
    }

    /// Adds the change that creates the file with the content.
    pub(crate) fn create(mut self, path: &str, content: &[u8]) -> Self {
        self.changes
            .push(Change::Create(fs_path(path), Node::file(content)));
        self
    }

    /// Adds the change that creates the directory.
    pub(crate) fn create_dir(mut self, path: &str) -> Self {
        self.changes
            .push(Change::Create(fs_path(path), Node::Dir { mode: DIR_MODE }));
        self
    }

    /// Adds the change that deletes the path.
    pub(crate) fn delete(mut self, path: &str) -> Self {
        self.changes.push(Change::Delete(fs_path(path)));
        self
    }

    /// Adds the change that renames the path.
    pub(crate) fn rename(mut self, from: &str, to: &str) -> Self {
        self.changes.push(Change::Rename(abs(from), abs(to)));
        self
    }

    /// Adds the change that sets the mode of the path.
    pub(crate) fn chmod(mut self, path: &str, mode: u32) -> Self {
        self.changes.push(Change::Chmod(fs_path(path), mode));
        self
    }

    /// Adds the change that appends the bytes to the path.
    pub(crate) fn append(mut self, path: &str, bytes: &[u8]) -> Self {
        self.changes
            .push(Change::Append(fs_path(path), bytes.to_vec()));
        self
    }

    /// Adds the change that sets the value with the name.
    pub(crate) fn set_value(mut self, name: &str, bytes: &[u8]) -> Self {
        self.changes
            .push(Change::SetValue(value_path(name), bytes.to_vec()));
        self
    }

    /// Marks the operation as caused only by external changes.
    pub(crate) fn external_only(mut self) -> Self {
        self.external = true;
        self
    }

    /// Sets the volumes that the operation touches.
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

/// Builds the error that reports an unsupported operation on the path.
fn unsupported(op: &str, path: &AbsPath) -> FsError {
    FsError::new(FsErrorKind::Unsupported, op, Some(path.as_path()))
}

impl WorldFs<'_> {
    /// Returns the node at the path for the operation.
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
    /// Returns the metadata of the path.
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

    /// Returns the extended metadata of the path.
    fn extended_metadata(&self, path: &AbsPath, _follow: Follow) -> FsResult<ExtendedMeta> {
        Err(unsupported("extended_metadata", path))
    }

    /// Reports that opening for reading is not supported.
    fn open_read(&self, path: &AbsPath) -> FsResult<Box<dyn ReadHandle>> {
        Err(unsupported("open", path))
    }

    /// Reports that opening a stream for reading is not supported.
    fn open_stream_read(&self, path: &AbsPath, _stream: &str) -> FsResult<Box<dyn ReadHandle>> {
        Err(unsupported("open_stream", path))
    }

    /// Returns the entries of the directory.
    fn read_dir<'a>(
        &'a self,
        path: &AbsPath,
    ) -> FsResult<Box<dyn Iterator<Item = FsResult<DirEntry>> + Send + 'a>> {
        Err(unsupported("read_dir", path))
    }

    /// Reports that reading links is not supported.
    fn read_link(&self, path: &AbsPath) -> FsResult<PathBuf> {
        Err(unsupported("read_link", path))
    }

    /// Returns the path unchanged as its real path.
    fn real_path(&self, path: &AbsPath) -> FsResult<AbsPath> {
        Ok(path.clone())
    }

    /// Returns the content hash of the node at the path.
    fn content_hash(&self, path: &AbsPath) -> FsResult<ContentHash> {
        self.node("hash", path)?
            .hash()
            .ok_or_else(|| FsError::new(FsErrorKind::IsADirectory, "hash", Some(path.as_path())))
    }

    /// Reports that volume information is not supported.
    fn volume(&self, path: &AbsPath) -> FsResult<VolumeInfo> {
        Err(unsupported("volume", path))
    }

    /// Reports that space information is not supported.
    fn space(&self, _volume: &VolumeId) -> FsResult<SpaceInfo> {
        Err(FsError::new(FsErrorKind::Unsupported, "space", None))
    }

    /// Returns the key of the path.
    fn path_key(&self, path: &AbsPath) -> FsResult<PathKey> {
        Ok(PathKey(
            path.as_path().as_os_str().as_encoded_bytes().to_vec(),
        ))
    }

    /// Returns no holders of the path.
    fn holders(&self, _path: &AbsPath) -> FsResult<Vec<Holder>> {
        Ok(Vec::new())
    }

    /// Returns that the directory is writable.
    fn can_write_dir(&self, _dir: &AbsPath) -> FsResult<bool> {
        Ok(true)
    }
}

impl EntrySource for TestLog {
    /// Returns the identifiers of the entries, newest first.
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

    /// Returns the pins of the store.
    fn pins(&self) -> Result<PinSet> {
        let files: Vec<Vec<u8>> = self.lock().pins.values().cloned().collect();
        let mut merged = PinSet::default();
        for file in files {
            merged.merge(&PinSet::parse(&file)?);
        }
        Ok(merged)
    }

    /// Returns the current time of the test clock.
    fn now(&self) -> WallTime {
        self.now_time()
    }
}

impl TargetProbe for TestLog {
    /// Observes the state of the path in the simulated file system.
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

    /// Returns the key that identifies the item at the path.
    fn item_key(&self, path: &TargetPath) -> Result<ItemKey> {
        let state = self.lock();
        conflict::fs_item_key(
            &WorldFs {
                world: &state.world,
            },
            path,
        )
    }

    /// Returns the content hashes of the blobs of the operation for the given targets.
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

    /// Marks the items of the operation as undone by the other operation.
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

    /// Sets the state of the entry and the optional cause of the undo.
    fn set_state(&self, op: OpId, state: EntryState, _cause: Option<UndoneCause>) -> Result<()> {
        self.lock().entries.get_mut(&op).unwrap().state = state;
        Ok(())
    }

    /// Returns the fail points of the store.
    fn failpoints(&self) -> &dyn Failpoints {
        &*self.failpoints
    }

    /// Returns true because the undo counts as an operation.
    fn count_undo_as_op(&self) -> bool {
        true
    }
}

impl PinBackend for TestLog {
    /// Takes no lock: the state of the test log is behind its own mutex.
    fn lock_pins(&self, _volume: &VolumeId) -> Result<crate::pin::PinGuard> {
        Ok(None)
    }

    /// Reads the pins of the volume.
    fn read_pins(&self, volume: &VolumeId) -> Result<PinSet> {
        match self.lock().pins.get(volume) {
            Some(bytes) => PinSet::parse(bytes),
            None => Ok(PinSet::default()),
        }
    }

    /// Writes the pins of the volume.
    fn write_pins(&self, volume: &VolumeId, pins: &PinSet) -> Result<()> {
        let bytes = pins.to_bytes()?;
        self.lock().pins.insert(volume.clone(), bytes);
        Ok(())
    }

    /// Returns the default maximum age of a pin.
    fn pin_max_age(&self) -> Duration {
        crate::pin::DEFAULT_PIN_MAX_AGE
    }

    /// Expires the entries that exceed the limits.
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
                return Err(Error::new(ErrorCode::TrashCorrupt, "blob missing"));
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

/// Builds the error that reports that the target changed during the operation.
fn stale(path: &TargetPath) -> Error {
    Error::new(ErrorCode::Stale, "the target changed during the undo")
        .with_detail("path", serde_json::to_value(path).unwrap())
}

/// Returns whether the node satisfies the expectation.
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
        let restored: Vec<TargetOutcome> = self.done.iter().map(|done| done.3.clone()).collect();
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
    /// Undoes the changes when the transaction is dropped before it finished.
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
    /// Creates the fail point that triggers the action at the point.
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
    /// Returns the action that the fail point triggers at the point.
    fn hit(&self, point: FailPoint, n: Option<u32>) -> nurt_fs::failpoint::FailAction {
        let mut fired = self.fired.lock().unwrap_or_else(PoisonError::into_inner);
        if !*fired && point == self.point && n == self.n {
            *fired = true;
            return self.action;
        }
        nurt_fs::failpoint::FailAction::Continue
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
