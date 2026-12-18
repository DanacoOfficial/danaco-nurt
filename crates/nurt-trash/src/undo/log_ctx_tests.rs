// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-trash::undo::log_ctx_tests
// Responsibility:   Tests of undo.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use nurt_contracts::config::OverwriteStrategy;
use nurt_contracts::error::ErrorCode;
use nurt_contracts::fs::{
    AbsPath, ContentHash, DirEntry, ExtendedMeta, FileKind, FileLock, FileMeta, Follow, Fs,
    FsFeatures, FsResult, FsWrite, Holder, LinkKind, MetaChange, MetaTransferReport, PathKey,
    ProviderKey, ProviderScheme, ProviderValue, ReadHandle, RemoveStats, RenameMode, ScopePurpose,
    SpaceInfo, TxScope, VolumeId, VolumeInfo, WriteHandle,
};
use nurt_contracts::log::{
    BeginRequest, EntryState, Expect, ExpiryReason, ExternalChange, ExternalChangeKind, FileOp,
    HistoryQuery, Mutation, OnConflict, OpId, OpKind, OpState, PinRequest, RedoRequest,
    RollbackReason, TargetAction, TargetPath, TargetSpec, UndoRequest, UndoScope, UndoSelector,
    UndoneCause, apply_ops,
};
use nurt_fs::clock::VirtualClock;
use nurt_fs::failpoint::NoFailpoints;
use nurt_fs::mem::{MemFs, VolumeSpec};

use super::testkit::program;
use super::{apply_source_updates, redo, rollback_committed, undo};
use crate::history::{details, history};
use crate::layout::{StateLayout, TrashLayout};
use crate::manifest;
use crate::pin::{PinSet, pin};
use crate::retention::ctx::CtxStore;
use crate::retention::tomb::{self, Tombstone};
use crate::store::test_support::{
    MemProvider, TestAdmission, TestLimits, TestLogs, default_retention,
};
use crate::store::{self, LogCtx, Settings, TrashLocation};

/// Mount point of the single test volume.
const MOUNT: &str = "/a";
/// Trash directory of the test volume.
const LOG: &str = "/a/nurt.trash";

/// Builds the absolute path for the test from the text.
fn abs(text: &str) -> AbsPath {
    AbsPath::for_test(text)
}

/// Builds the file system target path from the text.
fn fs_path(text: &str) -> TargetPath {
    TargetPath::Fs(abs(text))
}

/// One volume `/a` with its log and the account state in `/a/state`.
struct World {
    fs: Arc<MemFs>,
    ctx: LogCtx,
    registry: Arc<MemProvider>,
}

impl World {
    /// Creates the world: a memory file system with one volume that has the features of a modern POSIX volume, an empty trash directory, and a registry provider.
    fn new() -> Self {
        let features = FsFeatures {
            exchange: true,
            rename_noreplace: true,
            replace_with_backup: false,
            hardlink: true,
            reflink: false,
            xattr: true,
            acl: false,
            alternate_streams: false,
            durable_metadata: true,
            case_sensitive: true,
            decomposes_names: false,
        };
        let fs = Arc::new(
            MemFs::builder()
                .volume(VolumeSpec::posix(abs(MOUNT)).with_features(features))
                .build()
                .unwrap(),
        );
        let log = TrashLayout::new(abs(LOG));
        for dir in log.structure().unwrap() {
            fs.seed_dir(&dir).unwrap();
        }
        fs.seed_dir(&abs("/a/state")).unwrap();
        let dev = fs.volume(&abs(MOUNT)).unwrap().id.dev;
        let locations = HashMap::from([(dev, TrashLocation::Active(abs(LOG)))]);
        let registry = Arc::new(MemProvider::new("registry"));
        let ctx = LogCtx {
            fs: fs.clone(),
            providers: vec![registry.clone()],
            admission: Arc::new(TestAdmission::default()),
            limits: Arc::new(TestLimits(Mutex::new(default_retention()))),
            clock: Arc::new(VirtualClock::new(VirtualClock::DEFAULT_START)),
            logs: Arc::new(TestLogs(Mutex::new(locations))),
            state: StateLayout::new(abs("/a/state")),
            failpoints: Arc::new(NoFailpoints),
            settings: Settings {
                overwrite: OverwriteStrategy::Exchange,
                lock_timeout: Duration::from_millis(50),
                reference_schemes: Vec::new(),
                review_interval: std::time::Duration::ZERO,
                review_in_background: false,
            },
            space: None,
            startup: OnceLock::new(),
            rescue: crate::rescue::Rescue::default(),
        };
        Self { fs, ctx, registry }
    }

    /// Returns the content of the file when it exists.
    fn read(&self, path: &str) -> Option<Vec<u8>> {
        manifest::read_bytes(&*self.fs, &abs(path)).ok()
    }

    /// Overwrites a file outside the log, as another program would.
    fn overwrite(&self, path: &str, content: &[u8]) {
        let scope = store::scope(OpId(0), ScopePurpose::Operation);
        manifest::write_atomic(&*self.fs, &scope, &abs(MOUNT), &abs(path), content).unwrap();
    }

    /// Runs one recorded operation.
    fn run(&self, ops: Vec<FileOp>) -> OpId {
        let mut tx = crate::tx::begin(&self.ctx, begin("write"));
        apply_ops(tx.as_mut(), ops).unwrap();
        tx.commit().unwrap().op.unwrap()
    }

    /// Runs one recorded operation that declares each target directly
    /// before its change, as a control construct does.
    fn run_declaring_each(&self, ops: Vec<FileOp>) -> OpId {
        let mut tx = crate::tx::begin(&self.ctx, begin("write"));
        tx.allow_incremental();
        for op in ops {
            let preserved = tx.preserve(std::slice::from_ref(&op.target)).unwrap();
            tx.apply(preserved[0].index, op.mutation).unwrap();
        }
        tx.commit().unwrap().op.unwrap()
    }

    /// Reads the state record of the entry `op` from the world file system.
    fn state(&self, op: OpId) -> manifest::StateRecord {
        let entry = TrashLayout::new(abs(LOG)).entry(op).unwrap();
        manifest::read_state(&*self.fs, &entry.state().unwrap()).unwrap()
    }

    /// Reads the manifest of the entry `op` from the world file system.
    fn manifest(&self, op: OpId) -> manifest::Manifest {
        let entry = TrashLayout::new(abs(LOG)).entry(op).unwrap();
        manifest::read_manifest(&*self.fs, &entry.manifest().unwrap()).unwrap()
    }

    /// Returns the mode of the file.
    fn mode(&self, path: &str) -> u32 {
        self.fs.metadata(&abs(path), Follow::NoFollow).unwrap().mode
    }

    /// The same world with the log store reading through a
    /// [`ReadCounter`].
    fn with_read_counter() -> (Self, Arc<ReadCounter>) {
        let mut world = Self::new();
        let counter = Arc::new(ReadCounter {
            inner: world.fs.clone(),
            reads: Mutex::default(),
        });
        world.ctx.fs = counter.clone();
        (world, counter)
    }
}

/// File system that forwards every call to a [`MemFs`] and counts the
/// files opened for reading, per path.
struct ReadCounter {
    inner: Arc<MemFs>,
    reads: Mutex<HashMap<AbsPath, usize>>,
}

impl ReadCounter {
    /// Returns how many times the path was read.
    fn reads_of(&self, path: &AbsPath) -> usize {
        self.reads
            .lock()
            .unwrap()
            .get(path)
            .copied()
            .unwrap_or_default()
    }

    /// Clears the record of the reads.
    fn reset(&self) {
        self.reads.lock().unwrap().clear();
    }
}

impl Fs for ReadCounter {
    /// Returns the metadata of the path from the inner file system.
    fn metadata(&self, path: &AbsPath, follow: Follow) -> FsResult<FileMeta> {
        self.inner.metadata(path, follow)
    }

    /// Returns the extended metadata of the path from the inner file system.
    fn extended_metadata(&self, path: &AbsPath, follow: Follow) -> FsResult<ExtendedMeta> {
        self.inner.extended_metadata(path, follow)
    }

    /// Opens the file for reading and records the read.
    fn open_read(&self, path: &AbsPath) -> FsResult<Box<dyn ReadHandle>> {
        *self.reads.lock().unwrap().entry(path.clone()).or_default() += 1;
        self.inner.open_read(path)
    }

    /// Opens the stream of the file for reading in the inner file system.
    fn open_stream_read(&self, path: &AbsPath, stream: &str) -> FsResult<Box<dyn ReadHandle>> {
        self.inner.open_stream_read(path, stream)
    }

    /// Returns the entries of the directory from the inner file system.
    fn read_dir<'a>(
        &'a self,
        path: &AbsPath,
    ) -> FsResult<Box<dyn Iterator<Item = FsResult<DirEntry>> + Send + 'a>> {
        self.inner.read_dir(path)
    }

    /// Returns the target of the link from the inner file system.
    fn read_link(&self, path: &AbsPath) -> FsResult<PathBuf> {
        self.inner.read_link(path)
    }

    /// Returns the real path from the inner file system.
    fn real_path(&self, path: &AbsPath) -> FsResult<AbsPath> {
        self.inner.real_path(path)
    }

    /// Returns the content hash of the file from the inner file system.
    fn content_hash(&self, path: &AbsPath) -> FsResult<ContentHash> {
        self.inner.content_hash(path)
    }

    /// Returns the information about the volume from the inner file system.
    fn volume(&self, path: &AbsPath) -> FsResult<VolumeInfo> {
        self.inner.volume(path)
    }

    /// Returns the space of the volume from the inner file system.
    fn space(&self, volume: &VolumeId) -> FsResult<SpaceInfo> {
        self.inner.space(volume)
    }

    /// Returns the key of the path from the inner file system.
    fn path_key(&self, path: &AbsPath) -> FsResult<PathKey> {
        self.inner.path_key(path)
    }

    /// Returns the holders of the path from the inner file system.
    fn holders(&self, path: &AbsPath) -> FsResult<Vec<Holder>> {
        self.inner.holders(path)
    }

    /// Returns whether the directory is writable in the inner file system.
    fn can_write_dir(&self, dir: &AbsPath) -> FsResult<bool> {
        self.inner.can_write_dir(dir)
    }
}

impl FsWrite for ReadCounter {
    /// Creates a temporary file in the directory of the inner file system.
    fn create_temp_in(
        &self,
        scope: &TxScope,
        dir: &AbsPath,
        name_hint: &str,
    ) -> FsResult<Box<dyn WriteHandle>> {
        self.inner.create_temp_in(scope, dir, name_hint)
    }

    /// Creates a new file in the inner file system.
    fn create_new(&self, scope: &TxScope, path: &AbsPath) -> FsResult<Box<dyn WriteHandle>> {
        self.inner.create_new(scope, path)
    }

    /// Opens the file for writing in place in the inner file system.
    fn open_in_place(&self, scope: &TxScope, path: &AbsPath) -> FsResult<Box<dyn WriteHandle>> {
        self.inner.open_in_place(scope, path)
    }

    /// Opens the stream of the file for writing in the inner file system.
    fn open_stream_write(
        &self,
        scope: &TxScope,
        path: &AbsPath,
        stream: &str,
    ) -> FsResult<Box<dyn WriteHandle>> {
        self.inner.open_stream_write(scope, path, stream)
    }

    /// Renames the path in the inner file system.
    fn rename(
        &self,
        scope: &TxScope,
        from: &AbsPath,
        to: &AbsPath,
        mode: RenameMode,
    ) -> FsResult<()> {
        self.inner.rename(scope, from, to, mode)
    }

    /// Exchanges the two paths in the inner file system.
    fn exchange(&self, scope: &TxScope, a: &AbsPath, b: &AbsPath) -> FsResult<()> {
        self.inner.exchange(scope, a, b)
    }

    /// Replaces the target with the new file and keeps a backup in the inner file system.
    fn replace_with_backup(
        &self,
        scope: &TxScope,
        target: &AbsPath,
        replacement: &AbsPath,
        backup: &AbsPath,
    ) -> FsResult<()> {
        self.inner
            .replace_with_backup(scope, target, replacement, backup)
    }

    /// Creates a hard link in the inner file system.
    fn hard_link(&self, scope: &TxScope, existing: &AbsPath, new: &AbsPath) -> FsResult<()> {
        self.inner.hard_link(scope, existing, new)
    }

    /// Clones the file in the inner file system.
    fn clone_file(&self, scope: &TxScope, src: &AbsPath, dst: &AbsPath) -> FsResult<()> {
        self.inner.clone_file(scope, src, dst)
    }

    /// Copies the file in the inner file system and returns the number of copied bytes.
    fn copy_file(&self, scope: &TxScope, src: &AbsPath, dst: &AbsPath) -> FsResult<u64> {
        self.inner.copy_file(scope, src, dst)
    }

    /// Removes the file in the inner file system.
    fn remove_file(&self, scope: &TxScope, path: &AbsPath) -> FsResult<()> {
        self.inner.remove_file(scope, path)
    }

    /// Removes the directory in the inner file system.
    fn remove_dir(&self, scope: &TxScope, path: &AbsPath) -> FsResult<()> {
        self.inner.remove_dir(scope, path)
    }

    /// Removes the tree in the inner file system.
    fn remove_tree(
        &self,
        scope: &TxScope,
        path: &AbsPath,
        parallelism: usize,
    ) -> FsResult<RemoveStats> {
        self.inner.remove_tree(scope, path, parallelism)
    }

    /// Creates the directory with the mode in the inner file system.
    fn create_dir(&self, scope: &TxScope, path: &AbsPath, mode: u32) -> FsResult<()> {
        self.inner.create_dir(scope, path, mode)
    }

    /// Creates the link to the target in the inner file system.
    fn create_link(
        &self,
        scope: &TxScope,
        target: &Path,
        link: &AbsPath,
        kind: LinkKind,
    ) -> FsResult<()> {
        self.inner.create_link(scope, target, link, kind)
    }

    /// Changes the metadata of the path in the inner file system.
    fn set_meta(&self, scope: &TxScope, path: &AbsPath, change: &MetaChange) -> FsResult<()> {
        self.inner.set_meta(scope, path, change)
    }

    /// Restores the metadata of the path in the inner file system.
    fn restore_meta(
        &self,
        scope: &TxScope,
        path: &AbsPath,
        meta: &ExtendedMeta,
    ) -> FsResult<MetaTransferReport> {
        self.inner.restore_meta(scope, path, meta)
    }

    /// Truncates the file to the length in the inner file system.
    fn truncate(&self, scope: &TxScope, path: &AbsPath, length: u64) -> FsResult<()> {
        self.inner.truncate(scope, path, length)
    }

    /// Synchronizes the directory in the inner file system.
    fn sync_dir(&self, scope: &TxScope, dir: &AbsPath) -> FsResult<()> {
        self.inner.sync_dir(scope, dir)
    }

    /// Locks the path exclusively in the inner file system.
    fn lock_exclusive(&self, path: &AbsPath, timeout: Duration) -> FsResult<Box<dyn FileLock>> {
        self.inner.lock_exclusive(path, timeout)
    }

    /// Marks the path as hidden in the inner file system.
    fn mark_hidden(&self, scope: &TxScope, path: &AbsPath) -> FsResult<()> {
        self.inner.mark_hidden(scope, path)
    }
}

/// Numbers of files removed by the two bulk operations whose undo is
/// compared.
const SMALL_BULK: usize = 4;
const LARGE_BULK: usize = 64;
/// Upper bound of the reads of the source manifest by one undo.
const MAX_MANIFEST_READS: usize = 8;

/// Removes `count` files in one operation, undoes it and returns how many
/// times the undo opened the manifest of the removed entry.
fn manifest_reads_of_bulk_undo(count: usize) -> usize {
    let (world, counter) = World::with_read_counter();
    let paths: Vec<AbsPath> = (0..count).map(|n| abs(&format!("/a/f{n}"))).collect();
    for path in &paths {
        world.fs.seed_file(path, b"kept").unwrap();
    }
    let op = world.run(paths.iter().cloned().map(FileOp::remove).collect());
    let source = TrashLayout::new(abs(LOG))
        .entry(op)
        .unwrap()
        .manifest()
        .unwrap();
    counter.reset();
    let outcome = undo(&world.ctx, &select(UndoSelector::Op(op))).unwrap();
    assert_eq!(outcome.restored.len(), count);
    for path in &paths {
        assert_eq!(manifest::read_bytes(&*world.fs, path).unwrap(), b"kept");
    }
    counter.reads_of(&source)
}

/// Covers the case: bulk undo reads the source manifest a constant number of times.
#[test]
fn bulk_undo_reads_the_source_manifest_a_constant_number_of_times() {
    let small = manifest_reads_of_bulk_undo(SMALL_BULK);
    let large = manifest_reads_of_bulk_undo(LARGE_BULK);
    assert_eq!(small, large);
    assert!(
        (1..=MAX_MANIFEST_READS).contains(&large),
        "{large} reads of the source manifest"
    );
}

/// Creates `link` as a hard link of `existing` in one operation.
fn link_operation(world: &World, existing: &str, link: &str) -> OpId {
    let mut tx = crate::tx::begin(&world.ctx, begin("link"));
    let spec = TargetSpec {
        path: fs_path(link),
        action: TargetAction::Link,
        expect: Expect::Absent,
        size_hint: None,
    };
    let preserved = tx.preserve(&[spec]).unwrap();
    tx.apply(
        preserved[0].index,
        Mutation::CreateHardLink {
            existing: abs(existing),
        },
    )
    .unwrap();
    tx.commit().unwrap().op.unwrap()
}

/// Returns the metadata of the path in the world.
fn meta(world: &World, path: &str) -> nurt_contracts::fs::FileMeta {
    world.fs.metadata(&abs(path), Follow::NoFollow).unwrap()
}

/// Covers the case: undo of a rename over a file restores both names and redo repeats it.
#[test]
fn undo_of_a_rename_over_a_file_restores_both_names_and_redo_repeats_it() {
    let world = World::new();
    world.fs.seed_file(&abs("/a/src"), b"source").unwrap();
    world.fs.seed_file(&abs("/a/dst"), b"displaced").unwrap();
    let source_meta = meta(&world, "/a/src");
    let op = world.run(vec![FileOp::rename(abs("/a/src"), abs("/a/dst"), true)]);
    assert_eq!(world.read("/a/src"), None);
    assert_eq!(world.read("/a/dst").as_deref(), Some(&b"source"[..]));
    let undone = undo(&world.ctx, &select(UndoSelector::Op(op))).unwrap();
    assert_eq!(world.read("/a/src").as_deref(), Some(&b"source"[..]));
    assert_eq!(world.read("/a/dst").as_deref(), Some(&b"displaced"[..]));
    assert_eq!(meta(&world, "/a/src").mode, source_meta.mode);
    assert_eq!(meta(&world, "/a/src").links, 1);
    assert_eq!(world.state(op).state, EntryState::Undone);
    redo(&world.ctx, &redo_latest()).unwrap();
    assert_eq!(world.read("/a/src"), None);
    assert_eq!(world.read("/a/dst").as_deref(), Some(&b"source"[..]));
    assert_eq!(world.state(undone.entry).state, EntryState::Undone);
    undo(&world.ctx, &select(UndoSelector::Last)).unwrap();
    assert_eq!(world.read("/a/src").as_deref(), Some(&b"source"[..]));
    assert_eq!(world.read("/a/dst").as_deref(), Some(&b"displaced"[..]));
}

/// Covers the case: undo of an entry that changes one file twice restores the oldest content once.
#[test]
fn undo_of_an_entry_that_changes_one_file_twice_restores_the_oldest_content_once() {
    let world = World::new();
    world.fs.seed_file(&abs("/a/f"), b"old").unwrap();
    let op = world.run(vec![
        FileOp::write(abs("/a/f"), b"one".to_vec()),
        FileOp::write(abs("/a/f"), b"two".to_vec()),
    ]);
    assert_eq!(world.read("/a/f").as_deref(), Some(&b"two"[..]));
    undo(&world.ctx, &select(UndoSelector::Op(op))).unwrap();
    assert_eq!(world.read("/a/f").as_deref(), Some(&b"old"[..]));
    assert_eq!(world.state(op).state, EntryState::Undone);
    redo(&world.ctx, &redo_latest()).unwrap();
    assert_eq!(world.read("/a/f").as_deref(), Some(&b"two"[..]));
    undo(&world.ctx, &select(UndoSelector::Last)).unwrap();
    assert_eq!(world.read("/a/f").as_deref(), Some(&b"old"[..]));
}

/// Covers the case: undo of an entry that writes and then removes a file restores the oldest content.
#[test]
fn undo_of_an_entry_that_writes_and_then_removes_a_file_restores_the_oldest_content() {
    let world = World::new();
    world.fs.seed_file(&abs("/a/f"), b"old").unwrap();
    let op = world.run(vec![
        FileOp::write(abs("/a/f"), b"new".to_vec()),
        FileOp::remove(abs("/a/f")),
    ]);
    assert_eq!(world.read("/a/f"), None);
    undo(&world.ctx, &select(UndoSelector::Op(op))).unwrap();
    assert_eq!(world.read("/a/f").as_deref(), Some(&b"old"[..]));
    assert_eq!(world.state(op).state, EntryState::Undone);
}

/// Checks that undo of a created directory is refused while another program keeps an entry in it.
#[test]
fn undo_of_a_created_directory_is_refused_while_another_program_keeps_an_entry_in_it() {
    let world = World::new();
    let op = world.run(vec![FileOp::create_dir(abs("/a/newdir"), 0o755)]);
    world
        .fs
        .seed_file(&abs("/a/newdir/inner"), b"later")
        .unwrap();
    let error = undo(&world.ctx, &select(UndoSelector::Op(op))).unwrap_err();
    assert_eq!(error.code, ErrorCode::LogConflict);
    assert_eq!(
        world.read("/a/newdir/inner").as_deref(),
        Some(&b"later"[..])
    );
    assert_eq!(world.state(op).state, EntryState::Committed);
    let forced = UndoRequest {
        on_conflict: OnConflict::Force,
        ..select(UndoSelector::Op(op))
    };
    undo(&world.ctx, &forced).unwrap();
    assert_eq!(world.read("/a/newdir/inner"), None);
    redo(&world.ctx, &redo_latest()).unwrap();
    assert_eq!(
        world.read("/a/newdir/inner").as_deref(),
        Some(&b"later"[..])
    );
}

/// Checks that a forced undo of a removed tree keeps the entry that another program put at its address.
#[test]
fn forced_undo_of_a_removed_tree_keeps_what_another_program_put_in_its_place() {
    let world = World::new();
    world.fs.seed_file(&abs("/a/tree/a.txt"), b"alpha").unwrap();
    world
        .fs
        .seed_file(&abs("/a/tree/sub/b.txt"), b"beta")
        .unwrap();
    let op = world.run(vec![FileOp::remove(abs("/a/tree"))]);
    world.fs.seed_file(&abs("/a/tree/a.txt"), b"later").unwrap();
    let error = undo(&world.ctx, &select(UndoSelector::Op(op))).unwrap_err();
    assert_eq!(error.code, ErrorCode::LogConflict);
    let forced = UndoRequest {
        on_conflict: OnConflict::Force,
        ..select(UndoSelector::Op(op))
    };
    undo(&world.ctx, &forced).unwrap();
    assert_eq!(world.read("/a/tree/a.txt").as_deref(), Some(&b"alpha"[..]));
    assert_eq!(
        world.read("/a/tree/sub/b.txt").as_deref(),
        Some(&b"beta"[..])
    );
    redo(&world.ctx, &redo_latest()).unwrap();
    assert_eq!(world.read("/a/tree/a.txt").as_deref(), Some(&b"later"[..]));
    assert_eq!(world.read("/a/tree/sub/b.txt"), None);
}

/// Checks that a forced undo of a rename keeps the file that another program created under the old name.
#[test]
fn forced_undo_of_a_rename_keeps_the_file_created_under_the_old_name() {
    let world = World::new();
    world.fs.seed_file(&abs("/a/f"), b"mine").unwrap();
    let op = world.run(vec![FileOp::rename(abs("/a/f"), abs("/a/g"), false)]);
    world.fs.seed_file(&abs("/a/f"), b"later").unwrap();
    let error = undo(&world.ctx, &select(UndoSelector::Op(op))).unwrap_err();
    assert_eq!(error.code, ErrorCode::LogConflict);
    let forced = UndoRequest {
        on_conflict: OnConflict::Force,
        ..select(UndoSelector::Op(op))
    };
    undo(&world.ctx, &forced).unwrap();
    assert_eq!(world.read("/a/f").as_deref(), Some(&b"mine"[..]));
    assert_eq!(world.read("/a/g"), None);
    redo(&world.ctx, &redo_latest()).unwrap();
    assert_eq!(world.read("/a/f").as_deref(), Some(&b"later"[..]));
    assert_eq!(world.read("/a/g").as_deref(), Some(&b"mine"[..]));
}

/// Covers the case: undo of a created directory removes it when it holds only what the operation created.
#[test]
fn undo_of_a_created_directory_removes_it_when_it_holds_only_what_the_operation_created() {
    let world = World::new();
    let op = world.run(vec![
        FileOp::create_dir(abs("/a/newdir"), 0o755),
        FileOp::create(abs("/a/newdir/inner"), b"mine".to_vec()),
    ]);
    undo(&world.ctx, &select(UndoSelector::Op(op))).unwrap();
    assert_eq!(world.read("/a/newdir/inner"), None);
    assert_eq!(world.state(op).state, EntryState::Undone);
}

/// Records a run of a program that created the directory `dir` and wrote
/// `file` into it; the log records only the directory, as after a scan.
fn run_creating_directory(world: &World, dir: &str, file: &str) -> OpId {
    let mut tx = crate::tx::begin(&world.ctx, begin("run"));
    world.fs.seed_dir(&abs(dir)).unwrap();
    world
        .fs
        .seed_file(&abs(file), b"made by a program")
        .unwrap();
    tx.observe_external(&[ExternalChange {
        path: abs(dir),
        kind: ExternalChangeKind::Created,
        declared: None,
    }])
    .unwrap();
    tx.commit().unwrap().op.unwrap()
}

/// Checks that undo of a directory that a program created removes it together with what the program wrote into it.
#[test]
fn undo_of_a_directory_a_program_created_removes_what_the_program_wrote_into_it() {
    let world = World::new();
    let op = run_creating_directory(&world, "/a/modules", "/a/modules/index.js");
    undo(&world.ctx, &select(UndoSelector::Op(op))).unwrap();
    assert_eq!(world.read("/a/modules/index.js"), None);
    assert!(
        world
            .fs
            .metadata(&abs("/a/modules"), Follow::NoFollow)
            .is_err()
    );
    assert_eq!(world.state(op).state, EntryState::Undone);
    redo(&world.ctx, &redo_latest()).unwrap();
    assert_eq!(
        world.read("/a/modules/index.js").as_deref(),
        Some(&b"made by a program"[..])
    );
}

/// Checks that undo of a directory that a program created is refused while a later entry keeps its change inside it.
#[test]
fn undo_of_a_directory_a_program_created_is_refused_while_a_later_entry_changed_it() {
    let world = World::new();
    let op = run_creating_directory(&world, "/a/modules", "/a/modules/index.js");
    world.run(vec![FileOp::create(
        abs("/a/modules/later"),
        b"later".to_vec(),
    )]);
    let error = undo(&world.ctx, &select(UndoSelector::Op(op))).unwrap_err();
    assert_eq!(error.code, ErrorCode::LogConflict);
    assert_eq!(
        world.read("/a/modules/later").as_deref(),
        Some(&b"later"[..])
    );
    assert_eq!(world.state(op).state, EntryState::Committed);
}

/// Covers the case: undo of an entry that appends twice truncates to the oldest length.
#[test]
fn undo_of_an_entry_that_appends_twice_truncates_to_the_oldest_length() {
    let world = World::new();
    world.fs.seed_file(&abs("/a/f"), b"old\n").unwrap();
    let op = world.run(vec![
        FileOp::append(abs("/a/f"), b"one\n".to_vec()),
        FileOp::append(abs("/a/f"), b"two\n".to_vec()),
    ]);
    assert_eq!(world.read("/a/f").as_deref(), Some(&b"old\none\ntwo\n"[..]));
    undo(&world.ctx, &select(UndoSelector::Op(op))).unwrap();
    assert_eq!(world.read("/a/f").as_deref(), Some(&b"old\n"[..]));
    assert_eq!(world.state(op).state, EntryState::Undone);
}

/// Covers the case: undo of several entries that change one file restores the oldest content.
#[test]
fn undo_of_several_entries_that_change_one_file_restores_the_oldest_content() {
    let world = World::new();
    world.fs.seed_file(&abs("/a/f"), b"old").unwrap();
    let first = world.run(vec![FileOp::write(abs("/a/f"), b"one".to_vec())]);
    world.run(vec![FileOp::write(abs("/a/f"), b"two".to_vec())]);
    undo(
        &world.ctx,
        &select(UndoSelector::To {
            after: OpId(first.0 - 1),
            all_sessions: false,
        }),
    )
    .unwrap();
    assert_eq!(world.read("/a/f").as_deref(), Some(&b"old"[..]));
    assert_eq!(world.state(first).state, EntryState::Undone);
}

/// Covers the case: undo of entries that create a file and later remove it
/// leaves the file absent, as it was before them, restores the other files
/// and marks every entry undone; redo repeats them and undoes the undo.
#[test]
fn undo_of_entries_that_create_and_then_remove_a_file_leaves_it_absent() {
    let world = World::new();
    world.fs.seed_file(&abs("/a/f"), b"old").unwrap();
    let first = world.run(vec![FileOp::write(abs("/a/f"), b"new".to_vec())]);
    let created = world.run(vec![FileOp::create(abs("/a/tmp"), b"scratch".to_vec())]);
    let removed = world.run(vec![FileOp::remove(abs("/a/tmp"))]);
    let undone = undo(
        &world.ctx,
        &select(UndoSelector::To {
            after: OpId(first.0 - 1),
            all_sessions: false,
        }),
    )
    .unwrap();
    assert_eq!(world.read("/a/f").as_deref(), Some(&b"old"[..]));
    assert_eq!(world.read("/a/tmp"), None);
    for op in [first, created, removed] {
        assert_eq!(world.state(op).state, EntryState::Undone, "entry {}", op.0);
    }
    redo(&world.ctx, &redo_latest()).unwrap();
    assert_eq!(world.read("/a/f").as_deref(), Some(&b"new"[..]));
    assert_eq!(world.read("/a/tmp"), None);
    assert_eq!(world.state(undone.entry).state, EntryState::Undone);
}

/// Covers the case: undo of one entry that creates a scratch file, changes
/// another file and removes the scratch file again restores the other file
/// and leaves the scratch file absent.
#[test]
fn undo_of_an_entry_that_creates_and_then_removes_a_file_leaves_it_absent() {
    let world = World::new();
    world.fs.seed_file(&abs("/a/f"), b"old").unwrap();
    let op = world.run_declaring_each(vec![
        FileOp::create(abs("/a/tmp"), b"scratch".to_vec()),
        FileOp::write(abs("/a/f"), b"new".to_vec()),
        FileOp::remove(abs("/a/tmp")),
    ]);
    undo(&world.ctx, &select(UndoSelector::Op(op))).unwrap();
    assert_eq!(world.read("/a/f").as_deref(), Some(&b"old"[..]));
    assert_eq!(world.read("/a/tmp"), None);
    assert_eq!(world.state(op).state, EntryState::Undone);
}

/// Covers the case: undo of a file that was created and then removed again
/// brings nothing back; the entries become undone and the file stays absent.
#[test]
fn undo_of_a_creation_and_a_removal_of_one_file_leaves_it_absent() {
    let world = World::new();
    let created = world.run(vec![FileOp::create(abs("/a/tmp"), b"scratch".to_vec())]);
    let removed = world.run(vec![FileOp::remove(abs("/a/tmp"))]);
    undo(
        &world.ctx,
        &select(UndoSelector::File {
            path: abs("/a/tmp"),
            since: None,
        }),
    )
    .unwrap();
    assert_eq!(world.read("/a/tmp"), None);
    for op in [created, removed] {
        assert_eq!(world.state(op).state, EntryState::Undone, "entry {}", op.0);
    }
}

/// Covers the case: undo of entries that create a file and later move it,
/// over an existing file or to a new name, removes the moved file and brings
/// back the file it replaced; redo repeats both moves.
#[test]
fn undo_of_entries_that_create_and_then_move_a_file_leaves_it_absent() {
    let world = World::new();
    world.fs.seed_file(&abs("/a/f"), b"old").unwrap();
    let first = world.run(vec![FileOp::create(abs("/a/tmp"), b"draft".to_vec())]);
    world.run(vec![FileOp::rename(abs("/a/tmp"), abs("/a/f"), true)]);
    world.run(vec![FileOp::create(abs("/a/tmp"), b"other".to_vec())]);
    world.run(vec![FileOp::rename(abs("/a/tmp"), abs("/a/g"), false)]);
    undo(
        &world.ctx,
        &select(UndoSelector::To {
            after: OpId(first.0 - 1),
            all_sessions: false,
        }),
    )
    .unwrap();
    assert_eq!(world.read("/a/f").as_deref(), Some(&b"old"[..]));
    assert_eq!(world.read("/a/g"), None);
    assert_eq!(world.read("/a/tmp"), None);
    redo(&world.ctx, &redo_latest()).unwrap();
    assert_eq!(world.read("/a/f").as_deref(), Some(&b"draft"[..]));
    assert_eq!(world.read("/a/g").as_deref(), Some(&b"other"[..]));
    assert_eq!(world.read("/a/tmp"), None);
}

/// Covers the case: undo of entries that remove a directory and then create
/// an empty directory of the same name removes the new directory and brings
/// back the removed tree; redo repeats both.
#[test]
fn undo_of_entries_that_remove_a_directory_and_create_it_again_restores_the_tree() {
    let world = World::new();
    world.fs.seed_file(&abs("/a/d/x"), b"x").unwrap();
    world.fs.seed_file(&abs("/a/d/sub/y"), b"y").unwrap();
    let removed = world.run(vec![FileOp::remove(abs("/a/d"))]);
    let created = world.run(vec![FileOp::create_dir(abs("/a/d"), 0o755)]);
    undo(
        &world.ctx,
        &select(UndoSelector::To {
            after: OpId(removed.0 - 1),
            all_sessions: false,
        }),
    )
    .unwrap();
    assert_eq!(world.read("/a/d/x").as_deref(), Some(&b"x"[..]));
    assert_eq!(world.read("/a/d/sub/y").as_deref(), Some(&b"y"[..]));
    for op in [removed, created] {
        assert_eq!(world.state(op).state, EntryState::Undone, "entry {}", op.0);
    }
    redo(&world.ctx, &redo_latest()).unwrap();
    assert_eq!(world.read("/a/d/x"), None);
    assert!(world.fs.metadata(&abs("/a/d"), Follow::NoFollow).is_ok());
}

/// Covers the case: undo of entries that remove a file, create it again and
/// remove it again restores the content from before the first removal: the
/// restores of one address run from the newest change to the oldest.
#[test]
fn undo_of_entries_that_remove_create_and_remove_a_file_restores_the_oldest_content() {
    let world = World::new();
    world.fs.seed_file(&abs("/a/f"), b"first").unwrap();
    let first = world.run(vec![FileOp::remove(abs("/a/f"))]);
    world.run(vec![FileOp::create(abs("/a/f"), b"second".to_vec())]);
    world.run(vec![FileOp::remove(abs("/a/f"))]);
    undo(
        &world.ctx,
        &select(UndoSelector::To {
            after: OpId(first.0 - 1),
            all_sessions: false,
        }),
    )
    .unwrap();
    assert_eq!(world.read("/a/f").as_deref(), Some(&b"first"[..]));
}

/// Covers the case: undo of entries that remove a file and create a link of
/// the same name restores the file in place of the link and leaves the file
/// the link pointed to unchanged.
#[test]
fn undo_of_entries_that_replace_a_file_by_a_link_does_not_write_through_the_link() {
    let world = World::new();
    world.fs.seed_file(&abs("/a/f"), b"file").unwrap();
    world.fs.seed_file(&abs("/a/other"), b"other").unwrap();
    let removed = world.run(vec![FileOp::remove(abs("/a/f"))]);
    world.run(vec![FileOp::create_link(
        abs("/a/f"),
        PathBuf::from("/a/other"),
        LinkKind::SymlinkFile,
    )]);
    undo(
        &world.ctx,
        &select(UndoSelector::To {
            after: OpId(removed.0 - 1),
            all_sessions: false,
        }),
    )
    .unwrap();
    assert_eq!(world.read("/a/other").as_deref(), Some(&b"other"[..]));
    assert_eq!(world.read("/a/f").as_deref(), Some(&b"file"[..]));
    let meta = world.fs.metadata(&abs("/a/f"), Follow::NoFollow).unwrap();
    assert_eq!(meta.kind, FileKind::File);
}

/// Checks that undo of a rename over a file reports a changed destination and force restores both.
#[test]
fn undo_of_a_rename_over_a_file_reports_a_changed_destination_and_force_restores_both() {
    let world = World::new();
    world.fs.seed_file(&abs("/a/src"), b"source").unwrap();
    world.fs.seed_file(&abs("/a/dst"), b"displaced").unwrap();
    let op = world.run(vec![FileOp::rename(abs("/a/src"), abs("/a/dst"), true)]);
    world.overwrite("/a/dst", b"edited elsewhere");
    let error = undo(&world.ctx, &select(UndoSelector::Op(op))).unwrap_err();
    assert_eq!(error.code, ErrorCode::LogConflict);
    assert_eq!(world.read("/a/src"), None);
    assert_eq!(
        world.read("/a/dst").as_deref(),
        Some(&b"edited elsewhere"[..])
    );
    let forced = UndoRequest {
        on_conflict: OnConflict::Force,
        ..select(UndoSelector::Op(op))
    };
    undo(&world.ctx, &forced).unwrap();
    assert_eq!(
        world.read("/a/src").as_deref(),
        Some(&b"edited elsewhere"[..])
    );
    assert_eq!(world.read("/a/dst").as_deref(), Some(&b"displaced"[..]));
}

/// Marks the log of `world` as one whose start failed.
fn fail_start(world: &World) {
    let failure = nurt_contracts::error::Error::new(ErrorCode::Io, "recovery failed");
    assert!(world.ctx.startup.set(Err(failure)).is_ok());
}

/// Checks that undo without a started log changes nothing.
#[test]
fn undo_without_a_started_log_changes_nothing() {
    let world = World::new();
    world.fs.seed_file(&abs("/a/f"), b"old").unwrap();
    let op = world.run(vec![FileOp::write(abs("/a/f"), b"new".to_vec())]);
    fail_start(&world);
    let error = undo(&world.ctx, &select(UndoSelector::Op(op))).unwrap_err();
    assert_eq!(error.code, ErrorCode::Io);
    assert_eq!(error.problem.as_deref(), Some("log_unavailable"));
    assert_eq!(world.read("/a/f").as_deref(), Some(&b"new"[..]));
    assert_eq!(world.state(op).state, EntryState::Committed);
}

/// Checks that redo without a started log changes nothing.
#[test]
fn redo_without_a_started_log_changes_nothing() {
    let world = World::new();
    world.fs.seed_file(&abs("/a/f"), b"old").unwrap();
    let op = world.run(vec![FileOp::write(abs("/a/f"), b"new".to_vec())]);
    let undone = undo(&world.ctx, &select(UndoSelector::Op(op))).unwrap();
    fail_start(&world);
    let error = redo(&world.ctx, &redo_latest()).unwrap_err();
    assert_eq!(error.code, ErrorCode::Io);
    assert_eq!(error.problem.as_deref(), Some("log_unavailable"));
    assert_eq!(world.read("/a/f").as_deref(), Some(&b"old"[..]));
    assert_eq!(world.state(undone.entry).state, EntryState::Committed);
}

/// Covers the case: undo of a rename over a file is one entry of two targets.
#[test]
fn undo_of_a_rename_over_a_file_is_one_entry_of_two_targets() {
    let world = World::new();
    world.fs.seed_file(&abs("/a/src"), b"source").unwrap();
    world.fs.seed_file(&abs("/a/dst"), b"displaced").unwrap();
    let op = world.run(vec![FileOp::rename(abs("/a/src"), abs("/a/dst"), true)]);
    let outcome = undo(&world.ctx, &select(UndoSelector::Op(op))).unwrap();
    let entry = world.manifest(outcome.entry);
    assert_eq!(entry.undo_of, [op]);
    assert_eq!(entry.targets.len(), 2);
    assert_eq!(entry.items.len(), entry.targets.len());
    assert_eq!(entry.items[0].index, entry.items[1].index);
}

/// Covers the case: redo of a removed hard link recreates a link to the same file.
#[test]
fn redo_of_a_removed_hard_link_recreates_a_link_to_the_same_file() {
    let world = World::new();
    world.fs.seed_file(&abs("/a/original"), b"shared").unwrap();
    let op = link_operation(&world, "/a/original", "/a/link");
    assert_eq!(meta(&world, "/a/link").links, 2);
    undo(&world.ctx, &select(UndoSelector::Op(op))).unwrap();
    assert_eq!(world.read("/a/link"), None);
    redo(&world.ctx, &redo_latest()).unwrap();
    let (link, original) = (meta(&world, "/a/link"), meta(&world, "/a/original"));
    assert_eq!(link.file_id, original.file_id);
    assert!(link.links >= 2, "{} links", link.links);
    assert_eq!(world.read("/a/link").as_deref(), Some(&b"shared"[..]));
}

/// Builds the begin request for the command.
fn begin(command: &str) -> BeginRequest {
    BeginRequest {
        kind: OpKind::command(command),
        session: None,
        program: program(),
        corrections: Vec::new(),
        bulk: false,
        counts_as_step: true,
        preserve_budget: None,
    }
}

/// Builds the undo request for the selector.
fn select(selector: UndoSelector) -> UndoRequest {
    UndoRequest {
        selector,
        on_conflict: OnConflict::Report,
        session: None,
        program: program(),
    }
}

/// Builds the redo request for the latest undo.
fn redo_latest() -> RedoRequest {
    RedoRequest {
        undo_entry: None,
        session: None,
        program: program(),
    }
}

/// Returns the key of the registry provider.
fn registry_key() -> ProviderKey {
    ProviderKey {
        scheme: ProviderScheme("registry".to_owned()),
        segments: vec!["HKCU".to_owned(), "Environment".to_owned()],
        value: Some("PATH".to_owned()),
    }
}

/// Overwrites `/a/f`, removes `/a/g` and creates `/a/h` in one operation.
fn mixed_operation(world: &World) -> OpId {
    world.fs.seed_file(&abs("/a/f"), b"old").unwrap();
    world.fs.seed_file(&abs("/a/g"), b"gone").unwrap();
    world.run(vec![
        FileOp::write(abs("/a/f"), b"new".to_vec()),
        FileOp::remove(abs("/a/g")),
        FileOp::create(abs("/a/h"), b"made".to_vec()),
    ])
}

/// Checks that undo redo on the log store reapplies the undone operation.
#[test]
fn undo_redo_on_the_log_store_reapplies_the_undone_operation() {
    let world = World::new();
    let op = mixed_operation(&world);
    let outcome = undo(&world.ctx, &select(UndoSelector::Op(op))).unwrap();
    let redone = redo(&world.ctx, &redo_latest()).unwrap();
    assert_eq!(redone.sources, [outcome.entry]);
    assert_eq!(world.read("/a/f").as_deref(), Some(&b"new"[..]));
    assert_eq!(world.read("/a/g"), None);
    assert_eq!(world.read("/a/h").as_deref(), Some(&b"made"[..]));
    assert_eq!(world.state(outcome.entry).state, EntryState::Undone);
    assert_eq!(world.manifest(redone.entry).redo_of, Some(outcome.entry));
}

/// Checks that undo on the log store restores files and records the undo entry.
#[test]
fn undo_on_the_log_store_restores_files_and_records_the_undo_entry() {
    let world = World::new();
    let op = mixed_operation(&world);
    let outcome = undo(&world.ctx, &select(UndoSelector::Op(op))).unwrap();
    assert_eq!(outcome.sources, [op]);
    assert_eq!(outcome.restored.len(), 3);
    assert_eq!(world.read("/a/f").as_deref(), Some(&b"old"[..]));
    assert_eq!(world.read("/a/g").as_deref(), Some(&b"gone"[..]));
    assert_eq!(world.read("/a/h"), None);
    assert_eq!(world.state(op).state, EntryState::Undone);
    let undo_entry = world.manifest(outcome.entry);
    assert_eq!(undo_entry.kind, OpKind::undo());
    assert_eq!(undo_entry.undo_of, [op]);
    assert_eq!(undo_entry.scope, Some(UndoScope::Op));
    assert_eq!(undo_entry.items.len(), 3);
    let records = history(&world.ctx, &HistoryQuery::default()).unwrap();
    assert_eq!(
        records.iter().map(|r| r.id).collect::<Vec<_>>(),
        [outcome.entry.0, op.0]
    );
    assert_eq!(records[0].undo_of, [op.0]);
    assert_eq!(records[1].state, OpState::Undone);
}

/// Checks that undo on the log store reports a conflict and writes nothing.
#[test]
fn undo_on_the_log_store_reports_a_conflict_and_writes_nothing() {
    let world = World::new();
    world.fs.seed_file(&abs("/a/f"), b"old").unwrap();
    let op = world.run(vec![FileOp::write(abs("/a/f"), b"new".to_vec())]);
    world.overwrite("/a/f", b"edited elsewhere");
    let before = world.fs.snapshot(&abs(MOUNT)).unwrap();
    let error = undo(&world.ctx, &select(UndoSelector::Op(op))).unwrap_err();
    assert_eq!(error.code, ErrorCode::LogConflict);
    let after = world.fs.snapshot(&abs(MOUNT)).unwrap();
    assert!(before.diff(&after).is_empty(), "{:?}", before.diff(&after));
    let refused = undo(
        &world.ctx,
        &UndoRequest {
            on_conflict: OnConflict::Force,
            ..select(UndoSelector::Op(op))
        },
    )
    .unwrap_err();
    assert_eq!(refused.code, ErrorCode::LogConflict);
    assert_eq!(refused.problem.as_deref(), Some("overlap"));
    assert_eq!(
        world.read("/a/f").as_deref(),
        Some(&b"edited elsewhere"[..])
    );
    let restored = undo(
        &world.ctx,
        &UndoRequest {
            on_conflict: OnConflict::Restore,
            ..select(UndoSelector::Op(op))
        },
    )
    .unwrap();
    assert_eq!(restored.forced.len(), 1);
    assert_eq!(world.read("/a/f").as_deref(), Some(&b"old"[..]));
}

/// Checks that force on the log store removes an append and keeps later changes.
#[test]
fn force_on_the_log_store_removes_an_append_and_keeps_later_changes() {
    let world = World::new();
    world.fs.seed_file(&abs("/a/f"), b"l1\nl2\n").unwrap();
    let op = world.run(vec![FileOp::append(abs("/a/f"), b"l3\n".to_vec())]);
    world.overwrite("/a/f", b"LATE1\nl2\nl3\n");
    let forced = undo(
        &world.ctx,
        &UndoRequest {
            on_conflict: OnConflict::Force,
            ..select(UndoSelector::Op(op))
        },
    )
    .unwrap();
    assert_eq!(forced.restored.len(), 1);
    assert_eq!(world.read("/a/f").as_deref(), Some(&b"LATE1\nl2\n"[..]));
}

/// Checks that force on the log store keeps later changes of other lines.
#[test]
fn force_on_the_log_store_keeps_later_changes_of_other_lines() {
    let world = World::new();
    world
        .fs
        .seed_file(&abs("/a/f"), b"l1\nl2\nl3\nl4\n")
        .unwrap();
    let op = world.run(vec![FileOp::write(
        abs("/a/f"),
        b"l1\nl2\nOP3\nl4\n".to_vec(),
    )]);
    world.overwrite("/a/f", b"LATE1\nl2\nOP3\nl4\nLATE5\n");
    let forced = undo(
        &world.ctx,
        &UndoRequest {
            on_conflict: OnConflict::Force,
            ..select(UndoSelector::Op(op))
        },
    )
    .unwrap();
    assert_eq!(forced.forced.len(), 1);
    assert_eq!(
        world.read("/a/f").as_deref(),
        Some(&b"LATE1\nl2\nl3\nl4\nLATE5\n"[..])
    );
    let redone = redo(
        &world.ctx,
        &RedoRequest {
            undo_entry: Some(forced.entry),
            session: None,
            program: select(UndoSelector::Op(op)).program,
        },
    )
    .unwrap();
    assert_eq!(redone.restored.len(), 1);
    assert_eq!(
        world.read("/a/f").as_deref(),
        Some(&b"LATE1\nl2\nOP3\nl4\nLATE5\n"[..]),
        "the redo brings the merged change back and keeps the later changes"
    );
}

/// Checks that undo paths on the log store marks items for details.
#[test]
fn undo_paths_on_the_log_store_marks_items_for_details() {
    let world = World::new();
    let op = world.run(vec![
        FileOp::create(abs("/a/x"), b"x".to_vec()),
        FileOp::create(abs("/a/y"), b"y".to_vec()),
    ]);
    let first = undo(
        &world.ctx,
        &select(UndoSelector::Paths {
            op,
            paths: vec![fs_path("/a/x")],
        }),
    )
    .unwrap();
    assert_eq!(first.scope, UndoScope::Paths);
    assert_eq!(world.read("/a/x"), None);
    assert_eq!(world.read("/a/y").as_deref(), Some(&b"y"[..]));
    let found = details(&world.ctx, op).unwrap();
    assert_eq!(found.record.state, OpState::Partial);
    assert_eq!(
        found
            .items
            .iter()
            .map(|item| (item.path.clone(), item.undone))
            .collect::<Vec<_>>(),
        [(fs_path("/a/x"), true), (fs_path("/a/y"), false)]
    );
    let undo_manifest = world.manifest(first.entry);
    apply_source_updates(&world.ctx, &undo_manifest).unwrap();
    assert_eq!(details(&world.ctx, op).unwrap(), found);
    undo(&world.ctx, &select(UndoSelector::Op(op))).unwrap();
    assert_eq!(world.read("/a/y"), None);
    assert_eq!(world.state(op).state, EntryState::Undone);
}

/// Checks that undo on the log store restores a tree metadata and a value.
#[test]
fn undo_on_the_log_store_restores_a_tree_metadata_and_a_value() {
    let world = World::new();
    world.fs.seed_file(&abs("/a/d/x"), b"x").unwrap();
    world.fs.seed_file(&abs("/a/d/sub/y"), b"y").unwrap();
    world.fs.seed_file(&abs("/a/m"), b"m").unwrap();
    let mode = world.mode("/a/m");
    world
        .registry
        .values
        .lock()
        .unwrap()
        .insert(registry_key(), ProviderValue::Text("old".to_owned()));
    let value = FileOp {
        target: TargetSpec {
            path: TargetPath::Provider(registry_key()),
            action: TargetAction::Modify,
            expect: Expect::Unchecked,
            size_hint: None,
        },
        mutation: Mutation::ProviderSet(ProviderValue::Text("new".to_owned())),
    };
    let chmod = MetaChange {
        mode: Some(0o600),
        ..MetaChange::default()
    };
    let op = world.run(vec![
        FileOp::remove(abs("/a/d")),
        FileOp::set_meta(abs("/a/m"), chmod),
        value,
    ]);
    assert_eq!(world.read("/a/d/x"), None);
    assert_eq!(world.mode("/a/m"), 0o600);
    undo(&world.ctx, &select(UndoSelector::Op(op))).unwrap();
    assert_eq!(world.read("/a/d/x").as_deref(), Some(&b"x"[..]));
    assert_eq!(world.read("/a/d/sub/y").as_deref(), Some(&b"y"[..]));
    assert_eq!(world.mode("/a/m"), mode);
    assert_eq!(
        world.registry.values.lock().unwrap().get(&registry_key()),
        Some(&ProviderValue::Text("old".to_owned()))
    );
}

/// Builds the extended attribute with the name and the value.
fn xattr(name: &str, value: &[u8]) -> nurt_contracts::fs::Xattr {
    nurt_contracts::fs::Xattr {
        name: name.into(),
        value: value.to_vec(),
    }
}

/// Returns the extended attributes of the path in the world.
fn xattrs_of(world: &World, path: &str) -> Vec<nurt_contracts::fs::Xattr> {
    world
        .fs
        .extended_metadata(&abs(path), Follow::NoFollow)
        .unwrap()
        .xattrs
}

/// Covers the case: undo of a removed directory restores its time and attributes.
#[test]
fn undo_of_a_removed_directory_restores_its_time_and_attributes() {
    let world = World::new();
    world.fs.seed_file(&abs("/a/d/x"), b"x").unwrap();
    let wanted = MetaChange {
        mode: Some(0o750),
        modified_ns: Some(1_500_000_000_000_000_000),
        set_xattrs: vec![xattr("user.k", b"v")],
        ..MetaChange::default()
    };
    let scope = store::scope(OpId(0), ScopePurpose::Operation);
    world.fs.set_meta(&scope, &abs("/a/d"), &wanted).unwrap();
    let op = world.run(vec![FileOp::remove(abs("/a/d"))]);
    undo(&world.ctx, &select(UndoSelector::Op(op))).unwrap();
    assert_eq!(world.read("/a/d/x").as_deref(), Some(&b"x"[..]));
    let restored = world
        .fs
        .extended_metadata(&abs("/a/d"), Follow::NoFollow)
        .unwrap();
    assert_eq!(restored.basic.mode, 0o750);
    assert_eq!(restored.basic.modified_ns, 1_500_000_000_000_000_000);
    assert_eq!(restored.xattrs, wanted.set_xattrs);
}

/// Covers the case: undo of an attribute change restores the extended attributes.
#[test]
fn undo_of_an_attribute_change_restores_the_extended_attributes() {
    let world = World::new();
    world.fs.seed_file(&abs("/a/m"), b"m").unwrap();
    let scope = store::scope(OpId(0), ScopePurpose::Operation);
    let before = MetaChange {
        set_xattrs: vec![xattr("user.change", b"old"), xattr("user.keep", b"1")],
        ..MetaChange::default()
    };
    world.fs.set_meta(&scope, &abs("/a/m"), &before).unwrap();
    let change = MetaChange {
        set_xattrs: vec![xattr("user.added", b"x"), xattr("user.change", b"new")],
        remove_xattrs: vec!["user.keep".into()],
        ..MetaChange::default()
    };
    let op = world.run(vec![FileOp::set_meta(abs("/a/m"), change)]);
    assert_eq!(
        xattrs_of(&world, "/a/m"),
        [xattr("user.added", b"x"), xattr("user.change", b"new")]
    );
    undo(&world.ctx, &select(UndoSelector::Op(op))).unwrap();
    assert_eq!(xattrs_of(&world, "/a/m"), before.set_xattrs);
}
/// Builds the provider operation that sets the value.
fn provider_set(value: &str) -> FileOp {
    FileOp {
        target: TargetSpec {
            path: TargetPath::Provider(registry_key()),
            action: TargetAction::Modify,
            expect: Expect::Unchecked,
            size_hint: None,
        },
        mutation: Mutation::ProviderSet(ProviderValue::Text(value.to_owned())),
    }
}

/// Covers the case: undo of a provider change is a restore of the kept snapshot.
#[test]
fn undo_of_a_provider_change_is_a_restore_of_the_kept_snapshot() {
    let world = World::new();
    world
        .registry
        .values
        .lock()
        .unwrap()
        .insert(registry_key(), ProviderValue::Text("old".to_owned()));
    let op = world.run(vec![provider_set("new")]);
    undo(&world.ctx, &select(UndoSelector::Op(op))).unwrap();
    let restored = world.registry.restored.lock().unwrap();
    assert_eq!(restored.len(), 1, "the provider restores its own snapshot");
    assert!(restored[0].existed);
    assert_eq!(
        restored[0].value,
        Some(ProviderValue::Text("old".to_owned()))
    );
}

/// Covers the case: undo of a created provider target restores its absence through the provider.
#[test]
fn undo_of_a_created_provider_target_restores_its_absence_through_the_provider() {
    let world = World::new();
    let op = world.run(vec![provider_set("new")]);
    assert!(
        world
            .registry
            .values
            .lock()
            .unwrap()
            .contains_key(&registry_key())
    );
    undo(&world.ctx, &select(UndoSelector::Op(op))).unwrap();
    let restored = world.registry.restored.lock().unwrap();
    assert_eq!(restored.len(), 1);
    assert!(!restored[0].existed, "the target did not exist before");
    assert!(world.registry.values.lock().unwrap().is_empty());
}

/// Checks that undo rollback on the log store records the failed check.
#[test]
fn undo_rollback_on_the_log_store_records_the_failed_check() {
    let world = World::new();
    world.fs.seed_file(&abs("/a/f"), b"old").unwrap();
    let op = world.run(vec![FileOp::write(abs("/a/f"), b"new".to_vec())]);
    let outcome = rollback_committed(&world.ctx, op, RollbackReason::VerifyFailed).unwrap();
    assert_eq!(world.read("/a/f").as_deref(), Some(&b"old"[..]));
    assert_eq!(
        world.state(op),
        manifest::StateRecord::undone_after_commit(UndoneCause::VerifyFailed)
    );
    assert_eq!(world.manifest(outcome.entry).undo_of, [op]);
    assert_eq!(
        undo(&world.ctx, &select(UndoSelector::Last))
            .unwrap_err()
            .code,
        ErrorCode::LogNoop
    );
}

/// Covers the case: rollback after the commit marks the source whatever the reason.
#[test]
fn rollback_after_the_commit_marks_the_source_whatever_the_reason() {
    for reason in [
        RollbackReason::VerifyFailed,
        RollbackReason::ValidateFailed,
        RollbackReason::Cancelled,
        RollbackReason::TargetFailed,
    ] {
        let world = World::new();
        world.fs.seed_file(&abs("/a/f"), b"old").unwrap();
        let op = world.run(vec![FileOp::write(abs("/a/f"), b"new".to_vec())]);
        rollback_committed(&world.ctx, op, reason).unwrap();
        let state = world.state(op);
        assert_eq!(state.state, EntryState::Undone, "{reason:?}");
        assert!(state.after_commit, "{reason:?}");
    }
}

/// Checks that pin on the log store keeps pins outside the manifest.
#[test]
fn pin_on_the_log_store_keeps_pins_outside_the_manifest() {
    let world = World::new();
    let op = world.run(vec![FileOp::create(abs("/a/x"), b"x".to_vec())]);
    let sealed = history(&world.ctx, &HistoryQuery::default()).unwrap()[0]
        .manifest_sha256
        .clone();
    let request = PinRequest {
        ids: vec![op, OpId(9)],
        release: false,
        until: None,
    };
    let outcome = pin(&world.ctx, &request).unwrap();
    assert_eq!(outcome.changed, [op]);
    assert_eq!(outcome.not_available, [OpId(9)]);
    let file =
        manifest::read_bytes(&*world.fs, &TrashLayout::new(abs(LOG)).pins().unwrap()).unwrap();
    let now = nurt_contracts::env::Clock::now(&*world.ctx.clock);
    assert!(PinSet::parse(&file).unwrap().is_pinned(op, now));
    let record = history(&world.ctx, &HistoryQuery::default()).unwrap()[0].clone();
    assert!(record.pinned);
    assert_eq!(record.manifest_sha256, sealed);
    let released = pin(
        &world.ctx,
        &PinRequest {
            release: true,
            ..request
        },
    )
    .unwrap();
    assert_eq!(released.changed, [op]);
    assert!(!history(&world.ctx, &HistoryQuery::default()).unwrap()[0].pinned);
}

/// Checks that history on the log store lists tombstones as expired.
#[test]
fn history_on_the_log_store_lists_tombstones_as_expired() {
    let world = World::new();
    let op = world.run(vec![FileOp::create(abs("/a/x"), b"x".to_vec())]);
    let tombstone = Tombstone {
        op: OpId(op.0 + 1),
        time: nurt_contracts::env::Clock::now(&*world.ctx.clock),
        account: None,
        kind: OpKind::command("remove"),
        files: 3,
        bytes: 10,
        irreversible: Vec::new(),
        state: EntryState::Expired,
        reason: ExpiryReason::Ops,
    };
    tomb::write(&CtxStore(&world.ctx), &abs(MOUNT), &tombstone).unwrap();
    let records = history(&world.ctx, &HistoryQuery::default()).unwrap();
    assert_eq!(
        records.iter().map(|r| r.id).collect::<Vec<_>>(),
        [op.0 + 1, op.0]
    );
    assert_eq!(records[0].state, OpState::Expired);
    assert_eq!(records[0].files, 3);
    let error = undo(&world.ctx, &select(UndoSelector::Op(OpId(op.0 + 1)))).unwrap_err();
    assert_eq!(error.code, ErrorCode::TrashExpired);
}

/// Covers the case: history lists the tombstones of the account and of no account only.
#[test]
fn history_lists_the_tombstones_of_the_account_and_of_no_account_only() {
    let world = World::new();
    let op = world.run(vec![FileOp::create(abs("/a/x"), b"x".to_vec())]);
    let tombstone = |number: u64, account: Option<String>| Tombstone {
        op: OpId(number),
        time: nurt_contracts::env::Clock::now(&*world.ctx.clock),
        account,
        kind: OpKind::command("remove"),
        files: 1,
        bytes: 1,
        irreversible: Vec::new(),
        state: EntryState::Expired,
        reason: ExpiryReason::Ops,
    };
    let store = CtxStore(&world.ctx);
    let mine = Some(world.ctx.state.account_id());
    let theirs = Some(nurt_testkit::paths::abs("/home/other/.local/state/nurt"));
    tomb::write(&store, &abs(MOUNT), &tombstone(op.0 + 1, mine)).unwrap();
    tomb::write(&store, &abs(MOUNT), &tombstone(op.0 + 2, theirs)).unwrap();
    tomb::write(&store, &abs(MOUNT), &tombstone(op.0 + 3, None)).unwrap();
    let records = history(&world.ctx, &HistoryQuery::default()).unwrap();
    assert_eq!(
        records.iter().map(|r| r.id).collect::<Vec<_>>(),
        [op.0 + 3, op.0 + 1, op.0]
    );
}

/// Checks that undo of a provider value with a damaged snapshot reports corruption.
#[test]
fn undo_of_a_provider_value_with_a_damaged_snapshot_reports_corruption() {
    let world = World::new();
    world
        .registry
        .values
        .lock()
        .unwrap()
        .insert(registry_key(), ProviderValue::Text("old".to_owned()));
    let value = FileOp {
        target: TargetSpec {
            path: TargetPath::Provider(registry_key()),
            action: TargetAction::Modify,
            expect: Expect::Unchecked,
            size_hint: None,
        },
        mutation: Mutation::ProviderSet(ProviderValue::Text("new".to_owned())),
    };
    let op = world.run(vec![value]);
    let entry = TrashLayout::new(abs(LOG)).entry(op).unwrap();
    let snapshot = entry
        .blob(crate::layout::BlobId::new(
            nurt_contracts::log::TargetIndex(0),
            crate::layout::BlobRole::Previous,
        ))
        .unwrap();
    world.overwrite(&snapshot.to_string(), b"not json");
    let error = undo(&world.ctx, &select(UndoSelector::Op(op))).unwrap_err();
    assert_eq!(error.code, ErrorCode::TrashCorrupt);
    assert_eq!(error.problem.as_deref(), Some("damaged_preserved_value"));
    assert_eq!(world.state(op).state, EntryState::Committed);
    assert_eq!(
        world.registry.values.lock().unwrap().get(&registry_key()),
        Some(&ProviderValue::Text("new".to_owned()))
    );
}

/// Modification time of a file left untouched since the first second of
/// the epoch, far before the time of the virtual clock.
const OLD_MTIME_NS: i64 = 1_000_000_000;

/// Gives `path` the permission bits and the old modification time.
fn age(world: &World, path: &str, mode: u32) {
    let scope = store::scope(OpId(0), ScopePurpose::Operation);
    let change = MetaChange {
        mode: Some(mode),
        modified_ns: Some(OLD_MTIME_NS),
        ..MetaChange::default()
    };
    world.fs.set_meta(&scope, &abs(path), &change).unwrap();
}

/// Covers the case: overwrite keeps the mode and dates the new content while undo restores the old time.
#[test]
fn overwrite_keeps_the_mode_and_dates_the_new_content_while_undo_restores_the_old_time() {
    let world = World::new();
    world.fs.seed_file(&abs("/a/f"), b"old").unwrap();
    age(&world, "/a/f", 0o600);
    let op = world.run(vec![FileOp::write(abs("/a/f"), b"new".to_vec())]);
    let written = meta(&world, "/a/f");
    assert_eq!(world.read("/a/f").as_deref(), Some(&b"new"[..]));
    assert_eq!(written.mode & 0o777, 0o600);
    assert_ne!(written.modified_ns, OLD_MTIME_NS);
    undo(&world.ctx, &select(UndoSelector::Op(op))).unwrap();
    let restored = meta(&world, "/a/f");
    assert_eq!(world.read("/a/f").as_deref(), Some(&b"old"[..]));
    assert_eq!(restored.mode & 0o777, 0o600);
    assert_eq!(restored.modified_ns, OLD_MTIME_NS);
}

/// Covers the case: undo of a removed file restores its mode and time and redo finds no conflict.
#[test]
fn undo_of_a_removed_file_restores_its_mode_and_time_and_redo_finds_no_conflict() {
    let world = World::new();
    world.fs.seed_file(&abs("/a/secret"), b"key").unwrap();
    age(&world, "/a/secret", 0o600);
    let op = world.run(vec![FileOp::remove(abs("/a/secret"))]);
    assert_eq!(world.read("/a/secret"), None);
    undo(&world.ctx, &select(UndoSelector::Op(op))).unwrap();
    let restored = meta(&world, "/a/secret");
    assert_eq!(world.read("/a/secret").as_deref(), Some(&b"key"[..]));
    assert_eq!(restored.mode & 0o777, 0o600);
    assert_eq!(restored.modified_ns, OLD_MTIME_NS);
    redo(&world.ctx, &redo_latest()).unwrap();
    assert_eq!(world.read("/a/secret"), None);
}

/// Covers the case: undo of an append restores the previous modification time.
#[test]
fn undo_of_an_append_restores_the_previous_modification_time() {
    let world = World::new();
    world.fs.seed_file(&abs("/a/log"), b"abc").unwrap();
    age(&world, "/a/log", 0o640);
    let op = world.run(vec![FileOp::append(abs("/a/log"), b"def".to_vec())]);
    assert_ne!(meta(&world, "/a/log").modified_ns, OLD_MTIME_NS);
    undo(&world.ctx, &select(UndoSelector::Op(op))).unwrap();
    let restored = meta(&world, "/a/log");
    assert_eq!(world.read("/a/log").as_deref(), Some(&b"abc"[..]));
    assert_eq!(restored.mode & 0o777, 0o640);
    assert_eq!(restored.modified_ns, OLD_MTIME_NS);
}

/// Covers the case: the expiry of an irreversible entry that keeps nothing
/// reads that entry alone and not the manifests of the other entries of the
/// log, so the call that made the entry does not wait longer as the log of
/// the volume grows.
#[test]
fn the_expiry_of_an_entry_that_keeps_nothing_reads_that_entry_alone() {
    let (world, counter) = World::with_read_counter();
    let removed = abs("/a/other");
    world.fs.seed_file(&removed, b"kept").unwrap();
    let other = world.run(vec![FileOp::remove(removed)]);
    let mut tx = crate::tx::begin(&world.ctx, begin("restart"));
    tx.mark_irreversible(nurt_contracts::report::IrreversibleEntry::new(
        nurt_contracts::report::Irreversible::ExternalEffect,
    ));
    tx.record_exempt(nurt_contracts::log::ExemptWrite::ObjectStore { repo: abs(MOUNT) });
    let op = tx.commit().unwrap().op.unwrap();
    let layout = TrashLayout::new(abs(LOG));
    let other_manifest = layout.entry(other).unwrap().manifest().unwrap();
    counter.reset();
    crate::standing::mark_expired(&world.ctx, op, ExpiryReason::Irreversible).unwrap();
    assert_eq!(counter.reads_of(&other_manifest), 0);
    let state = layout.entry(op).unwrap().state().unwrap();
    assert!(manifest::read_state(&*world.fs, &state).is_err());
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
