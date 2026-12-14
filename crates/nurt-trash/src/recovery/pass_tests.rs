// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-trash::recovery::pass_tests
// Responsibility:   Tests of recovery.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

use std::collections::HashMap;
use std::io::{Seek, Write};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use nurt_contracts::config::OverwriteStrategy;
use nurt_contracts::env::{BootId, ClockStamp, WallTime};
use nurt_contracts::fs::{
    AbsPath, FileKind, Follow, Fs, FsErrorKind, FsFeatures, FsWrite, MetaChange, ProviderKey,
    ProviderScheme, ProviderSnapshot, ProviderValue, RenameMode, ScopePurpose,
};
use nurt_contracts::log::{
    EntryState, OpId, OpKind, PreserveMode, TargetAction, TargetIndex, TargetPath, UndoneCause,
};
use nurt_fs::clock::VirtualClock;
use nurt_fs::failpoint::{
    FailAction, FailPlan, FailPoint, FailRule, NoFailpoints, SeededFailpoints,
};
use nurt_fs::mem::{MemFault, MemFs, VolumeSpec};

use super::{ensure_recovered, recover, recover_detailed};
use crate::layout::{BlobId, BlobRole, TrashLayout, StateLayout};
use crate::manifest::{
    self, AfterRecord, BeforeRecord, FORMAT_VERSION, IndexPart, IndexRow, Integrity, ItemState,
    Items, Manifest, PartRef, StateRecord, TargetRecord, TargetRole,
};
use crate::store::test_support::{
    MemProvider, TestAdmission, TestLogs, TestLimits, default_retention,
};
use crate::store::{self, LogCtx, TrashLocation, Settings};

const VOLUMES: [&str; 2] = ["/a", "/b"];
const OLD: &[u8] = b"previous content";
const NEW: &[u8] = b"new content of the operation";

/// Builds the absolute path for the test from the text.
fn abs(text: &str) -> AbsPath {
    AbsPath::for_test(text)
}

/// Returns the file system features used by the tests.
fn features() -> FsFeatures {
    FsFeatures {
        exchange: true,
        rename_noreplace: true,
        replace_with_backup: true,
        hardlink: true,
        reflink: true,
        xattr: true,
        acl: true,
        alternate_streams: false,
        durable_metadata: true,
        case_sensitive: true,
        decomposes_names: false,
    }
}

/// Two volumes `/a` and `/b`, each with a log in `nurt.trash`;
/// the account state lives in `/a/state`.
struct World {
    fs: Arc<MemFs>,
    ctx: LogCtx,
    logs: Vec<TrashLayout>,
    registry: Arc<MemProvider>,
}

impl World {
    /// Creates a world with a memory file system, one active trash log on each test volume, a registry provider and a context over them.
    fn new() -> Self {
        let mut builder = MemFs::builder();
        for mount in VOLUMES {
            builder = builder.volume(VolumeSpec::posix(abs(mount)).with_features(features()));
        }
        let fs = Arc::new(builder.build().unwrap());
        let mut locations = HashMap::new();
        let mut logs = Vec::new();
        for mount in VOLUMES {
            let log = TrashLayout::new(abs(&format!("{mount}/nurt.trash")));
            for dir in log.structure().unwrap() {
                fs.seed_dir(&dir).unwrap();
            }
            let dev = fs.volume(&abs(mount)).unwrap().id.dev;
            locations.insert(dev, TrashLocation::Active(log.root().clone()));
            logs.push(log);
        }
        fs.seed_dir(&abs("/a/state")).unwrap();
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
            },
            space: None,
            startup: OnceLock::new(),
            rescue: crate::rescue::Rescue::default(),
        };
        Self {
            fs,
            ctx,
            logs,
            registry,
        }
    }

    /// Returns the first log of the world.
    fn log(&self) -> &TrashLayout {
        &self.logs[0]
    }

    /// Returns the scope of the operation.
    fn scope(op: u64) -> nurt_contracts::fs::TxScope {
        store::scope(OpId(op), ScopePurpose::Operation)
    }

    /// Returns the content of the file when it exists.
    fn read(&self, path: &str) -> Option<Vec<u8>> {
        manifest::read_bytes(&*self.fs, &abs(path)).ok()
    }

    /// Returns whether the path exists.
    fn exists(&self, path: &AbsPath) -> bool {
        self.fs.metadata(path, Follow::NoFollow).is_ok()
    }

    /// Returns the path of the stored previous content of the item `index` of the entry `op` in the log number `log`.
    fn blob(&self, log: usize, op: u64, index: u32) -> AbsPath {
        self.logs[log]
            .entry(OpId(op))
            .unwrap()
            .blob(BlobId::new(TargetIndex(index), BlobRole::Previous))
            .unwrap()
    }

    /// Returns the path of the staged file of the operation and the target index.
    fn staged(path: &str, op: u64, index: u32) -> AbsPath {
        let target = abs(path);
        target
            .parent()
            .unwrap()
            .join_name(&crate::layout::staged_name(OpId(op), TargetIndex(index)))
            .unwrap()
    }

    /// State before the change of the file at `path`, kept by `store` in
    /// the block of target `index`.
    fn before(&self, path: &str, store: PreserveMode, index: u32) -> BeforeRecord {
        let meta = self.fs.metadata(&abs(path), Follow::NoFollow).unwrap();
        let id = BlobId::new(TargetIndex(index), BlobRole::Previous);
        BeforeRecord {
            exists: true,
            kind: Some(meta.kind),
            size: Some(meta.size),
            mode: Some(meta.mode),
            uid: meta.uid,
            gid: meta.gid,
            modified_ns: Some(meta.modified_ns),
            hash: None,
            links: Some(meta.links),
            file_id: Some(meta.file_id),
            store,
            blob: Some(id.content_name()),
            meta: Some(id.meta_name()),
            inline: None,
        }
    }

    /// Returns the reference to the part of an entry that lies in the log number `log`.
    fn part(&self, log: usize) -> PartRef {
        PartRef {
            vol: self.fs.volume(&abs(VOLUMES[log])).unwrap().id,
            dir: self.logs[log].root().clone(),
        }
    }

    /// Writes the manifest, state and optional marker of an entry and
    /// returns the manifest digest.
    fn write_entry(
        &self,
        log: usize,
        mut entry: Manifest,
        state: StateRecord,
        marker: bool,
    ) -> nurt_contracts::fs::ContentHash {
        let layout = &self.logs[log];
        let digest = entry.seal().unwrap();
        let dir = layout.entry(entry.op).unwrap();
        self.fs
            .seed_file(&dir.manifest().unwrap(), &entry.encode().unwrap())
            .unwrap();
        self.fs
            .seed_file(&dir.state().unwrap(), &state.encode())
            .unwrap();
        self.fs.seed_dir(&dir.blobs().unwrap()).ok();
        if marker {
            self.fs
                .seed_file(&layout.pending(entry.op).unwrap(), b"")
                .unwrap();
        }
        digest
    }

    /// Reads the state record of the entry `op` in the log number `log`.
    fn state(&self, log: usize, op: u64) -> StateRecord {
        let path = self.logs[log]
            .entry(OpId(op))
            .unwrap()
            .state()
            .unwrap();
        manifest::read_state(&*self.fs, &path).unwrap()
    }

    /// Tells whether the pending marker of the entry `op` exists in the log number `log`.
    fn marked(&self, log: usize, op: u64) -> bool {
        self.exists(&self.logs[log].pending(OpId(op)).unwrap())
    }

    /// Returns the content of the displaced file of the item `index` of the entry `op`, or nothing when it is not stored.
    fn displaced(&self, op: u64, index: u32) -> Option<Vec<u8>> {
        let path = self
            .log()
            .entry(OpId(op))
            .unwrap()
            .displaced(TargetIndex(index))
            .unwrap();
        manifest::read_bytes(&*self.fs, &path).ok()
    }
}

/// Builds the manifest of the operation with the targets and the parts.
fn entry_of(op: u64, targets: Vec<TargetRecord>, parts: Vec<PartRef>) -> Manifest {
    let wall = WallTime(1_700_000_000_000_000_000);
    Manifest {
        v: FORMAT_VERSION,
        op: OpId(op),
        uuid: uuid::Uuid::from_u128(u128::from(op)),
        time: wall,
        time_basis: ClockStamp {
            wall,
            boot: BootId("boot".to_owned()),
            since_boot_with_suspend: Duration::from_secs(60),
            since_boot_active: Duration::from_secs(60),
        },
        kind: OpKind::command("write"),
        session: None,
        account: None,
        ast_hash: manifest::hash_bytes(b"program"),
        ast: serde_json::json!({}),
        corrections: Vec::new(),
        bulk: false,
        counts_as_step: true,
        targets,
        parts,
        bytes_held: 0,
        irreversible: Vec::new(),
        notable: Vec::new(),
        exempt: Vec::new(),
        expires: None,
        undo_of: Vec::new(),
        redo_of: None,
        scope: None,
        items: Vec::new(),
        integrity: Integrity::default(),
    }
}

/// State before the change of an entry that did not exist, with the
/// planned preserve mode `store` and no preserved data.
fn absent(store: PreserveMode) -> BeforeRecord {
    BeforeRecord {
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
        store,
        blob: None,
        meta: None,
        inline: None,
    }
}

/// Builds the target record with the index, the path, the action and the state before.
fn target(index: u32, path: &str, action: TargetAction, before: BeforeRecord) -> TargetRecord {
    TargetRecord {
        index: TargetIndex(index),
        path: TargetPath::Fs(abs(path)),
        action,
        role: TargetRole::Whole,
        before,
        replaced: None,
        after: None,
        in_place: false,
        bytes_held: 0,
        irreversible: None,
        notable: Vec::new(),
    }
}

/// Builds the state record of a prepared entry.
fn prepared() -> StateRecord {
    StateRecord::new(EntryState::Prepared)
}

/// Prepared single-target entry 1 overwriting `/a/f`, kept by `store`.
fn overwrite_entry(world: &World, store: PreserveMode) {
    world.fs.seed_file(&abs("/a/f"), OLD).unwrap();
    let before = world.before("/a/f", store, 0);
    let parts = vec![world.part(0)];
    let entry = entry_of(
        1,
        vec![target(0, "/a/f", TargetAction::Modify, before)],
        parts,
    );
    world.write_entry(0, entry, prepared(), true);
    world
        .fs
        .seed_file(&World::staged("/a/f", 1, 0), NEW)
        .unwrap();
}

/// Asserts that the world is in the state before the operation.
fn assert_rolled_back(world: &World) {
    assert_eq!(world.read("/a/f").as_deref(), Some(OLD));
    assert_eq!(world.state(0, 1), StateRecord::undone(UndoneCause::Crash));
    assert!(!world.marked(0, 1));
    assert!(!world.exists(&World::staged("/a/f", 1, 0)));
}

/// Checks that unfinished entry directory is removed and targets untouched.
#[test]
fn unfinished_entry_directory_is_removed_and_targets_untouched() {
    let world = World::new();
    world.fs.seed_file(&abs("/a/f"), OLD).unwrap();
    let unfinished = world.log().entry_tmp(OpId(1)).unwrap();
    world
        .fs
        .seed_file(&unfinished.manifest().unwrap(), b"{}")
        .unwrap();
    world
        .fs
        .seed_file(&world.log().pending(OpId(1)).unwrap(), b"")
        .unwrap();
    let report = recover(&world.ctx).unwrap();
    assert_eq!(report.rolled_back, vec![OpId(1)]);
    assert!(!world.exists(unfinished.dir()));
    assert!(!world.marked(0, 1));
    assert_eq!(world.read("/a/f").as_deref(), Some(OLD));
}

/// Covers the case: prepared entry without preserved content becomes undone by crash.
#[test]
fn prepared_entry_without_preserved_content_becomes_undone_by_crash() {
    let world = World::new();
    overwrite_entry(&world, PreserveMode::Exchange);
    let report = recover(&world.ctx).unwrap();
    assert_eq!(report.rolled_back, vec![OpId(1)]);
    assert_rolled_back(&world);
}

/// Covers the case: moved file and tree are moved back by rename.
#[test]
fn moved_file_and_tree_are_moved_back_by_rename() {
    let world = World::new();
    world.fs.seed_file(&abs("/a/f"), OLD).unwrap();
    for n in 0..10_000 {
        world
            .fs
            .seed_file(&abs(&format!("/a/tree/d{}/f{n}", n % 100)), b"x")
            .unwrap();
    }
    let targets = vec![
        target(
            0,
            "/a/f",
            TargetAction::Delete,
            world.before("/a/f", PreserveMode::Moved, 0),
        ),
        target(
            1,
            "/a/tree",
            TargetAction::Delete,
            world.before("/a/tree", PreserveMode::Moved, 1),
        ),
    ];
    world.write_entry(
        0,
        entry_of(1, targets, vec![world.part(0)]),
        prepared(),
        true,
    );
    let scope = World::scope(1);
    world
        .fs
        .rename(
            &scope,
            &abs("/a/f"),
            &world.blob(0, 1, 0),
            RenameMode::NoReplace,
        )
        .unwrap();
    world
        .fs
        .rename(
            &scope,
            &abs("/a/tree"),
            &world.blob(0, 1, 1),
            RenameMode::NoReplace,
        )
        .unwrap();
    world.fs.reset_counters();
    recover(&world.ctx).unwrap();
    assert_rolled_back(&world);
    assert!(world.exists(&abs("/a/tree/d7/f9907")));
    let counters = world.fs.counters();
    assert_eq!(counters.bytes_copied, 0);
    assert!(counters.renames <= 6, "{counters:?}");
}

/// Prepared entry 1 that removed the file `/a/d/f` and then the directory
/// `/a/d`, both moved into the entry.
fn removed_file_and_directory(world: &World) {
    world.fs.seed_file(&abs("/a/d/f"), OLD).unwrap();
    let targets = vec![
        target(
            0,
            "/a/d/f",
            TargetAction::Delete,
            world.before("/a/d/f", PreserveMode::Moved, 0),
        ),
        target(
            1,
            "/a/d",
            TargetAction::Delete,
            world.before("/a/d", PreserveMode::Moved, 1),
        ),
    ];
    world.write_entry(
        0,
        entry_of(1, targets, vec![world.part(0)]),
        prepared(),
        true,
    );
    let scope = World::scope(1);
    for (path, index) in [("/a/d/f", 0), ("/a/d", 1)] {
        world
            .fs
            .rename(
                &scope,
                &abs(path),
                &world.blob(0, 1, index),
                RenameMode::NoReplace,
            )
            .unwrap();
    }
}

/// Covers the case: a file is moved back into the directory that the same rollback restores.
#[test]
fn a_file_is_moved_back_into_the_directory_that_the_same_rollback_restores() {
    let world = World::new();
    removed_file_and_directory(&world);
    let report = recover(&world.ctx).unwrap();
    assert_eq!(report.rolled_back, vec![OpId(1)]);
    assert_eq!(world.read("/a/d/f").as_deref(), Some(OLD));
    assert_eq!(world.state(0, 1), StateRecord::undone(UndoneCause::Crash));
    assert!(!world.marked(0, 1));
}

/// Covers the case: a rollback into a directory that is gone ends as corrupt with the content kept.
#[test]
fn a_rollback_into_a_directory_that_is_gone_ends_as_corrupt_with_the_content_kept() {
    let world = World::new();
    world.fs.seed_file(&abs("/a/d/f"), OLD).unwrap();
    let before = world.before("/a/d/f", PreserveMode::Moved, 0);
    world.write_entry(
        0,
        entry_of(
            1,
            vec![target(0, "/a/d/f", TargetAction::Delete, before)],
            vec![world.part(0)],
        ),
        prepared(),
        true,
    );
    let scope = World::scope(1);
    world
        .fs
        .rename(
            &scope,
            &abs("/a/d/f"),
            &world.blob(0, 1, 0),
            RenameMode::NoReplace,
        )
        .unwrap();
    world.fs.remove_tree(&scope, &abs("/a/d"), 1).unwrap();

    let report = recover(&world.ctx).unwrap();
    assert_eq!(report.corrupt, vec![OpId(1)]);
    assert_eq!(world.state(0, 1).state, EntryState::Corrupt);
    assert!(!world.marked(0, 1));
    assert!(!world.exists(&abs("/a/d")));
    assert_eq!(
        manifest::read_bytes(&*world.fs, &world.blob(0, 1, 0))
            .ok()
            .as_deref(),
        Some(OLD)
    );
    let again = recover(&world.ctx).unwrap();
    assert!(again.corrupt.is_empty() && again.rolled_back.is_empty());
}

/// Covers the case: a started rollback into a directory that is gone ends as corrupt.
#[test]
fn a_started_rollback_into_a_directory_that_is_gone_ends_as_corrupt() {
    let world = World::new();
    world.fs.seed_file(&abs("/a/d/f"), OLD).unwrap();
    let before = world.before("/a/d/f", PreserveMode::Moved, 0);
    world.write_entry(
        0,
        entry_of(
            1,
            vec![target(0, "/a/d/f", TargetAction::Delete, before)],
            vec![world.part(0)],
        ),
        StateRecord::rolling_back(UndoneCause::Crash),
        true,
    );
    let scope = World::scope(1);
    world
        .fs
        .rename(
            &scope,
            &abs("/a/d/f"),
            &world.blob(0, 1, 0),
            RenameMode::NoReplace,
        )
        .unwrap();
    world.fs.remove_tree(&scope, &abs("/a/d"), 1).unwrap();

    let report = recover(&world.ctx).unwrap();
    assert_eq!(report.corrupt, vec![OpId(1)]);
    assert!(report.completed_rollbacks.is_empty());
    assert!(!world.marked(0, 1));
}

/// Covers the case: exchange interrupted before move to block restores from staged name.
#[test]
fn exchange_interrupted_before_move_to_block_restores_from_staged_name() {
    let world = World::new();
    overwrite_entry(&world, PreserveMode::Exchange);
    world
        .fs
        .exchange(&World::scope(1), &abs("/a/f"), &World::staged("/a/f", 1, 0))
        .unwrap();
    recover(&world.ctx).unwrap();
    assert_rolled_back(&world);
    assert_eq!(world.displaced(1, 0).as_deref(), Some(NEW));
}

/// Covers the case: repeated target is restored by the first one.
#[test]
fn repeated_target_is_restored_by_the_first_one() {
    let world = World::new();
    world.fs.seed_file(&abs("/a/f"), OLD).unwrap();
    let first = world.before("/a/f", PreserveMode::Exchange, 0);
    let second = world.before("/a/f", PreserveMode::Exchange, 1);
    let entry = entry_of(
        1,
        vec![
            target(0, "/a/f", TargetAction::Modify, first),
            target(1, "/a/f", TargetAction::Modify, second),
        ],
        vec![world.part(0)],
    );
    world.write_entry(0, entry, prepared(), true);
    let scope = World::scope(1);
    let staged = World::staged("/a/f", 1, 0);
    world.fs.seed_file(&staged, NEW).unwrap();
    world.fs.exchange(&scope, &abs("/a/f"), &staged).unwrap();
    world
        .fs
        .rename(&scope, &staged, &world.blob(0, 1, 0), RenameMode::NoReplace)
        .unwrap();
    recover(&world.ctx).unwrap();
    assert_rolled_back(&world);
}

/// Covers the case: exchange after move to block restores from block.
#[test]
fn exchange_after_move_to_block_restores_from_block() {
    let world = World::new();
    overwrite_entry(&world, PreserveMode::Exchange);
    let scope = World::scope(1);
    let staged = World::staged("/a/f", 1, 0);
    world.fs.exchange(&scope, &abs("/a/f"), &staged).unwrap();
    world
        .fs
        .rename(&scope, &staged, &world.blob(0, 1, 0), RenameMode::NoReplace)
        .unwrap();
    recover(&world.ctx).unwrap();
    assert_rolled_back(&world);
    assert_eq!(world.displaced(1, 0).as_deref(), Some(NEW));
}

/// Covers the case: hard link fallback is restored after switch.
#[test]
fn hard_link_fallback_is_restored_after_switch() {
    let world = World::new();
    overwrite_entry(&world, PreserveMode::Hardlink);
    let scope = World::scope(1);
    world
        .fs
        .hard_link(&scope, &abs("/a/f"), &world.blob(0, 1, 0))
        .unwrap();
    world
        .fs
        .rename(
            &scope,
            &World::staged("/a/f", 1, 0),
            &abs("/a/f"),
            RenameMode::Replace,
        )
        .unwrap();
    recover(&world.ctx).unwrap();
    assert_rolled_back(&world);
}

/// Covers the case: backup name is restored after complete and partial replacement.
#[test]
fn backup_name_is_restored_after_complete_and_partial_replacement() {
    let world = World::new();
    overwrite_entry(&world, PreserveMode::ReplaceBackup);
    world
        .fs
        .replace_with_backup(
            &World::scope(1),
            &abs("/a/f"),
            &World::staged("/a/f", 1, 0),
            &world.blob(0, 1, 0),
        )
        .unwrap();
    recover(&world.ctx).unwrap();
    assert_rolled_back(&world);

    let partial = World::new();
    overwrite_entry(&partial, PreserveMode::ReplaceBackup);
    partial
        .fs
        .rename(
            &World::scope(1),
            &abs("/a/f"),
            &partial.blob(0, 1, 0),
            RenameMode::NoReplace,
        )
        .unwrap();
    recover(&partial.ctx).unwrap();
    assert_rolled_back(&partial);
}

/// Covers the case: copy block is restored after switch and new content kept in entry.
#[test]
fn copy_block_is_restored_after_switch_and_new_content_kept_in_entry() {
    let world = World::new();
    overwrite_entry(&world, PreserveMode::Copy);
    let scope = World::scope(1);
    world
        .fs
        .copy_file(&scope, &abs("/a/f"), &world.blob(0, 1, 0))
        .unwrap();
    world
        .fs
        .rename(
            &scope,
            &World::staged("/a/f", 1, 0),
            &abs("/a/f"),
            RenameMode::Replace,
        )
        .unwrap();
    recover(&world.ctx).unwrap();
    assert_rolled_back(&world);
    assert_eq!(world.displaced(1, 0).as_deref(), Some(NEW));
}

/// Covers the case: target equal to recorded hash is kept.
#[test]
fn target_equal_to_recorded_hash_is_kept() {
    let world = World::new();
    world.fs.seed_file(&abs("/a/f"), OLD).unwrap();
    let mut before = world.before("/a/f", PreserveMode::Copy, 0);
    before.file_id = None;
    before.modified_ns = None;
    before.hash = Some(manifest::hash_bytes(OLD));
    world.write_entry(
        0,
        entry_of(
            1,
            vec![target(0, "/a/f", TargetAction::Modify, before)],
            vec![world.part(0)],
        ),
        prepared(),
        true,
    );
    world
        .fs
        .copy_file(&World::scope(1), &abs("/a/f"), &world.blob(0, 1, 0))
        .unwrap();
    recover(&world.ctx).unwrap();
    assert_eq!(world.read("/a/f").as_deref(), Some(OLD));
    assert_eq!(world.displaced(1, 0), None);
    assert!(world.exists(&world.blob(0, 1, 0)));
}

/// Covers the case: staged files are removed.
#[test]
fn staged_files_are_removed() {
    let world = World::new();
    overwrite_entry(&world, PreserveMode::Copy);
    assert!(world.exists(&World::staged("/a/f", 1, 0)));
    recover(&world.ctx).unwrap();
    assert_rolled_back(&world);
}

/// Covers the case: started rollback is completed after each restored target.
#[test]
fn started_rollback_is_completed_after_each_restored_target() {
    for restored in 0..=2_u32 {
        let world = World::new();
        world.fs.seed_file(&abs("/a/f0"), b"zero").unwrap();
        world.fs.seed_file(&abs("/a/f1"), b"one").unwrap();
        let targets = (0..2)
            .map(|n| {
                let path = format!("/a/f{n}");
                target(
                    n,
                    &path,
                    TargetAction::Delete,
                    world.before(&path, PreserveMode::Moved, n),
                )
            })
            .collect();
        world.write_entry(
            0,
            entry_of(1, targets, vec![world.part(0)]),
            StateRecord::rolling_back(UndoneCause::RolledBack),
            true,
        );
        let scope = World::scope(1);
        for n in 0..2 {
            let path = abs(&format!("/a/f{n}"));
            world
                .fs
                .rename(&scope, &path, &world.blob(0, 1, n), RenameMode::NoReplace)
                .unwrap();
        }
        for n in (2 - restored)..2 {
            let path = abs(&format!("/a/f{n}"));
            world
                .fs
                .rename(&scope, &world.blob(0, 1, n), &path, RenameMode::NoReplace)
                .unwrap();
        }
        let report = recover(&world.ctx).unwrap();
        assert_eq!(report.completed_rollbacks, vec![OpId(1)], "{restored}");
        assert_eq!(world.read("/a/f0").as_deref(), Some(&b"zero"[..]));
        assert_eq!(world.read("/a/f1").as_deref(), Some(&b"one"[..]));
        assert_eq!(
            world.state(0, 1),
            StateRecord::undone(UndoneCause::RolledBack)
        );
    }
}

/// Committed entry 1 deleting `/a/f0` and `/a/f1` by moving them into the
/// entry, with a marker.
fn committed_deletion(world: &World) -> nurt_contracts::fs::ContentHash {
    world.fs.seed_file(&abs("/a/f0"), b"zero").unwrap();
    world.fs.seed_file(&abs("/a/f1"), b"one").unwrap();
    let targets = (0..2)
        .map(|n| {
            let path = format!("/a/f{n}");
            let mut record = target(
                n,
                &path,
                TargetAction::Delete,
                world.before(&path, PreserveMode::Moved, n),
            );
            record.after = Some(AfterRecord::default());
            record
        })
        .collect();
    let digest = world.write_entry(
        0,
        entry_of(1, targets, vec![world.part(0)]),
        StateRecord::new(EntryState::Committed),
        true,
    );
    let scope = World::scope(1);
    for n in 0..2 {
        let path = abs(&format!("/a/f{n}"));
        world
            .fs
            .rename(&scope, &path, &world.blob(0, 1, n), RenameMode::NoReplace)
            .unwrap();
    }
    digest
}

/// Checks that released items are reconciled after interrupted release.
#[test]
fn released_items_are_reconciled_after_interrupted_release() {
    let world = World::new();
    committed_deletion(&world);
    let entry = world.log().entry(OpId(1)).unwrap();
    let items = Items {
        items: vec![ItemState {
            index: TargetIndex(0),
            released: true,
            undone_by: None,
        }],
    };
    world
        .fs
        .seed_file(&entry.items().unwrap(), &items.encode().unwrap())
        .unwrap();
    world
        .fs
        .remove_file(&World::scope(1), &world.blob(0, 1, 1))
        .unwrap();
    let outcome = recover_detailed(&world.ctx).unwrap();
    assert!(!world.exists(&world.blob(0, 1, 0)));
    let items = manifest::read_items(&*world.fs, &entry.items().unwrap()).unwrap();
    assert!(items.items.iter().all(|item| item.released));
    assert_eq!(items.items.len(), 2);
    assert_eq!(world.state(0, 1).state, EntryState::Partial);
    assert_eq!(outcome.index_appended, vec![OpId(1)]);
    assert!(!world.marked(0, 1));
}

/// Checks that damaged item state is left for salvage.
#[test]
fn damaged_item_state_is_left_for_salvage() {
    let world = World::new();
    committed_deletion(&world);
    let entry = world.log().entry(OpId(1)).unwrap();
    world
        .fs
        .seed_file(&entry.items().unwrap(), b"{\"items\":[]}\ncrc32 00000000\n")
        .unwrap();
    let outcome = recover_detailed(&world.ctx).unwrap();
    assert_eq!(outcome.items_damaged, vec![OpId(1)]);
    assert!(world.exists(&world.blob(0, 1, 0)));
    assert!(world.exists(&world.blob(0, 1, 1)));
    assert_eq!(world.state(0, 1).state, EntryState::Committed);
}

/// Entry 1 moving `/a/f` and `/b/g` into the logs of their volumes.
fn two_volume_entry(world: &World, states: [StateRecord; 2]) {
    world.fs.seed_file(&abs("/a/f"), OLD).unwrap();
    world.fs.seed_file(&abs("/b/g"), OLD).unwrap();
    let parts = vec![world.part(0), world.part(1)];
    for (log, path) in ["/a/f", "/b/g"].into_iter().enumerate() {
        let mut record = target(
            0,
            path,
            TargetAction::Delete,
            world.before(path, PreserveMode::Moved, 0),
        );
        record.after = Some(AfterRecord::default());
        world.write_entry(
            log,
            entry_of(1, vec![record], parts.clone()),
            states[log],
            true,
        );
        world
            .fs
            .rename(
                &World::scope(1),
                &abs(path),
                &world.blob(log, 1, 0),
                RenameMode::NoReplace,
            )
            .unwrap();
    }
}

/// Covers the case: multi volume entry is completed when any part is committed.
#[test]
fn multi_volume_entry_is_completed_when_any_part_is_committed() {
    let world = World::new();
    two_volume_entry(
        &world,
        [prepared(), StateRecord::new(EntryState::Committed)],
    );
    let outcome = recover_detailed(&world.ctx).unwrap();
    assert_eq!(world.state(0, 1).state, EntryState::Committed);
    assert_eq!(world.state(1, 1).state, EntryState::Committed);
    assert_eq!(outcome.rolled_forward, vec![OpId(1)]);
    let rows = manifest::read_index(&*world.fs, &world.ctx.state.index().unwrap()).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].parts.len(), 2);
    assert!(!world.exists(&abs("/a/f")));
    assert!(!world.exists(&abs("/b/g")));
}

/// Covers the case: multi volume entry is rolled back when no part is committed.
#[test]
fn multi_volume_entry_is_rolled_back_when_no_part_is_committed() {
    let world = World::new();
    two_volume_entry(&world, [prepared(), prepared()]);
    recover(&world.ctx).unwrap();
    assert_eq!(world.read("/a/f").as_deref(), Some(OLD));
    assert_eq!(world.read("/b/g").as_deref(), Some(OLD));
    assert_eq!(world.state(0, 1), StateRecord::undone(UndoneCause::Crash));
    assert_eq!(world.state(1, 1), StateRecord::undone(UndoneCause::Crash));
}

/// Checks that interrupted undo entry is rolled back and source marks cleared.
#[test]
fn interrupted_undo_entry_is_rolled_back_and_source_marks_cleared() {
    let world = World::new();
    committed_deletion(&world);
    let source = world.log().entry(OpId(1)).unwrap();
    world
        .fs
        .remove_file(&World::scope(1), &world.log().pending(OpId(1)).unwrap())
        .unwrap();
    let marks = Items {
        items: vec![ItemState {
            index: TargetIndex(0),
            released: false,
            undone_by: Some(OpId(2)),
        }],
    };
    world
        .fs
        .seed_file(&source.items().unwrap(), &marks.encode().unwrap())
        .unwrap();
    world
        .fs
        .seed_file(&abs("/a/f0"), b"restored by undo")
        .unwrap();
    let mut undo = entry_of(2, Vec::new(), vec![world.part(0)]);
    undo.kind = OpKind::undo();
    undo.undo_of = vec![OpId(1)];
    let created = absent(PreserveMode::Created);
    undo.targets = vec![target(0, "/a/f0", TargetAction::Create, created)];
    world.write_entry(0, undo, prepared(), true);
    let report = recover(&world.ctx).unwrap();
    assert_eq!(report.rolled_back, vec![OpId(2)]);
    assert!(!world.exists(&abs("/a/f0")));
    assert_eq!(world.state(0, 1).state, EntryState::Committed);
    let marks = manifest::read_items(&*world.fs, &source.items().unwrap()).unwrap();
    assert_eq!(marks.items[0].undone_by, None);
    assert_eq!(
        world.displaced(2, 0).as_deref(),
        Some(&b"restored by undo"[..])
    );
}

/// Checks that missing index row is appended once and the fork is reported.
#[test]
fn missing_index_row_is_appended_once_and_the_fork_is_reported() {
    let world = World::new();
    let index = world.ctx.state.index().unwrap();
    let first = committed_deletion(&world);
    let part = world.part(0);
    let row = |op: u64, digest| IndexRow {
        op: OpId(op),
        time: WallTime(1),
        kind: OpKind::command("write"),
        session: None,
        bulk: false,
        counts_as_step: true,
        parts: vec![IndexPart {
            vol: part.vol.clone(),
            dir: part.dir.clone(),
            manifest_sha256: digest,
        }],
    };
    let maintenance = store::scope(OpId(1), ScopePurpose::Maintenance);
    manifest::append_index_row(&*world.fs, &maintenance, &index, &row(1, first)).unwrap();
    let mut unindexed = entry_of(2, Vec::new(), vec![part.clone()]);
    unindexed.integrity.chain = Some(first);
    let unindexed_digest =
        world.write_entry(0, unindexed, StateRecord::new(EntryState::Committed), true);
    let mut later = entry_of(3, Vec::new(), vec![part.clone()]);
    later.integrity.chain = Some(first);
    let later_digest =
        world.write_entry(0, later, StateRecord::new(EntryState::Committed), false);
    manifest::append_index_row(&*world.fs, &maintenance, &index, &row(3, later_digest))
        .unwrap();

    let outcome = recover_detailed(&world.ctx).unwrap();
    assert_eq!(outcome.index_appended, vec![OpId(2)]);
    world
        .fs
        .seed_file(&world.log().pending(OpId(2)).unwrap(), b"")
        .unwrap();
    let again = recover_detailed(&world.ctx).unwrap();
    assert!(again.index_appended.is_empty());
    let rows = manifest::read_index(&*world.fs, &index).unwrap();
    assert_eq!(
        rows.iter().map(|row| row.op.0).collect::<Vec<_>>(),
        vec![1, 3, 2]
    );
    assert_eq!(rows[2].digest(), Some(unindexed_digest));
}

/// Checks that part state tells a rollback after the commit from one before it.
#[test]
fn part_state_tells_a_rollback_after_the_commit_from_one_before_it() {
    use super::{PartState, part_state};

    let world = World::new();
    let part = world.part(0);
    let cases = [
        (
            1,
            StateRecord::undone(UndoneCause::ValidateFailed),
            PartState::NotCommitted,
        ),
        (
            2,
            StateRecord::undone_after_commit(UndoneCause::ValidateFailed),
            PartState::Committed,
        ),
        (
            3,
            StateRecord::undone(UndoneCause::RolledBack),
            PartState::NotCommitted,
        ),
        (
            4,
            StateRecord::undone_after_commit(UndoneCause::RolledBack),
            PartState::Committed,
        ),
        (
            5,
            StateRecord::undone(UndoneCause::VerifyFailed),
            PartState::NotCommitted,
        ),
        (
            6,
            StateRecord::undone(UndoneCause::Undo),
            PartState::Committed,
        ),
    ];
    for (op, state, expected) in cases {
        let entry = entry_of(op, Vec::new(), vec![part.clone()]);
        world.write_entry(0, entry, state, false);
        assert_eq!(
            part_state(&*world.fs, world.log(), OpId(op)),
            expected,
            "{state:?}"
        );
    }
}

/// Covers the case: index row of an entry of another account is left to that account.
#[test]
fn index_row_of_an_entry_of_another_account_is_left_to_that_account() {
    let world = World::new();
    let index = world.ctx.state.index().unwrap();
    let part = world.part(0);
    let mut foreign = entry_of(1, Vec::new(), vec![part.clone()]);
    foreign.account = Some(nurt_testkit::paths::abs("/home/other/.local/state/nurt"));
    world.write_entry(0, foreign, StateRecord::new(EntryState::Committed), true);
    let mut own = entry_of(2, Vec::new(), vec![part]);
    own.account = Some(world.ctx.state.account_id());
    world.write_entry(0, own, StateRecord::new(EntryState::Committed), true);

    let outcome = recover_detailed(&world.ctx).unwrap();
    assert_eq!(outcome.index_appended, vec![OpId(2)]);
    assert_eq!(outcome.unresolved, vec![OpId(1)]);
    assert!(world.marked(0, 1));
    assert!(!world.marked(0, 2));
    let rows = manifest::read_index(&*world.fs, &index).unwrap();
    assert_eq!(rows.iter().map(|row| row.op.0).collect::<Vec<_>>(), [2]);
}

/// Rewrites the path `/a/f` in the manifest of the entry `op` to `/a/x`, so that its digest no longer matches.
fn tamper_manifest(world: &World, op: u64) {
    let path = world.log().entry(OpId(op)).unwrap().manifest().unwrap();
    let mut bytes = manifest::read_bytes(&*world.fs, &path).unwrap();
    let text = String::from_utf8(bytes.clone())
        .unwrap()
        .replace("/a/f", "/a/x");
    bytes = text.into_bytes();
    let mut handle = world.fs.open_in_place(&World::scope(op), &path).unwrap();
    handle.set_length(0).unwrap();
    handle.write_all(&bytes).unwrap();
}

/// Covers the case: committed entry with mismatching digest becomes corrupt with data kept.
#[test]
fn committed_entry_with_mismatching_digest_becomes_corrupt_with_data_kept() {
    let world = World::new();
    committed_deletion(&world);
    tamper_manifest(&world, 1);
    let report = recover(&world.ctx).unwrap();
    assert_eq!(report.corrupt, vec![OpId(1)]);
    assert_eq!(world.state(0, 1).state, EntryState::Corrupt);
    assert!(world.exists(&world.blob(0, 1, 0)));
    assert!(world.exists(&world.blob(0, 1, 1)));
}

/// Covers the case: prepared entry with mismatching digest is kept as found.
#[test]
fn prepared_entry_with_mismatching_digest_is_kept_as_found() {
    let world = World::new();
    overwrite_entry(&world, PreserveMode::Exchange);
    let scope = World::scope(1);
    let staged = World::staged("/a/f", 1, 0);
    world.fs.exchange(&scope, &abs("/a/f"), &staged).unwrap();
    world
        .fs
        .rename(&scope, &staged, &world.blob(0, 1, 0), RenameMode::NoReplace)
        .unwrap();
    tamper_manifest(&world, 1);
    let report = recover(&world.ctx).unwrap();
    assert_eq!(report.corrupt, vec![OpId(1)]);
    assert_eq!(world.read("/a/f").as_deref(), Some(NEW));
    assert_eq!(
        manifest::read_bytes(&*world.fs, &world.blob(0, 1, 0)).unwrap(),
        OLD
    );
}

/// Checks that garbage state marks entry corrupt.
#[test]
fn garbage_state_marks_entry_corrupt() {
    let world = World::new();
    overwrite_entry(&world, PreserveMode::Exchange);
    let state = world.log().entry(OpId(1)).unwrap().state().unwrap();
    let mut handle = world.fs.open_in_place(&World::scope(1), &state).unwrap();
    handle.set_length(0).unwrap();
    handle.write_all(b"\xffwhat").unwrap();
    drop(handle);
    let report = recover(&world.ctx).unwrap();
    assert_eq!(report.corrupt, vec![OpId(1)]);
    assert_eq!(world.read("/a/f").as_deref(), Some(OLD));
}

/// Covers the case: previous content that cannot be found marks entry corrupt without changes.
#[test]
fn previous_content_that_cannot_be_found_marks_entry_corrupt_without_changes() {
    let world = World::new();
    overwrite_entry(&world, PreserveMode::Exchange);
    world
        .fs
        .remove_file(&World::scope(1), &abs("/a/f"))
        .unwrap();
    world.fs.seed_file(&abs("/a/f"), NEW).unwrap();
    let report = recover(&world.ctx).unwrap();
    assert_eq!(report.corrupt, vec![OpId(1)]);
    assert_eq!(world.read("/a/f").as_deref(), Some(NEW));
    assert!(world.exists(&World::staged("/a/f", 1, 0)));
}

/// Checks that entry locked by live transaction is untouched.
#[test]
fn entry_locked_by_live_transaction_is_untouched() {
    let world = World::new();
    overwrite_entry(&world, PreserveMode::Exchange);
    let lock = world
        .fs
        .lock_exclusive(
            &world.log().entry_lock(OpId(1)).unwrap(),
            Duration::ZERO,
        )
        .unwrap();
    let outcome = recover_detailed(&world.ctx).unwrap();
    assert_eq!(outcome.live, vec![OpId(1)]);
    assert_eq!(world.state(0, 1).state, EntryState::Prepared);
    assert!(world.marked(0, 1));
    assert!(world.exists(&World::staged("/a/f", 1, 0)));
    drop(lock);
    recover(&world.ctx).unwrap();
    assert_rolled_back(&world);
}

/// Two prepared entries: 1 overwrites `/a/f` by exchange, 2 deletes
/// `/a/g` by move.
fn two_entries(world: &World) {
    overwrite_entry(world, PreserveMode::Exchange);
    let scope = World::scope(1);
    let staged = World::staged("/a/f", 1, 0);
    world.fs.exchange(&scope, &abs("/a/f"), &staged).unwrap();
    world
        .fs
        .rename(&scope, &staged, &world.blob(0, 1, 0), RenameMode::NoReplace)
        .unwrap();
    world.fs.seed_file(&abs("/a/g"), b"g").unwrap();
    let before = world.before("/a/g", PreserveMode::Moved, 0);
    world.write_entry(
        0,
        entry_of(
            2,
            vec![target(0, "/a/g", TargetAction::Delete, before)],
            vec![world.part(0)],
        ),
        prepared(),
        true,
    );
    world
        .fs
        .rename(
            &World::scope(2),
            &abs("/a/g"),
            &world.blob(0, 2, 0),
            RenameMode::NoReplace,
        )
        .unwrap();
}

/// Covers the case: interrupted recovery reaches the same final state.
#[test]
fn interrupted_recovery_reaches_the_same_final_state() {
    let reference = World::new();
    two_entries(&reference);
    recover(&reference.ctx).unwrap();
    let expected = reference.fs.snapshot(&abs("/a")).unwrap();

    let crash_rules = [
        (FailPoint::RecoveryStarted, None),
        (FailPoint::RecoveryEntry, Some(1)),
        (FailPoint::RecoveryEntry, Some(2)),
    ];
    for (point, n) in crash_rules {
        let mut world = World::new();
        two_entries(&world);
        let rule = FailRule {
            point,
            n,
            occurrence: 0,
            action: FailAction::Crash,
        };
        world.ctx.failpoints = Arc::new(SeededFailpoints::new(FailPlan::at(7, rule)));
        assert!(recover(&world.ctx).is_err(), "{point:?}");
        world.ctx.failpoints = Arc::new(NoFailpoints);
        recover(&world.ctx).unwrap();
        let found = world.fs.snapshot(&abs("/a")).unwrap();
        assert!(
            expected.diff(&found).is_empty(),
            "{point:?}: {:?}",
            expected.diff(&found)
        );
    }

    let world = World::new();
    two_entries(&world);
    world
        .fs
        .inject(MemFault::once(
            world.blob(0, 2, 0),
            "rename",
            FsErrorKind::Io,
        ))
        .unwrap();
    let error = recover(&world.ctx).unwrap_err();
    assert_eq!(error.details["deferred"], serde_json::json!([2]));
    assert_eq!(
        world.state(0, 2),
        StateRecord::rolling_back(UndoneCause::Crash)
    );
    recover(&world.ctx).unwrap();
    let found = world.fs.snapshot(&abs("/a")).unwrap();
    assert!(
        expected.diff(&found).is_empty(),
        "{:?}",
        expected.diff(&found)
    );
}

/// Covers the case: first transaction waits for one recovery pass.
#[test]
fn first_transaction_waits_for_one_recovery_pass() {
    let world = World::new();
    overwrite_entry(&world, PreserveMode::Exchange);
    std::thread::scope(|scope| {
        for _ in 0..8 {
            scope.spawn(|| ensure_recovered(&world.ctx).unwrap());
        }
    });
    assert_rolled_back(&world);
    world.fs.seed_file(&abs("/a/g"), b"g").unwrap();
    let before = world.before("/a/g", PreserveMode::Moved, 0);
    world.write_entry(
        0,
        entry_of(
            2,
            vec![target(0, "/a/g", TargetAction::Delete, before)],
            vec![world.part(0)],
        ),
        prepared(),
        true,
    );
    ensure_recovered(&world.ctx).unwrap();
    assert!(world.marked(0, 2));
    assert_eq!(world.ctx.startup.get().map(Result::is_ok), Some(true));
}

/// Checks that unreadable log fails the gate for every caller.
#[test]
fn unreadable_log_fails_the_gate_for_every_caller() {
    let world = World::new();
    world
        .fs
        .deny_access(&world.log().pending_dir().unwrap())
        .unwrap();
    world
        .fs
        .deny_access(&world.log().ops_dir().unwrap())
        .unwrap();
    assert!(ensure_recovered(&world.ctx).is_err());
    world.fs.clear_faults();
    assert!(ensure_recovered(&world.ctx).is_err());
}

/// Checks that committed entries without markers are not read.
#[test]
fn committed_entries_without_markers_are_not_read() {
    let world = World::new();
    for op in 10..100_010 {
        world
            .fs
            .seed_dir(world.log().entry(OpId(op)).unwrap().dir())
            .unwrap();
    }
    overwrite_entry(&world, PreserveMode::Exchange);
    let outcome = recover_detailed(&world.ctx).unwrap();
    assert_eq!(outcome.states_read, 1);
    assert!(outcome.report.corrupt.is_empty());
    assert!(!world.exists(&world.log().entry(OpId(500)).unwrap().state().unwrap()));
    assert_rolled_back(&world);
}

/// Checks that unreadable markers trigger a full scan that completes rollbacks only.
#[test]
fn unreadable_markers_trigger_a_full_scan_that_completes_rollbacks_only() {
    let world = World::new();
    world.fs.seed_file(&abs("/a/g"), b"g").unwrap();
    let before = world.before("/a/g", PreserveMode::Moved, 0);
    world.write_entry(
        0,
        entry_of(
            1,
            vec![target(0, "/a/g", TargetAction::Delete, before)],
            vec![world.part(0)],
        ),
        StateRecord::rolling_back(UndoneCause::RolledBack),
        false,
    );
    world
        .fs
        .rename(
            &World::scope(1),
            &abs("/a/g"),
            &world.blob(0, 1, 0),
            RenameMode::NoReplace,
        )
        .unwrap();
    world.fs.seed_file(&abs("/a/h"), b"h").unwrap();
    let before = world.before("/a/h", PreserveMode::Moved, 0);
    world.write_entry(
        0,
        entry_of(
            2,
            vec![target(0, "/a/h", TargetAction::Delete, before)],
            vec![world.part(0)],
        ),
        prepared(),
        false,
    );
    let unfinished = world.log().entry_tmp(OpId(3)).unwrap();
    world
        .fs
        .seed_file(&unfinished.manifest().unwrap(), b"{}")
        .unwrap();
    world
        .fs
        .deny_access(&world.log().pending_dir().unwrap())
        .unwrap();
    let outcome = recover_detailed(&world.ctx).unwrap();
    assert_eq!(outcome.full_scans.len(), 1);
    assert_eq!(outcome.full_scans[0].entries, 2);
    assert_eq!(outcome.report.completed_rollbacks, vec![OpId(1)]);
    assert_eq!(outcome.report.rolled_back, vec![OpId(3)]);
    assert_eq!(outcome.unresolved, vec![OpId(2)]);
    assert_eq!(world.read("/a/g").as_deref(), Some(&b"g"[..]));
    assert_eq!(world.state(0, 2).state, EntryState::Prepared);
}

/// Checks that log with unknown format version is untouched.
#[test]
fn log_with_unknown_format_version_is_untouched() {
    let world = World::new();
    overwrite_entry(&world, PreserveMode::Exchange);
    world
        .fs
        .seed_file(&world.log().version().unwrap(), b"nurt-trash 9\n")
        .unwrap();
    let outcome = recover_detailed(&world.ctx).unwrap();
    assert_eq!(outcome.foreign, vec![world.log().root().clone()]);
    assert_eq!(world.state(0, 1).state, EntryState::Prepared);
}

/// Checks that metadata append and rename targets are rolled back.
#[test]
fn metadata_append_and_rename_targets_are_rolled_back() {
    let world = World::new();
    world.fs.seed_file(&abs("/a/m"), b"m").unwrap();
    world.fs.seed_file(&abs("/a/log"), b"abc").unwrap();
    world.fs.seed_file(&abs("/a/src"), b"source").unwrap();
    world.fs.seed_file(&abs("/a/dst"), b"destination").unwrap();
    let entry = world.log().entry(OpId(1)).unwrap();
    world.fs.seed_dir(&entry.blobs().unwrap()).ok();
    let meta = world
        .fs
        .extended_metadata(&abs("/a/m"), Follow::NoFollow)
        .unwrap();
    let meta_id = BlobId::new(TargetIndex(0), BlobRole::Previous);
    world
        .fs
        .seed_file(
            &entry.blob_meta(meta_id).unwrap(),
            &serde_json::to_vec(&meta).unwrap(),
        )
        .unwrap();
    let mut appended = world.before("/a/log", PreserveMode::Append, 1);
    appended.hash = Some(manifest::hash_bytes(b"abc"));
    let mut renamed = target(
        2,
        "/a/src",
        TargetAction::Rename {
            to: abs("/a/dst"),
            replace: true,
        },
        world.before("/a/src", PreserveMode::Rename, 2),
    );
    let mut replaced = world.before("/a/dst", PreserveMode::Moved, 2);
    replaced.blob = Some(BlobId::new(TargetIndex(2), BlobRole::Destination).content_name());
    renamed.replaced = Some(replaced);
    let targets = vec![
        target(
            0,
            "/a/m",
            TargetAction::Attributes,
            world.before("/a/m", PreserveMode::Meta, 0),
        ),
        target(1, "/a/log", TargetAction::Append, appended),
        renamed,
    ];
    world.write_entry(
        0,
        entry_of(1, targets, vec![world.part(0)]),
        prepared(),
        true,
    );
    let scope = World::scope(1);
    let change = MetaChange {
        mode: Some(0o600),
        ..MetaChange::default()
    };
    world.fs.set_meta(&scope, &abs("/a/m"), &change).unwrap();
    let mut log = world.fs.open_in_place(&scope, &abs("/a/log")).unwrap();
    log.seek(std::io::SeekFrom::End(0)).unwrap();
    log.write_all(b"def").unwrap();
    drop(log);
    let destination_blob = entry
        .blob(BlobId::new(TargetIndex(2), BlobRole::Destination))
        .unwrap();
    world
        .fs
        .rename(
            &scope,
            &abs("/a/dst"),
            &destination_blob,
            RenameMode::NoReplace,
        )
        .unwrap();
    world
        .fs
        .rename(
            &scope,
            &abs("/a/src"),
            &abs("/a/dst"),
            RenameMode::NoReplace,
        )
        .unwrap();

    recover(&world.ctx).unwrap();
    let mode = world
        .fs
        .metadata(&abs("/a/m"), Follow::NoFollow)
        .unwrap()
        .mode;
    assert_eq!(mode & 0o777, meta.basic.mode & 0o777);
    assert_eq!(world.read("/a/log").as_deref(), Some(&b"abc"[..]));
    assert_eq!(world.displaced(1, 1).as_deref(), Some(&b"abcdef"[..]));
    assert_eq!(world.read("/a/src").as_deref(), Some(&b"source"[..]));
    assert_eq!(world.read("/a/dst").as_deref(), Some(&b"destination"[..]));
    assert_eq!(world.state(0, 1), StateRecord::undone(UndoneCause::Crash));
}

/// Checks that provider value and created target are rolled back.
#[test]
fn provider_value_and_created_target_are_rolled_back() {
    let world = World::new();
    let key = ProviderKey {
        scheme: ProviderScheme("registry".to_owned()),
        segments: vec!["HKCU".to_owned(), "Software".to_owned()],
        value: Some("Setting".to_owned()),
    };
    let snapshot = ProviderSnapshot {
        key: key.clone(),
        existed: false,
        value: None,
        subtree: None,
    };
    let entry = world.log().entry(OpId(1)).unwrap();
    world.fs.seed_dir(&entry.blobs().unwrap()).ok();
    let blob_id = BlobId::new(TargetIndex(0), BlobRole::Previous);
    world
        .fs
        .seed_file(
            &entry.blob(blob_id).unwrap(),
            &serde_json::to_vec(&snapshot).unwrap(),
        )
        .unwrap();
    let mut value = target(
        0,
        "/a/unused",
        TargetAction::Modify,
        BeforeRecord {
            blob: Some(blob_id.content_name()),
            ..absent(PreserveMode::Value)
        },
    );
    value.path = TargetPath::Provider(key.clone());
    let created = absent(PreserveMode::Created);
    let targets = vec![value, target(1, "/a/new", TargetAction::Create, created)];
    world.write_entry(
        0,
        entry_of(1, targets, vec![world.part(0)]),
        prepared(),
        true,
    );
    world
        .registry
        .values
        .lock()
        .unwrap()
        .insert(key.clone(), ProviderValue::Text("changed".to_owned()));
    world.fs.seed_file(&abs("/a/new"), b"created").unwrap();
    recover(&world.ctx).unwrap();
    assert!(world.registry.values.lock().unwrap().get(&key).is_none());
    assert!(!world.exists(&abs("/a/new")));
    assert_eq!(world.displaced(1, 1).as_deref(), Some(&b"created"[..]));
}

/// Checks that superfluous marker of terminal entry is removed.
#[test]
fn superfluous_marker_of_terminal_entry_is_removed() {
    let world = World::new();
    world.write_entry(
        0,
        entry_of(1, Vec::new(), vec![world.part(0)]),
        StateRecord::undone(UndoneCause::Undo),
        true,
    );
    recover(&world.ctx).unwrap();
    assert!(!world.marked(0, 1));
    assert_eq!(world.state(0, 1), StateRecord::undone(UndoneCause::Undo));
    let kind = world
        .fs
        .metadata(
            world.log().entry(OpId(1)).unwrap().dir(),
            Follow::NoFollow,
        )
        .unwrap()
        .kind;
    assert_eq!(kind, FileKind::Directory);
}

/// Checks that prepared entry without a manifest becomes corrupt without changes.
#[test]
fn prepared_entry_without_a_manifest_becomes_corrupt_without_changes() {
    let world = World::new();
    overwrite_entry(&world, PreserveMode::Exchange);
    let manifest_path = world.log().entry(OpId(1)).unwrap().manifest().unwrap();
    world
        .fs
        .remove_file(&World::scope(1), &manifest_path)
        .unwrap();
    let report = recover(&world.ctx).unwrap();
    assert_eq!(report.corrupt, vec![OpId(1)]);
    assert_eq!(world.state(0, 1).state, EntryState::Corrupt);
    assert!(!world.marked(0, 1));
    assert_eq!(world.read("/a/f").as_deref(), Some(OLD));
    assert!(world.exists(&World::staged("/a/f", 1, 0)));
}

/// Checks that prepared entry with a truncated manifest becomes corrupt without changes.
#[test]
fn prepared_entry_with_a_truncated_manifest_becomes_corrupt_without_changes() {
    let world = World::new();
    overwrite_entry(&world, PreserveMode::Exchange);
    let manifest_path = world.log().entry(OpId(1)).unwrap().manifest().unwrap();
    let mut handle = world
        .fs
        .open_in_place(&World::scope(1), &manifest_path)
        .unwrap();
    handle.set_length(0).unwrap();
    handle.write_all(b"{\"v\":").unwrap();
    drop(handle);
    let report = recover(&world.ctx).unwrap();
    assert_eq!(report.corrupt, vec![OpId(1)]);
    assert_eq!(world.state(0, 1).state, EntryState::Corrupt);
    assert_eq!(world.read("/a/f").as_deref(), Some(OLD));
    assert!(world.exists(&World::staged("/a/f", 1, 0)));
}

/// Covers the case: started rollback with a damaged manifest becomes corrupt.
#[test]
fn started_rollback_with_a_damaged_manifest_becomes_corrupt() {
    let world = World::new();
    world.fs.seed_file(&abs("/a/f"), OLD).unwrap();
    let before = world.before("/a/f", PreserveMode::Exchange, 0);
    world.write_entry(
        0,
        entry_of(
            1,
            vec![target(0, "/a/f", TargetAction::Modify, before)],
            vec![world.part(0)],
        ),
        StateRecord::rolling_back(UndoneCause::Crash),
        true,
    );
    tamper_manifest(&world, 1);
    let report = recover(&world.ctx).unwrap();
    assert_eq!(report.corrupt, vec![OpId(1)]);
    assert!(report.completed_rollbacks.is_empty());
    assert_eq!(world.state(0, 1).state, EntryState::Corrupt);
    assert_eq!(world.read("/a/f").as_deref(), Some(OLD));
}

/// Prepared entry 1 that appended to `/a/log`, which held `abc`.
fn append_entry(world: &World) {
    world.fs.seed_file(&abs("/a/log"), b"abc").unwrap();
    let before = world.before("/a/log", PreserveMode::Append, 0);
    world.write_entry(
        0,
        entry_of(
            1,
            vec![target(0, "/a/log", TargetAction::Append, before)],
            vec![world.part(0)],
        ),
        prepared(),
        true,
    );
}

/// Covers the case: append rollback of an unchanged file changes nothing.
#[test]
fn append_rollback_of_an_unchanged_file_changes_nothing() {
    let world = World::new();
    append_entry(&world);
    let report = recover(&world.ctx).unwrap();
    assert_eq!(report.rolled_back, vec![OpId(1)]);
    assert_eq!(world.read("/a/log").as_deref(), Some(&b"abc"[..]));
    assert_eq!(world.displaced(1, 0), None);
    assert_eq!(world.state(0, 1), StateRecord::undone(UndoneCause::Crash));
}

/// Covers the case: append rollback of a shortened file marks the entry corrupt.
#[test]
fn append_rollback_of_a_shortened_file_marks_the_entry_corrupt() {
    let world = World::new();
    append_entry(&world);
    let mut handle = world
        .fs
        .open_in_place(&World::scope(1), &abs("/a/log"))
        .unwrap();
    handle.set_length(2).unwrap();
    drop(handle);
    let report = recover(&world.ctx).unwrap();
    assert_eq!(report.corrupt, vec![OpId(1)]);
    assert_eq!(world.read("/a/log").as_deref(), Some(&b"ab"[..]));
    assert_eq!(world.state(0, 1).state, EntryState::Corrupt);
}

/// Covers the case: repeated recovery changes nothing.
#[test]
fn repeated_recovery_changes_nothing() {
    let world = World::new();
    two_entries(&world);
    recover(&world.ctx).unwrap();
    let first = world.fs.snapshot(&abs("/a")).unwrap();
    let again = recover(&world.ctx).unwrap();
    assert!(again.rolled_back.is_empty(), "{again:?}");
    assert!(again.corrupt.is_empty(), "{again:?}");
    let second = world.fs.snapshot(&abs("/a")).unwrap();
    assert!(first.diff(&second).is_empty(), "{:?}", first.diff(&second));
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
