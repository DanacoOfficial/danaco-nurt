// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-trash::store::tests
// Responsibility:   Log store on the in-memory file system, driven through the log interface and the entry catalog.
// Dependencies:     nurt_contracts, nurt_fs, serde_json
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-15
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Log store on the in-memory file system, driven through the log
//! interface and the entry catalog.
//!
//! The file system has the volumes `/` and `/home`; only `/home` has a
//! log, in `/home/<trash directory>`, and the account state directory
//! lies on it as well.

use std::sync::Arc;
use std::time::Duration;

use nurt_contracts::bound::{BoundDocument, BoundProgram};
use nurt_contracts::config::{ConfigLayer, ConfigLevel, StepLimit};
use nurt_contracts::error::ErrorCode;
use nurt_contracts::fs::{AbsPath, Fs as _, FsWrite as _, RenameMode, ScopePurpose, VolumeInfo};
use nurt_contracts::log::{
    BeginRequest, EntryState, ExemptWrite, ExpiredEntry, ExpiryReason, FileOp, HistoryQuery,
    InactiveReason, LimitsRequest, LimitsScope, LogStore, OnConflict, OpHandle, OpId, OpKind,
    OpState, PinRequest, PurgeRequest, PurgeSelector, RedoRequest, SessionId, UndoRequest,
    UndoSelector, apply_ops,
};
use nurt_contracts::report::{Irreversible, IrreversibleEntry};
use nurt_fs::clock::VirtualClock;
use nurt_fs::failpoint::{FailAction, FailPlan, FailPoint, FailRule, SeededFailpoints};
use nurt_fs::mem::{MemFs, VolumeSpec};
use serde_json::{Value, json};

use super::test_support::TestAdmission;
use super::{EntryCatalog, Log, LogBuilder, TrashLocation, VolumeTrashes, scope};
use crate::ConfiguredLimits;
use crate::layout::{self, StateLayout, TrashLayout};
use crate::manifest::{self, IndexRow, StateRecord};

const HOME: &str = "/home";
const STATE_DIR: &str = "/home/user/.local/state/nurt";
const OTHER_STATE_DIR: &str = "/home/other/.local/state/nurt";
const OTHER_FILE: &str = "/home/user/docs/other.txt";
const NOTES: &str = "/home/user/docs/notes.txt";
const USER_CONFIG: &str = "/home/user/.config/nurt/config.toml";
/// One minute over the built-in age limit of 24 hours.
const PAST_AGE_LIMIT: Duration = Duration::from_secs(24 * 3600 + 60);
/// Review interval of the logs that repeat the expiry review rarely.
const REVIEW_INTERVAL: Duration = Duration::from_secs(48 * 3600);
/// Short lock wait, so that a held entry lock fails a second taker at once.
const LOCK_TIMEOUT: Duration = Duration::from_millis(20);

fn path(text: &str) -> AbsPath {
    AbsPath::for_test(text)
}

fn trash_root() -> AbsPath {
    path(HOME).join_name("nurt.trash").unwrap()
}

fn trash_layout() -> TrashLayout {
    TrashLayout::new(trash_root())
}

/// Trash directory of the volume `/home` only.
struct HomeTrash;

impl VolumeTrashes for HomeTrash {
    fn locate(&self, volume: &VolumeInfo) -> TrashLocation {
        if volume.mount == path(HOME) {
            TrashLocation::Active(trash_root())
        } else {
            TrashLocation::Inactive(InactiveReason::NoAnchor)
        }
    }

    fn active(&self) -> Vec<AbsPath> {
        vec![trash_root()]
    }
}

/// Trash directory of the volume `/home` only, which also keeps the
/// previous content of the volumes that hold no trash.
struct HomeTrashWithFallback(VolumeInfo);

impl VolumeTrashes for HomeTrashWithFallback {
    fn locate(&self, volume: &VolumeInfo) -> TrashLocation {
        HomeTrash.locate(volume)
    }

    fn fallback(&self, _volume: &VolumeInfo) -> Option<(VolumeInfo, AbsPath)> {
        Some((self.0.clone(), trash_root()))
    }

    fn active(&self) -> Vec<AbsPath> {
        HomeTrash.active()
    }
}

fn program() -> BoundDocument {
    BoundDocument::new(
        "catalog",
        "corrections",
        BoundProgram {
            statements: Vec::new(),
        },
    )
}

fn request(command: &str) -> BeginRequest {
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

fn undo_last() -> UndoRequest {
    UndoRequest {
        selector: UndoSelector::Last,
        on_conflict: OnConflict::Report,
        session: None,
        program: program(),
    }
}

fn redo_last() -> RedoRequest {
    RedoRequest {
        undo_entry: None,
        session: None,
        program: program(),
    }
}

fn steps(count: u32, preview: bool) -> LimitsRequest {
    LimitsRequest {
        steps: Some(StepLimit::Limited(count)),
        age: None,
        size: None,
        scope: LimitsScope::Session(SessionId("s1".to_owned())),
        volume: None,
        preview,
    }
}

fn user_steps(count: u32) -> LimitsRequest {
    LimitsRequest {
        scope: LimitsScope::User,
        ..steps(count, false)
    }
}

fn ids(list: &[OpId]) -> Vec<u64> {
    list.iter().map(|op| op.0).collect()
}

/// In-memory volumes, a virtual clock and the user configuration layer
/// `{ log: <settings> }`.
struct Env {
    fs: Arc<MemFs>,
    clock: Arc<VirtualClock>,
    admission: Arc<TestAdmission>,
    layers: Vec<ConfigLayer>,
}

impl Env {
    fn new(settings: &Value) -> Self {
        let clock = Arc::new(VirtualClock::default());
        let fs = MemFs::builder()
            .clock(clock.clone())
            .volume(VolumeSpec::posix(path("/")))
            .volume(VolumeSpec::posix(path(HOME)))
            .build()
            .unwrap();
        for dir in trash_layout().structure().unwrap() {
            fs.seed_dir(&dir).unwrap();
        }
        fs.seed_dir(&path(STATE_DIR)).unwrap();
        fs.seed_dir(&path("/home/user/docs")).unwrap();
        let values = crate::retention::resolve::config_sections(settings.clone());
        Self {
            fs: Arc::new(fs),
            clock,
            admission: Arc::new(TestAdmission::default()),
            layers: vec![ConfigLayer::new(
                ConfigLevel::User,
                "user.toml",
                values.as_object().cloned().unwrap_or_default(),
            )],
        }
    }

    fn builder(&self) -> LogBuilder {
        self.builder_in(STATE_DIR)
    }

    /// Builder of the log of the account whose state directory is
    /// `state_dir`; the trash directory of the volume is shared.
    fn builder_in(&self, state_dir: &str) -> LogBuilder {
        let limits =
            ConfiguredLimits::new(&self.layers, false, self.fs.clone(), &path(state_dir)).unwrap();
        LogBuilder::new(
            self.fs.clone(),
            self.admission.clone(),
            self.clock.clone(),
            Arc::new(HomeTrash),
            Arc::new(limits),
            path(state_dir),
        )
        .lock_timeout(LOCK_TIMEOUT)
    }

    /// Log of a second account that works on the same volume.
    fn other_account(&self) -> Log {
        self.fs.seed_dir(&path(OTHER_STATE_DIR)).unwrap();
        self.builder_in(OTHER_STATE_DIR).build().unwrap()
    }

    fn log(&self) -> Log {
        self.builder().build().unwrap()
    }

    /// Store whose volumes without a trash keep their previous content in
    /// the trash of `/home`.
    fn trash_with_fallback(&self) -> Log {
        let home = self.fs.volume(&path(HOME)).unwrap();
        let limits =
            ConfiguredLimits::new(&self.layers, false, self.fs.clone(), &path(STATE_DIR)).unwrap();
        LogBuilder::new(
            self.fs.clone(),
            self.admission.clone(),
            self.clock.clone(),
            Arc::new(HomeTrashWithFallback(home)),
            Arc::new(limits),
            path(STATE_DIR),
        )
        .lock_timeout(LOCK_TIMEOUT)
        .build()
        .unwrap()
    }

    /// Log whose process stops at the first pass of `point`.
    fn crashing_at(&self, point: FailPoint) -> Log {
        self.crashing_at_target(point, None)
    }

    /// Log that crashes when `point` is reached for the target `n`.
    fn crashing_at_target(&self, point: FailPoint, n: Option<u32>) -> Log {
        let rule = FailRule {
            point,
            n,
            occurrence: 0,
            action: FailAction::Crash,
        };
        let mut builder = self.builder();
        builder.ctx.failpoints = Arc::new(SeededFailpoints::new(FailPlan::at(0, rule)));
        builder.build().unwrap()
    }

    fn seed(&self, target: &str, content: &[u8]) -> AbsPath {
        let target = path(target);
        self.fs.seed_file(&target, content).unwrap();
        target
    }

    fn read(&self, target: &AbsPath) -> Vec<u8> {
        manifest::read_bytes(self.fs.as_ref(), target).unwrap()
    }

    fn exists(&self, target: &AbsPath) -> bool {
        self.fs
            .metadata(target, nurt_contracts::fs::Follow::NoFollow)
            .is_ok()
    }

    fn state(&self, op: u64) -> EntryState {
        let entry = trash_layout().entry(OpId(op)).unwrap();
        manifest::read_state(self.fs.as_ref(), &entry.state().unwrap())
            .unwrap()
            .state
    }

    /// The entry is still committed; an entry that a review is reclaiming,
    /// or has reclaimed, no longer has a state to read.
    fn still_committed(&self, op: u64) -> bool {
        let entry = trash_layout().entry(OpId(op)).unwrap();
        manifest::read_state(self.fs.as_ref(), &entry.state().unwrap())
            .is_ok_and(|record| record.state == EntryState::Committed)
    }

    fn set_state(&self, op: u64, state: EntryState) {
        let entry = trash_layout().entry(OpId(op)).unwrap();
        manifest::write_state(
            self.fs.as_ref(),
            &scope(OpId(op), ScopePurpose::Maintenance),
            entry.dir(),
            &entry.state().unwrap(),
            StateRecord::new(state),
        )
        .unwrap();
    }

    fn home(&self) -> nurt_contracts::fs::VolumeId {
        self.fs.volume(&path(HOME)).unwrap().id
    }

    /// Log that writes the user configuration file [`USER_CONFIG`].
    fn log_with_user_config(&self) -> Log {
        self.builder()
            .user_config(path(USER_CONFIG))
            .build()
            .unwrap()
    }

    /// Row of the operation index for entry `op`.
    fn index_row(&self, op: OpId) -> IndexRow {
        let index = StateLayout::new(path(STATE_DIR)).index().unwrap();
        manifest::read_index(self.fs.as_ref(), &index)
            .unwrap()
            .into_iter()
            .find(|row| row.op == op)
            .unwrap()
    }

    /// Makes the operation of `log` crash after the switch of `target`,
    /// leaving an interrupted entry.
    fn interrupt(&self, target: &AbsPath) {
        let crashed = self.crashing_at(FailPoint::ApplySwitched);
        let mut tx = crashed.begin(request("write"));
        assert!(
            apply_ops(
                tx.as_mut(),
                vec![FileOp::write(target.clone(), b"lost".to_vec())]
            )
            .is_err()
        );
    }
}

fn write(log: &Log, target: &AbsPath, content: &[u8]) -> OpHandle {
    let mut tx = log.begin(request("write"));
    apply_ops(
        tx.as_mut(),
        vec![FileOp::write(target.clone(), content.to_vec())],
    )
    .unwrap();
    tx.commit().unwrap()
}

#[test]
fn build_fails_without_the_state_directory() {
    let env = Env::new(&json!({}));
    let limits =
        ConfiguredLimits::new(&env.layers, false, env.fs.clone(), &path(STATE_DIR)).unwrap();
    let error = LogBuilder::new(
        env.fs.clone(),
        env.admission.clone(),
        env.clock.clone(),
        Arc::new(HomeTrash),
        Arc::new(limits),
        path("/home/user/missing"),
    )
    .build()
    .err()
    .unwrap();
    assert_eq!(error.code, ErrorCode::NotFound);
}

#[test]
fn an_incremental_transaction_preserves_after_its_first_change_and_is_one_entry() {
    let env = Env::new(&json!({}));
    let first = env.seed(NOTES, b"one");
    let second = env.seed(OTHER_FILE, b"two");
    let log = env.log();

    let mut tx = log.begin(request("steps"));
    tx.allow_incremental();
    apply_ops(
        tx.as_mut(),
        vec![FileOp::write(first.clone(), b"ONE".to_vec())],
    )
    .unwrap();
    apply_ops(
        tx.as_mut(),
        vec![FileOp::write(second.clone(), b"TWO".to_vec())],
    )
    .unwrap();
    let handle = tx.commit().unwrap();
    assert_eq!(handle.op, Some(OpId(1)));
    assert_eq!(env.read(&first), b"ONE");
    assert_eq!(env.read(&second), b"TWO");
    assert_eq!(handle.targets.len(), 2);
    assert_eq!(log.history(&HistoryQuery::default()).unwrap().len(), 1);

    log.undo(&undo_last()).unwrap();
    assert_eq!(env.read(&first), b"one");
    assert_eq!(env.read(&second), b"two");
}

#[test]
fn rolling_back_an_incremental_transaction_restores_every_target() {
    let env = Env::new(&json!({}));
    let first = env.seed(NOTES, b"one");
    let second = env.seed(OTHER_FILE, b"two");
    let log = env.log();

    let mut tx = log.begin(request("steps"));
    tx.allow_incremental();
    apply_ops(
        tx.as_mut(),
        vec![FileOp::write(first.clone(), b"ONE".to_vec())],
    )
    .unwrap();
    apply_ops(
        tx.as_mut(),
        vec![FileOp::write(second.clone(), b"TWO".to_vec())],
    )
    .unwrap();
    let report = tx
        .rollback(nurt_contracts::log::RollbackReason::TargetFailed)
        .unwrap();
    assert!(report.failed.is_empty());
    assert_eq!(env.read(&first), b"one");
    assert_eq!(env.read(&second), b"two");
    assert!(log.history(&HistoryQuery::default()).unwrap().is_empty());
}

#[test]
fn a_transaction_that_is_not_incremental_refuses_to_preserve_after_a_change() {
    let env = Env::new(&json!({}));
    let first = env.seed(NOTES, b"one");
    let second = env.seed(OTHER_FILE, b"two");
    let log = env.log();

    let mut tx = log.begin(request("write"));
    apply_ops(
        tx.as_mut(),
        vec![FileOp::write(first.clone(), b"ONE".to_vec())],
    )
    .unwrap();
    let refused = apply_ops(
        tx.as_mut(),
        vec![FileOp::write(second.clone(), b"TWO".to_vec())],
    );
    assert!(refused.is_err());
    assert_eq!(env.read(&first), b"one");
    assert_eq!(env.read(&second), b"two");
}

#[test]
fn an_incremental_transaction_interrupted_at_each_point_is_rolled_back_by_recovery() {
    for (point, occurrence) in [
        (FailPoint::PreserveDurable, Some(1)),
        (FailPoint::ApplySwitched, Some(0)),
        (FailPoint::ApplySwitched, Some(1)),
        (FailPoint::CommitWritten, None),
    ] {
        let env = Env::new(&json!({}));
        let first = env.seed(NOTES, b"one");
        let second = env.seed(OTHER_FILE, b"two");
        let crashed = env.crashing_at_target(point, occurrence);
        let mut tx = crashed.begin(request("steps"));
        tx.allow_incremental();
        let outcome = apply_ops(
            tx.as_mut(),
            vec![FileOp::write(first.clone(), b"ONE".to_vec())],
        )
        .and_then(|_| {
            apply_ops(
                tx.as_mut(),
                vec![FileOp::write(second.clone(), b"TWO".to_vec())],
            )
        })
        .and_then(|_| tx.commit().map(drop));
        assert!(outcome.is_err(), "{point:?} {occurrence:?}");
        drop(crashed);

        let log = env.log();
        log.recover().unwrap();
        assert_eq!(env.read(&first), b"one", "{point:?} {occurrence:?}");
        assert_eq!(env.read(&second), b"two", "{point:?} {occurrence:?}");
        assert!(
            layout::pending_entries(env.fs.as_ref(), &trash_layout())
                .unwrap()
                .is_empty(),
            "{point:?} {occurrence:?}"
        );
    }
}

/// Writes `content` to `target` in the open transaction.
fn put(tx: &mut dyn nurt_contracts::log::MutationTx, target: &AbsPath, content: &[u8]) {
    apply_ops(tx, vec![FileOp::write(target.clone(), content.to_vec())]).unwrap();
}

#[test]
fn savepoints_nest_and_each_rollback_restores_only_its_own_changes() {
    let env = Env::new(&json!({}));
    let a = env.seed(NOTES, b"a0");
    let b = env.seed(OTHER_FILE, b"b0");
    let c = env.seed("/home/user/docs/third.txt", b"c0");
    let log = env.log();

    let mut tx = log.begin(request("steps"));
    tx.allow_incremental();
    put(tx.as_mut(), &a, b"a1");
    tx.savepoint();
    put(tx.as_mut(), &b, b"b1");
    tx.savepoint();
    put(tx.as_mut(), &c, b"c1");
    tx.rollback_to_savepoint().unwrap();
    assert_eq!(env.read(&c), b"c0");
    assert_eq!(env.read(&b), b"b1");
    tx.rollback_to_savepoint().unwrap();
    assert_eq!(env.read(&b), b"b0");
    assert_eq!(env.read(&a), b"a1");
    let handle = tx.commit().unwrap();
    assert_eq!(handle.op, Some(OpId(1)));
    log.undo(&undo_last()).unwrap();
    assert_eq!(env.read(&a), b"a0");
    assert_eq!(env.read(&b), b"b0");
    assert_eq!(env.read(&c), b"c0");
}

#[test]
fn releasing_an_inner_savepoint_keeps_the_outer_one() {
    let env = Env::new(&json!({}));
    let a = env.seed(NOTES, b"a0");
    let b = env.seed(OTHER_FILE, b"b0");
    let log = env.log();

    let mut tx = log.begin(request("steps"));
    tx.allow_incremental();
    tx.savepoint();
    put(tx.as_mut(), &a, b"a1");
    tx.savepoint();
    put(tx.as_mut(), &b, b"b1");
    tx.release_savepoint();
    tx.rollback_to_savepoint().unwrap();
    assert_eq!(env.read(&a), b"a0");
    assert_eq!(env.read(&b), b"b0");
}

#[test]
fn a_rolled_back_rename_is_not_restored_twice() {
    let env = Env::new(&json!({}));
    let a = env.seed(NOTES, b"a0");
    let b = env.seed(OTHER_FILE, b"b0");
    let moved = path("/home/user/docs/moved.txt");
    let log = env.log();

    let mut tx = log.begin(request("steps"));
    tx.allow_incremental();
    put(tx.as_mut(), &a, b"a1");
    tx.savepoint();
    apply_ops(
        tx.as_mut(),
        vec![FileOp::rename(b.clone(), moved.clone(), false)],
    )
    .unwrap();
    assert!(env.exists(&moved));
    tx.rollback_to_savepoint().unwrap();
    assert_eq!(env.read(&b), b"b0");
    assert!(!env.exists(&moved));
    // A later rollback of the whole transaction does not touch it again.
    let report = tx
        .rollback(nurt_contracts::log::RollbackReason::TargetFailed)
        .unwrap();
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    assert_eq!(env.read(&a), b"a0");
    assert_eq!(env.read(&b), b"b0");
}

#[test]
fn a_committed_entry_with_a_rolled_back_rename_undoes_cleanly() {
    let env = Env::new(&json!({}));
    let a = env.seed(NOTES, b"a0");
    let b = env.seed(OTHER_FILE, b"b0");
    let moved = path("/home/user/docs/moved.txt");
    let log = env.log();

    let mut tx = log.begin(request("steps"));
    tx.allow_incremental();
    put(tx.as_mut(), &a, b"a1");
    tx.savepoint();
    apply_ops(
        tx.as_mut(),
        vec![FileOp::rename(b.clone(), moved.clone(), false)],
    )
    .unwrap();
    tx.rollback_to_savepoint().unwrap();
    tx.commit().unwrap();
    log.undo(&undo_last()).unwrap();
    assert_eq!(env.read(&a), b"a0");
    assert_eq!(env.read(&b), b"b0");
    assert!(!env.exists(&moved));
}

#[test]
fn write_is_listed_undone_and_redone() {
    let env = Env::new(&json!({}));
    let notes = env.seed(NOTES, b"draft");
    let log = env.log();

    let handle = write(&log, &notes, b"final");
    assert_eq!(handle.op, Some(OpId(1)));
    assert_eq!(env.read(&notes), b"final");
    let history = log.history(&HistoryQuery::default()).unwrap();
    assert_eq!(
        history.iter().map(|record| record.id).collect::<Vec<_>>(),
        [1]
    );
    assert_eq!(log.details(OpId(1)).unwrap().items.len(), 1);

    let undone = log.undo(&undo_last()).unwrap();
    assert_eq!(undone.sources, [OpId(1)]);
    assert_eq!(env.read(&notes), b"draft");
    let source = HistoryQuery {
        id: Some(OpId(1)),
        ..HistoryQuery::default()
    };
    assert_eq!(log.history(&source).unwrap()[0].state, OpState::Undone);

    let redone = log
        .redo(&RedoRequest {
            undo_entry: Some(undone.entry),
            session: None,
            program: program(),
        })
        .unwrap();
    assert!(redone.entry > undone.entry);
    assert_eq!(env.read(&notes), b"final");
    assert_eq!(log.history(&HistoryQuery::default()).unwrap().len(), 3);
}

#[test]
fn recover_rolls_back_an_operation_interrupted_by_a_crash() {
    let env = Env::new(&json!({}));
    let notes = env.seed(NOTES, b"draft");
    let crashed = env.crashing_at(FailPoint::ApplySwitched);
    let mut tx = crashed.begin(request("write"));
    let applied = apply_ops(
        tx.as_mut(),
        vec![FileOp::write(notes.clone(), b"final".to_vec())],
    );
    assert!(applied.is_err());
    drop(tx);
    drop(crashed);

    let log = env.log();
    let report = log.recover().unwrap();
    assert_eq!(report.rolled_back, [OpId(1)]);
    assert_eq!(env.read(&notes), b"draft");
    assert!(
        layout::pending_entries(env.fs.as_ref(), &trash_layout())
            .unwrap()
            .is_empty()
    );
    assert!(write(&log, &notes, b"again").op.is_some());
    assert_eq!(env.read(&notes), b"again");
}

#[test]
fn first_transaction_recovers_interrupted_entries() {
    let env = Env::new(&json!({}));
    let notes = env.seed(NOTES, b"draft");
    let crashed = env.crashing_at(FailPoint::ApplySwitched);
    let mut tx = crashed.begin(request("write"));
    assert!(
        apply_ops(
            tx.as_mut(),
            vec![FileOp::write(notes.clone(), b"lost".to_vec())]
        )
        .is_err()
    );
    drop(tx);
    drop(crashed);

    let log = env.log();
    let other = env.seed("/home/user/docs/other.txt", b"other");
    assert!(write(&log, &other, b"changed").op.is_some());
    assert_eq!(env.read(&notes), b"draft");
    assert_eq!(env.state(1), EntryState::Undone);
}

#[test]
fn recover_completes_the_source_update_of_an_interrupted_undo() {
    let env = Env::new(&json!({}));
    let notes = env.seed(NOTES, b"draft");
    let log = env.log();
    write(&log, &notes, b"final");
    let undone = log.undo(&undo_last()).unwrap();
    assert_eq!(env.state(1), EntryState::Undone);
    drop(log);

    env.set_state(1, EntryState::Committed);
    let marker = trash_layout().pending(undone.entry).unwrap();
    env.fs.seed_file(&marker, b"").unwrap();

    let log = env.log();
    log.recover().unwrap();
    assert_eq!(env.state(1), EntryState::Undone);
    assert!(!env.exists(&marker));
    assert_eq!(env.read(&notes), b"draft");
}

/// Log with the operations 1, 2 and 3, each writing its own file.
fn three_operations(env: &Env) -> Log {
    let log = env.log();
    for (n, name) in ["a", "b", "c"].into_iter().enumerate() {
        let target = env.seed(&format!("/home/user/docs/{name}.txt"), name.as_bytes());
        assert_eq!(
            write(&log, &target, b"new").op,
            Some(OpId(u64::try_from(n).unwrap() + 1))
        );
    }
    log
}

#[test]
fn status_and_limits_follow_the_retention_limits() {
    let env = Env::new(&json!({}));
    let log = three_operations(&env);
    let state = log.status(None).unwrap().remove(0);
    assert_eq!(state.volume, path(HOME));
    assert_eq!((state.entries_total, state.entries_available), (3, 3));
    let unused = log.status(Some(&path("/srv"))).unwrap();
    assert_eq!(unused.len(), 1);
    assert_eq!(unused[0].volume, path("/"));
    assert_eq!(
        (unused[0].entries_total, unused[0].entries_available),
        (0, 0)
    );

    let preview = log.limits(&steps(2, true)).unwrap();
    assert!(!preview.applied);
    assert_eq!(ids(&preview.expiring), [1]);
    assert_eq!(log.status(None).unwrap()[0].entries_available, 3);
    let lowered = log.limits(&steps(2, false)).unwrap();
    assert!(lowered.applied);
    assert_eq!(ids(&lowered.expiring), [1]);
    assert_eq!(log.status(None).unwrap()[0].entries_available, 2);
}

#[test]
fn purge_releases_selected_entries_and_sweep_finds_nothing_more() {
    let env = Env::new(&json!({}));
    let log = three_operations(&env);
    let purged = log
        .purge(&PurgeRequest {
            volume: None,
            selector: PurgeSelector::Ids(vec![OpId(2)]),
            scope: nurt_contracts::log::LogScope::AllAccounts,
            session: None,
        })
        .unwrap();
    assert_eq!(ids(&purged.released), [2]);
    assert!(log.sweep().unwrap().expired.is_empty());
    let state = log.status(None).unwrap().remove(0);
    assert_eq!(state.entries_available, 2);
    assert_eq!(state.oldest.map(|oldest| oldest.op), Some(OpId(1)));
}

#[test]
fn pin_reports_changed_and_unavailable_entries() {
    let env = Env::new(&json!({}));
    let notes = env.seed(NOTES, b"draft");
    let log = env.log();
    write(&log, &notes, b"final");
    let pinned = log
        .pin(&PinRequest {
            ids: vec![OpId(1), OpId(9)],
            release: false,
            until: None,
        })
        .unwrap();
    assert_eq!(
        (ids(&pinned.changed), ids(&pinned.not_available)),
        (vec![1], vec![9])
    );
    let record = log
        .history(&HistoryQuery {
            id: Some(OpId(1)),
            ..HistoryQuery::default()
        })
        .unwrap()
        .remove(0);
    assert!(record.pinned);
    let released = log
        .pin(&PinRequest {
            ids: vec![OpId(1)],
            release: true,
            until: None,
        })
        .unwrap();
    assert_eq!(ids(&released.changed), [1]);
}

#[test]
fn space_requires_a_space_reporter() {
    let env = Env::new(&json!({}));
    let error = env.log().space(None).unwrap_err();
    assert_eq!(error.code, ErrorCode::ServiceNotRunning);
}

#[test]
fn catalog_lists_entries_with_held_bytes_and_overdue_limits() {
    let env = Env::new(&json!({ "max_ops": 1 }));
    let log = env.log();
    let a = env.seed("/home/user/docs/a.txt", b"aaaa");
    let b = env.seed("/home/user/docs/b.txt", b"bbbbbb");
    write(&log, &a, b"A");
    write(&log, &b, b"B");

    let mut entries = log.entries(&env.home()).unwrap();
    entries.sort_by_key(|entry| entry.op);
    assert_eq!(
        entries.iter().map(|entry| entry.op.0).collect::<Vec<_>>(),
        [1, 2]
    );
    assert!(
        entries
            .iter()
            .all(|entry| entry.state == EntryState::Committed)
    );
    assert!(entries.iter().all(|entry| entry.bytes > 0 && !entry.pinned));
    assert_eq!(entries[0].overdue, Some(ExpiryReason::Ops));
    assert_eq!(entries[1].overdue, None);

    let items = log.held_items(&env.home(), OpId(1)).unwrap();
    assert_eq!(items.len(), 1);
    assert!(env.exists(&items[0].data));
    let error = log.held_items(&env.home(), OpId(7)).unwrap_err();
    assert_eq!(error.code, ErrorCode::LogNoop);
    let error = log
        .entries(&env.fs.volume(&path("/")).unwrap().id)
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::NotFound);
}

#[test]
fn catalog_releases_items_under_the_entry_lock() {
    let env = Env::new(&json!({}));
    let log = env.log();
    let a = env.seed("/home/user/docs/a.txt", b"aaaa");
    write(&log, &a, b"A");
    let home = env.home();

    let lock = log.lock_entry(&home, OpId(1)).unwrap();
    let error = log.lock_entry(&home, OpId(1)).err().unwrap();
    assert_eq!(error.code, ErrorCode::InUse);
    let item = log.held_items(&home, OpId(1)).unwrap().remove(0);
    log.mark_released(&home, OpId(1), &[item.index]).unwrap();
    let marker = trash_layout().pending(OpId(1)).unwrap();
    assert!(env.exists(&marker));
    assert_eq!(env.state(1), EntryState::Partial);
    env.fs
        .remove_file(&scope(OpId(1), ScopePurpose::Reclaim), &item.data)
        .unwrap();
    log.finish_release(&home, OpId(1)).unwrap();
    assert!(!env.exists(&marker));
    drop(lock);

    let entry = log.entries(&home).unwrap().remove(0);
    assert_eq!((entry.state, entry.bytes), (EntryState::Partial, 0));
    assert!(log.held_items(&home, OpId(1)).unwrap().is_empty());
    log.recover().unwrap();
    assert_eq!(env.state(1), EntryState::Partial);
}

#[test]
fn catalog_reclaims_a_whole_entry_and_leaves_a_tombstone() {
    let env = Env::new(&json!({}));
    let log = env.log();
    let a = env.seed("/home/user/docs/a.txt", b"aaaa");
    write(&log, &a, b"A");
    let home = env.home();

    let lock = log.lock_entry(&home, OpId(1)).unwrap();
    let paths = log
        .begin_reclaim(&home, OpId(1), ExpiryReason::Space)
        .unwrap();
    assert_eq!(paths.entry, *trash_layout().entry(OpId(1)).unwrap().dir());
    assert!(!env.exists(&paths.reap));
    let reclaim = scope(OpId(1), ScopePurpose::Reclaim);
    env.fs
        .rename(&reclaim, &paths.entry, &paths.reap, RenameMode::NoReplace)
        .unwrap();
    let reaped = log.entries(&home).unwrap().remove(0);
    assert_eq!(reaped.state, EntryState::Expiring);
    env.fs.remove_tree(&reclaim, &paths.reap, 1).unwrap();
    let expired = log.complete_reclaim(&home, OpId(1)).unwrap();
    drop(lock);

    assert_eq!(
        expired,
        ExpiredEntry {
            op: OpId(1),
            reason: ExpiryReason::Space
        }
    );
    assert!(env.exists(&trash_layout().tomb(OpId(1)).unwrap()));
    assert!(log.entries(&home).unwrap().is_empty());
    assert_eq!(log.complete_reclaim(&home, OpId(1)).unwrap(), expired);
    let error = log
        .begin_reclaim(&home, OpId(1), ExpiryReason::Space)
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::LogNoop);
    let record = log.history(&HistoryQuery::default()).unwrap().remove(0);
    assert_eq!(record.state, OpState::Expired);
}

#[test]
fn recover_expires_overdue_entries_after_the_recovery() {
    let env = Env::new(&json!({}));
    three_operations(&env);
    env.clock.advance(PAST_AGE_LIMIT);
    let notes = env.seed(NOTES, b"draft");
    env.interrupt(&notes);

    let log = env.log();
    let report = log.recover().unwrap();
    assert_eq!(report.rolled_back, [OpId(4)]);
    assert_eq!(ids(&report.expired), [1, 2, 3]);
    assert_eq!(env.read(&notes), b"draft");
    for op in 1..=3 {
        assert!(env.exists(&trash_layout().tomb(OpId(op)).unwrap()));
    }
    let again = log.recover().unwrap();
    assert!(again.rolled_back.is_empty() && again.expired.is_empty());
}

#[test]
fn first_transaction_recovers_without_expiring_overdue_entries() {
    let env = Env::new(&json!({}));
    let a = env.seed("/home/user/docs/a.txt", b"a");
    write(&env.log(), &a, b"A");
    env.clock.advance(PAST_AGE_LIMIT);
    let notes = env.seed(NOTES, b"draft");
    env.interrupt(&notes);

    let log = env.log();
    let b = env.seed("/home/user/docs/b.txt", b"b");
    assert_eq!(write(&log, &b, b"B").op, Some(OpId(3)));
    assert_eq!(env.read(&notes), b"draft");
    assert_eq!(env.state(1), EntryState::Committed);
    assert_eq!(ids(&log.recover().unwrap().expired), [1]);
}

#[test]
fn recover_reports_the_recovery_when_the_expiry_pass_fails() {
    let env = Env::new(&json!({}));
    let a = env.seed("/home/user/docs/a.txt", b"a");
    write(&env.log(), &a, b"A");
    env.clock.advance(PAST_AGE_LIMIT);

    let crashed = env.crashing_at(FailPoint::ReclaimMoved);
    let error = crashed.recover().unwrap_err();
    assert!(error.details.contains_key("recovered"), "{error:?}");
    drop(crashed);
    env.log().recover().unwrap();
    let b = env.seed("/home/user/docs/b.txt", b"b");
    assert!(write(&env.log(), &b, b"B").op.is_some());
}

#[test]
fn recover_leaves_an_overdue_entry_to_a_later_pass_while_its_lock_is_held() {
    let env = Env::new(&json!({}));
    let log = env.log();
    let a = env.seed("/home/user/docs/a.txt", b"a");
    write(&log, &a, b"A");
    env.clock.advance(PAST_AGE_LIMIT);

    let lock = log.lock_entry(&env.home(), OpId(1)).unwrap();
    assert!(log.recover().unwrap().expired.is_empty());
    assert_eq!(env.state(1), EntryState::Committed);
    drop(lock);
    assert_eq!(ids(&log.recover().unwrap().expired), [1]);
    let b = env.seed("/home/user/docs/b.txt", b"b");
    assert_eq!(write(&log, &b, b"B").op, Some(OpId(2)));
}

/// Log that repeats the expiry review of `recover` at most once per
/// [`REVIEW_INTERVAL`].
fn reviewing_log(env: &Env) -> Log {
    env.builder()
        .review_interval(REVIEW_INTERVAL)
        .build()
        .unwrap()
}

#[test]
fn recover_does_not_repeat_the_review_within_the_review_interval() {
    let env = Env::new(&json!({}));
    let log = reviewing_log(&env);
    let a = env.seed("/home/user/docs/a.txt", b"a");
    write(&log, &a, b"A");
    assert!(log.recover().unwrap().expired.is_empty());
    assert!(env.exists(&path(STATE_DIR).join_name("review-stamp.json").unwrap()));

    env.clock.advance(PAST_AGE_LIMIT);
    assert!(log.recover().unwrap().expired.is_empty());
    assert_eq!(env.state(1), EntryState::Committed);

    env.clock.advance(REVIEW_INTERVAL);
    assert_eq!(ids(&log.recover().unwrap().expired), [1]);
    assert!(log.recover().unwrap().expired.is_empty());
}

#[test]
fn recover_repeats_the_review_after_an_operation_of_the_account() {
    let env = Env::new(&json!({}));
    let log = reviewing_log(&env);
    let a = env.seed("/home/user/docs/a.txt", b"a");
    write(&log, &a, b"A");
    log.recover().unwrap();
    env.clock.advance(PAST_AGE_LIMIT);
    let b = env.seed("/home/user/docs/b.txt", b"b");
    write(&log, &b, b"B");
    assert_eq!(ids(&log.recover().unwrap().expired), [1]);
}

#[test]
fn recover_repeats_the_review_after_a_reboot() {
    let env = Env::new(&json!({}));
    let log = reviewing_log(&env);
    let a = env.seed("/home/user/docs/a.txt", b"a");
    write(&log, &a, b"A");
    log.recover().unwrap();
    env.clock.advance(PAST_AGE_LIMIT);
    assert!(log.recover().unwrap().expired.is_empty());
    env.clock.reboot(Duration::from_secs(1));
    assert_eq!(ids(&log.recover().unwrap().expired), [1]);
}

#[test]
fn recover_reviews_at_every_call_without_a_review_interval() {
    let env = Env::new(&json!({}));
    let log = env.log();
    let a = env.seed("/home/user/docs/a.txt", b"a");
    write(&log, &a, b"A");
    assert!(log.recover().unwrap().expired.is_empty());
    env.clock.advance(PAST_AGE_LIMIT);
    assert_eq!(ids(&log.recover().unwrap().expired), [1]);
    assert!(!env.exists(&path(STATE_DIR).join_name("review-stamp.json").unwrap()));
}

#[test]
fn sweep_does_not_consult_the_review_interval() {
    let env = Env::new(&json!({}));
    let log = reviewing_log(&env);
    let a = env.seed("/home/user/docs/a.txt", b"a");
    write(&log, &a, b"A");
    log.recover().unwrap();
    env.clock.advance(PAST_AGE_LIMIT);
    let swept: Vec<OpId> = log
        .sweep()
        .unwrap()
        .expired
        .iter()
        .map(|entry| entry.op)
        .collect();
    assert_eq!(ids(&swept), [1]);
}

#[test]
fn a_commit_applies_the_limits_once_the_review_interval_has_passed() {
    let env = Env::new(&json!({}));
    let log = reviewing_log(&env);
    let a = env.seed("/home/user/docs/a.txt", b"a");
    write(&log, &a, b"A");
    env.clock.advance(PAST_AGE_LIMIT);
    env.clock.advance(REVIEW_INTERVAL);
    let b = env.seed("/home/user/docs/b.txt", b"b");
    write(&log, &b, b"B");
    // The commit of the second change reviewed the first entry, which is
    // older than the age limit, so nothing is left for the sweep.
    assert!(log.sweep().unwrap().expired.is_empty());
}

#[test]
fn a_review_in_the_background_does_not_hold_the_commit_and_still_applies_the_limits() {
    let env = Env::new(&json!({}));
    let log = env
        .builder()
        .review_interval(REVIEW_INTERVAL)
        .review_in_background(true)
        .build()
        .unwrap();
    let a = env.seed("/home/user/docs/a.txt", b"a");
    write(&log, &a, b"A");
    env.clock.advance(PAST_AGE_LIMIT);
    env.clock.advance(REVIEW_INTERVAL);
    let b = env.seed("/home/user/docs/b.txt", b"b");
    assert_eq!(write(&log, &b, b"B").op, Some(OpId(2)));
    // The review runs on its own thread and expires the first entry soon
    // after the commit returned.
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while env.still_committed(1) && std::time::Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(!env.still_committed(1));
}

#[test]
fn a_commit_without_a_review_interval_leaves_the_limits_to_the_sweep() {
    let env = Env::new(&json!({}));
    let log = env.log();
    let a = env.seed("/home/user/docs/a.txt", b"a");
    write(&log, &a, b"A");
    env.clock.advance(PAST_AGE_LIMIT);
    let b = env.seed("/home/user/docs/b.txt", b"b");
    write(&log, &b, b"B");
    assert_eq!(
        ids(&log
            .sweep()
            .unwrap()
            .expired
            .iter()
            .map(|entry| entry.op)
            .collect::<Vec<_>>()),
        [1]
    );
}

#[test]
fn user_scope_writes_the_configuration_file_in_an_undoable_entry() {
    let env = Env::new(&json!({}));
    let original = "# account settings\n[nurt-trash]\nmax_age = \"1h\"\n";
    let config = env.seed(USER_CONFIG, original.as_bytes());
    let log = env.log_with_user_config();
    for name in ["a", "b", "c"] {
        let target = env.seed(&format!("/home/user/docs/{name}.txt"), name.as_bytes());
        write(&log, &target, b"new");
    }

    let outcome = log.limits(&user_steps(2)).unwrap();
    assert!(outcome.applied);
    assert_eq!(ids(&outcome.expiring), [1]);
    let limits = &outcome.effective[0].limits;
    assert_eq!(limits.max_ops.value, StepLimit::Limited(2));
    assert_eq!(limits.max_ops.source, ConfigLevel::User);
    let written = String::from_utf8(env.read(&config)).unwrap();
    assert!(
        written.starts_with("# account settings\n[nurt-trash]\n"),
        "{written}"
    );
    assert!(written.contains("max_age = \"1h\""), "{written}");
    assert!(written.contains("max_ops = 2"), "{written}");

    let row = env.index_row(OpId(4));
    assert_eq!(row.kind, OpKind::command("trash.limits"));
    assert!(!row.counts_as_step);
    let undone = log
        .undo(&UndoRequest {
            selector: UndoSelector::Op(OpId(4)),
            ..undo_last()
        })
        .unwrap();
    assert_eq!(undone.sources, [OpId(4)]);
    assert_eq!(env.read(&config), original.as_bytes());
}

#[test]
fn user_scope_creates_the_missing_configuration_directories() {
    let env = Env::new(&json!({}));
    let log = env.log_with_user_config();
    let outcome = log.limits(&user_steps(5)).unwrap();
    assert!(outcome.applied && outcome.expiring.is_empty());
    let written = String::from_utf8(env.read(&path(USER_CONFIG))).unwrap();
    assert!(written.contains("[nurt-log]"), "{written}");
    assert!(written.contains("max_ops = 5"), "{written}");
    assert!(!env.index_row(OpId(1)).counts_as_step);

    log.undo(&undo_last()).unwrap();
    assert!(!env.exists(&path(USER_CONFIG)));
    assert!(!env.exists(&path("/home/user/.config")));
}

#[test]
fn user_scope_without_a_configuration_file_is_unsupported() {
    let env = Env::new(&json!({}));
    let log = three_operations(&env);
    for request in [
        user_steps(1),
        LimitsRequest {
            preview: true,
            ..user_steps(1)
        },
    ] {
        let error = log.limits(&request).unwrap_err();
        assert_eq!(error.code, ErrorCode::Unsupported);
        assert_eq!(
            error.message,
            "the trash has no user configuration file; configure its path or use scope: session"
        );
    }
    assert_eq!(log.status(None).unwrap()[0].entries_available, 3);
    let report = log
        .limits(&LimitsRequest {
            steps: None,
            ..user_steps(1)
        })
        .unwrap();
    assert!(!report.applied);
    assert_eq!(
        report.effective[0].limits.max_ops.value,
        StepLimit::Limited(30)
    );
}

#[test]
fn undo_of_another_session_finds_nothing_to_undo() {
    let env = Env::new(&json!({}));
    let notes = env.seed(NOTES, b"draft");
    let log = env.log();
    write(&log, &notes, b"final");
    let error = log
        .undo(&UndoRequest {
            session: Some(SessionId("other".to_owned())),
            ..undo_last()
        })
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::LogNoop);
    assert_eq!(env.read(&notes), b"final");
    assert_eq!(env.state(1), EntryState::Committed);
}

#[test]
fn undo_is_redone_by_another_process_of_the_account() {
    let env = Env::new(&json!({}));
    let notes = env.seed(NOTES, b"draft");
    let first = env.log();
    write(&first, &notes, b"final");
    let undone = first.undo(&undo_last()).unwrap();
    assert_eq!(env.read(&notes), b"draft");
    drop(first);

    let second = env.log();
    let redone = second
        .redo(&RedoRequest {
            undo_entry: None,
            session: None,
            program: program(),
        })
        .unwrap();
    assert_eq!(redone.sources, [undone.entry]);
    assert_eq!(env.read(&notes), b"final");
    assert_eq!(env.state(undone.entry.0), EntryState::Undone);
}

#[test]
fn undo_interrupted_at_each_point_is_rolled_back_by_recovery_and_can_be_repeated() {
    for point in [
        FailPoint::PreserveDurable,
        FailPoint::ApplySwitched,
        FailPoint::ApplyDone,
    ] {
        let env = Env::new(&json!({}));
        let notes = env.seed(NOTES, b"draft");
        let first = env.log();
        write(&first, &notes, b"final");
        drop(first);

        let crashed = env.crashing_at(point);
        assert!(crashed.undo(&undo_last()).is_err(), "{point:?}");
        drop(crashed);

        let log = env.log();
        log.recover().unwrap();
        assert_eq!(env.read(&notes), b"final", "{point:?}");
        assert_eq!(env.state(1), EntryState::Committed, "{point:?}");
        let interrupted = trash_layout().entry(OpId(2)).unwrap();
        if env.exists(&interrupted.state().unwrap()) {
            assert_eq!(env.state(2), EntryState::Undone, "{point:?}");
        }
        let undone = log.undo(&undo_last()).unwrap();
        assert_eq!(undone.sources, [OpId(1)], "{point:?}");
        assert_eq!(env.read(&notes), b"draft", "{point:?}");
    }
}

#[test]
fn undo_of_an_entry_with_a_damaged_manifest_reports_corruption_and_changes_nothing() {
    let env = Env::new(&json!({}));
    let notes = env.seed(NOTES, b"draft");
    let log = env.log();
    write(&log, &notes, b"final");
    let entry = trash_layout().entry(OpId(1)).unwrap();
    manifest::write_atomic(
        env.fs.as_ref(),
        &scope(OpId(1), ScopePurpose::Maintenance),
        entry.dir(),
        &entry.manifest().unwrap(),
        b"damaged",
    )
    .unwrap();
    let error = log
        .undo(&UndoRequest {
            selector: UndoSelector::Op(OpId(1)),
            ..undo_last()
        })
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::TrashCorrupt);
    assert_eq!(env.read(&notes), b"final");
}

#[test]
fn undo_without_a_number_leaves_the_entries_of_another_account_alone() {
    let env = Env::new(&json!({}));
    let notes = env.seed(NOTES, b"draft");
    let other_file = env.seed(OTHER_FILE, b"theirs");
    let mine = env.log();
    let theirs = env.other_account();
    write(&mine, &notes, b"final");
    let foreign = write(&theirs, &other_file, b"changed").op.unwrap();
    assert!(foreign > OpId(1));

    let undone = mine.undo(&undo_last()).unwrap();
    assert_eq!(undone.sources, [OpId(1)]);
    assert_eq!(env.read(&notes), b"draft");
    assert_eq!(env.read(&other_file), b"changed");
    let error = mine.undo(&undo_last()).unwrap_err();
    assert_eq!(error.code, ErrorCode::LogNoop);
    assert_eq!(env.read(&other_file), b"changed");
    assert_eq!(env.state(foreign.0), EntryState::Committed);
}

#[test]
fn history_and_undo_by_number_see_the_entries_of_the_account_only() {
    let env = Env::new(&json!({}));
    let notes = env.seed(NOTES, b"draft");
    let other_file = env.seed(OTHER_FILE, b"theirs");
    let mine = env.log();
    let theirs = env.other_account();
    write(&mine, &notes, b"final");
    let foreign = write(&theirs, &other_file, b"changed").op.unwrap();

    let listed = |log: &Log| {
        log.history(&HistoryQuery::default())
            .unwrap()
            .iter()
            .map(|record| record.id)
            .collect::<Vec<_>>()
    };
    assert_eq!(listed(&mine), [1]);
    assert_eq!(listed(&theirs), [foreign.0]);
    let by_number = UndoRequest {
        selector: UndoSelector::Op(foreign),
        ..undo_last()
    };
    assert!(mine.undo(&by_number).is_err());
    assert_eq!(env.read(&other_file), b"changed");
}

#[allow(clippy::cognitive_complexity)] // one assertion per property of the entry, kept in one table
#[test]
fn an_erase_entry_keeps_nothing_marks_every_target_and_refuses_undo() {
    use nurt_contracts::log::PreserveMode;
    use nurt_contracts::report::Irreversible;

    let env = Env::new(&json!({}));
    let a = env.seed(NOTES, b"a0");
    let b = env.seed(OTHER_FILE, b"b0");
    let log = env.log();

    let mut tx = log.begin(request("erase"));
    tx.allow_incremental();
    for target in [&a, &b] {
        let op = FileOp::remove(target.clone());
        tx.savepoint();
        let kept = tx.preserve(std::slice::from_ref(&op.target)).unwrap();
        assert_eq!(kept[0].mode, PreserveMode::None);
        assert_eq!(kept[0].bytes_held, 0);
        assert_eq!(
            kept[0].irreversible,
            Some(Irreversible::PreviousContentNotKept)
        );
        tx.apply(kept[0].index, op.mutation).unwrap();
        tx.release_savepoint();
    }
    let handle = tx.commit().unwrap();
    assert!(!env.exists(&a));
    assert!(!env.exists(&b));
    assert!(handle.kind.is_erase());
    assert_eq!(handle.targets.len(), 2);
    assert!(
        handle
            .targets
            .iter()
            .all(|target| target.mode == PreserveMode::None && target.bytes_held == 0)
    );
    assert_eq!(handle.irreversible.len(), 2);
    for marker in &handle.irreversible {
        assert_eq!(marker.reason, Irreversible::PreviousContentNotKept);
        let detail = marker.detail.as_deref().unwrap();
        assert!(detail.contains("erased"), "{detail}");
        assert!(detail.contains("on request"), "{detail}");
        assert!(detail.contains("`undo` cannot bring it back"), "{detail}");
        assert!(
            !detail.contains("decision of the configuration"),
            "{detail}"
        );
    }

    let op = handle.op.expect("the operation has an entry");
    let by_number = UndoRequest {
        selector: UndoSelector::Op(op),
        ..undo_last()
    };
    let error = log.undo(&by_number).unwrap_err();
    assert_eq!(error.code(), ErrorCode::LogNoop);
    assert_eq!(
        error.problem.as_deref(),
        Some("not_kept_on_request"),
        "{error:?}"
    );
    assert!(
        error.message.contains("not kept on request"),
        "{}",
        error.message
    );
    // The entry has nothing to restore, so the plain `undo` does not select it.
    let error = log.undo(&undo_last()).unwrap_err();
    assert_eq!(error.code(), ErrorCode::LogNoop);
    assert!(!env.exists(&a));
    assert!(!env.exists(&b));
}

#[test]
fn an_erase_unit_that_fails_is_dropped_and_the_others_stay_in_the_entry() {
    use nurt_contracts::fs::{Etag, FileId};
    use nurt_contracts::log::{Expect, PreserveMode};

    let env = Env::new(&json!({}));
    let a = env.seed(NOTES, b"a0");
    let b = env.seed(OTHER_FILE, b"b0");
    let c = env.seed("/home/user/docs/third.txt", b"c0");
    let log = env.log();

    let mut tx = log.begin(request("erase"));
    tx.allow_incremental();
    let wrong = Etag {
        size: 99,
        modified_ns: 1,
        file_id: FileId {
            volume: 0,
            low: 0,
            high: 0,
        },
        hash: None,
    };
    let mut erased = 0;
    for (target, stale) in [(&a, false), (&b, true), (&c, false)] {
        let mut op = FileOp::remove(target.clone());
        if stale {
            op = op.expecting(Expect::Etag(wrong.clone()));
        }
        tx.savepoint();
        let attempt = match tx.preserve(std::slice::from_ref(&op.target)) {
            Ok(kept) => tx.apply(kept[0].index, op.mutation.clone()).map(drop),
            Err(error) => Err(error),
        };
        match attempt {
            Ok(()) => {
                tx.release_savepoint();
                erased += 1;
            }
            Err(error) => {
                assert!(stale, "{error:?}");
                assert_eq!(error.code(), ErrorCode::Stale);
                tx.rollback_to_savepoint().unwrap();
            }
        }
    }
    assert_eq!(erased, 2);
    let handle = tx.commit().unwrap();
    assert!(!env.exists(&a));
    assert_eq!(env.read(&b), b"b0");
    assert!(!env.exists(&c));
    assert_eq!(handle.targets.len(), 2);
    assert!(
        handle
            .targets
            .iter()
            .all(|target| target.mode == PreserveMode::None)
    );
}

#[test]
fn only_the_erase_command_asks_the_log_to_keep_nothing() {
    let env = Env::new(&json!({}));
    let a = env.seed(NOTES, b"a0");
    let log = env.log();
    let mut tx = log.begin(request("remove"));
    let op = FileOp::remove(a.clone());
    let kept = tx.preserve(std::slice::from_ref(&op.target)).unwrap();
    assert!(kept[0].mode.is_preserved());
    assert_eq!(kept[0].irreversible, None);
    tx.apply(kept[0].index, op.mutation).unwrap();
    let handle = tx.commit().unwrap();
    assert!(!handle.kind.is_erase());
    log.undo(&undo_last()).unwrap();
    assert_eq!(env.read(&a), b"a0");
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl

#[test]
fn undo_restores_a_file_changed_on_a_volume_without_a_trash() {
    let env = Env::new(&json!({}));
    env.fs.seed_dir(&path("/scratch")).unwrap();
    let target = env.seed("/scratch/a.txt", b"old");
    let log = env.trash_with_fallback();

    let handle = write(&log, &target, b"new");
    assert_eq!(handle.op, Some(OpId(1)));
    assert!(handle.irreversible.iter().all(|entry| entry.path.is_none()));
    assert_eq!(env.read(&target), b"new");
    assert_eq!(log.history(&HistoryQuery::default()).unwrap().len(), 1);

    log.undo(&undo_last()).unwrap();
    assert_eq!(env.read(&target), b"old");
}

#[test]
fn undo_removes_a_file_created_on_a_volume_without_a_trash() {
    let env = Env::new(&json!({}));
    env.fs.seed_dir(&path("/scratch")).unwrap();
    let target = path("/scratch/new.txt");
    let log = env.trash_with_fallback();

    let mut tx = log.begin(request("write"));
    apply_ops(
        tx.as_mut(),
        vec![FileOp::create(target.clone(), b"created".to_vec())],
    )
    .unwrap();
    tx.commit().unwrap();
    assert!(env.exists(&target));
    assert_eq!(log.history(&HistoryQuery::default()).unwrap().len(), 1);

    log.undo(&undo_last()).unwrap();
    assert!(!env.exists(&target));
}

#[test]
fn undo_restores_a_file_removed_on_a_volume_without_a_trash() {
    let env = Env::new(&json!({}));
    env.fs.seed_dir(&path("/scratch")).unwrap();
    let target = env.seed("/scratch/gone.txt", b"kept");
    let log = env.trash_with_fallback();

    let mut tx = log.begin(request("remove"));
    apply_ops(tx.as_mut(), vec![FileOp::remove(target.clone())]).unwrap();
    tx.commit().unwrap();
    assert!(!env.exists(&target));

    log.undo(&undo_last()).unwrap();
    assert_eq!(env.read(&target), b"kept");
}

/// A volume without a trash that no other volume serves is not a failure: the
/// previous content goes to the cascade of preservation paths and the entry
/// names it, so that `undo` works.
#[test]
fn a_volume_without_a_trash_and_without_a_fallback_is_kept_by_the_cascade() {
    let env = Env::new(&json!({}));
    env.fs.seed_dir(&path("/scratch")).unwrap();
    let target = env.seed("/scratch/a.txt", b"old");
    let log = env.log();

    let handle = write(&log, &target, b"new");
    assert!(handle.irreversible.is_empty(), "{handle:?}");
    assert_eq!(log.history(&HistoryQuery::default()).unwrap().len(), 1);

    log.undo(&undo_last()).unwrap();
    assert_eq!(env.read(&target), b"old");
}

#[test]
fn undo_restores_a_rename_over_a_file_on_a_volume_without_a_trash() {
    let env = Env::new(&json!({}));
    env.fs.seed_dir(&path("/scratch")).unwrap();
    let from = env.seed("/scratch/a.txt", b"a");
    let to = env.seed("/scratch/b.txt", b"b");
    let log = env.trash_with_fallback();

    let mut tx = log.begin(request("move"));
    apply_ops(
        tx.as_mut(),
        vec![FileOp::rename(from.clone(), to.clone(), true)],
    )
    .unwrap();
    let handle = tx.commit().unwrap();
    assert!(handle.irreversible.iter().all(|entry| entry.path.is_none()));
    assert!(!env.exists(&from));
    assert_eq!(env.read(&to), b"a");

    log.undo(&undo_last()).unwrap();
    assert_eq!(env.read(&from), b"a");
    assert_eq!(env.read(&to), b"b");
}

#[test]
fn redo_repeats_a_rename_over_a_file_on_a_volume_without_a_trash() {
    let env = Env::new(&json!({}));
    env.fs.seed_dir(&path("/scratch")).unwrap();
    let from = env.seed("/scratch/a.txt", b"a");
    let to = env.seed("/scratch/b.txt", b"b");
    let log = env.trash_with_fallback();

    let mut tx = log.begin(request("move"));
    apply_ops(
        tx.as_mut(),
        vec![FileOp::rename(from.clone(), to.clone(), true)],
    )
    .unwrap();
    tx.commit().unwrap();
    log.undo(&undo_last()).unwrap();
    assert_eq!(env.read(&from), b"a");
    assert_eq!(env.read(&to), b"b");

    log.redo(&redo_last()).unwrap();
    assert!(!env.exists(&from));
    assert_eq!(env.read(&to), b"a");

    log.undo(&undo_last()).unwrap();
    assert_eq!(env.read(&from), b"a");
    assert_eq!(env.read(&to), b"b");
}

#[test]
fn undo_restores_a_move_from_a_volume_without_a_trash() {
    let env = Env::new(&json!({}));
    env.fs.seed_dir(&path("/scratch")).unwrap();
    let from = env.seed("/scratch/a.txt", b"a");
    let to = path("/home/user/docs/a.txt");
    let log = env.trash_with_fallback();

    let mut tx = log.begin(request("move"));
    apply_ops(
        tx.as_mut(),
        vec![FileOp::rename(from.clone(), to.clone(), false)],
    )
    .unwrap();
    tx.commit().unwrap();
    assert!(!env.exists(&from));
    assert_eq!(env.read(&to), b"a");

    log.undo(&undo_last()).unwrap();
    assert_eq!(env.read(&from), b"a");
    assert!(!env.exists(&to));
}

/// Trash directories of both volumes, `/` and `/home`.
struct BothTrashes;

impl VolumeTrashes for BothTrashes {
    fn locate(&self, volume: &VolumeInfo) -> TrashLocation {
        if volume.mount == path(HOME) {
            TrashLocation::Active(trash_root())
        } else {
            TrashLocation::Active(path("/nurt.trash"))
        }
    }

    fn active(&self) -> Vec<AbsPath> {
        vec![path("/nurt.trash"), trash_root()]
    }
}

#[test]
fn undo_restores_a_move_across_two_volumes_with_a_trash() {
    let env = Env::new(&json!({}));
    for dir in TrashLayout::new(path("/nurt.trash")).structure().unwrap() {
        env.fs.seed_dir(&dir).unwrap();
    }
    env.fs.seed_dir(&path("/scratch")).unwrap();
    let from = env.seed("/scratch/a.txt", b"a");
    let to = path("/home/user/docs/a.txt");
    let limits =
        ConfiguredLimits::new(&env.layers, false, env.fs.clone(), &path(STATE_DIR)).unwrap();
    let log = LogBuilder::new(
        env.fs.clone(),
        env.admission.clone(),
        env.clock.clone(),
        Arc::new(BothTrashes),
        Arc::new(limits),
        path(STATE_DIR),
    )
    .lock_timeout(LOCK_TIMEOUT)
    .build()
    .unwrap();

    let mut tx = log.begin(request("move"));
    apply_ops(
        tx.as_mut(),
        vec![FileOp::rename(from.clone(), to.clone(), false)],
    )
    .unwrap();
    tx.commit().unwrap();
    assert!(!env.exists(&from));

    log.undo(&undo_last()).unwrap();
    assert_eq!(env.read(&from), b"a");
    assert!(!env.exists(&to));
}

#[test]
fn undo_of_a_move_over_a_file_across_two_volumes_keeps_each_content_at_its_own_address() {
    let env = Env::new(&json!({}));
    for dir in TrashLayout::new(path("/nurt.trash")).structure().unwrap() {
        env.fs.seed_dir(&dir).unwrap();
    }
    env.fs.seed_dir(&path("/scratch")).unwrap();
    let from = env.seed("/scratch/a.txt", b"moved content");
    let to = env.seed("/home/user/docs/a.txt", b"displaced content");
    let limits =
        ConfiguredLimits::new(&env.layers, false, env.fs.clone(), &path(STATE_DIR)).unwrap();
    let log = LogBuilder::new(
        env.fs.clone(),
        env.admission.clone(),
        env.clock.clone(),
        Arc::new(BothTrashes),
        Arc::new(limits),
        path(STATE_DIR),
    )
    .lock_timeout(LOCK_TIMEOUT)
    .build()
    .unwrap();

    let mut tx = log.begin(request("move"));
    apply_ops(
        tx.as_mut(),
        vec![FileOp::rename(from.clone(), to.clone(), true)],
    )
    .unwrap();
    tx.commit().unwrap();
    assert!(!env.exists(&from));
    assert_eq!(env.read(&to), b"moved content");

    log.undo(&undo_last()).unwrap();
    assert_eq!(env.read(&from), b"moved content");
    assert_eq!(env.read(&to), b"displaced content");
}

/// Commits an operation of `command` whose only effect lies outside the file
/// system (as `sysctl.set` or `restart`), with a reason of irreversibility
/// when `irreversible`.
fn external_only(log: &Log, command: &str, irreversible: bool) -> OpId {
    let mut tx = log.begin(request(command));
    let reason = if irreversible {
        Irreversible::ExternalEffect
    } else {
        Irreversible::ServiceChanged
    };
    tx.mark_irreversible(IrreversibleEntry::new(reason));
    tx.record_exempt(ExemptWrite::ObjectStore { repo: path(HOME) });
    tx.commit().unwrap().op.unwrap()
}

/// Covers the case: an entry that inverse programs undid is recorded as
/// undone in the log, so `history`, its filter and a bare `undo` read the
/// state from the log itself.
#[test]
fn an_entry_undone_by_inverse_programs_is_undone_in_the_log() {
    let env = Env::new(&json!({}));
    let log = env.log();
    let op = external_only(&log, "sysctl.set", false);
    log.mark_undone(op).unwrap();
    assert_eq!(env.state(op.0), EntryState::Undone);
    let listed = log.history(&HistoryQuery::default()).unwrap();
    assert_eq!(listed[0].state, OpState::Undone);
    let available = HistoryQuery {
        state: Some(OpState::Available),
        ..HistoryQuery::default()
    };
    assert!(log.history(&available).unwrap().is_empty());
    // A second record changes nothing.
    log.mark_undone(op).unwrap();
    // The log has nothing left to undo, instead of failing on the entry.
    let error = log.undo(&undo_last()).unwrap_err();
    assert_eq!(error.code, ErrorCode::LogNoop, "{error}");
}

/// Covers the case: an entry that changes state while an undo by inverse
/// programs waits for its lock keeps the new state; the state read before
/// the lock does not overwrite it.
#[test]
fn an_entry_changed_while_the_undo_waits_for_its_lock_keeps_its_state() {
    let env = Env::new(&json!({}));
    let log = env
        .builder()
        .lock_timeout(std::time::Duration::from_secs(10))
        .build()
        .unwrap();
    let op = external_only(&log, "sysctl.set", false);
    let lock = log.lock_entry(&env.home(), op).unwrap();
    std::thread::scope(|scope| {
        let waiting = scope.spawn(|| log.mark_undone(op));
        std::thread::sleep(std::time::Duration::from_millis(200));
        assert!(
            !waiting.is_finished(),
            "the undo does not wait for the lock"
        );
        env.set_state(op.0, EntryState::Expiring);
        drop(lock);
        let error = waiting.join().unwrap().unwrap_err();
        assert_eq!(error.code, ErrorCode::LogNoop, "{error}");
    });
    assert_eq!(env.state(op.0), EntryState::Expiring);
}

/// Covers the case: an entry with content that the log restores keeps the
/// state of the log.
#[test]
fn an_entry_with_restorable_content_is_not_marked() {
    let env = Env::new(&json!({}));
    let notes = env.seed(NOTES, b"one");
    let log = env.log();
    let op = write(&log, &notes, b"two").op.unwrap();
    let error = log.mark_undone(op).unwrap_err();
    assert_eq!(error.code, ErrorCode::LogNoop, "{error}");
    let error = log
        .mark_expired(op, ExpiryReason::Irreversible)
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::LogNoop, "{error}");
    assert_eq!(env.state(op.0), EntryState::Committed);
    assert_eq!(
        log.mark_undone(OpId(99)).unwrap_err().code,
        ErrorCode::LogNoop
    );
}

/// Covers the case: an irreversible entry with nothing to restore expires at
/// once with the reason `irreversible`.
#[test]
fn an_irreversible_entry_with_nothing_to_restore_expires_at_once() {
    let env = Env::new(&json!({}));
    let log = env.log();
    let op = external_only(&log, "restart", true);
    log.mark_expired(op, ExpiryReason::Irreversible).unwrap();
    let listed = log
        .history(&HistoryQuery {
            id: Some(op),
            ..HistoryQuery::default()
        })
        .unwrap();
    assert_eq!(listed[0].state, OpState::Expired);
    assert_eq!(listed[0].expired_by.as_deref(), Some("irreversible"));
    let expired = HistoryQuery {
        state: Some(OpState::Expired),
        limit: Some(1),
        ..HistoryQuery::default()
    };
    assert_eq!(log.history(&expired).unwrap().len(), 1);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
