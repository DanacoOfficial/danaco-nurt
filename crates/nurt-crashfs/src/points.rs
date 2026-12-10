// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-crashfs::points
// Responsibility:   Seeded generator of crash points and corpus driver.
// Dependencies:     nurt_contracts, nurt_fs, serde
// Author:           Danaco Official
// Version:          0.1.10, 2026-11-27
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Seeded generator of crash points and corpus driver.
//!
//! A [`Scenario`] performs one operation on a [`CrashFs`] and recovers after
//! a crash. [`Harness::enumerate`] runs it once without faults and lists every
//! protocol hit and every file system call as a possible crash trigger.
//! [`Harness::run_point`] repeats the scenario from the same initial state,
//! crashes at the chosen trigger, optionally crashes again during recovery,
//! and checks the result with the scenario oracle before recovery, after
//! recovery and after a second recovery. An operation that returns before the
//! trigger is reached is checked as returned and again after a power loss
//! that follows its return. Every run is determined by its seed and point,
//! which a [`Failure`] records for replay.

use std::fs::File;
use std::io::BufWriter;
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use nurt_contracts::fs::{AbsPath, FsResult};
use nurt_fs::failpoint::{FailAction, FailPlan, FailPoint, FailRule, SeededFailpoints, SplitMix64};
use serde::{Deserialize, Serialize};

use crate::crash::{CrashFs, CrashProfile, VolumeSpec};
use crate::oracle::{OpOutcome, TreeSnapshot, Violation, check_idempotent};

/// Maximum number of recovery calls considered for a crash during recovery.
const RECOVERY_CALL_WINDOW: u64 = 64;
/// Maximum occurrence of [`FailPoint::RecoveryEntry`] drawn for a crash
/// during recovery.
const RECOVERY_ENTRY_WINDOW: u64 = 8;
/// Probability, per million, that a random point also crashes recovery.
const RECOVERY_CRASH_PER_MILLION: u32 = 250_000;
const SEED_STRIDE: u64 = 0xD1B5_4A32_D192_ED03;

/// Event at which a crash happens.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "at", rename_all = "snake_case")]
pub enum Trigger {
    /// A hit of a protocol point.
    Protocol {
        /// Point hit.
        point: FailPoint,
        /// Target or item index.
        n: Option<u32>,
        /// Zero-based number of the hit with the same point and index.
        occurrence: u32,
    },
    /// The start of file system call number `call`, counted from one.
    FsCall {
        /// Call number.
        call: u64,
    },
}

impl Trigger {
    /// Returns the failure plan of the point.
    fn plan(self, seed: u64) -> FailPlan {
        match self {
            Self::Protocol {
                point,
                n,
                occurrence,
            } => FailPlan::at(
                seed,
                FailRule {
                    point,
                    n,
                    occurrence,
                    action: FailAction::Crash,
                },
            ),
            Self::FsCall { .. } => FailPlan::observe(seed),
        }
    }

    /// Arms the failpoints on the file system.
    fn arm(self, fs: &CrashFs, seed: u64) -> Arc<SeededFailpoints> {
        let failpoints = Arc::new(SeededFailpoints::new(self.plan(seed)));
        fs.attach_failpoints(Arc::clone(&failpoints));
        fs.reset_stats();
        if let Self::FsCall { call } = self {
            fs.arm_crash_at_call(call);
        }
        failpoints
    }
}

/// Crash point: a trigger in the operation and, optionally, a second trigger
/// in the recovery that follows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct CrashPoint {
    /// Trigger during the operation.
    pub run: Trigger,
    /// Trigger during the first recovery.
    pub recovery: Option<Trigger>,
}

/// Moment of an oracle check.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    /// On the image left by the crash, before recovery.
    AfterCrash,
    /// After a complete recovery.
    AfterRecovery,
}

/// Operation under test together with its recovery and oracle.
pub trait Scenario {
    /// Stable name used in reports.
    fn name(&self) -> &str;

    /// Volumes of the file system.
    fn volumes(&self) -> Vec<VolumeSpec>;

    /// Creates the initial state; the harness makes it durable.
    ///
    /// # Errors
    ///
    /// Fails with the error of the file system call that failed.
    fn setup(&self, fs: &CrashFs) -> FsResult<()>;

    /// Performs the operation with `failpoints` attached to the protocol.
    fn run(&self, fs: &CrashFs, failpoints: &Arc<SeededFailpoints>) -> OpOutcome;

    /// Recovers after a crash, as a new process would.
    ///
    /// # Errors
    ///
    /// Fails when recovery itself was interrupted or failed.
    fn recover(&self, fs: &CrashFs, failpoints: &Arc<SeededFailpoints>) -> FsResult<()>;

    /// Checks the state in `phase`; `outcome` is the result of the operation.
    /// [`Phase::AfterCrash`] with a returned outcome is the power loss that
    /// follows the return of the operation.
    ///
    /// # Errors
    ///
    /// Fails with the first violated property.
    fn check(&self, fs: &CrashFs, phase: Phase, outcome: OpOutcome) -> Result<(), Violation>;
}

/// Possible crash triggers of a scenario.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Enumeration {
    /// Protocol hits of a run without faults.
    pub protocol: Vec<Trigger>,
    /// Number of file system calls of that run.
    pub fs_calls: u64,
}

impl Enumeration {
    /// Every trigger: each protocol hit and each file system call.
    #[must_use]
    pub fn triggers(&self) -> Vec<Trigger> {
        let calls = (1..=self.fs_calls).map(|call| Trigger::FsCall { call });
        self.protocol.iter().copied().chain(calls).collect()
    }
}

/// Oracle failure with what is needed to replay it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Failure {
    /// Scenario name.
    pub scenario: String,
    /// Persistence profile.
    pub profile: CrashProfile,
    /// Seed of the run.
    pub seed: u64,
    /// Crash point.
    pub point: CrashPoint,
    /// Phase of the failed check.
    pub phase: Phase,
    /// Violated property.
    pub violation: Violation,
}

/// Result of one point that passed the oracle.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PointReport {
    /// Crashes performed: zero when the trigger was not reached, two when
    /// recovery crashed as well.
    pub crashes: u32,
    /// Result of the operation.
    pub outcome: OpOutcome,
}

/// Totals of a corpus run, written as the result file of the run.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CorpusReport {
    /// Scenario name.
    pub scenario: String,
    /// Persistence profile.
    pub profile: CrashProfile,
    /// Operating system of the run.
    pub os: String,
    /// Base seed of the run.
    pub seed: u64,
    /// Points executed.
    pub points: u64,
    /// Crashes performed, including crashes during recovery.
    pub crashes: u64,
    /// Oracle failures.
    pub failures: Vec<Failure>,
    /// Wall time of the run in milliseconds.
    pub elapsed_ms: u64,
}

impl CorpusReport {
    /// Creates the report of the scenario.
    fn new(scenario: &str, profile: CrashProfile, seed: u64) -> Self {
        Self {
            scenario: scenario.to_owned(),
            profile,
            os: std::env::consts::OS.to_owned(),
            seed,
            points: 0,
            crashes: 0,
            failures: Vec::new(),
            elapsed_ms: 0,
        }
    }

    /// Records the result of a point.
    fn record(&mut self, result: Result<PointReport, Failure>) {
        self.points += 1;
        match result {
            Ok(report) => self.crashes += u64::from(report.crashes),
            Err(failure) => {
                self.crashes += 1;
                self.failures.push(failure);
            }
        }
    }

    /// Adds the totals of `other`, keeping the scenario and seed of `self`.
    pub fn merge(&mut self, other: CorpusReport) {
        self.points += other.points;
        self.crashes += other.crashes;
        self.failures.extend(other.failures);
        self.elapsed_ms += other.elapsed_ms;
    }

    /// Writes the report as JSON to `path`.
    ///
    /// # Errors
    ///
    /// Fails when the file cannot be created or written.
    pub fn write_json(&self, path: &Path) -> std::io::Result<()> {
        let file = BufWriter::new(File::create(path)?);
        serde_json::to_writer_pretty(file, self).map_err(std::io::Error::other)
    }
}

/// Corpus driver for one persistence profile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Harness {
    /// Persistence profile.
    pub profile: CrashProfile,
}

impl Harness {
    /// Creates a driver for `profile`.
    #[must_use]
    pub fn new(profile: CrashProfile) -> Self {
        Self { profile }
    }

    /// Prepares the file system for the scenario.
    fn prepare(self, scenario: &dyn Scenario, seed: u64) -> FsResult<CrashFs> {
        let fs = CrashFs::new(self.profile, seed, scenario.volumes())?;
        scenario.setup(&fs)?;
        fs.sync_all();
        fs.reset_stats();
        Ok(fs)
    }

    /// Runs `scenario` without faults and lists its crash triggers.
    ///
    /// # Errors
    ///
    /// Fails when the initial state cannot be created.
    pub fn enumerate(&self, scenario: &dyn Scenario, seed: u64) -> FsResult<Enumeration> {
        let fs = self.prepare(scenario, seed)?;
        let failpoints = Arc::new(SeededFailpoints::new(FailPlan::observe(seed)));
        fs.attach_failpoints(Arc::clone(&failpoints));
        scenario.run(&fs, &failpoints);
        let protocol = failpoints
            .record()
            .hits
            .iter()
            .map(|hit| Trigger::Protocol {
                point: hit.point,
                n: hit.n,
                occurrence: hit.occurrence,
            })
            .collect();
        Ok(Enumeration {
            protocol,
            fs_calls: fs.stats().calls,
        })
    }

    /// Runs one crash point and checks it.
    ///
    /// # Errors
    ///
    /// Fails with the first oracle violation, recorded for replay.
    pub fn run_point(
        &self,
        scenario: &dyn Scenario,
        seed: u64,
        point: CrashPoint,
    ) -> Result<PointReport, Failure> {
        let fail = |phase: Phase, violation: Violation| Failure {
            scenario: scenario.name().to_owned(),
            profile: self.profile,
            seed,
            point,
            phase,
            violation,
        };
        let fs = self
            .prepare(scenario, seed)
            .map_err(|err| fail(Phase::AfterCrash, err.into()))?;
        let failpoints = point.run.arm(&fs, seed);
        let outcome = scenario.run(&fs, &failpoints);
        if !fs.is_halted() {
            fs.detach_failpoints();
            scenario
                .check(&fs, Phase::AfterRecovery, outcome)
                .map_err(|violation| fail(Phase::AfterRecovery, violation))?;
            fs.crash();
            scenario
                .check(&fs, Phase::AfterCrash, outcome)
                .map_err(|violation| fail(Phase::AfterCrash, violation))?;
            return Ok(PointReport {
                crashes: 0,
                outcome,
            });
        }
        fs.crash();
        scenario
            .check(&fs, Phase::AfterCrash, OpOutcome::Crashed)
            .map_err(|violation| fail(Phase::AfterCrash, violation))?;
        let mut crashes = 1;
        if let Some(trigger) = point.recovery {
            let failpoints = trigger.arm(&fs, seed);
            // The complete recovery that follows checks the result of the
            // interrupted one.
            let _interrupted = scenario.recover(&fs, &failpoints);
            if fs.is_halted() {
                fs.crash();
                crashes += 1;
                scenario
                    .check(&fs, Phase::AfterCrash, OpOutcome::Crashed)
                    .map_err(|violation| fail(Phase::AfterCrash, violation))?;
            } else {
                fs.disarm_crash();
            }
        }
        Self::recover_and_check(scenario, &fs, seed)
            .map_err(|violation| fail(Phase::AfterRecovery, violation))?;
        Ok(PointReport {
            crashes,
            outcome: OpOutcome::Crashed,
        })
    }

    /// Recovers the file system after the crash and checks it.
    fn recover_and_check(
        scenario: &dyn Scenario,
        fs: &CrashFs,
        seed: u64,
    ) -> Result<(), Violation> {
        let observe = || {
            let failpoints = Arc::new(SeededFailpoints::new(FailPlan::observe(seed)));
            fs.attach_failpoints(Arc::clone(&failpoints));
            failpoints
        };
        scenario.recover(fs, &observe())?;
        scenario.check(fs, Phase::AfterRecovery, OpOutcome::Crashed)?;
        let first = Self::volume_snapshot(scenario, fs)?;
        scenario.recover(fs, &observe())?;
        let second = Self::volume_snapshot(scenario, fs)?;
        fs.detach_failpoints();
        check_idempotent(&first, &second)
    }

    /// Returns the snapshot of the volume of the scenario.
    fn volume_snapshot(scenario: &dyn Scenario, fs: &CrashFs) -> FsResult<TreeSnapshot> {
        let mounts: Vec<AbsPath> = scenario
            .volumes()
            .into_iter()
            .map(|volume| volume.mount)
            .collect();
        TreeSnapshot::capture_all(fs, &mounts)
    }

    /// Runs every trigger of `enumeration` once, without crashes during
    /// recovery.
    pub fn run_all(
        &self,
        scenario: &dyn Scenario,
        enumeration: &Enumeration,
        seed: u64,
    ) -> CorpusReport {
        let started = Instant::now();
        let mut report = CorpusReport::new(scenario.name(), self.profile, seed);
        for (index, run) in enumeration.triggers().into_iter().enumerate() {
            let point_seed = derive_seed(seed, index as u64);
            let point = CrashPoint {
                run,
                recovery: None,
            };
            report.record(self.run_point(scenario, point_seed, point));
        }
        report.elapsed_ms = elapsed_ms(started);
        report
    }

    /// Runs `count` points drawn from `enumeration` with seeds derived from
    /// `seed`; a share of them crashes recovery as well.
    pub fn run_random(
        &self,
        scenario: &dyn Scenario,
        enumeration: &Enumeration,
        seed: u64,
        count: u64,
    ) -> CorpusReport {
        let started = Instant::now();
        let mut report = CorpusReport::new(scenario.name(), self.profile, seed);
        let triggers = enumeration.triggers();
        for index in 0..count {
            let point_seed = derive_seed(seed, index);
            let point = random_point(&triggers, point_seed);
            report.record(self.run_point(scenario, point_seed, point));
        }
        report.elapsed_ms = elapsed_ms(started);
        report
    }

    /// Repeats the run recorded in `failure`.
    ///
    /// # Errors
    ///
    /// Fails with the violation found again.
    pub fn replay(
        &self,
        scenario: &dyn Scenario,
        failure: &Failure,
    ) -> Result<PointReport, Failure> {
        self.run_point(scenario, failure.seed, failure.point)
    }
}

/// Returns the milliseconds elapsed since the start.
fn elapsed_ms(started: Instant) -> u64 {
    u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX)
}

/// Seed of point `index` of a run with base seed `seed`.
#[must_use]
pub fn derive_seed(seed: u64, index: u64) -> u64 {
    SplitMix64::new(seed ^ index.wrapping_mul(SEED_STRIDE)).next_u64()
}

/// Draws a crash point from `triggers`; with a fixed probability the point
/// crashes recovery as well.
#[must_use]
pub fn random_point(triggers: &[Trigger], seed: u64) -> CrashPoint {
    let mut rng = SplitMix64::new(seed);
    let index = usize::try_from(rng.below(triggers.len() as u64)).unwrap_or(0);
    let run = triggers
        .get(index)
        .copied()
        .unwrap_or(Trigger::FsCall { call: 1 });
    let recovery = rng
        .chance(RECOVERY_CRASH_PER_MILLION)
        .then(|| recovery_trigger(&mut rng));
    CrashPoint { run, recovery }
}

/// Returns the trigger of a failure during recovery.
fn recovery_trigger(rng: &mut SplitMix64) -> Trigger {
    match rng.below(3) {
        0 => Trigger::Protocol {
            point: FailPoint::RecoveryStarted,
            n: None,
            occurrence: 0,
        },
        1 => Trigger::Protocol {
            point: FailPoint::RecoveryEntry,
            n: None,
            occurrence: u32::try_from(rng.below(RECOVERY_ENTRY_WINDOW)).unwrap_or(0),
        },
        _ => Trigger::FsCall {
            call: 1 + rng.below(RECOVERY_CALL_WINDOW),
        },
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write;
    use std::path::PathBuf;

    use nurt_contracts::fs::{Durability, Follow, Fs, FsWrite, ScopePurpose, TxScope};
    use nurt_contracts::log::OpId;

    use super::*;

    /// Returns the root of the volume used by the tests.
    fn root() -> AbsPath {
        AbsPath::new(if cfg!(windows) { "C:\\vol" } else { "/vol" }).unwrap()
    }

    /// Returns the transaction scope of operation 1 with the maintenance purpose, which the tests of this module use.
    #[allow(clippy::disallowed_methods)] // the test builds a transaction scope as the log does
    fn scope() -> TxScope {
        TxScope::new_for_log(OpId(1), ScopePurpose::Maintenance)
    }

    /// Creates a durable file `f`; with `broken`, its oracle rejects every state.
    struct Writer {
        broken: bool,
    }

    impl Scenario for Writer {
        /// Returns the name of the scenario.
        fn name(&self) -> &str {
            "writer"
        }

        /// Returns the volumes of the scenario.
        fn volumes(&self) -> Vec<VolumeSpec> {
            vec![VolumeSpec::new(root())]
        }

        /// Prepares nothing because the scenario needs no setup.
        fn setup(&self, _fs: &CrashFs) -> FsResult<()> {
            Ok(())
        }

        /// Runs the scenario, which writes a file.
        fn run(&self, fs: &CrashFs, _failpoints: &Arc<SeededFailpoints>) -> OpOutcome {
            let path = root().join_name("f").unwrap();
            let done = fs
                .create_new(&scope(), &path)
                .and_then(|mut handle| {
                    handle.write_all(b"data").ok();
                    handle.sync(Durability::Full)
                })
                .and_then(|()| fs.sync_dir(&scope(), &root()))
                .is_ok();
            if done {
                OpOutcome::Committed {
                    irreversible: false,
                }
            } else {
                OpOutcome::Crashed
            }
        }

        /// Recovers nothing because the scenario needs no recovery.
        fn recover(&self, _fs: &CrashFs, _failpoints: &Arc<SeededFailpoints>) -> FsResult<()> {
            Ok(())
        }

        /// Checks the outcome of the scenario.
        fn check(&self, fs: &CrashFs, _phase: Phase, outcome: OpOutcome) -> Result<(), Violation> {
            if self.broken {
                return Err(Violation::SilentError);
            }
            let path = root().join_name("f").unwrap();
            let present = fs.metadata(&path, Follow::NoFollow).is_ok();
            if matches!(outcome, OpOutcome::Committed { .. }) && !present {
                return Err(Violation::PreviousContentLost {
                    path: PathBuf::from("f"),
                });
            }
            Ok(())
        }
    }

    /// Creates a failure for the tests.
    fn failure() -> Failure {
        Failure {
            scenario: "s".to_owned(),
            profile: CrashProfile::Xfs,
            seed: 1,
            point: CrashPoint {
                run: Trigger::FsCall { call: 1 },
                recovery: None,
            },
            phase: Phase::AfterCrash,
            violation: Violation::SilentError,
        }
    }

    /// Covers the case: derived seeds are stable and differ by index and base.
    #[test]
    fn derived_seeds_are_stable_and_differ_by_index_and_base() {
        assert_eq!(derive_seed(5, 1), derive_seed(5, 1));
        assert_ne!(derive_seed(5, 1), derive_seed(5, 2));
        assert_ne!(derive_seed(5, 1), derive_seed(6, 1));
    }

    /// Covers the case: triggers list protocol hits before file system calls.
    #[test]
    fn triggers_list_protocol_hits_before_file_system_calls() {
        let hit = Trigger::Protocol {
            point: FailPoint::RecoveryStarted,
            n: None,
            occurrence: 0,
        };
        let enumeration = Enumeration {
            protocol: vec![hit],
            fs_calls: 2,
        };
        assert_eq!(
            enumeration.triggers(),
            [
                hit,
                Trigger::FsCall { call: 1 },
                Trigger::FsCall { call: 2 }
            ]
        );
        assert!(Enumeration::default().triggers().is_empty());
    }

    /// Covers the case: random points are deterministic and stay in their windows.
    #[test]
    fn random_points_are_deterministic_and_stay_in_their_windows() {
        let triggers: Vec<Trigger> = (1..=20).map(|call| Trigger::FsCall { call }).collect();
        assert_eq!(random_point(&triggers, 11), random_point(&triggers, 11));
        assert_eq!(random_point(&[], 11).run, Trigger::FsCall { call: 1 });
        let mut with_recovery = 0;
        for seed in 0..400 {
            let point = random_point(&triggers, seed);
            assert!(triggers.contains(&point.run));
            match point.recovery {
                Some(Trigger::FsCall { call }) => {
                    assert!((1..=RECOVERY_CALL_WINDOW).contains(&call));
                    with_recovery += 1;
                }
                Some(Trigger::Protocol {
                    point: FailPoint::RecoveryEntry,
                    occurrence,
                    ..
                }) => {
                    assert!(u64::from(occurrence) < RECOVERY_ENTRY_WINDOW);
                    with_recovery += 1;
                }
                Some(Trigger::Protocol {
                    point: FailPoint::RecoveryStarted,
                    occurrence: 0,
                    ..
                }) => with_recovery += 1,
                Some(other) => panic!("unexpected recovery trigger {other:?}"),
                None => {}
            }
        }
        assert!(with_recovery > 0 && with_recovery < 400);
    }

    /// Covers the case: crash points survive a round trip through json.
    #[test]
    fn crash_points_survive_a_round_trip_through_json() {
        let point = CrashPoint {
            run: Trigger::Protocol {
                point: FailPoint::RecoveryEntry,
                n: Some(2),
                occurrence: 1,
            },
            recovery: Some(Trigger::FsCall { call: 3 }),
        };
        let text = serde_json::to_string(&point).unwrap();
        assert_eq!(serde_json::from_str::<CrashPoint>(&text).unwrap(), point);
        let failed = failure();
        let text = serde_json::to_string(&failed).unwrap();
        assert_eq!(serde_json::from_str::<Failure>(&text).unwrap(), failed);
    }

    /// Covers the case: reports count points crashes and failures and merge.
    #[test]
    fn reports_count_points_crashes_and_failures_and_merge() {
        let mut report = CorpusReport::new("s", CrashProfile::Xfs, 1);
        report.record(Ok(PointReport {
            crashes: 2,
            outcome: OpOutcome::Crashed,
        }));
        report.record(Err(failure()));
        assert_eq!(
            (report.points, report.crashes, report.failures.len()),
            (2, 3, 1)
        );
        let mut total = CorpusReport::new("s", CrashProfile::Xfs, 1);
        total.merge(report.clone());
        total.merge(report);
        assert_eq!(
            (total.points, total.crashes, total.failures.len()),
            (4, 6, 2)
        );
    }

    /// Covers the case: a report is written as json.
    #[test]
    fn a_report_is_written_as_json() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("report.json");
        let report = CorpusReport::new("s", CrashProfile::Btrfs, 4);
        report.write_json(&path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert_eq!(serde_json::from_str::<CorpusReport>(&text).unwrap(), report);
    }

    /// Covers the case: a scenario is enumerated and every point passes its oracle.
    #[test]
    fn a_scenario_is_enumerated_and_every_point_passes_its_oracle() {
        let harness = Harness::new(CrashProfile::PosixWorstCase);
        let scenario = Writer { broken: false };
        let enumeration = harness.enumerate(&scenario, 1).unwrap();
        assert_eq!(enumeration.fs_calls, 4);
        assert!(enumeration.protocol.is_empty());
        let report = harness.run_all(&scenario, &enumeration, 1);
        assert_eq!(report.points, 4);
        assert!(report.failures.is_empty(), "{:?}", report.failures);
        let random = harness.run_random(&scenario, &enumeration, 2, 20);
        assert_eq!(random.points, 20);
        assert!(random.failures.is_empty(), "{:?}", random.failures);
    }

    /// Covers the case: a point after the end of the operation checks the returned state.
    #[test]
    fn a_point_after_the_end_of_the_operation_checks_the_returned_state() {
        let harness = Harness::new(CrashProfile::PosixWorstCase);
        let point = CrashPoint {
            run: Trigger::FsCall { call: 99 },
            recovery: None,
        };
        let report = harness
            .run_point(&Writer { broken: false }, 1, point)
            .unwrap();
        assert_eq!(report.crashes, 0);
        assert_eq!(
            report.outcome,
            OpOutcome::Committed {
                irreversible: false
            }
        );
    }

    /// Covers the case: a recovery that makes no call is not crashed again.
    #[test]
    fn a_recovery_that_makes_no_call_is_not_crashed_again() {
        let harness = Harness::new(CrashProfile::PosixWorstCase);
        let point = CrashPoint {
            run: Trigger::FsCall { call: 2 },
            recovery: Some(Trigger::FsCall { call: 1 }),
        };
        let report = harness
            .run_point(&Writer { broken: false }, 1, point)
            .unwrap();
        assert_eq!(report.crashes, 1);
        assert_eq!(report.outcome, OpOutcome::Crashed);
    }

    /// Covers the case: oracle failures are recorded and replayed.
    #[test]
    fn oracle_failures_are_recorded_and_replayed() {
        let harness = Harness::new(CrashProfile::Ext4Ordered);
        let scenario = Writer { broken: true };
        let enumeration = harness.enumerate(&scenario, 1).unwrap();
        let report = harness.run_all(&scenario, &enumeration, 1);
        assert_eq!(report.failures.len() as u64, report.points);
        let first = report.failures[0].clone();
        assert_eq!(first.scenario, "writer");
        assert_eq!(first.profile, CrashProfile::Ext4Ordered);
        let again = harness.replay(&scenario, &first).unwrap_err();
        assert_eq!(again, first);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
