// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-trash::tx::tests
// Responsibility:   Tests of tx.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-15
// License:          see the LICENSE file or https://www.danaco-group.pl

use std::collections::BTreeSet;
use std::sync::Arc;

use nurt_contracts::bound::{BoundDocument, BoundProgram};
use nurt_contracts::config::{OverwriteStrategy, SizeSetting};
use nurt_contracts::fs::{Fs, MetaChange, ProviderKey, ProviderScheme, ProviderValue};
use nurt_contracts::log::{EntryState, ExternalChangeKind, InactiveReason, OpKind, RescueSite};
use nurt_fs::failpoint::{FailAction, FailPlan, FailRule, NoFailpoints, SeededFailpoints};

use super::*;
use crate::store::test_support::{Fixture, unflushed};

/// Builds the begin request for the command.
fn request(command: &str) -> BeginRequest {
    BeginRequest {
        kind: OpKind::command(command),
        session: None,
        program: BoundDocument::new(
            "cat-1",
            "corr-1",
            BoundProgram {
                statements: Vec::new(),
            },
        ),
        corrections: Vec::new(),
        bulk: false,
        counts_as_step: true,
        preserve_budget: None,
    }
}

/// Builds the target specification for the path and the action.
fn spec(path: &AbsPath, action: TargetAction) -> TargetSpec {
    TargetSpec {
        path: TargetPath::Fs(path.clone()),
        action,
        expect: Expect::Unchecked,
        size_hint: None,
    }
}

/// Fixture with a shared context.
struct Env {
    fixture: Fixture,
    ctx: LogCtx,
}

impl Env {
    /// Creates the environment with a new fixture.
    fn new() -> Self {
        let fixture = Fixture::new();
        let ctx = fixture.ctx();
        Self { fixture, ctx }
    }

    /// Creates the environment with an audited context.
    fn audited() -> Self {
        let fixture = Fixture::new();
        let ctx = fixture.audited_ctx();
        Self { fixture, ctx }
    }

    /// Writes `bytes` to `<volume>/<name>` outside any transaction.
    fn file(&self, relative: &str, bytes: &[u8]) -> AbsPath {
        let path = self.fixture.fs.path(relative);
        self.fixture.write(&path, bytes);
        path
    }

    /// Makes the log decline the volume `index` because of its class,
    /// while every other volume, the one of the state directory included,
    /// stays eligible.
    fn decline_volume(&self, index: usize, reason: InactiveReason) {
        *self.fixture.admission.only_volume.lock().unwrap() =
            Some(self.fixture.fs.volume_at(index).id);
        *self.fixture.admission.eligibility.lock().unwrap() = Eligibility::Inactive(reason);
    }

    /// Returns the layout of the trash directory of the volume number `volume`.
    fn layout(&self, volume: usize) -> TrashLayout {
        TrashLayout::new(self.fixture.trash_dir(volume))
    }

    /// Returns the state record of the operation on the volume.
    fn state(&self, volume: usize, op: u64) -> StateRecord {
        let entry = self.layout(volume).entry(OpId(op)).unwrap();
        manifest::read_state(&self.fixture.fs, &entry.state().unwrap()).unwrap()
    }

    /// Returns the manifest of the operation on the volume.
    fn manifest(&self, volume: usize, op: u64) -> Manifest {
        let entry = self.layout(volume).entry(OpId(op)).unwrap();
        manifest::read_manifest(&self.fixture.fs, &entry.manifest().unwrap()).unwrap()
    }

    /// Returns the path of the blob of the operation on the volume.
    fn blob(&self, volume: usize, op: u64, index: u32, role: BlobRole) -> AbsPath {
        let entry = self.layout(volume).entry(OpId(op)).unwrap();
        entry.blob(BlobId::new(TargetIndex(index), role)).unwrap()
    }

    /// Returns the pending operations of the volume.
    fn pending(&self, volume: usize) -> Vec<OpId> {
        layout::pending_entries(&self.fixture.fs, &self.layout(volume)).unwrap()
    }

    /// Returns the rows of the index.
    fn index(&self) -> Vec<IndexRow> {
        manifest::read_index(&self.fixture.fs, &self.ctx.state.index().unwrap()).unwrap()
    }

    /// Returns the content of the file.
    fn read(&self, path: &AbsPath) -> Vec<u8> {
        self.fixture.read(path)
    }

    /// Replaces the content of `path` in one committed operation.
    fn overwrite(&self, path: &AbsPath, bytes: &[u8]) -> OpHandle {
        let mut tx = begin(&self.ctx, request("write"));
        tx.preserve(&[spec(path, TargetAction::Modify)]).unwrap();
        tx.apply(TargetIndex(0), Mutation::WriteBytes(bytes.to_vec()))
            .unwrap();
        tx.commit().unwrap()
    }
}

/// Returns the position of the first log line that satisfies the predicate.
fn position(log: &[String], predicate: impl Fn(&str) -> bool) -> usize {
    log.iter()
        .position(|entry| predicate(entry))
        .unwrap_or_else(|| panic!("no matching entry in {log:#?}"))
}

/// Covers the case: overwrite of a large file exchanges names without copying.
#[test]
fn overwrite_of_a_large_file_exchanges_names_without_copying() {
    let env = Env::new();
    let path = env.fixture.fs.path("vol-a/big.bin");
    std::fs::File::create(path.as_path())
        .unwrap()
        .set_len(1 << 30)
        .unwrap();
    let handle = env.overwrite(&path, b"new");
    assert_eq!(handle.op, Some(OpId(1)));
    let outcome = &handle.targets[0];
    assert_eq!(outcome.mode, PreserveMode::Exchange);
    assert_eq!(outcome.bytes_held, 1 << 30);
    assert_eq!(env.fixture.fs.copied(), 0);
    assert_eq!(env.read(&path), b"new");
    let blob = env.blob(0, 1, 0, BlobRole::Previous);
    assert_eq!(std::fs::metadata(blob.as_path()).unwrap().len(), 1 << 30);
    assert_eq!(env.state(0, 1).state, EntryState::Committed);
    let manifest = env.manifest(0, 1);
    assert!(matches!(
        crate::integrity::verify_manifest(&manifest.encode().unwrap()),
        crate::integrity::ManifestVerdict::Intact { .. }
    ));
    assert_eq!(manifest.integrity.chain, None);
    assert!(manifest.targets[0].after.as_ref().unwrap().hash.is_some());
    assert!(env.pending(0).is_empty());
    assert_eq!(env.index().len(), 1);
    assert!(!handle.irreversible.iter().any(|entry| entry.path.is_some()));
}

/// Creates `count` small files `vol-a/bulk/f<N>.txt`.
fn bulk_files(env: &Env, count: usize) -> Vec<AbsPath> {
    std::fs::create_dir_all(env.fixture.fs.path("vol-a/bulk").as_path()).unwrap();
    (0..count)
        .map(|index| {
            let path = env.file(
                &format!("vol-a/bulk/f{index}.txt"),
                format!("old {index}\n").as_bytes(),
            );
            #[cfg(unix)]
            {
                let mut permissions = std::fs::metadata(path.as_path()).unwrap().permissions();
                std::os::unix::fs::PermissionsExt::set_mode(&mut permissions, 0o640);
                std::fs::set_permissions(path.as_path(), permissions).unwrap();
            }
            path
        })
        .collect()
}

/// Returns the permission mode of the file.
#[cfg(unix)]
fn mode_of(path: &AbsPath) -> u32 {
    std::os::unix::fs::PermissionsExt::mode(
        &std::fs::metadata(path.as_path()).unwrap().permissions(),
    ) & 0o777
}

/// Covers the case: bulk overwrite keeps small previous content in a packed manifest.
#[test]
#[allow(clippy::cognitive_complexity)] // one scenario with many checks
fn bulk_overwrite_keeps_small_previous_content_in_a_packed_manifest() {
    let env = Env::new();
    let count = manifest::PACKED_MIN_TARGETS + 4;
    let paths = bulk_files(&env, count);
    let specs: Vec<TargetSpec> = paths
        .iter()
        .map(|path| spec(path, TargetAction::Modify))
        .collect();
    let mut tx = begin(&env.ctx, request("replace"));
    let preserved = tx.preserve(&specs).unwrap();
    assert!(preserved.iter().all(|kept| kept.mode == PreserveMode::Copy));
    for (index, kept) in preserved.iter().enumerate() {
        tx.apply(
            kept.index,
            Mutation::WriteBytes(format!("new {index}\n").into_bytes()),
        )
        .unwrap();
    }
    let handle = tx.commit().unwrap();
    let op = handle.op.unwrap();
    for (index, path) in paths.iter().enumerate() {
        assert_eq!(env.read(path), format!("new {index}\n").as_bytes());
        #[cfg(unix)]
        assert_eq!(mode_of(path), 0o640);
    }
    let entry = env.layout(0).entry(op).unwrap();
    assert_eq!(
        std::fs::read_dir(entry.blobs().unwrap().as_path())
            .unwrap()
            .count(),
        0,
        "no block is written for inline content"
    );
    let bytes = manifest::read_bytes(&env.fixture.fs, &entry.manifest().unwrap()).unwrap();
    assert!(matches!(
        crate::integrity::verify_manifest(&bytes),
        crate::integrity::ManifestVerdict::Intact { .. }
    ));
    let manifest = env.manifest(0, op.0);
    assert_eq!(manifest.v, manifest::PACKED_FORMAT_VERSION);
    assert_eq!(manifest.targets.len(), count);
    for (index, record) in manifest.targets.iter().enumerate() {
        assert_eq!(
            record.before.inline.as_deref(),
            Some(format!("old {index}\n").as_bytes())
        );
        assert!(record.before.blob.is_none() && record.before.meta.is_none());
        assert_eq!(record.before.store, PreserveMode::Copy);
    }
    assert_eq!(env.state(0, op.0).state, EntryState::Committed);
}

/// Covers the case: rollback of a bulk overwrite restores inline content and permissions.
#[test]
fn rollback_of_a_bulk_overwrite_restores_inline_content_and_permissions() {
    let env = Env::new();
    let paths = bulk_files(&env, BATCH_MIN_TARGETS + 6);
    let specs: Vec<TargetSpec> = paths
        .iter()
        .map(|path| spec(path, TargetAction::Modify))
        .collect();
    let mut tx = begin(&env.ctx, request("replace"));
    let preserved = tx.preserve(&specs).unwrap();
    for kept in &preserved {
        tx.apply(kept.index, Mutation::WriteBytes(b"replaced\n".to_vec()))
            .unwrap();
    }
    assert_eq!(env.read(&paths[0]), b"replaced\n");
    tx.rollback(RollbackReason::ValidateFailed).unwrap();
    for (index, path) in paths.iter().enumerate() {
        assert_eq!(env.read(path), format!("old {index}\n").as_bytes());
        #[cfg(unix)]
        assert_eq!(mode_of(path), 0o640);
    }
    assert_eq!(env.state(0, 1).state, EntryState::Undone);
    assert!(env.pending(0).is_empty());
}

/// Covers the case: failed flush before the commit rolls the bulk operation back.
#[test]
fn failed_flush_before_the_commit_rolls_the_bulk_operation_back() {
    let env = Env::new();
    let paths = bulk_files(&env, BATCH_MIN_TARGETS + 2);
    let specs: Vec<TargetSpec> = paths
        .iter()
        .map(|path| spec(path, TargetAction::Modify))
        .collect();
    let mut tx = begin(&env.ctx, request("replace"));
    let preserved = tx.preserve(&specs).unwrap();
    for kept in &preserved {
        tx.apply(kept.index, Mutation::WriteBytes(b"replaced\n".to_vec()))
            .unwrap();
    }
    // The directory flush of the deferred changes is the first flush of the
    // directory of the targets: no change was made durable before the commit.
    env.fixture
        .fs
        .fail("sync_dir", "vol-a/bulk", FsErrorKind::Io);
    tx.commit().unwrap_err();
    for (index, path) in paths.iter().enumerate() {
        assert_eq!(env.read(path), format!("old {index}\n").as_bytes());
    }
    assert_eq!(env.state(0, 1).state, EntryState::Undone);
    assert!(env.pending(0).is_empty());
    assert!(env.index().is_empty());
}

/// Covers the case: small operations keep the block per file layout.
#[test]
fn small_operations_keep_the_block_per_file_layout() {
    let env = Env::new();
    let paths = bulk_files(&env, INLINE_MIN_TARGETS - 1);
    let specs: Vec<TargetSpec> = paths
        .iter()
        .map(|path| spec(path, TargetAction::Modify))
        .collect();
    let mut tx = begin(&env.ctx, request("replace"));
    let preserved = tx.preserve(&specs).unwrap();
    assert!(
        preserved
            .iter()
            .all(|kept| kept.mode == PreserveMode::Exchange)
    );
    for kept in &preserved {
        tx.apply(kept.index, Mutation::WriteBytes(b"new\n".to_vec()))
            .unwrap();
    }
    let op = tx.commit().unwrap().op.unwrap();
    let manifest = env.manifest(0, op.0);
    assert_eq!(manifest.v, manifest::FORMAT_VERSION);
    assert!(
        manifest
            .targets
            .iter()
            .all(|record| record.before.inline.is_none() && record.before.blob.is_some())
    );
}

/// Covers the case: consecutive entries are chained through the index.
#[test]
fn consecutive_entries_are_chained_through_the_index() {
    let env = Env::new();
    let path = env.file("vol-a/a.txt", b"one");
    env.overwrite(&path, b"two");
    env.overwrite(&path, b"three");
    let rows = env.index();
    assert_eq!(rows.len(), 2);
    assert_eq!(env.manifest(0, 2).integrity.chain, rows[0].digest());
    assert_eq!(
        rows[1].digest(),
        env.manifest(0, 2).integrity.manifest_sha256
    );
}

/// Covers the case: exchange unsupported falls back to a hard link.
#[test]
fn exchange_unsupported_falls_back_to_a_hard_link() {
    let env = Env::new();
    env.fixture
        .fs
        .configure(0, |volume| volume.features.exchange = false);
    let path = env.file("vol-a/a.txt", b"old content");
    let handle = env.overwrite(&path, b"new");
    assert_eq!(handle.targets[0].mode, PreserveMode::Hardlink);
    assert_eq!(handle.targets[0].bytes_held, 11);
    assert_eq!(
        env.read(&env.blob(0, 1, 0, BlobRole::Previous)),
        b"old content"
    );
    assert_eq!(env.fixture.fs.copied(), 0);
}

/// Covers the case: windows style volume replaces with a backup name.
#[test]
fn windows_style_volume_replaces_with_a_backup_name() {
    let env = Env::new();
    env.fixture.fs.configure(0, |volume| {
        volume.features.exchange = false;
        volume.features.hardlink = false;
        volume.features.replace_with_backup = true;
    });
    let path = env.file("vol-a/a.txt", b"old");
    let handle = env.overwrite(&path, b"new");
    assert_eq!(handle.targets[0].mode, PreserveMode::ReplaceBackup);
    assert_eq!(env.read(&env.blob(0, 1, 0, BlobRole::Previous)), b"old");
}

/// Covers the case: incomplete metadata transfer skips the exchange and writes in place.
#[test]
fn incomplete_metadata_transfer_skips_the_exchange_and_writes_in_place() {
    for reflink in [false, true] {
        let env = Env::new();
        env.fixture
            .fs
            .configure(0, |volume| volume.features.reflink = reflink);
        env.fixture
            .fs
            .refuse_meta(&["account", "xattr:security.selinux"]);
        let path = env.file("vol-a/a.txt", b"old");
        let inode = std::fs::metadata(path.as_path()).unwrap();
        let handle = env.overwrite(&path, b"new");
        let expected = if reflink {
            PreserveMode::Clone
        } else {
            PreserveMode::Copy
        };
        assert_eq!(handle.targets[0].mode, expected);
        assert_eq!(env.read(&path), b"new");
        assert_eq!(env.read(&env.blob(0, 1, 0, BlobRole::Previous)), b"old");
        use crate::store::test_support::file_ino;
        assert_eq!(
            file_ino(&std::fs::metadata(path.as_path()).unwrap()),
            file_ino(&inode)
        );
        assert!(env.manifest(0, 1).targets[0].in_place);
    }
}

/// Covers the case: changed account after replacement reverts to a copy.
#[test]
fn changed_account_after_replacement_reverts_to_a_copy() {
    let env = Env::new();
    env.fixture.fs.configure(0, |volume| {
        volume.features.exchange = false;
        volume.features.hardlink = false;
        volume.features.replace_with_backup = true;
    });
    let path = env.file("vol-a/a.txt", b"old");
    env.fixture.fs.set_sid(&path, "S-1-5-21-1001");
    env.fixture.fs.transfer_sid(false);
    let handle = env.overwrite(&path, b"new");
    assert_eq!(handle.targets[0].mode, PreserveMode::Copy);
    assert_eq!(env.read(&path), b"new");
    assert_eq!(env.read(&env.blob(0, 1, 0, BlobRole::Previous)), b"old");
    let account = env
        .fixture
        .fs
        .extended_metadata(&path, Follow::NoFollow)
        .unwrap()
        .account_sid;
    assert_eq!(account.as_deref(), Some("S-1-5-21-1001"));
}

/// Covers the case: clone or copy strategy clones or copies before the change.
#[test]
fn clone_or_copy_strategy_clones_or_copies_before_the_change() {
    for (reflink, mode) in [(true, PreserveMode::Clone), (false, PreserveMode::Copy)] {
        let mut env = Env::new();
        env.ctx.settings.overwrite = OverwriteStrategy::CloneOrCopy;
        env.fixture
            .fs
            .configure(0, |volume| volume.features.reflink = reflink);
        let path = env.file("vol-a/a.txt", b"old!");
        let handle = env.overwrite(&path, b"new");
        assert_eq!(handle.targets[0].mode, mode);
        assert_eq!(handle.targets[0].bytes_held, 4);
        let copied = if reflink { 0 } else { 4 };
        assert_eq!(env.fixture.fs.copied(), copied);
        assert_eq!(env.read(&env.blob(0, 1, 0, BlobRole::Previous)), b"old!");
        assert_eq!(env.read(&path), b"new");
    }
}

/// Covers the case: lack of space for a copy overwrites without preservation.
#[test]
fn lack_of_space_for_a_copy_overwrites_without_preservation() {
    let env = Env::new();
    env.fixture.fs.configure(0, |volume| {
        volume.features.exchange = false;
        volume.features.hardlink = false;
    });
    let path = env.file("vol-a/a.txt", b"old");
    env.fixture
        .fs
        .fail_always("copy_file", "a.txt", FsErrorKind::NoSpace);
    let handle = env.overwrite(&path, b"new");
    assert_eq!(handle.targets[0].mode, PreserveMode::None);
    assert_eq!(
        handle.targets[0].irreversible,
        Some(Irreversible::NoSpaceForCopy)
    );
    assert_eq!(handle.irreversible[0].reason, Irreversible::NoSpaceForCopy);
    assert_eq!(env.read(&path), b"new");
}

/// Checks that file with several links is written in place.
#[test]
fn file_with_several_links_is_written_in_place() {
    let env = Env::new();
    let path = env.file("vol-a/a.txt", b"old");
    let other = env.fixture.fs.path("vol-a/other.txt");
    std::fs::hard_link(path.as_path(), other.as_path()).unwrap();
    let handle = env.overwrite(&path, b"new");
    assert_eq!(handle.targets[0].mode, PreserveMode::Copy);
    assert_eq!(env.read(&other), b"new");
    assert!(matches!(
        handle.notable.as_slice(),
        [LogNotable::HardlinkSetPreserved { .. }]
    ));
    env.fixture
        .fs
        .fail_always("copy_file", "a.txt", FsErrorKind::NoSpace);
    let handle = env.overwrite(&path, b"newer");
    assert_eq!(handle.targets[0].mode, PreserveMode::None);
    assert_eq!(env.read(&other), b"newer");
}

/// Covers the case: writes through a handle opened before the exchange change the blob.
#[test]
fn writes_through_a_handle_opened_before_the_exchange_change_the_blob() {
    let env = Env::new();
    let path = env.file("vol-a/a.txt", b"old");
    let mut etag = env.fixture.fs.etag(&path, Follow::NoFollow).unwrap();
    etag.hash = Some(manifest::hash_bytes(b"old"));
    env.fixture.fs.write_after_exchange(&path, b"+late");
    let mut tx = begin(&env.ctx, request("write"));
    let mut target = spec(&path, TargetAction::Modify);
    target.expect = Expect::Etag(etag);
    let preserved = tx.preserve(&[target]).unwrap();
    assert_eq!(preserved[0].before.hash, Some(manifest::hash_bytes(b"old")));
    tx.apply(TargetIndex(0), Mutation::WriteBytes(b"new".to_vec()))
        .unwrap();
    tx.commit().unwrap();
    assert_eq!(
        env.read(&env.blob(0, 1, 0, BlobRole::Previous)),
        b"old+late"
    );
    assert_eq!(
        env.manifest(0, 1).targets[0].before.hash,
        Some(manifest::hash_bytes(b"old"))
    );
}

/// Covers the case: append records length and prefix hash and rolls back by truncation.
#[test]
fn append_records_length_and_prefix_hash_and_rolls_back_by_truncation() {
    let env = Env::new();
    let path = env.file("vol-a/log.txt", b"abc");
    let mut tx = begin(&env.ctx, request("write"));
    let preserved = tx.preserve(&[spec(&path, TargetAction::Append)]).unwrap();
    assert_eq!(preserved[0].mode, PreserveMode::Append);
    assert_eq!(preserved[0].before.size, Some(3));
    assert_eq!(preserved[0].before.hash, Some(manifest::hash_bytes(b"abc")));
    let applied = tx
        .apply(TargetIndex(0), Mutation::AppendBytes(b"def".to_vec()))
        .unwrap();
    assert_eq!(applied.after.hash, Some(manifest::hash_bytes(b"abcdef")));
    tx.rollback(RollbackReason::Cancelled).unwrap();
    assert_eq!(env.read(&path), b"abc");
    assert_eq!(
        env.state(0, 1),
        StateRecord::undone(UndoneCause::RolledBack)
    );
}

/// Covers the case: prepend is recorded as an overwrite.
#[test]
fn prepend_is_recorded_as_an_overwrite() {
    let env = Env::new();
    let path = env.file("vol-a/a.txt", b"body");
    let handle = env.overwrite(&path, b"head body");
    assert_eq!(handle.targets[0].mode, PreserveMode::Exchange);
    assert_eq!(env.read(&path), b"head body");
}

/// Checks that a directory that a build recreates is removed without a copy
/// in the trash and the result says so, while another directory is kept.
#[test]
fn a_reproducible_directory_is_removed_without_a_copy_in_the_trash() {
    let env = Env::new();
    let dependencies = env.fixture.fs.path("vol-a/proj/node_modules");
    let data = env.fixture.fs.path("vol-a/proj/data");
    for (directory, name, content) in [
        (&dependencies, "index.js", &b"module"[..]),
        (&data, "notes.txt", &b"notes"[..]),
    ] {
        std::fs::create_dir_all(directory.as_path()).unwrap();
        std::fs::write(directory.as_path().join(name), content).unwrap();
    }
    let mut tx = begin(&env.ctx, request("remove"));
    tx.preserve(&[
        spec(&dependencies, TargetAction::Delete),
        spec(&data, TargetAction::Delete),
    ])
    .unwrap();
    tx.apply(TargetIndex(0), Mutation::Remove).unwrap();
    tx.apply(TargetIndex(1), Mutation::Remove).unwrap();
    let handle = tx.commit().unwrap();
    assert!(!env.fixture.exists(&dependencies) && !env.fixture.exists(&data));
    assert_eq!(handle.targets[0].mode, PreserveMode::None);
    assert_eq!(
        handle.targets[0].irreversible,
        Some(Irreversible::PreviousContentNotKept)
    );
    assert_eq!(handle.targets[1].mode, PreserveMode::Moved);
    assert_eq!(handle.irreversible.len(), 1);
    let detail = handle.irreversible[0].detail.as_deref().unwrap();
    assert!(detail.contains("can be recreated by the build"), "{detail}");
    assert!(detail.contains("node_modules"), "{detail}");
}

/// Covers the case: deletion moves a file or a whole tree with one rename.
#[test]
fn deletion_moves_a_file_or_a_whole_tree_with_one_rename() {
    let env = Env::new();
    let file = env.file("vol-a/a.txt", b"data");
    let tree = env.fixture.fs.path("vol-a/tree");
    for dir in 0..10 {
        let sub = tree.as_path().join(format!("d{dir}"));
        std::fs::create_dir_all(&sub).unwrap();
        for name in 0..100 {
            std::fs::write(sub.join(format!("f{name}")), b"x").unwrap();
        }
    }
    env.fixture.fs.clear_log();
    let mut tx = begin(&env.ctx, request("remove"));
    tx.preserve(&[
        spec(&file, TargetAction::Delete),
        spec(&tree, TargetAction::Delete),
    ])
    .unwrap();
    tx.apply(TargetIndex(0), Mutation::Remove).unwrap();
    tx.apply(TargetIndex(1), Mutation::Remove).unwrap();
    let handle = tx.commit().unwrap();
    assert!(handle.targets.iter().all(|t| t.mode == PreserveMode::Moved));
    assert_eq!(handle.targets[0].bytes_held, 4);
    assert!(!env.fixture.exists(&file) && !env.fixture.exists(&tree));
    let tree_renames = env
        .fixture
        .fs
        .log()
        .iter()
        .filter(|entry| entry.starts_with("rename ") && entry.contains("/tree"))
        .count();
    assert_eq!(tree_renames, 1);
    assert_eq!(env.fixture.fs.copied(), 0);
    let blobs = env.layout(0).entry(OpId(1)).unwrap().blobs().unwrap();
    assert!(
        env.fixture
            .names(&blobs)
            .iter()
            .all(|name| !name.ends_with(".tree"))
    );
    assert_eq!(
        env.fixture
            .names(&env.blob(0, 1, 1, BlobRole::Previous))
            .len(),
        10
    );
}

/// Checks that deleting a file with other names holds no bytes.
#[test]
fn deleting_a_file_with_other_names_holds_no_bytes() {
    let env = Env::new();
    let path = env.file("vol-a/a.txt", b"shared");
    std::fs::hard_link(path.as_path(), env.fixture.fs.path("vol-a/b.txt").as_path()).unwrap();
    let mut tx = begin(&env.ctx, request("remove"));
    tx.preserve(&[spec(&path, TargetAction::Delete)]).unwrap();
    tx.apply(TargetIndex(0), Mutation::Remove).unwrap();
    let handle = tx.commit().unwrap();
    assert_eq!(handle.targets[0].bytes_held, 0);
    assert!(matches!(
        handle.notable.as_slice(),
        [LogNotable::SharedData { .. }]
    ));
}

/// Covers the case: creation metadata rename and truncation use their modes.
#[test]
fn creation_metadata_rename_and_truncation_use_their_modes() {
    let env = Env::new();
    let created = env.fixture.fs.path("vol-a/new.txt");
    let dir = env.fixture.fs.path("vol-a/newdir");
    let meta = env.file("vol-a/meta.txt", b"m");
    let from = env.file("vol-a/from.txt", b"from");
    let to = env.file("vol-a/to.txt", b"to");
    let truncated = env.file("vol-a/trunc.txt", b"123456");
    let mut tx = begin(&env.ctx, request("mixed"));
    let mut create = spec(&created, TargetAction::Create);
    create.expect = Expect::Absent;
    let preserved = tx
        .preserve(&[
            create,
            spec(&dir, TargetAction::Create),
            spec(&meta, TargetAction::Attributes),
            spec(
                &from,
                TargetAction::Rename {
                    to: to.clone(),
                    replace: true,
                },
            ),
            spec(&truncated, TargetAction::Truncate),
        ])
        .unwrap();
    let modes: Vec<PreserveMode> = preserved.iter().map(|p| p.mode).collect();
    assert_eq!(
        modes,
        [
            PreserveMode::Created,
            PreserveMode::Created,
            PreserveMode::Meta,
            PreserveMode::Rename,
            PreserveMode::Exchange
        ]
    );
    tx.apply(TargetIndex(0), Mutation::WriteBytes(b"c".to_vec()))
        .unwrap();
    tx.apply(TargetIndex(1), Mutation::CreateDir { mode: 0o755 })
        .unwrap();
    let change = MetaChange {
        mode: Some(0o600),
        ..MetaChange::default()
    };
    tx.apply(TargetIndex(2), Mutation::SetMeta(change)).unwrap();
    tx.apply(TargetIndex(3), Mutation::Rename).unwrap();
    tx.apply(TargetIndex(4), Mutation::SetLength(2)).unwrap();
    tx.commit().unwrap();
    assert_eq!(env.read(&created), b"c");
    assert!(env.fixture.exists(&dir));
    assert_eq!(env.read(&to), b"from");
    assert_eq!(env.read(&env.blob(0, 1, 3, BlobRole::Destination)), b"to");
    assert_eq!(env.read(&truncated), b"12");
    let manifest = env.manifest(0, 1);
    let renamed = manifest.target(TargetIndex(3), TargetRole::Whole).unwrap();
    assert_eq!(
        renamed.replaced.as_ref().unwrap().store,
        PreserveMode::Moved
    );
    let meta_blob = env.layout(0).entry(OpId(1)).unwrap();
    let meta_blob = meta_blob
        .blob_meta(BlobId::new(TargetIndex(2), BlobRole::Previous))
        .unwrap();
    assert!(manifest::read_meta(&env.fixture.fs, &meta_blob).is_ok());
}

/// Covers the case: rollback restores created renamed and attribute targets.
#[test]
fn rollback_restores_created_renamed_and_attribute_targets() {
    let env = Env::new();
    let created = env.fixture.fs.path("vol-a/new.txt");
    let meta = env.file("vol-a/meta.txt", b"m");
    crate::store::test_support::set_path_mode(meta.as_path(), 0o644).unwrap();
    let from = env.file("vol-a/from.txt", b"from");
    let to = env.file("vol-a/to.txt", b"to");
    let mut tx = begin(&env.ctx, request("mixed"));
    tx.preserve(&[
        spec(&created, TargetAction::Create),
        spec(&meta, TargetAction::Attributes),
        spec(
            &from,
            TargetAction::Rename {
                to: to.clone(),
                replace: true,
            },
        ),
    ])
    .unwrap();
    tx.apply(TargetIndex(0), Mutation::WriteBytes(b"c".to_vec()))
        .unwrap();
    let change = MetaChange {
        mode: Some(0o600),
        ..MetaChange::default()
    };
    tx.apply(TargetIndex(1), Mutation::SetMeta(change)).unwrap();
    tx.apply(TargetIndex(2), Mutation::Rename).unwrap();
    let report = tx.rollback(RollbackReason::ValidateFailed).unwrap();
    assert_eq!(report.restored.len(), 3);
    assert!(!env.fixture.exists(&created));
    assert_eq!(env.read(&from), b"from");
    assert_eq!(env.read(&to), b"to");
    let mode = env
        .fixture
        .fs
        .metadata(&meta, Follow::NoFollow)
        .unwrap()
        .mode;
    assert_eq!(mode, 0o644);
    assert_eq!(
        env.state(0, 1),
        StateRecord::undone(UndoneCause::ValidateFailed)
    );
}

/// Covers the case: provider values are snapshotted and restored.
#[test]
fn provider_values_are_snapshotted_and_restored() {
    let env = Env::new();
    let key = |scheme: &str| ProviderKey {
        scheme: ProviderScheme(scheme.to_owned()),
        segments: vec!["HKCU".to_owned(), "Software".to_owned()],
        value: Some("Theme".to_owned()),
    };
    env.fixture
        .registry
        .values
        .lock()
        .unwrap()
        .insert(key("registry"), ProviderValue::Text("dark".to_owned()));
    let refs = Arc::new(crate::store::test_support::MemProvider::new("gitref"));
    let mut ctx = env.fixture.ctx();
    ctx.providers.push(refs.clone());
    let target = |scheme: &str| TargetSpec {
        path: TargetPath::Provider(key(scheme)),
        action: TargetAction::Modify,
        expect: Expect::Unchecked,
        size_hint: None,
    };
    let mut tx = begin(&ctx, request("registry.set"));
    let preserved = tx
        .preserve(&[target("registry"), target("gitref")])
        .unwrap();
    assert_eq!(preserved[0].mode, PreserveMode::Value);
    assert_eq!(preserved[1].mode, PreserveMode::Ref);
    let value = ProviderValue::Text("light".to_owned());
    tx.apply(TargetIndex(0), Mutation::ProviderSet(value.clone()))
        .unwrap();
    tx.apply(TargetIndex(1), Mutation::ProviderSet(value.clone()))
        .unwrap();
    assert!(env.fixture.exists(&env.blob(0, 1, 0, BlobRole::Previous)));
    tx.rollback(RollbackReason::Cancelled).unwrap();
    let values = env.fixture.registry.values.lock().unwrap();
    assert_eq!(
        values.get(&key("registry")),
        Some(&ProviderValue::Text("dark".to_owned()))
    );
    assert!(refs.values.lock().unwrap().is_empty());
}

/// Covers the case: external writes are copied before and observed after.
#[test]
fn external_writes_are_copied_before_and_observed_after() {
    let env = Env::new();
    let db = env.file("vol-a/db.sqlite", b"old db");
    let untouched = env.file("vol-a/untouched", b"same");
    let mut tx = begin(&env.ctx, request("sql.exec"));
    let preserved = tx
        .preserve(&[
            spec(&db, TargetAction::ExternalWrite),
            spec(&untouched, TargetAction::ExternalWrite),
        ])
        .unwrap();
    assert_eq!(preserved[0].mode, PreserveMode::Copy);
    env.fixture.write(&db, b"new db");
    let scanned = env.file("vol-a/scanned", b"made by a program");
    let applied = tx
        .observe_external(&[
            ExternalChange {
                path: db.clone(),
                kind: ExternalChangeKind::Modified,
                declared: Some(TargetIndex(0)),
            },
            ExternalChange {
                path: scanned,
                kind: ExternalChangeKind::Modified,
                declared: None,
            },
        ])
        .unwrap();
    assert_eq!(applied[0].after.hash, Some(manifest::hash_bytes(b"new db")));
    let handle = tx.commit().unwrap();
    assert_eq!(handle.targets.len(), 1);
    assert_eq!(
        handle.irreversible[0].reason,
        Irreversible::PreviousContentNotKept
    );
    assert_eq!(env.read(&env.blob(0, 1, 0, BlobRole::Previous)), b"old db");
    assert!(!env.fixture.exists(&env.blob(0, 1, 1, BlobRole::Previous)));
}

/// Covers the case: a rollback puts back the external write that a program
/// changed and neither rewrites nor reports the one it did not touch.
#[test]
fn a_rollback_restores_only_the_external_writes_that_changed() {
    let env = Env::new();
    let db = env.file("vol-a/db.sqlite", b"old db");
    let untouched = env.file("vol-a/untouched", b"same");
    let mut tx = begin(&env.ctx, request("run"));
    tx.preserve(&[
        spec(&db, TargetAction::ExternalWrite),
        spec(&untouched, TargetAction::ExternalWrite),
    ])
    .unwrap();
    env.fixture.write(&db, b"a new and longer db");
    let report = tx.rollback(RollbackReason::TargetFailed).unwrap();
    assert_eq!(report.restored.len(), 1);
    assert!(report.failed.is_empty());
    assert_eq!(env.read(&db), b"old db");
    assert_eq!(env.read(&untouched), b"same");
}

/// Covers the case: a program that rewrites a file with the same size and
/// puts its modification time back (`cp -p`, `touch -r`, `rsync -t`) does not
/// hide the change from a rollback: the content decides.
#[test]
fn a_rollback_restores_an_external_write_that_kept_the_size_and_the_time() {
    let env = Env::new();
    let kept = env.file("vol-a/kept-time", b"same");
    let modified = std::fs::metadata(kept.as_path())
        .unwrap()
        .modified()
        .unwrap();
    let mut tx = begin(&env.ctx, request("run"));
    tx.preserve(&[spec(&kept, TargetAction::ExternalWrite)])
        .unwrap();
    env.fixture.write(&kept, b"diff");
    std::fs::File::options()
        .write(true)
        .open(kept.as_path())
        .unwrap()
        .set_modified(modified)
        .unwrap();
    let report = tx.rollback(RollbackReason::TargetFailed).unwrap();
    assert_eq!(report.restored.len(), 1);
    assert_eq!(env.read(&kept), b"same");
}

/// Covers the case: kept content that cannot be read does not let the size
/// and the time decide; the target is restored or reported as not restored,
/// never skipped as untouched.
#[test]
fn a_rollback_does_not_skip_an_external_write_whose_kept_content_is_unreadable() {
    let env = Env::new();
    let before = vec![b'a'; 256 * 1024];
    let kept = env.file("vol-a/kept-unreadable", &before);
    let modified = std::fs::metadata(kept.as_path())
        .unwrap()
        .modified()
        .unwrap();
    let mut tx = begin(&env.ctx, request("run"));
    tx.preserve(&[spec(&kept, TargetAction::ExternalWrite)])
        .unwrap();
    let blob = env.blob(0, 1, 0, BlobRole::Previous);
    if env.fixture.exists(&blob) {
        std::fs::remove_file(blob.as_path()).unwrap();
    }
    env.fixture.write(&kept, &vec![b'b'; 256 * 1024]);
    std::fs::File::options()
        .write(true)
        .open(kept.as_path())
        .unwrap()
        .set_modified(modified)
        .unwrap();
    let report = tx.rollback(RollbackReason::TargetFailed).unwrap();
    assert_eq!(report.restored.len() + report.failed.len(), 1);
}

/// Covers the case: an undeclared created entry is not irreversible.
#[test]
fn an_undeclared_created_entry_is_not_irreversible() {
    let env = Env::new();
    let made = env.file("vol-a/made", b"made by a program");
    let mut tx = begin(&env.ctx, request("run"));
    tx.observe_external(&[ExternalChange {
        path: made,
        kind: ExternalChangeKind::Created,
        declared: None,
    }])
    .unwrap();
    let handle = tx.commit().unwrap();
    assert!(handle.irreversible.is_empty());
}

/// Covers the case: operation with markers only gets an entry at commit.
#[test]
fn operation_with_markers_only_gets_an_entry_at_commit() {
    let env = Env::new();
    let mut tx = begin(&env.ctx, request("http.request"));
    assert_eq!(tx.op(), None);
    tx.mark_irreversible(IrreversibleEntry::new(Irreversible::Network));
    tx.record_exempt(ExemptWrite::ObjectStore {
        repo: env.fixture.fs.path("vol-a"),
    });
    let handle = tx.commit().unwrap();
    assert_eq!(handle.op, Some(OpId(1)));
    assert_eq!(handle.irreversible[0].reason, Irreversible::Network);
    assert_eq!(env.state(0, 1).state, EntryState::Committed);
    assert_eq!(env.manifest(0, 1).irreversible.len(), 1);
    assert_eq!(env.index()[0].parts.len(), 1);
    let empty = begin(&env.ctx, request("noop")).commit().unwrap();
    assert_eq!(empty.op, None);
}

/// Covers the case: special files are never preserved.
#[test]
fn special_files_are_never_preserved() {
    let env = Env::new();
    let path = env.file("vol-a/fifo", b"");
    env.fixture.fs.mark_special(&path);
    let mut tx = begin(&env.ctx, request("write"));
    let preserved = tx.preserve(&[spec(&path, TargetAction::Modify)]).unwrap();
    assert_eq!(preserved[0].mode, PreserveMode::None);
    assert_eq!(preserved[0].irreversible, Some(Irreversible::SpecialFile));
}

/// Checks that a removed special file is moved into the trash.
#[test]
fn a_removed_special_file_is_moved_into_the_log() {
    let env = Env::new();
    let path = env.file("vol-a/fifo", b"");
    env.fixture.fs.mark_special(&path);
    let mut tx = begin(&env.ctx, request("remove"));
    let preserved = tx.preserve(&[spec(&path, TargetAction::Delete)]).unwrap();
    assert_eq!(preserved[0].mode, PreserveMode::Moved);
    assert_eq!(preserved[0].irreversible, None);
    tx.apply(TargetIndex(0), Mutation::Remove).unwrap();
    let handle = tx.commit().unwrap();
    assert!(handle.irreversible.is_empty());
    assert!(!env.fixture.exists(&path));
    let kept = env.blob(0, 1, 0, BlobRole::Previous);
    assert!(env.fixture.exists(&kept));
}

/// Covers the case: operation on two volumes has one number and commits after all changes.
#[test]
fn operation_on_two_volumes_has_one_number_and_commits_after_all_changes() {
    let env = Env::new();
    let a = env.file("vol-a/a.txt", b"a");
    let b = env.file("vol-b/b.txt", b"b");
    env.fixture.fs.clear_log();
    let mut tx = begin(&env.ctx, request("replace"));
    tx.preserve(&[
        spec(&a, TargetAction::Modify),
        spec(&b, TargetAction::Modify),
    ])
    .unwrap();
    tx.apply(TargetIndex(0), Mutation::WriteBytes(b"A".to_vec()))
        .unwrap();
    tx.apply(TargetIndex(1), Mutation::WriteBytes(b"B".to_vec()))
        .unwrap();
    let handle = tx.commit().unwrap();
    assert_eq!(handle.op, Some(OpId(1)));
    for volume in 0..2 {
        let manifest = env.manifest(volume, 1);
        assert_eq!(manifest.parts.len(), 2);
        assert_eq!(manifest.targets.len(), 1);
        assert_eq!(env.state(volume, 1).state, EntryState::Committed);
    }
    assert_eq!(env.index()[0].parts.len(), 2);
    let log = env.fixture.fs.log();
    let last_change = log
        .iter()
        .rposition(|entry| entry.starts_with("exchange "))
        .unwrap();
    let first_commit = position(&log, |e| e.starts_with("rename ") && e.ends_with("/STATE"));
    assert!(last_change < first_commit);
    let manifests_final = log
        .iter()
        .rposition(|e| e.starts_with("rename ") && e.ends_with("/op.json"))
        .unwrap();
    assert!(manifests_final < first_commit);
}

/// Checks that overlay lower layer is preserved by copy.
#[test]
fn overlay_lower_layer_is_preserved_by_copy() {
    let env = Env::new();
    let dir = env.fixture.fs.path("vol-a/lower");
    std::fs::create_dir(dir.as_path()).unwrap();
    std::fs::write(dir.as_path().join("f"), b"lower").unwrap();
    env.fixture.fs.lower_layer(&dir);
    let mut tx = begin(&env.ctx, request("remove"));
    tx.preserve(&[spec(&dir, TargetAction::Delete)]).unwrap();
    tx.apply(TargetIndex(0), Mutation::Remove).unwrap();
    let handle = tx.commit().unwrap();
    assert_eq!(handle.targets[0].mode, PreserveMode::Copy);
    assert!(matches!(
        handle.notable.as_slice(),
        [LogNotable::CrossDeviceCopy { .. }]
    ));
    assert!(!env.fixture.exists(&dir));
    let blob = env.blob(0, 1, 0, BlobRole::Previous);
    assert_eq!(std::fs::read(blob.as_path().join("f")).unwrap(), b"lower");

    std::fs::create_dir(dir.as_path()).unwrap();
    std::fs::write(dir.as_path().join("f"), b"lower").unwrap();
    env.fixture.fs.fail("copy_file", "/f", FsErrorKind::NoSpace);
    let mut tx = begin(&env.ctx, request("remove"));
    tx.preserve(&[spec(&dir, TargetAction::Delete)]).unwrap();
    tx.apply(TargetIndex(0), Mutation::Remove).unwrap();
    let handle = tx.commit().unwrap();
    // The log had no space for the copy; the tree went to the other
    // volume and the entry names it.
    assert_eq!(handle.targets[0].irreversible, None);
    assert_eq!(handle.targets[0].mode, PreserveMode::Copy);
    let [
        LogNotable::PreviousContentRelocated {
            site: RescueSite::OtherVolume,
            location: Some(location),
            ..
        },
    ] = handle.notable.as_slice()
    else {
        panic!("{:?}", handle.notable);
    };
    assert_eq!(
        std::fs::read(std::path::Path::new(location).join("f")).unwrap(),
        b"lower"
    );
    assert!(!env.fixture.exists(&dir));
}

/// Checks that move across volumes records source and destination in their trashes.
#[test]
fn move_across_volumes_records_source_and_destination_in_their_trashes() {
    let env = Env::new();
    let from = env.file("vol-a/x.txt", b"moved");
    let to = env.fixture.fs.path("vol-b/y.txt");
    let mut tx = begin(&env.ctx, request("move"));
    tx.preserve(&[spec(
        &from,
        TargetAction::Rename {
            to: to.clone(),
            replace: false,
        },
    )])
    .unwrap();
    tx.apply(TargetIndex(0), Mutation::Rename).unwrap();
    tx.commit().unwrap();
    assert_eq!(env.read(&to), b"moved");
    assert!(!env.fixture.exists(&from));
    let source = env.manifest(0, 1);
    let source = source.target(TargetIndex(0), TargetRole::Source).unwrap();
    assert_eq!(source.before.store, PreserveMode::Moved);
    let destination = env.manifest(1, 1);
    let destination = destination
        .target(TargetIndex(0), TargetRole::Destination)
        .unwrap();
    assert_eq!(destination.before.store, PreserveMode::Created);
    assert_eq!(env.read(&env.blob(0, 1, 0, BlobRole::Previous)), b"moved");
}

/// Covers the case: stale target rolls back without a new entry.
#[test]
fn stale_target_rolls_back_without_a_new_entry() {
    let env = Env::new();
    let a = env.file("vol-a/a.txt", b"a");
    let b = env.file("vol-a/b.txt", b"b");
    let mut tx = begin(&env.ctx, request("write"));
    let mut stale_spec = spec(&b, TargetAction::Modify);
    let mut etag = env.fixture.fs.etag(&b, Follow::NoFollow).unwrap();
    etag.hash = Some(manifest::hash_bytes(b"b"));
    stale_spec.expect = Expect::Etag(etag);
    tx.preserve(&[spec(&a, TargetAction::Modify), stale_spec])
        .unwrap();
    tx.apply(TargetIndex(0), Mutation::WriteBytes(b"A".to_vec()))
        .unwrap();
    env.fixture.write(&b, b"changed by someone");
    let error = tx
        .apply(TargetIndex(1), Mutation::WriteBytes(b"B".to_vec()))
        .unwrap_err();
    assert_eq!(error.code(), ErrorCode::Stale);
    assert_eq!(env.read(&a), b"a");
    assert_eq!(env.read(&b), b"changed by someone");
    assert_eq!(
        env.state(0, 1),
        StateRecord::undone(UndoneCause::RolledBack)
    );
    assert!(env.pending(0).is_empty());
    assert!(env.index().is_empty());
    let next = tx.apply(TargetIndex(0), Mutation::WriteBytes(Vec::new()));
    assert_eq!(next.unwrap_err().code(), ErrorCode::RolledBack);
    assert_eq!(tx.commit().unwrap_err().code(), ErrorCode::RolledBack);
    assert_eq!(env.overwrite(&a, b"x").op, Some(OpId(2)));
}

/// Covers the case: failure of a target restores the targets changed before.
#[test]
fn failure_of_a_target_restores_the_targets_changed_before() {
    let env = Env::new();
    let a = env.file("vol-a/a.txt", b"a");
    let gone = env.file("vol-a/gone.txt", b"gone");
    let b = env.file("vol-a/b.txt", b"b");
    let mut tx = begin(&env.ctx, request("write"));
    tx.preserve(&[
        spec(&a, TargetAction::Modify),
        spec(&gone, TargetAction::Delete),
        spec(&b, TargetAction::Modify),
    ])
    .unwrap();
    tx.apply(TargetIndex(0), Mutation::WriteBytes(b"A".to_vec()))
        .unwrap();
    tx.apply(TargetIndex(1), Mutation::Remove).unwrap();
    env.fixture
        .fs
        .fail("create_new", ".nurt-tmp-1-2", FsErrorKind::PermissionDenied);
    let error = tx
        .apply(TargetIndex(2), Mutation::WriteBytes(b"B".to_vec()))
        .unwrap_err();
    assert_eq!(error.code(), ErrorCode::Permission);
    assert_eq!(env.read(&a), b"a");
    assert_eq!(env.read(&gone), b"gone");
    assert_eq!(env.read(&b), b"b");
    assert_eq!(
        env.state(0, 1),
        StateRecord::undone(UndoneCause::RolledBack)
    );
}

/// Covers the case: dropping an uncommitted transaction rolls it back.
#[test]
fn dropping_an_uncommitted_transaction_rolls_it_back() {
    let env = Env::new();
    let a = env.file("vol-a/a.txt", b"a");
    let mut tx = begin(&env.ctx, request("write"));
    tx.preserve(&[spec(&a, TargetAction::Modify)]).unwrap();
    tx.apply(TargetIndex(0), Mutation::WriteBytes(b"A".to_vec()))
        .unwrap();
    drop(tx);
    assert_eq!(env.read(&a), b"a");
    assert_eq!(env.state(0, 1).state, EntryState::Undone);
    assert!(env.pending(0).is_empty());
}

/// Covers the case: incomplete rollback leaves the entry rolling back.
#[test]
fn incomplete_rollback_leaves_the_entry_rolling_back() {
    let env = Env::new();
    let gone = env.file("vol-a/gone.txt", b"gone");
    let b = env.file("vol-a/b.txt", b"b");
    let mut tx = begin(&env.ctx, request("remove"));
    tx.preserve(&[
        spec(&gone, TargetAction::Delete),
        spec(&b, TargetAction::Modify),
    ])
    .unwrap();
    tx.apply(TargetIndex(0), Mutation::Remove).unwrap();
    env.fixture
        .fs
        .fail_always("rename", "0000000000000000.blob", FsErrorKind::Io);
    env.fixture
        .fs
        .fail("create_new", ".nurt-tmp-1-1", FsErrorKind::Io);
    let error = tx
        .apply(TargetIndex(1), Mutation::WriteBytes(b"B".to_vec()))
        .unwrap_err();
    assert_eq!(error.code(), ErrorCode::RollbackFailed);
    assert_eq!(
        env.state(0, 1),
        StateRecord::rolling_back(UndoneCause::RolledBack)
    );
    assert_eq!(env.pending(0), vec![OpId(1)]);
    assert_eq!(env.read(&env.blob(0, 1, 0, BlobRole::Previous)), b"gone");
}

/// Covers the case: protocol misuse fails and rolls back.
#[test]
fn protocol_misuse_fails_and_rolls_back() {
    let env = Env::new();
    let a = env.file("vol-a/a.txt", b"a");
    let mut tx = begin(&env.ctx, request("write"));
    tx.preserve(&[spec(&a, TargetAction::Modify)]).unwrap();
    tx.apply(TargetIndex(0), Mutation::WriteBytes(b"A".to_vec()))
        .unwrap();
    let error = tx.preserve(&[spec(&a, TargetAction::Delete)]).unwrap_err();
    assert_eq!(error.code(), ErrorCode::StageFailed);
    assert_eq!(env.read(&a), b"a");
    assert_eq!(
        tx.stage(TargetIndex(0)).err().map(|e| e.code()),
        Some(ErrorCode::RolledBack)
    );
    for mutation in [Mutation::Remove, Mutation::AppendBytes(Vec::new())] {
        let mut tx = begin(&env.ctx, request("write"));
        tx.preserve(&[spec(&a, TargetAction::Modify)]).unwrap();
        assert_eq!(
            tx.apply(TargetIndex(0), mutation).unwrap_err().code(),
            ErrorCode::StageFailed
        );
    }
    let mut tx = begin(&env.ctx, request("write"));
    tx.preserve(&[spec(&a, TargetAction::Modify)]).unwrap();
    let error = tx.apply(TargetIndex(9), Mutation::Remove).unwrap_err();
    assert_eq!(error.code(), ErrorCode::StageFailed);
    let missing = env.fixture.fs.path("vol-a/missing");
    let mut tx = begin(&env.ctx, request("remove"));
    let error = tx
        .preserve(&[spec(&missing, TargetAction::Delete)])
        .unwrap_err();
    assert_eq!(error.code(), ErrorCode::NotFound);
    let mut tx = begin(&env.ctx, request("write"));
    let error = tx.preserve(&[spec(&a, TargetAction::Create)]).unwrap_err();
    assert_eq!(error.code(), ErrorCode::Exists);
}

/// Covers the case: abandoned transaction before preserve consumes no number.
#[test]
fn abandoned_transaction_before_preserve_consumes_no_number() {
    let env = Env::new();
    let tx = begin(&env.ctx, request("write"));
    assert_eq!(tx.op(), None);
    drop(tx);
    let a = env.file("vol-a/a.txt", b"a");
    let mut tx = begin(&env.ctx, request("write"));
    tx.preserve(&[spec(&a, TargetAction::Modify)]).unwrap();
    assert_eq!(tx.op(), Some(OpId(1)));
}

/// Checks that number named in a shared trash is never assigned.
#[test]
fn number_named_in_a_shared_trash_is_never_assigned() {
    let env = Env::new();
    let layout = env.layout(0);
    let used = [
        layout.entry(OpId(1)).unwrap(),
        layout.entry_tmp(OpId(2)).unwrap(),
    ];
    for entry in &used {
        std::fs::create_dir_all(entry.dir().as_path()).unwrap();
    }
    env.fixture
        .write(&env.ctx.state.seq().unwrap(), &seq::encode(OpId(0)));
    let path = env.file("vol-a/a.txt", b"old");
    let handle = env.overwrite(&path, b"new");
    assert_eq!(handle.op, Some(OpId(3)));
    assert_eq!(handle.targets[0].mode, PreserveMode::Exchange);
    assert!(handle.irreversible.is_empty(), "{handle:?}");
    assert_eq!(env.read(&env.blob(0, 3, 0, BlobRole::Previous)), b"old");
    assert!(used.iter().all(|entry| env.fixture.exists(entry.dir())));
}

/// Logs that become known to the account on the first `locate`, as
/// with the volume registry of a new account.
struct FirstUse {
    inner: Arc<crate::store::test_support::TestLogs>,
    known: std::sync::Mutex<Vec<AbsPath>>,
}

impl crate::store::VolumeTrashes for FirstUse {
    /// Returns the location that the inner locations give and remembers each active directory the first time it is seen.
    fn locate(&self, volume: &VolumeInfo) -> TrashLocation {
        let location = self.inner.locate(volume);
        if let TrashLocation::Active(dir) = &location {
            let mut known = self.known.lock().unwrap();
            if !known.contains(dir) {
                known.push(dir.clone());
                known.sort();
            }
        }
        location
    }

    /// Returns the known active volumes.
    fn active(&self) -> Vec<AbsPath> {
        self.known.lock().unwrap().clone()
    }
}

/// Checks that number used by another account on a volume met first is replaced.
#[test]
fn number_used_by_another_account_on_a_volume_met_first_is_replaced() {
    let mut env = Env::new();
    env.ctx.logs = Arc::new(FirstUse {
        inner: env.fixture.logs.clone(),
        known: std::sync::Mutex::new(Vec::new()),
    });
    let used = env.layout(0).entry(OpId(1)).unwrap();
    std::fs::create_dir_all(used.dir().as_path()).unwrap();
    let path = env.file("vol-a/a.txt", b"old");
    let handle = env.overwrite(&path, b"new");
    assert_eq!(handle.op, Some(OpId(2)));
    assert_eq!(handle.targets[0].mode, PreserveMode::Exchange);
    assert!(handle.irreversible.is_empty(), "{handle:?}");
    assert_eq!(env.read(&env.blob(0, 2, 0, BlobRole::Previous)), b"old");
    assert!(env.fixture.exists(used.dir()));
}

/// Covers the case: failed preparation removes its temporary entry directory.
#[test]
fn failed_preparation_removes_its_temporary_entry_directory() {
    let env = Env::new();
    let path = env.file("vol-a/a.txt", b"old");
    env.fixture
        .fs
        .fail("create_new", "op.json", FsErrorKind::NoSpace);
    let handle = env.overwrite(&path, b"new");
    assert_eq!(
        handle.targets[0].irreversible,
        Some(Irreversible::TrashError)
    );
    assert_eq!(env.read(&path), b"new");
    let tmp = env.layout(0).entry_tmp(OpId(1)).unwrap();
    assert!(!env.fixture.exists(tmp.dir()));
    assert!(env.pending(0).is_empty());
}

/// Covers the case: overwrite keeps the mode and gives the new content the time of the write.
#[test]
fn overwrite_keeps_the_mode_and_gives_the_new_content_the_time_of_the_write() {
    let env = Env::new();
    let path = env.file("vol-a/a.txt", b"old");
    let old = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000);
    std::fs::File::options()
        .write(true)
        .open(path.as_path())
        .unwrap()
        .set_modified(old)
        .unwrap();
    // Windows keeps of the permission bits only the read-only flag.
    let mode = if cfg!(windows) { 0o444 } else { 0o600 };
    crate::store::test_support::set_path_mode(path.as_path(), mode).unwrap();
    env.overwrite(&path, b"new");
    let written = env.fixture.fs.metadata(&path, Follow::NoFollow).unwrap();
    assert_eq!(env.read(&path), b"new");
    assert_eq!(written.mode & 0o777, mode);
    assert!(written.modified_ns > 1_000_000_000_000, "{written:?}");
}

/// Covers the case: copied content is made by the file system copy which keeps holes.
#[test]
fn copied_content_is_made_by_the_file_system_copy_which_keeps_holes() {
    let env = Env::new();
    let source = env.file("vol-a/source.txt", b"copied");
    let target = env.fixture.fs.path("vol-a/copy.txt");
    env.fixture.fs.clear_log();
    for clone in [CloneMode::Auto, CloneMode::Never] {
        let mut tx = begin(&env.ctx, request("copy"));
        tx.preserve(&[spec(&target, TargetAction::Create)]).unwrap();
        tx.apply(
            TargetIndex(0),
            Mutation::CopyFrom {
                source: source.clone(),
                clone,
            },
        )
        .unwrap();
        tx.commit().unwrap();
        assert_eq!(env.read(&target), b"copied");
        let log = env.fixture.fs.log();
        assert!(log.iter().any(|entry| entry.starts_with("copy_file ")));
        std::fs::remove_file(target.as_path()).unwrap();
        env.fixture.fs.clear_log();
    }
}

/// Covers the case: a copy over a file with several names takes the time of its source.
#[test]
fn a_copy_over_a_file_with_several_names_takes_the_time_of_its_source() {
    let env = Env::new();
    let path = env.file("vol-a/a.txt", b"old");
    let other = env.fixture.fs.path("vol-a/other.txt");
    std::fs::hard_link(path.as_path(), other.as_path()).unwrap();
    let source = env.file("vol-a/source.txt", b"copied");
    let old = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000);
    std::fs::File::options()
        .write(true)
        .open(source.as_path())
        .unwrap()
        .set_modified(old)
        .unwrap();
    let mut tx = begin(&env.ctx, request("copy"));
    tx.preserve(&[spec(&path, TargetAction::Modify)]).unwrap();
    tx.apply(
        TargetIndex(0),
        Mutation::CopyFrom {
            source,
            clone: CloneMode::Never,
        },
    )
    .unwrap();
    tx.commit().unwrap();
    assert_eq!(env.read(&other), b"copied");
    let written = env.fixture.fs.metadata(&other, Follow::NoFollow).unwrap();
    assert_eq!(written.modified_ns, 1_000_000_000_000);
}

/// Covers the case: a copy takes the times of its source.
#[test]
fn a_copy_takes_the_times_of_its_source() {
    let env = Env::new();
    let source = env.file("vol-a/source.txt", b"copied");
    let old = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000);
    std::fs::File::options()
        .write(true)
        .open(source.as_path())
        .unwrap()
        .set_modified(old)
        .unwrap();
    let target = env.fixture.fs.path("vol-a/copy.txt");
    let mut tx = begin(&env.ctx, request("copy"));
    tx.preserve(&[spec(&target, TargetAction::Create)]).unwrap();
    tx.apply(
        TargetIndex(0),
        Mutation::CopyFrom {
            source,
            clone: CloneMode::Never,
        },
    )
    .unwrap();
    tx.commit().unwrap();
    let copied = env.fixture.fs.metadata(&target, Follow::NoFollow).unwrap();
    assert_eq!(env.read(&target), b"copied");
    assert_eq!(copied.modified_ns, 1_000_000_000_000);
}

/// Covers the case: write at and set length change the content in place of the range.
#[test]
fn write_at_and_set_length_change_the_content_in_place_of_the_range() {
    let env = Env::new();
    let path = env.file("vol-a/a.txt", b"abcdef");
    let mut tx = begin(&env.ctx, request("write"));
    tx.preserve(&[spec(&path, TargetAction::Modify)]).unwrap();
    tx.apply(
        TargetIndex(0),
        Mutation::WriteAt {
            offset: 2,
            bytes: b"XY".to_vec(),
        },
    )
    .unwrap();
    tx.commit().unwrap();
    assert_eq!(env.read(&path), b"abXYef");
    let grown = env.file("vol-a/b.txt", b"abc");
    let mut tx = begin(&env.ctx, request("write"));
    tx.preserve(&[spec(&grown, TargetAction::Truncate)])
        .unwrap();
    tx.apply(TargetIndex(0), Mutation::SetLength(5)).unwrap();
    tx.commit().unwrap();
    assert_eq!(env.read(&grown), b"abc\0\0");
}

/// Covers the case: append to a missing file creates it and rollback removes it.
#[test]
fn append_to_a_missing_file_creates_it_and_rollback_removes_it() {
    let env = Env::new();
    let path = env.fixture.fs.path("vol-a/new.log");
    let mut tx = begin(&env.ctx, request("write"));
    let preserved = tx.preserve(&[spec(&path, TargetAction::Append)]).unwrap();
    assert_eq!(preserved[0].mode, PreserveMode::Created);
    tx.apply(TargetIndex(0), Mutation::AppendBytes(b"x".to_vec()))
        .unwrap();
    assert_eq!(env.read(&path), b"x");
    tx.rollback(RollbackReason::Cancelled).unwrap();
    assert!(!env.fixture.exists(&path));
}

/// Covers the case: a created fifo is a created target and rollback removes it.
#[cfg(target_os = "linux")]
#[test]
fn a_created_fifo_is_a_created_target_and_rollback_removes_it() {
    use nurt_contracts::fs::SpecialNode;

    let env = Env::new();
    let path = env.fixture.fs.path("vol-a/pipe");
    let mut tx = begin(&env.ctx, request("create"));
    let preserved = tx.preserve(&[spec(&path, TargetAction::Create)]).unwrap();
    assert_eq!(preserved[0].mode, PreserveMode::Created);
    tx.apply(
        TargetIndex(0),
        Mutation::CreateNode {
            node: SpecialNode::fifo(),
            mode: Some(0o600),
        },
    )
    .unwrap();
    let meta = std::fs::symlink_metadata(path.as_path()).unwrap();
    assert!(std::os::unix::fs::FileTypeExt::is_fifo(&meta.file_type()));
    tx.rollback(RollbackReason::Cancelled).unwrap();
    assert!(!env.fixture.exists(&path));
}

/// Covers the case: replacing a file by a directory is rolled back to the file.
#[test]
fn replacing_a_file_by_a_directory_is_rolled_back_to_the_file() {
    let env = Env::new();
    let path = env.file("vol-a/x", b"file");
    let mut tx = begin(&env.ctx, request("replace"));
    let preserved = tx.preserve(&[spec(&path, TargetAction::Replace)]).unwrap();
    assert_eq!(preserved[0].mode, PreserveMode::Moved);
    tx.apply(TargetIndex(0), Mutation::Remove).unwrap();
    tx.apply(TargetIndex(0), Mutation::CreateDir { mode: 0o755 })
        .unwrap();
    assert!(std::fs::metadata(path.as_path()).unwrap().is_dir());
    tx.rollback(RollbackReason::Cancelled).unwrap();
    assert_eq!(env.read(&path), b"file");
}

/// Checks that content staged with a read-only mode (`file_mode: "0444"`) is
/// switched in and keeps that mode: the commit reopens the staged file, which
/// the mode set on the staging handle no longer lets be opened for writing.
#[cfg(unix)]
#[test]
fn staged_content_with_a_read_only_mode_is_switched_in_with_that_mode() {
    use std::os::unix::fs::PermissionsExt;
    let env = Env::new();
    let target = env.fixture.fs.path("vol-a/read-only.txt");
    let mut tx = begin(&env.ctx, request("write"));
    tx.preserve(&[spec(&target, TargetAction::Create)]).unwrap();
    let mut handle = tx.stage(TargetIndex(0)).unwrap();
    std::io::Write::write_all(&mut handle, b"fixed").unwrap();
    let mut meta = env
        .ctx
        .fs
        .extended_metadata(handle.path(), nurt_contracts::fs::Follow::NoFollow)
        .unwrap();
    meta.basic.mode = 0o444;
    handle.apply_meta(&meta).unwrap();
    drop(handle);
    let applied = tx.apply(TargetIndex(0), Mutation::CommitStaged).unwrap();
    assert_eq!(applied.after.hash, Some(manifest::hash_bytes(b"fixed")));
    tx.commit().unwrap();
    assert_eq!(env.read(&target), b"fixed");
    let mode = std::fs::metadata(target.as_path())
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o444);
    let leftovers = std::fs::read_dir(target.as_path().parent().unwrap())
        .unwrap()
        .filter_map(|entry| entry.ok())
        .filter(|entry| entry.file_name().to_string_lossy().starts_with(".nurt-tmp"))
        .count();
    assert_eq!(leftovers, 0);
}

/// Checks that the copy of a read-only file is made and keeps the mode of
/// the source.
#[cfg(unix)]
#[test]
fn copy_of_a_read_only_file_is_made_with_the_mode_of_the_source() {
    use std::os::unix::fs::PermissionsExt;
    let env = Env::new();
    let source = env.file("vol-a/object", b"packed");
    std::fs::set_permissions(source.as_path(), std::fs::Permissions::from_mode(0o444)).unwrap();
    let target = env.fixture.fs.path("vol-a/object-copy");
    let mut tx = begin(&env.ctx, request("copy"));
    tx.preserve(&[spec(&target, TargetAction::Create)]).unwrap();
    let applied = tx
        .apply(
            TargetIndex(0),
            Mutation::CopyFrom {
                source,
                clone: CloneMode::Auto,
            },
        )
        .unwrap();
    assert_eq!(applied.after.hash, Some(manifest::hash_bytes(b"packed")));
    tx.commit().unwrap();
    assert_eq!(env.read(&target), b"packed");
    let mode = std::fs::metadata(target.as_path())
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o444);
}

/// Covers the case: expected state that differs fails the declaration as stale.
#[test]
fn expected_state_that_differs_fails_the_declaration_as_stale() {
    let env = Env::new();
    let path = env.file("vol-a/a.txt", b"a");
    let mut wrong_hash = spec(&path, TargetAction::Modify);
    wrong_hash.expect = Expect::Hash(manifest::hash_bytes(b"other"));
    let mut tx = begin(&env.ctx, request("write"));
    assert_eq!(
        tx.preserve(&[wrong_hash]).unwrap_err().code(),
        ErrorCode::Stale
    );
    let mut not_absent = spec(&path, TargetAction::Modify);
    not_absent.expect = Expect::Absent;
    let mut tx = begin(&env.ctx, request("write"));
    assert_eq!(
        tx.preserve(&[not_absent]).unwrap_err().code(),
        ErrorCode::Stale
    );
    let mut right_hash = spec(&path, TargetAction::Modify);
    right_hash.expect = Expect::Hash(manifest::hash_bytes(b"a"));
    let mut tx = begin(&env.ctx, request("write"));
    tx.preserve(&[right_hash]).unwrap();
    assert_eq!(env.read(&path), b"a");
}

/// Rewrites `path` with `bytes` of the same size and sets its
/// modification time back to `time`, as a coarse timestamp would.
fn foreign_rewrite_keeping_time(path: &AbsPath, bytes: &[u8], time: std::time::SystemTime) {
    std::fs::write(path.as_path(), bytes).unwrap();
    std::fs::File::options()
        .write(true)
        .open(path.as_path())
        .unwrap()
        .set_modified(time)
        .unwrap();
}

/// Modifies the file in a way that races with the operation.
fn racy_modify(env: &Env, path: &AbsPath, etag: nurt_contracts::fs::Etag) -> Result<()> {
    let mut target = spec(path, TargetAction::Modify);
    target.expect = Expect::Etag(etag);
    let mut tx = begin(&env.ctx, request("write"));
    tx.preserve(&[target]).map(|_| ())
}

mod more;
// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
