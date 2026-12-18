// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-trash::retention::ctx::tests
// Responsibility:   Tests of ctx.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-18
// License:          see the LICENSE file or https://www.danaco-group.pl

use std::cell::RefCell;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use nurt_contracts::config::{ConfigLevel, OverwriteStrategy, StepLimit};
use nurt_contracts::env::{Clock as _, WallTime};
use nurt_contracts::fs::{ContentHash, Fs as _, VolumeInfo};
use nurt_contracts::log::{
    ExpiredEntry, LimitsRequest, LimitsScope, OpKind, PurgeRequest, PurgeSelector, SessionId,
    StatusRequest,
};
use nurt_fs::clock::VirtualClock;
use nurt_fs::failpoint::{
    FailAction, FailPlan, FailRule, Failpoints, NoFailpoints, SeededFailpoints,
};
use nurt_fs::mem::{MemFs, VolumeSpec};
use serde_json::{Value, json};

use super::super::expiry::{
    BudgetAdmission, ORPHAN_LOCKS_PER_PASS, admit_size, complete_reap, purge, sweep,
};
use super::super::limits::{SESSION_DIR, limits, status};
use super::super::resolve::ConfiguredLimits;
use super::*;
use crate::layout::StateLayout;
use crate::manifest::{IndexRow, Integrity};
use crate::store::test_support::TestAdmission;
use crate::store::{Settings, TrashLocation, VolumeTrashes};

const MIB: u64 = 1 << 20;
const GIB: u64 = 1 << 30;
const MINUTE: u64 = 60;
const HOUR: u64 = 3600;
const DAY: u64 = 24 * HOUR;
/// Volume of the home directory, which also holds the state directory.
const HOME: &str = "/home";
const HOME_CAPACITY: u64 = 500 * GIB;
/// Second volume with a log.
const DATA: &str = "/mnt/data";
const DATA_CAPACITY: u64 = 100 * GIB;
const STATE_DIR: &str = "/home/user/.local/state/nurt";
/// Short lock wait, so that a held entry lock fails the call at once.
const LOCK_TIMEOUT: Duration = Duration::from_millis(20);

/// Builds the absolute path of the mount point.
fn mount(path: &str) -> AbsPath {
    AbsPath::for_test(path)
}

/// Returns the state directory of the tests.
fn state_dir() -> AbsPath {
    mount(STATE_DIR)
}

/// Returns the layout of the trash directory on the volume `volume`.
fn trash_of(volume: &str) -> TrashLayout {
    TrashLayout::new(mount(volume).join_name("nurt.trash").unwrap())
}

/// Builds the expired entry with the operation and the reason.
fn expired(op: u64, reason: ExpiryReason) -> ExpiredEntry {
    ExpiredEntry {
        op: OpId(op),
        reason,
    }
}

/// Returns the numbers of the operations.
fn ops(list: &[OpId]) -> Vec<u64> {
    list.iter().map(|op| op.0).collect()
}

/// Builds the limits request that sets the step limit.
fn steps(count: u32, scope: LimitsScope, preview: bool) -> LimitsRequest {
    LimitsRequest {
        steps: Some(StepLimit::Limited(count)),
        age: None,
        size: None,
        scope,
        volume: None,
        preview,
    }
}

/// Returns the limits scope of the test session.
fn session() -> LimitsScope {
    LimitsScope::Session(SessionId("s1".to_owned()))
}

/// Log directories of both volumes, always active.
struct Logs(Vec<AbsPath>);

impl VolumeTrashes for Logs {
    /// Returns the trash directory of the volume as active and any other volume as having no anchor.
    fn locate(&self, volume: &VolumeInfo) -> TrashLocation {
        self.0
            .iter()
            .find(|dir| dir.parent().as_ref() == Some(&volume.mount))
            .map_or(TrashLocation::Inactive(InactiveReason::NoAnchor), |dir| {
                TrashLocation::Active(dir.clone())
            })
    }

    /// Returns the active volumes.
    fn active(&self) -> Vec<AbsPath> {
        self.0.clone()
    }
}

/// In-memory file system with the volumes `/`, `/home` (500 GiB) and
/// `/mnt/data` (100 GiB), a virtual clock and the user configuration
/// layer `{ log: <settings> }`.
struct Env {
    fs: Arc<MemFs>,
    clock: Arc<VirtualClock>,
    admission: Arc<TestAdmission>,
    layers: Vec<ConfigLayer>,
    index: RefCell<Vec<u8>>,
}

impl Env {
    /// Creates the test world with the limits `settings` in the user
    /// configuration layer.
    fn new(settings: Value) -> Self {
        let clock = Arc::new(VirtualClock::default());
        let fs = MemFs::builder()
            .clock(clock.clone())
            .volume(VolumeSpec::posix(mount("/")))
            .volume(VolumeSpec::posix(mount(HOME)).with_capacity(HOME_CAPACITY))
            .volume(VolumeSpec::posix(mount(DATA)).with_capacity(DATA_CAPACITY))
            .build()
            .unwrap();
        for volume in [HOME, DATA] {
            for dir in trash_of(volume).structure().unwrap() {
                fs.seed_dir(&dir).unwrap();
            }
        }
        fs.seed_dir(&state_dir()).unwrap();
        let values = crate::retention::resolve::config_sections(settings);
        Self {
            fs: Arc::new(fs),
            clock,
            admission: Arc::new(TestAdmission::default()),
            layers: vec![ConfigLayer::new(
                ConfigLevel::User,
                "user.toml",
                values.as_object().cloned().unwrap_or_default(),
            )],
            index: RefCell::new(Vec::new()),
        }
    }

    /// Builds a context without fail points.
    fn ctx(&self) -> LogCtx {
        self.ctx_with(Arc::new(NoFailpoints))
    }

    /// Builds a context that simulates a crash at the fail point `point`.
    fn crashing_at(&self, point: FailPoint) -> LogCtx {
        let rule = FailRule {
            point,
            n: None,
            occurrence: 0,
            action: FailAction::Crash,
        };
        self.ctx_with(Arc::new(SeededFailpoints::new(FailPlan::at(0, rule))))
    }

    /// Builds the context with the fail points `failpoints`, over the file system, the limits and the logs of both volumes.
    fn ctx_with(&self, failpoints: Arc<dyn Failpoints>) -> LogCtx {
        let limits =
            ConfiguredLimits::new(&self.layers, false, self.fs.clone(), &state_dir()).unwrap();
        LogCtx {
            fs: self.fs.clone(),
            providers: Vec::new(),
            admission: self.admission.clone(),
            limits: Arc::new(limits),
            clock: self.clock.clone(),
            logs: Arc::new(Logs(vec![
                trash_of(HOME).root().clone(),
                trash_of(DATA).root().clone(),
            ])),
            state: StateLayout::new(state_dir()),
            failpoints,
            settings: Settings {
                overwrite: OverwriteStrategy::default(),
                lock_timeout: LOCK_TIMEOUT,
                reference_schemes: Vec::new(),
                review_interval: std::time::Duration::ZERO,
                review_in_background: false,
            },
            space: None,
            startup: OnceLock::new(),
            rescue: crate::rescue::Rescue::default(),
        }
    }

    /// Commits entry `op` with one part of the given logical size per
    /// volume and appends its row to the operation index.
    fn commit(&self, op: u64, parts: &[(&str, u64)]) {
        self.commit_by(op, parts, None);
    }

    /// As [`Env::commit`], for an entry made by `account`; the index of
    /// the account under test has no row for the entry of another one.
    fn commit_by(&self, op: u64, parts: &[(&str, u64)], account: Option<&str>) {
        let stamp = self.clock.stamp();
        for (volume, bytes) in parts {
            let entry = trash_of(volume).entry(OpId(op)).unwrap();
            self.fs.seed_dir(entry.dir()).unwrap();
            let manifest = Manifest {
                v: manifest::FORMAT_VERSION,
                op: OpId(op),
                uuid: uuid::Uuid::nil(),
                time: stamp.wall,
                time_basis: stamp.clone(),
                kind: OpKind::command("write"),
                session: None,
                account: account.map(account_of),
                ast_hash: ContentHash([0; 32]),
                ast: serde_json::Value::Null,
                corrections: Vec::new(),
                bulk: false,
                counts_as_step: true,
                targets: Vec::new(),
                parts: Vec::new(),
                bytes_held: *bytes,
                irreversible: Vec::new(),
                notable: Vec::new(),
                exempt: Vec::new(),
                expires: None,
                undo_of: Vec::new(),
                redo_of: None,
                scope: None,
                items: Vec::new(),
                integrity: Integrity::default(),
            };
            self.fs
                .seed_file(&entry.manifest().unwrap(), &manifest.encode().unwrap())
                .unwrap();
            self.fs
                .seed_file(
                    &entry.state().unwrap(),
                    &StateRecord::new(EntryState::Committed).encode(),
                )
                .unwrap();
        }
        if account.is_some_and(|owner| owner != STATE_DIR) {
            return;
        }
        let row = IndexRow {
            op: OpId(op),
            time: stamp.wall,
            kind: OpKind::command("write"),
            session: None,
            bulk: false,
            counts_as_step: true,
            parts: Vec::new(),
        };
        let mut index = self.index.borrow_mut();
        index.extend(row.encode().unwrap());
        let state = StateLayout::new(state_dir());
        self.replace(state.root(), &state.index().unwrap(), &index);
    }

    /// Commits the operations of the range on the volume.
    fn commit_all(&self, volume: &str, ops: std::ops::RangeInclusive<u64>) {
        for op in ops {
            self.commit(op, &[(volume, MIB)]);
        }
    }

    /// Replaces the file at the path in the directory with the content.
    fn replace(&self, dir: &AbsPath, path: &AbsPath, content: &[u8]) {
        let scope = scope(MAINTENANCE_OP, ScopePurpose::Maintenance);
        manifest::write_atomic(self.fs.as_ref(), &scope, dir, path, content).unwrap();
    }

    /// Overwrites the state record of the entry `op` of `volume` with text that is not a state record.
    fn corrupt_state(&self, volume: &str, op: u64) {
        let entry = trash_of(volume).entry(OpId(op)).unwrap();
        self.replace(entry.dir(), &entry.state().unwrap(), b"not a state record");
    }

    /// Pins the entry `op` of `volume` until `until` by writing a pin file.
    fn pin(&self, volume: &str, op: u64, until: WallTime) {
        let mut pins = PinSet::default();
        pins.pin(OpId(op), until);
        self.fs
            .seed_file(&trash_of(volume).pins().unwrap(), &pins.to_bytes().unwrap())
            .unwrap();
    }

    /// Lists the numbers of the entries that remain in the log of `volume`, in ascending order.
    fn live(&self, volume: &str) -> Vec<u64> {
        let mut live: Vec<u64> = layout::entries(self.fs.as_ref(), &trash_of(volume))
            .unwrap()
            .into_iter()
            .map(|op| op.0)
            .collect();
        live.sort_unstable();
        live
    }

    /// Returns whether the path exists.
    fn exists(&self, path: &AbsPath) -> bool {
        exists(self.fs.as_ref(), path).unwrap()
    }

    /// Returns the names of the entries of the directory.
    fn names(&self, dir: &AbsPath) -> Vec<String> {
        list_names(self.fs.as_ref(), dir).unwrap()
    }

    /// Returns the information about the volume of the path.
    fn volume(&self, path: &str) -> VolumeInfo {
        self.fs.volume(&mount(path)).unwrap()
    }
}

/// Account that shares the log of `HOME` with the one under test.
const OTHER_ACCOUNT: &str = "/srv/other/.local/state/nurt";

/// Identifier of the account whose state directory is `dir`, as
/// [`StateLayout::account_id`] writes it: in the native form of the host.
fn account_of(dir: &str) -> String {
    mount(dir).as_path().to_string_lossy().into_owned()
}

/// Returns the numbers and the states of the entries.
fn states(facts: &[EntryFacts]) -> Vec<(u64, EntryState)> {
    facts.iter().map(|part| (part.op.0, part.state)).collect()
}

/// Covers the case: a review does not read the state of an entry of another account.
#[test]
fn a_review_does_not_read_the_state_of_an_entry_of_another_account() {
    let env = Env::new(json!({}));
    env.commit_by(1, &[(HOME, MIB)], Some(OTHER_ACCOUNT));
    env.commit_by(2, &[(HOME, MIB)], Some(STATE_DIR));
    env.commit_by(3, &[(HOME, MIB)], None);
    for op in 1..=3 {
        env.corrupt_state(HOME, op);
    }
    let ctx = env.ctx();
    let store = CtxStore(&ctx);
    let full = store.entries(&mount(HOME)).unwrap();
    let review = store.review_entries(&mount(HOME)).unwrap();
    assert_eq!(
        states(&full),
        [
            (1, EntryState::Corrupt),
            (2, EntryState::Corrupt),
            (3, EntryState::Corrupt)
        ]
    );
    assert_eq!(
        states(&review),
        [
            (1, EntryState::Committed),
            (2, EntryState::Corrupt),
            (3, EntryState::Corrupt)
        ],
        "only the state of the entry of the other account is not read"
    );
    assert_eq!(review[0].bytes_held, full[0].bytes_held);
    assert_eq!(review[0].account, Some(account_of(OTHER_ACCOUNT)));
}

/// Covers the case: a review expires only own entries and counts the bytes of the others.
#[test]
fn a_review_expires_only_own_entries_and_counts_the_bytes_of_the_others() {
    let env = Env::new(json!({ "max_size": "4mib" }));
    for op in 1..=3 {
        env.commit_by(op, &[(HOME, MIB)], Some(OTHER_ACCOUNT));
    }
    for op in 4..=6 {
        env.commit_by(op, &[(HOME, MIB)], Some(STATE_DIR));
    }
    let report = sweep(&env.ctx()).unwrap();
    assert_eq!(
        report.expired,
        [
            expired(4, ExpiryReason::Size),
            expired(5, ExpiryReason::Size)
        ]
    );
    assert_eq!(env.live(HOME), [1, 2, 3, 6]);
}

/// Covers the case: the review stamp measures the operation index in the
/// command log of the account, which need not be the state directory, so a
/// commit makes the next review due.
#[test]
fn the_review_stamp_measures_the_index_in_the_command_log() {
    let env = Env::new(json!({}));
    let log_dir = mount(HOME).join_name("command-log").unwrap();
    env.fs.seed_dir(&log_dir).unwrap();
    let mut ctx = env.ctx();
    ctx.state = StateLayout::new(state_dir()).with_log(log_dir);
    let store = CtxStore(&ctx);
    assert_eq!(store.index_len().unwrap(), 0);
    env.fs
        .seed_file(&ctx.state.index().unwrap(), b"{}\n")
        .unwrap();
    assert_eq!(store.index_len().unwrap(), 3);
    let stamp = super::super::review::ReviewStamp::observe(&store).unwrap();
    assert_eq!(stamp.index_len, 3);
}

/// Checks that sweep expires the entry over the step limit.
#[test]
fn sweep_expires_the_entry_over_the_step_limit() {
    let env = Env::new(json!({}));
    env.commit_all(HOME, 1..=31);
    let ctx = env.ctx();
    let report = sweep(&ctx).unwrap();
    assert_eq!(report.expired, [expired(1, ExpiryReason::Ops)]);
    assert_eq!(report.bytes, MIB);
    assert_eq!(env.live(HOME), (2..=31).collect::<Vec<_>>());
    let log = trash_of(HOME);
    assert!(!env.exists(log.reaped(OpId(1)).unwrap().dir()));
    assert!(env.exists(&log.tomb(OpId(1)).unwrap()));
    assert!(env.exists(&state_dir().join_name(AGE_STATE_FILE).unwrap()));
    assert!(sweep(&ctx).unwrap().expired.is_empty());
}

/// Covers the case: sweep measures age by the wall clock including suspend.
#[test]
fn sweep_measures_age_by_the_wall_clock_including_suspend() {
    let env = Env::new(json!({ "max_age": "30m" }));
    env.commit(1, &[(HOME, MIB)]);
    let ctx = env.ctx();
    env.clock.advance(Duration::from_secs(30 * MINUTE - 1));
    assert!(sweep(&ctx).unwrap().expired.is_empty());
    env.clock.advance(Duration::from_secs(1));
    assert_eq!(
        sweep(&ctx).unwrap().expired,
        [expired(1, ExpiryReason::Time)]
    );

    env.commit(2, &[(HOME, MIB)]);
    env.clock.suspend(Duration::from_secs(2 * HOUR));
    assert_eq!(
        sweep(&ctx).unwrap().expired,
        [expired(2, ExpiryReason::Time)]
    );
}

/// Covers the case: sweep measures age by running time with the active clock.
#[test]
fn sweep_measures_age_by_running_time_with_the_active_clock() {
    let env = Env::new(json!({ "age_clock": "active", "max_age": "30m" }));
    env.commit(1, &[(HOME, MIB)]);
    let ctx = env.ctx();
    env.clock.suspend(Duration::from_secs(2 * HOUR));
    assert!(sweep(&ctx).unwrap().expired.is_empty());
    env.clock.advance(Duration::from_secs(30 * MINUTE));
    assert_eq!(
        sweep(&ctx).unwrap().expired,
        [expired(1, ExpiryReason::Time)]
    );
}

/// Covers the case: sweep keeps a pinned entry over the step limit.
#[test]
fn sweep_keeps_a_pinned_entry_over_the_step_limit() {
    let env = Env::new(json!({}));
    env.commit_all(HOME, 1..=31);
    env.pin(
        HOME,
        1,
        env.clock.now().saturating_add(Duration::from_secs(DAY)),
    );
    let ctx = env.ctx();
    assert!(sweep(&ctx).unwrap().expired.is_empty());
    assert_eq!(env.live(HOME).first(), Some(&1));
}

/// Checks that sweep keeps every entry while the pin file is damaged.
#[test]
fn sweep_keeps_every_entry_while_the_pin_file_is_damaged() {
    let env = Env::new(json!({}));
    env.commit_all(HOME, 1..=31);
    env.fs
        .seed_file(&trash_of(HOME).pins().unwrap(), b"not a pin file")
        .unwrap();
    let ctx = env.ctx();
    assert!(sweep(&ctx).unwrap().expired.is_empty());
    assert_eq!(env.live(HOME).len(), 31);
}

/// Checks that sweep leaves the entry unchanged while its lock is held.
#[test]
fn sweep_leaves_the_entry_unchanged_while_its_lock_is_held() {
    let env = Env::new(json!({}));
    env.commit_all(HOME, 1..=31);
    let log = trash_of(HOME);
    env.fs.seed_dir(&log.lock_dir().unwrap()).unwrap();
    let lock = env
        .fs
        .lock_exclusive(&log.entry_lock(OpId(1)).unwrap(), LOCK_TIMEOUT)
        .unwrap();
    let ctx = env.ctx();
    assert!(sweep(&ctx).unwrap().expired.is_empty());
    assert_eq!(env.live(HOME).len(), 31);
    assert!(!env.exists(log.reaped(OpId(1)).unwrap().dir()));
    drop(lock);
    assert!(env.exists(&log.entry_lock(OpId(1)).unwrap()));
    assert_eq!(
        sweep(&ctx).unwrap().expired,
        [expired(1, ExpiryReason::Ops)]
    );
    assert!(
        !env.exists(&log.entry_lock(OpId(1)).unwrap()),
        "the lock file of a reclaimed entry is removed with it"
    );
}

/// Creates the empty lock file of entry `op` in the log of `HOME`.
fn seed_lock(env: &Env, op: u64) -> AbsPath {
    let path = trash_of(HOME).entry_lock(OpId(op)).unwrap();
    env.fs.seed_file(&path, b"").unwrap();
    path
}

/// Creates the locks for the operations of the range and returns their paths.
fn seed_locks(env: &Env, ops: std::ops::RangeInclusive<u64>) -> Vec<AbsPath> {
    ops.map(|op| seed_lock(env, op)).collect()
}

/// Checks that sweep removes the lock files that belong to no entry.
#[test]
fn sweep_removes_the_lock_files_that_belong_to_no_entry() {
    let env = Env::new(json!({ "max_age": "7d" }));
    env.commit_all(HOME, 1..=3);
    let live = seed_locks(&env, 1..=3);
    let orphans = seed_locks(&env, 100..=102);
    let log_lock = trash_of(HOME).log_lock().unwrap();
    env.fs.seed_file(&log_lock, b"").unwrap();
    env.clock.advance(Duration::from_secs(HOUR));
    assert!(sweep(&env.ctx()).unwrap().expired.is_empty());
    for path in &orphans {
        assert!(!env.exists(path), "{path} is an orphan");
    }
    for path in live.iter().chain([&log_lock]) {
        assert!(env.exists(path), "{path} belongs to the log");
    }
}

/// Covers the case: sweep keeps a young lock file and a lock file that is held.
#[test]
fn sweep_keeps_a_young_lock_file_and_a_lock_file_that_is_held() {
    let env = Env::new(json!({}));
    let held = seed_lock(&env, 100);
    env.clock.advance(Duration::from_secs(HOUR));
    let young = seed_lock(&env, 101);
    let lock = env
        .fs
        .lock_exclusive(&held, LOCK_TIMEOUT)
        .expect("the lock of the orphan is free");
    let ctx = env.ctx();
    sweep(&ctx).unwrap();
    assert!(env.exists(&held), "a file that a process holds is kept");
    assert!(env.exists(&young), "a young file is not examined");
    drop(lock);
    sweep(&ctx).unwrap();
    assert!(!env.exists(&held), "a released orphan is removed");
    assert!(env.exists(&young), "a young file is still not examined");
    env.clock.advance(Duration::from_secs(HOUR));
    sweep(&ctx).unwrap();
    assert!(!env.exists(&young), "the file is removed once it is old");
}

/// Checks that sweep keeps the lock file of every kind of entry.
#[test]
fn sweep_keeps_the_lock_file_of_every_kind_of_entry() {
    let env = Env::new(json!({}));
    let log = trash_of(HOME);
    env.fs
        .seed_file(&log.pending(OpId(200)).unwrap(), b"")
        .unwrap();
    env.fs
        .seed_dir(log.entry_tmp(OpId(201)).unwrap().dir())
        .unwrap();
    env.fs
        .seed_dir(log.reaped(OpId(202)).unwrap().dir())
        .unwrap();
    env.fs
        .seed_dir(log.entry(OpId(203)).unwrap().dir())
        .unwrap();
    let locks = seed_locks(&env, 200..=203);
    env.clock.advance(Duration::from_secs(HOUR));
    sweep(&env.ctx()).unwrap();
    for path in &locks {
        assert!(env.exists(path), "{path} belongs to an entry");
    }
}

/// Covers the case: a pass examines a limited number of lock files.
#[test]
fn a_pass_examines_a_limited_number_of_lock_files() {
    let env = Env::new(json!({}));
    let total = u64::try_from(ORPHAN_LOCKS_PER_PASS).unwrap() + 5;
    let orphans = seed_locks(&env, 1..=total);
    env.clock.advance(Duration::from_secs(HOUR));
    let ctx = env.ctx();
    sweep(&ctx).unwrap();
    let left: Vec<&AbsPath> = orphans.iter().filter(|path| env.exists(path)).collect();
    assert_eq!(left, orphans.iter().rev().take(5).rev().collect::<Vec<_>>());
    sweep(&ctx).unwrap();
    assert!(orphans.iter().all(|path| !env.exists(path)));
}

/// Checks that purge removes every orphaned lock file of the selected volume.
#[test]
fn purge_removes_every_orphaned_lock_file_of_the_selected_volume() {
    let env = Env::new(json!({}));
    let total = u64::try_from(ORPHAN_LOCKS_PER_PASS).unwrap() * 2;
    let orphans = seed_locks(&env, 1..=total);
    let other = trash_of(DATA).entry_lock(OpId(1)).unwrap();
    env.fs.seed_file(&other, b"").unwrap();
    env.clock.advance(Duration::from_secs(HOUR));
    let request = PurgeRequest {
        volume: Some(mount(HOME)),
        selector: PurgeSelector::All,
        scope: nurt_contracts::log::LogScope::AllAccounts,
        session: None,
    };
    purge(&env.ctx(), &request).unwrap();
    assert!(orphans.iter().all(|path| !env.exists(path)));
    assert!(env.exists(&other), "the other volume is not selected");
}

/// Checks that sweep removes the temporary files of atomic writes that a
/// stopped process left in the state directory and in the trash directory, and
/// keeps a young file and the file of another writer.
#[test]
fn sweep_removes_the_temporary_files_that_a_stopped_process_left() {
    let env = Env::new(json!({}));
    env.commit_all(HOME, 1..=1);
    let in_state = state_dir()
        .join_name("..nurt-write.4242.7.1a2b.tmp")
        .unwrap();
    let in_log = trash_of(HOME)
        .root()
        .join_name(".nurt-write.1092-3-0001f00d")
        .unwrap();
    let other = state_dir().join_name(".index.json.4242.1.tmp").unwrap();
    for path in [&in_state, &in_log, &other] {
        env.fs.seed_file(path, b"partial").unwrap();
    }
    let ctx = env.ctx();
    sweep(&ctx).unwrap();
    assert!(
        env.exists(&in_state),
        "a young file may belong to a write in progress"
    );
    assert!(
        env.exists(&in_log),
        "a young file may belong to a write in progress"
    );
    env.clock.advance(Duration::from_secs(HOUR));
    let young = state_dir()
        .join_name("..nurt-write.4242.8.1a2c.tmp")
        .unwrap();
    env.fs.seed_file(&young, b"partial").unwrap();
    sweep(&ctx).unwrap();
    assert!(
        !env.exists(&in_state),
        "{in_state} was left by a stopped process"
    );
    assert!(
        !env.exists(&in_log),
        "{in_log} was left by a stopped process"
    );
    assert!(env.exists(&young), "a young file is not removed");
    assert!(env.exists(&other), "a file of another writer is kept");
}

/// Covers the case: corrupt entries are counted but never expired.
#[test]
fn corrupt_entries_are_counted_but_never_expired() {
    let env = Env::new(json!({}));
    env.commit_all(HOME, 1..=31);
    env.corrupt_state(HOME, 1);
    let ctx = env.ctx();
    assert!(sweep(&ctx).unwrap().expired.is_empty());
    let state = status(&ctx, &StatusRequest::account(Some(mount(HOME))))
        .unwrap()
        .remove(0);
    assert_eq!((state.entries_total, state.entries_available), (31, 30));
    assert_eq!(state.oldest.map(|oldest| oldest.op), Some(OpId(2)));
}

/// Checks that session limits expire entries and reach the store limits.
#[test]
fn session_limits_expire_entries_and_reach_the_store_limits() {
    let env = Env::new(json!({}));
    env.commit_all(HOME, 1..=25);
    let ctx = env.ctx();
    let lowered = limits(&ctx, &steps(10, session(), false)).unwrap();
    assert!(lowered.applied);
    assert_eq!(ops(&lowered.expiring), (1..=15).collect::<Vec<_>>());
    assert_eq!(lowered.expiring_bytes, 15 * MIB);
    assert_eq!(env.live(HOME), (16..=25).collect::<Vec<_>>());
    assert_eq!(
        env.names(&state_dir().join_name(SESSION_DIR).unwrap())
            .len(),
        1
    );
    let effective = ctx.limits.effective(&env.volume(HOME));
    assert_eq!(effective.max_ops.value, StepLimit::Limited(10));
    assert_eq!(effective.max_ops.source, ConfigLevel::Runtime);

    let raised = limits(&ctx, &steps(30, session(), false)).unwrap();
    assert!(raised.expiring.is_empty());
    assert_eq!(env.live(HOME), (16..=25).collect::<Vec<_>>());
    assert!(env.exists(&trash_of(HOME).tomb(OpId(15)).unwrap()));
}

/// Covers the case: limits preview changes nothing.
#[test]
fn limits_preview_changes_nothing() {
    let env = Env::new(json!({}));
    env.commit_all(HOME, 1..=25);
    let ctx = env.ctx();
    let outcome = limits(&ctx, &steps(10, session(), true)).unwrap();
    assert!(!outcome.applied);
    assert_eq!(outcome.expiring.len(), 15);
    assert_eq!(outcome.expiring_bytes, 15 * MIB);
    assert_eq!(env.live(HOME).len(), 25);
    assert!(
        env.names(&state_dir().join_name(SESSION_DIR).unwrap())
            .is_empty()
    );
}

/// Covers the case: user scope is unsupported without the user configuration file.
#[test]
fn user_scope_is_unsupported_without_the_user_configuration_file() {
    let env = Env::new(json!({}));
    env.commit_all(HOME, 1..=12);
    let ctx = env.ctx();
    let error = limits(&ctx, &steps(10, LimitsScope::User, false)).unwrap_err();
    assert_eq!(error.code(), ErrorCode::Unsupported);
    assert_eq!(
        error.message,
        "the trash has no user configuration file; configure its path or use scope: session"
    );
    assert_eq!(env.live(HOME).len(), 12);
    let error = limits(&ctx, &steps(10, LimitsScope::User, true)).unwrap_err();
    assert_eq!(error.code(), ErrorCode::Unsupported);
    let mut report = steps(10, LimitsScope::User, false);
    report.steps = None;
    assert!(!limits(&ctx, &report).unwrap().applied);
}

/// Covers the case: status reports every volume and the volume of a path.
#[test]
fn status_reports_every_volume_and_the_volume_of_a_path() {
    let env = Env::new(json!({}));
    for op in 1..=3 {
        env.commit(op, &[(HOME, 4 * MIB)]);
    }
    env.commit(4, &[(DATA, MIB)]);
    let ctx = env.ctx();
    let states = status(&ctx, &StatusRequest::account(None)).unwrap();
    let volumes: Vec<AbsPath> = states.iter().map(|state| state.volume.clone()).collect();
    assert_eq!(volumes, [mount(HOME), mount(DATA)]);
    let home = &states[0];
    assert_eq!(
        (
            home.entries_total,
            home.entries_available,
            home.entries_expired
        ),
        (3, 3, 0)
    );
    assert_eq!(home.bytes_held, 12 * MIB);
    assert_eq!(home.oldest.as_ref().map(|oldest| oldest.op), Some(OpId(1)));
    assert_eq!(home.limits.max_ops.value, StepLimit::Limited(30));
    assert_eq!(home.limits.max_ops.source, ConfigLevel::Builtin);
    assert_eq!((home.inactive, home.over_limit), (None, 0));

    let data = status(
        &ctx,
        &StatusRequest::account(Some(mount("/mnt/data/project"))),
    )
    .unwrap();
    assert_eq!(data.len(), 1);
    assert_eq!(data[0].volume, mount(DATA));
    let unused = status(&ctx, &StatusRequest::account(Some(mount("/srv")))).unwrap();
    assert_eq!(unused.len(), 1);
    assert_eq!(unused[0].volume, mount("/"));
    assert_eq!(
        (unused[0].entries_total, unused[0].entries_available),
        (0, 0)
    );

    *env.admission.liveness.lock().unwrap() = ServiceLiveness::Down;
    assert!(
        status(&ctx, &StatusRequest::account(None))
            .unwrap()
            .iter()
            .all(|state| state.inactive == Some(InactiveReason::ServiceDown))
    );
}

/// Checks that share of free space counts the bytes held by the log.
#[test]
fn share_of_free_space_counts_the_bytes_held_by_the_log() {
    let env = Env::new(json!({ "max_size": "10%free" }));
    env.commit(1, &[(DATA, GIB)]);
    let ctx = env.ctx();
    let state = status(&ctx, &StatusRequest::account(Some(mount(DATA))))
        .unwrap()
        .remove(0);
    let free = env.fs.space(&env.volume(DATA).id).unwrap().available;
    assert_eq!(state.limits.max_size_bytes, Some((free + GIB) / 10));
}

/// Returns the limits of the volume `/home` as the status command reports them.
fn home_limits(env: &Env) -> nurt_contracts::log::EffectiveRetention {
    let ctx = env.ctx();
    status(&ctx, &StatusRequest::account(Some(mount(HOME))))
        .unwrap()
        .remove(0)
        .limits
}

/// Checks that admission expires the oldest entries that make room for the operation.
#[test]
fn admission_expires_the_oldest_entries_that_make_room_for_the_operation() {
    let env = Env::new(json!({ "max_size": "4mib" }));
    env.commit_all(HOME, 1..=4);
    let ctx = env.ctx();
    let limits = home_limits(&env);
    let admission = admit_size(&ctx, &mount(HOME), 2 * MIB, 2 * MIB, &limits, &[]).unwrap();
    assert_eq!(
        admission,
        BudgetAdmission::Fits {
            victims: vec![OpId(1), OpId(2)]
        }
    );
    assert_eq!(env.live(HOME), [3, 4]);
    assert!(env.exists(&trash_of(HOME).tomb(OpId(1)).unwrap()));
}

/// Covers the case: admission of an operation over the budget expires nothing.
#[test]
fn admission_of_an_operation_over_the_budget_expires_nothing() {
    let env = Env::new(json!({ "max_size": "4mib" }));
    env.commit_all(HOME, 1..=2);
    let ctx = env.ctx();
    let limits = home_limits(&env);
    let admission = admit_size(&ctx, &mount(HOME), 5 * MIB, 5 * MIB, &limits, &[]).unwrap();
    assert_eq!(
        admission,
        BudgetAdmission::TooLarge {
            size: 5 * MIB,
            limit: 4 * MIB
        }
    );
    assert_eq!(env.live(HOME), [1, 2]);
}

/// Covers the case: admission without a budget leaves the entries alone.
#[test]
fn admission_without_a_budget_leaves_the_entries_alone() {
    let env = Env::new(json!({}));
    env.commit_all(HOME, 1..=3);
    let ctx = env.ctx();
    let limits = home_limits(&env);
    let admission = admit_size(&ctx, &mount(HOME), GIB, GIB, &limits, &[]).unwrap();
    assert_eq!(
        admission,
        BudgetAdmission::Fits {
            victims: Vec::new()
        }
    );
    assert_eq!(env.live(HOME), [1, 2, 3]);
}

/// Checks that purge releases selected entries and appends an audit record.
#[test]
fn purge_releases_selected_entries_and_appends_an_audit_record() {
    let env = Env::new(json!({}));
    env.commit_all(HOME, 1..=5);
    env.commit(6, &[(DATA, MIB)]);
    env.pin(
        HOME,
        2,
        env.clock.now().saturating_add(Duration::from_secs(DAY)),
    );
    let ctx = env.ctx();
    let request = |volume: Option<&str>, selector| PurgeRequest {
        volume: volume.map(mount),
        selector,
        scope: nurt_contracts::log::LogScope::AllAccounts,
        session: None,
    };
    let first = purge(&ctx, &request(Some(HOME), PurgeSelector::UpTo(OpId(2)))).unwrap();
    assert_eq!((ops(&first.released), first.bytes), (vec![1, 2], 2 * MIB));
    let second = purge(
        &ctx,
        &request(None, PurgeSelector::Ids(vec![OpId(4), OpId(9)])),
    )
    .unwrap();
    assert_eq!(ops(&second.released), [4]);
    let third = purge(&ctx, &request(None, PurgeSelector::All)).unwrap();
    assert_eq!(ops(&third.released), [3, 5, 6]);
    assert!(env.live(HOME).is_empty() && env.live(DATA).is_empty());

    let store = CtxStore(&ctx);
    let pinned = tomb::read(&store, &mount(HOME), OpId(2)).unwrap().unwrap();
    assert_eq!(pinned.reason, ExpiryReason::Purge);
    assert_eq!(store.steps().unwrap().len(), 6);
    let audit =
        manifest::read_bytes(env.fs.as_ref(), &state_dir().join_name(AUDIT_FILE).unwrap()).unwrap();
    let records: Vec<Value> = audit
        .split(|byte| *byte == b'\n')
        .filter(|line| !line.is_empty())
        .map(|line| serde_json::from_slice(line).unwrap())
        .collect();
    assert_eq!(records.len(), 3);
    assert_eq!(records[0]["event"], "trash.purge");
    assert_eq!(records[0]["released"], json!([1, 2]));
}

/// Checks that purge releases an entry on every volume.
#[test]
fn purge_releases_an_entry_on_every_volume() {
    let env = Env::new(json!({}));
    env.commit(1, &[(HOME, MIB), (DATA, 2 * MIB)]);
    env.commit(2, &[(DATA, MIB)]);
    let ctx = env.ctx();
    let outcome = purge(
        &ctx,
        &PurgeRequest {
            volume: Some(mount(DATA)),
            selector: PurgeSelector::All,
            scope: nurt_contracts::log::LogScope::AllAccounts,
            session: None,
        },
    )
    .unwrap();
    assert_eq!(
        (ops(&outcome.released), outcome.bytes),
        (vec![1, 2], 4 * MIB)
    );
    assert!(env.live(HOME).is_empty());
    for volume in [HOME, DATA] {
        assert!(env.exists(&trash_of(volume).tomb(OpId(1)).unwrap()));
    }
}

/// Checks that complete reap finishes an entry left in the reclaim area.
#[test]
fn complete_reap_finishes_an_entry_left_in_the_reclaim_area() {
    let env = Env::new(json!({}));
    env.commit_all(HOME, 1..=31);
    let error = sweep(&env.crashing_at(FailPoint::ReclaimMoved)).unwrap_err();
    assert_eq!(error.code(), ErrorCode::Internal);
    let log = trash_of(HOME);
    let reaped = log.reaped(OpId(1)).unwrap();
    assert!(env.exists(reaped.dir()));

    let ctx = env.ctx();
    assert_eq!(
        status(&ctx, &StatusRequest::account(Some(mount(HOME)))).unwrap()[0].over_limit,
        1
    );
    let first = complete_reap(&ctx, OpId(1)).unwrap();
    assert_eq!(first, expired(1, ExpiryReason::Ops));
    assert!(!env.exists(reaped.dir()));
    assert!(env.exists(&log.tomb(OpId(1)).unwrap()));
    assert_eq!(complete_reap(&ctx, OpId(1)).unwrap(), first);
    let error = complete_reap(&ctx, OpId(2)).unwrap_err();
    assert_eq!(error.code(), ErrorCode::LogNoop);
}

/// Checks that complete reap uses the tombstone when the manifest is gone.
#[test]
fn complete_reap_uses_the_tombstone_when_the_manifest_is_gone() {
    let env = Env::new(json!({}));
    env.commit(5, &[(HOME, 7)]);
    let ctx = env.ctx();
    let store = CtxStore(&ctx);
    let volume = mount(HOME);
    store
        .begin_reap(&volume, OpId(5), ExpiryReason::Time)
        .unwrap();
    let part = store.entries(&volume).unwrap().remove(0);
    assert_eq!(
        (part.state, part.reason),
        (EntryState::Expiring, Some(ExpiryReason::Time))
    );
    tomb::write(
        &store,
        &volume,
        &tomb::Tombstone::of(&part, ExpiryReason::Time),
    )
    .unwrap();
    let reaped = trash_of(HOME).reaped(OpId(5)).unwrap();
    env.fs
        .remove_file(
            &scope(OpId(5), ScopePurpose::Reclaim),
            &reaped.manifest().unwrap(),
        )
        .unwrap();
    let remaining = store.entries(&volume).unwrap();
    assert_eq!(remaining.len(), 1);
    assert_eq!(remaining[0].bytes_held, 7);

    assert_eq!(
        complete_reap(&ctx, OpId(5)).unwrap(),
        expired(5, ExpiryReason::Time)
    );
    assert!(!env.exists(reaped.dir()));
}

/// Covers the case: pin default duration follows the configured pin max age.
#[test]
fn pin_default_duration_follows_the_configured_pin_max_age() {
    use crate::pin::{DEFAULT_PIN_MAX_AGE, PinBackend};

    assert_eq!(Env::new(json!({})).ctx().pin_max_age(), DEFAULT_PIN_MAX_AGE);
    let week = Env::new(json!({ "pin_max_age": "7d" })).ctx();
    assert_eq!(week.pin_max_age(), Duration::from_secs(7 * DAY));
    let short = Env::new(json!({ "pin_max_age": "90s" })).ctx();
    assert_eq!(short.pin_max_age(), Duration::from_secs(90));
}

/// Covers the case: undone entry without an index row was rolled back before its commit.
#[test]
fn undone_entry_without_an_index_row_was_rolled_back_before_its_commit() {
    let env = Env::new(json!({}));
    env.commit(2, &[(HOME, MIB)]);
    let ctx = env.ctx();
    let commits = Commits::new(&ctx);
    let rolled_back = StateRecord::undone(UndoneCause::RolledBack);
    assert!(commits.rolled_back(OpId(1), &rolled_back));
    assert!(commits.rolled_back(OpId(1), &StateRecord::undone(UndoneCause::Crash)));
    assert!(!commits.rolled_back(OpId(2), &rolled_back));
    assert!(!commits.rolled_back(OpId(1), &StateRecord::undone(UndoneCause::Undo)));
    assert!(!commits.rolled_back(OpId(1), &StateRecord::new(EntryState::Committed)));
}

/// Covers the case: no entry is hidden when the operation index cannot be read.
#[test]
fn no_entry_is_hidden_when_the_operation_index_cannot_be_read() {
    let env = Env::new(json!({}));
    let state = StateLayout::new(state_dir());
    env.replace(state.root(), &state.index().unwrap(), b"not json\n");
    let ctx = env.ctx();
    let commits = Commits::new(&ctx);
    assert!(!commits.rolled_back(OpId(1), &StateRecord::undone(UndoneCause::RolledBack)));
}

/// Covers the case: index rows are classified as steps by kind and flag.
#[test]
fn index_rows_are_classified_as_steps_by_kind_and_flag() {
    let env = Env::new(json!({}));
    let rows = [
        (1, OpKind::command("write"), true),
        (2, OpKind::undo(), true),
        (3, OpKind::command("redo"), true),
        (4, OpKind::command("write"), false),
        (5, OpKind::undo(), false),
    ];
    let mut bytes = Vec::new();
    for (op, kind, counts_as_step) in rows {
        let row = IndexRow {
            op: OpId(op),
            time: env.clock.now(),
            kind,
            session: None,
            bulk: false,
            counts_as_step,
            parts: Vec::new(),
        };
        bytes.extend(row.encode().unwrap());
    }
    let state = StateLayout::new(state_dir());
    env.replace(state.root(), &state.index().unwrap(), &bytes);
    let ctx = env.ctx();
    let steps = CtxStore(&ctx).steps().unwrap();
    let kinds: Vec<StepKind> = steps.iter().map(|mark| mark.kind).collect();
    assert_eq!(
        kinds,
        [
            StepKind::Operation,
            StepKind::Undo,
            StepKind::Undo,
            StepKind::NotCounted,
            StepKind::NotCounted
        ]
    );
    let ops: Vec<u64> = steps.iter().map(|mark| mark.op.0).collect();
    assert_eq!(ops, [1, 2, 3, 4, 5]);
}

/// Covers the case: catalog lists entries with pins and overdue limits.
#[test]
fn catalog_lists_entries_with_pins_and_overdue_limits() {
    let env = Env::new(json!({}));
    env.commit_all(HOME, 1..=32);
    env.pin(
        HOME,
        1,
        env.clock.now().saturating_add(Duration::from_secs(DAY)),
    );
    let ctx = env.ctx();
    let summaries = crate::catalog::entries(&ctx, &env.volume(HOME).id).unwrap();
    assert_eq!(summaries.len(), 32);
    let first = &summaries[0];
    assert_eq!(first.op, OpId(1));
    assert_eq!(first.state, EntryState::Committed);
    assert_eq!((first.files, first.directories, first.bytes), (2, 1, 0));
    assert!(first.pinned);
    assert_eq!(first.overdue, None);
    assert!(!summaries[1].pinned);
    assert_eq!(summaries[1].overdue, Some(ExpiryReason::Ops));
    assert_eq!(summaries[2].overdue, None);
}

/// Checks that catalog refuses a volume without an active trash.
#[test]
fn catalog_refuses_a_volume_without_an_active_trash() {
    let env = Env::new(json!({}));
    let ctx = env.ctx();
    let id = env.volume("/").id;
    let error = crate::catalog::entries(&ctx, &id).err().unwrap();
    assert_eq!(error.code(), ErrorCode::NotFound);
    let error = crate::catalog::finish_release(&ctx, &id, OpId(1)).unwrap_err();
    assert_eq!(error.code(), ErrorCode::NotFound);
}

/// Checks that catalog reports unknown entries as nothing to do.
#[test]
fn catalog_reports_unknown_entries_as_nothing_to_do() {
    let env = Env::new(json!({}));
    env.commit_all(HOME, 1..=1);
    let ctx = env.ctx();
    let id = env.volume(HOME).id;
    let unknown = OpId(9);
    let held = crate::catalog::held_items(&ctx, &id, unknown)
        .err()
        .unwrap();
    assert_eq!(held.code(), ErrorCode::LogNoop);
    let marked = crate::catalog::mark_released(&ctx, &id, unknown, &[0]).unwrap_err();
    assert_eq!(marked.code(), ErrorCode::LogNoop);
    let begun = crate::catalog::begin_reclaim(&ctx, &id, unknown, ExpiryReason::Space).unwrap_err();
    assert_eq!(begun.code(), ErrorCode::LogNoop);
    assert!(
        crate::catalog::held_items(&ctx, &id, OpId(1))
            .unwrap()
            .is_empty()
    );
    assert!(!env.exists(&trash_of(HOME).pending(unknown).unwrap()));
}

/// Checks that catalog marks items released and makes the entry partial.
#[test]
fn catalog_marks_items_released_and_makes_the_entry_partial() {
    let env = Env::new(json!({}));
    env.commit_all(HOME, 1..=1);
    let ctx = env.ctx();
    let id = env.volume(HOME).id;
    let log = trash_of(HOME);
    let entry = log.entry(OpId(1)).unwrap();
    crate::catalog::mark_released(&ctx, &id, OpId(1), &[0, 2]).unwrap();
    assert!(env.exists(&log.pending(OpId(1)).unwrap()));
    let items = manifest::read_items(env.fs.as_ref(), &entry.items().unwrap()).unwrap();
    let released: Vec<u32> = items.items.iter().map(|item| item.index.0).collect();
    assert_eq!(released, [0, 2]);
    assert!(items.items.iter().all(|item| item.released));
    let state = manifest::read_state(env.fs.as_ref(), &entry.state().unwrap()).unwrap();
    assert_eq!(state, StateRecord::new(EntryState::Partial));

    crate::catalog::mark_released(&ctx, &id, OpId(1), &[2]).unwrap();
    let items = manifest::read_items(env.fs.as_ref(), &entry.items().unwrap()).unwrap();
    assert_eq!(items.items.len(), 2);

    crate::catalog::finish_release(&ctx, &id, OpId(1)).unwrap();
    assert!(!env.exists(&log.pending(OpId(1)).unwrap()));
    crate::catalog::finish_release(&ctx, &id, OpId(1)).unwrap();
}

/// Checks that catalog reclaims an entry in two steps and keeps its tombstone.
#[test]
fn catalog_reclaims_an_entry_in_two_steps_and_keeps_its_tombstone() {
    let env = Env::new(json!({}));
    env.commit_all(HOME, 1..=1);
    let ctx = env.ctx();
    let id = env.volume(HOME).id;
    let log = trash_of(HOME);
    let paths = crate::catalog::begin_reclaim(&ctx, &id, OpId(1), ExpiryReason::Space).unwrap();
    assert_eq!(&paths.entry, log.entry(OpId(1)).unwrap().dir());
    assert_eq!(&paths.reap, log.reaped(OpId(1)).unwrap().dir());
    assert!(env.exists(&log.tomb(OpId(1)).unwrap()));
    assert!(env.exists(&paths.entry.join_name(EXPIRY_FILE).unwrap()));

    let moving = scope(OpId(1), ScopePurpose::Reclaim);
    env.fs
        .rename(&moving, &paths.entry, &paths.reap, RenameMode::NoReplace)
        .unwrap();
    let done = crate::catalog::complete_reclaim(&ctx, &id, OpId(1)).unwrap();
    assert_eq!(done, expired(1, ExpiryReason::Space));
    assert!(!env.exists(&paths.reap));
    assert!(env.exists(&log.tomb(OpId(1)).unwrap()));
    assert!(env.live(HOME).is_empty());
}

/// Covers the case: catalog entry locks exclude a second taker.
#[test]
fn catalog_entry_locks_exclude_a_second_taker() {
    let env = Env::new(json!({}));
    env.commit_all(HOME, 1..=1);
    let ctx = env.ctx();
    let id = env.volume(HOME).id;
    let first = crate::catalog::lock_entry(&ctx, &id, OpId(1)).unwrap();
    assert!(crate::catalog::lock_entry(&ctx, &id, OpId(1)).is_err());
    drop(first);
    assert!(crate::catalog::lock_entry(&ctx, &id, OpId(1)).is_ok());
}

/// Covers the case: the facts of an entry list every irreversible reason once.
#[test]
fn the_facts_of_an_entry_list_every_irreversible_reason_once() {
    use nurt_contracts::report::Irreversible;

    let mut manifest = crate::manifest::tests::sample();
    let template = manifest.targets[0].clone();
    manifest.targets.clear();
    for reason in [
        Irreversible::Network,
        Irreversible::Database,
        Irreversible::Network,
    ] {
        let mut target = template.clone();
        target.irreversible = Some(reason);
        manifest.targets.push(target);
    }
    let volume = mount(HOME);
    let part = PartState {
        volume: &volume,
        op: OpId(1),
        state: EntryState::Committed,
        reason: None,
        pinned: false,
        rolled_back: false,
    };
    let now = manifest.time_basis.clone();
    let basis = basis_of(&manifest.time_basis, &AgeState::default(), &now);
    let facts = facts_of(&part, &manifest, basis);
    assert_eq!(
        facts.irreversible,
        [Irreversible::Network, Irreversible::Database]
    );
}

/// Covers the case: expiry reasons round trip through the reason file.
#[test]
fn expiry_reasons_round_trip_through_the_reason_file() {
    for reason in [
        ExpiryReason::Ops,
        ExpiryReason::Time,
        ExpiryReason::Size,
        ExpiryReason::Space,
        ExpiryReason::Purge,
    ] {
        assert_eq!(parse_reason(reason_text(reason).as_bytes()), Some(reason));
    }
    assert_eq!(parse_reason(b"later"), None);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
