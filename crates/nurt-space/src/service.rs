// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-space::service
// Responsibility:   Space module of the service process.
// Dependencies:     nurt_contracts, nurt_fs, nurt_trash, nurt_testkit
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Space module of the service process.
//!
//! The service process hosts the space module next to other modules. The
//! host owns the process, the single-instance lock and the transport that
//! answers pings, and drives the module through [`SpaceService`]: one
//! [`start`](SpaceService::start), then [`tick`](SpaceService::tick) after
//! each returned delay, and [`stop`](SpaceService::stop). The module never
//! panics and never ends the process. A failed step of one iteration is kept
//! in [`SpaceModule::last_error`] and the next iteration runs normally.
//!
//! Every heartbeat round expires entries over their limits before it writes
//! the heartbeat. After a suspend the heartbeat is stale, callers keep no new
//! data, and the first round expires overdue entries before a fresh heartbeat
//! lets callers keep data again.

use std::sync::Arc;
use std::time::Duration;

use nurt_contracts::config::{NurtTrashConfig, SpaceConfig};
use nurt_contracts::env::{BootId, Clock};
use nurt_contracts::error::{Error, Result};
use nurt_contracts::fs::{AbsPath, Fs, FsErrorKind, FsWrite, VolumeId, VolumeInfo};
use nurt_contracts::log::{
    Admission, Eligibility, LogStore, RecoveryReport, ServiceLiveness, SweepReport, VolumeState,
};
use nurt_contracts::stage::CancelToken;
use nurt_trash::layout::TMP_SUFFIX;
use nurt_trash::volumes::{Registry, VolumeRecord, evaluate_eligibility};

use crate::probe::VolumeProbe;

pub use crate::heartbeat::{PING_TIMEOUT, ServiceProbe, liveness};

use crate::admission::{ServiceLink, SpaceAdmission};
use crate::heartbeat::{self, Heartbeat, RunState};
use crate::measure::MIN_POLL_PERIOD;

/// Name of the scratch directory of cost model calibration, inside the
/// log directory of a volume.
const CALIBRATION_DIR: &str = "calibration";

/// Space module hosted by the service process.
pub trait SpaceService: Send {
    /// Starts the module. It runs crash recovery with the synchronous expiry
    /// review and writes the first heartbeat. The reclaim cost model of a
    /// volume is calibrated later, once, before the first reclaim on that
    /// volume: a start that reclaims nothing creates no calibration files.
    /// Calling it on a started module does nothing.
    ///
    /// # Errors
    ///
    /// Fails with the error of log recovery. The module then stays
    /// stopped and writes no heartbeat, so callers keep no new data.
    fn start(&mut self) -> Result<()>;

    /// Runs one iteration. The iteration measures and reclaims every volume,
    /// and in every heartbeat round it expires entries by limits before it
    /// writes the heartbeat. The returned delay until the next iteration is
    /// the setting `space.poll_ms` when every volume is in the normal state,
    /// and the setting `space.poll_fast_ms` otherwise.
    fn tick(&mut self) -> Duration;

    /// Answers a ping. The module is alive when it is started and its last
    /// heartbeat round is not older than the setting
    /// `space.heartbeat_max_age_ms`.
    fn ping(&self) -> ServiceLiveness;

    /// Stops the module and writes a heartbeat marked stopped. A reclaim step
    /// never spans iterations, so no step is in progress when the host calls
    /// this method.
    fn stop(&mut self);
}

/// Log operations the space module drives. Every [`LogStore`]
/// implements them.
pub trait LogMaintenance: Send + Sync {
    /// Runs recovery with the synchronous expiry review, as the method
    /// [`LogStore::recover`] does.
    ///
    /// # Errors
    ///
    /// Fails as the method [`LogStore::recover`] fails.
    fn recover(&self) -> Result<RecoveryReport>;

    /// Expires entries by limits, as the method [`LogStore::sweep`] does.
    ///
    /// # Errors
    ///
    /// Fails as the method [`LogStore::sweep`] fails.
    fn sweep(&self) -> Result<SweepReport>;
}

impl<T: LogStore + ?Sized> LogMaintenance for T {
    /// Recovers the log by delegating to the method [`LogStore::recover`].
    ///
    /// # Errors
    ///
    /// Fails as the method [`LogStore::recover`] fails.
    fn recover(&self) -> Result<RecoveryReport> {
        LogStore::recover(self)
    }

    /// Sweeps the log by delegating to the method [`LogStore::sweep`].
    ///
    /// # Errors
    ///
    /// Fails as the method [`LogStore::sweep`] fails.
    fn sweep(&self) -> Result<SweepReport> {
        LogStore::sweep(self)
    }
}

/// Measurement, calibration and reclaim of one volume, as the space module
/// needs them. The admission control [`SpaceAdmission`] implements them.
pub trait SpaceWorker: Send + Sync {
    /// Calibrates the reclaim cost model of `volume` in the scratch
    /// directory `scratch`, which does not exist yet.
    ///
    /// # Errors
    ///
    /// Fails with the file system error of the calibration.
    fn calibrate(&self, volume: &VolumeInfo, scratch: &AbsPath) -> Result<()>;

    /// Current state of `volume` with respect to its thresholds.
    fn state(&self, volume: &VolumeInfo) -> VolumeState;

    /// Reclaims on the volume towards the target of its state within the budget.
    ///
    /// # Errors
    ///
    /// Fails with the error of measurement or of the log index.
    fn reclaim(&self, volume: &VolumeId, budget: Duration) -> Result<()>;
}

impl SpaceWorker for SpaceAdmission {
    /// Calibrates the volume with the scratch path.
    fn calibrate(&self, volume: &VolumeInfo, scratch: &AbsPath) -> Result<()> {
        SpaceAdmission::calibrate(self, volume, scratch).map(|_| ())
    }

    /// Returns the state of the volume.
    fn state(&self, volume: &VolumeInfo) -> VolumeState {
        match Admission::eligibility(self, volume) {
            Eligibility::Eligible => Admission::volume_status(self, &volume.id).state,
            Eligibility::Inactive(_) => VolumeState::Normal,
        }
    }

    /// Reclaims space on the volume within the budget.
    fn reclaim(&self, volume: &VolumeId, budget: Duration) -> Result<()> {
        SpaceAdmission::reclaim(self, volume, budget).map(|_| ())
    }
}

/// Space module: drives recovery, expiry, reclaim and heartbeats of the
/// log volumes recorded in the registry of the account.
pub struct SpaceModule<J: ?Sized> {
    fs: Arc<dyn FsWrite>,
    clock: Arc<dyn Clock>,
    log: Arc<J>,
    worker: Arc<dyn SpaceWorker>,
    registry: Registry,
    config: SpaceConfig,
    probe: Arc<VolumeProbe>,
    pid: u32,
    seq: u64,
    running: bool,
    last_round: Option<(BootId, Duration)>,
    last_error: Option<Error>,
    calibrated: Vec<VolumeId>,
}

impl<J: LogMaintenance + ?Sized> SpaceModule<J> {
    /// Space module over a file system, a clock, the log, the
    /// measurement and reclaim worker, the registry of the account and the
    /// `[space]` configuration.
    #[must_use]
    pub fn new(
        fs: Arc<dyn FsWrite>,
        clock: Arc<dyn Clock>,
        log: Arc<J>,
        worker: Arc<dyn SpaceWorker>,
        registry: Registry,
        config: SpaceConfig,
    ) -> Self {
        let reader: Arc<dyn Fs> = fs.clone();
        let probe = Arc::new(VolumeProbe::new(reader, &config));
        Self {
            fs,
            clock,
            log,
            worker,
            registry,
            config,
            probe,
            pid: std::process::id(),
            seq: 0,
            running: false,
            last_round: None,
            last_error: None,
            calibrated: Vec::new(),
        }
    }

    /// Error of the latest failed step, kept for diagnostics of the host.
    #[must_use]
    pub fn last_error(&self) -> Option<&Error> {
        self.last_error.as_ref()
    }

    /// Replaces the probe of the recorded volumes.
    #[must_use]
    pub fn with_volume_probe(mut self, probe: Arc<VolumeProbe>) -> Self {
        self.probe = probe;
        self
    }

    /// Probe that asks the recorded volumes with the time limit
    /// `space.volume_probe_ms`. A host shares it with the [`RegistryLink`] of
    /// admission, so a volume that did not answer is asked about once.
    #[must_use]
    pub fn volume_probe(&self) -> Arc<VolumeProbe> {
        Arc::clone(&self.probe)
    }

    /// One concise note about the recorded volumes skipped in the latest
    /// round, or `None` when every recorded volume answered. The volumes are
    /// asked again at the next start and after a minute.
    #[must_use]
    pub fn volume_note(&self) -> Option<String> {
        self.probe.note()
    }

    /// Writes a heartbeat when a recorded volume has none or the heartbeat
    /// round is due, without recovery, expiry or reclaim. A host that runs
    /// the module inside a command process calls it before it asks for the
    /// liveness, because volumes are recorded after the module started.
    pub fn refresh(&mut self) {
        if !self.running {
            return;
        }
        let volumes = self.volumes();
        let missing = volumes
            .iter()
            .any(|(_, dir)| heartbeat::read(self.fs.as_ref(), dir).is_none());
        if missing || self.heartbeat_due() {
            self.beat(&volumes, RunState::Running);
        }
    }

    /// Converts the milliseconds into a duration.
    fn millis(value: u32) -> Duration {
        Duration::from_millis(u64::from(value))
    }

    /// Recorded volumes that are mounted where recorded, with their log
    /// directories. A volume that does not answer within the limit, or
    /// fails, is left out of the round and kept in the registry.
    fn volumes(&mut self) -> Vec<(VolumeInfo, AbsPath)> {
        let records = match self.registry.load(self.fs.as_ref()) {
            Ok(records) => records,
            Err(error) => {
                self.last_error = Some(error.into());
                return Vec::new();
            }
        };
        self.probe.scan(records, self.clock.monotonic()).mounted
    }

    /// Reports whether a heartbeat is due.
    fn heartbeat_due(&self) -> bool {
        let stamp = self.clock.stamp();
        let period = Self::millis(self.config.heartbeat_ms);
        self.last_round.as_ref().is_none_or(|(boot, at)| {
            *boot != stamp.boot || stamp.since_boot_with_suspend.saturating_sub(*at) >= period
        })
    }

    /// Sweeps the log and keeps the error of a failed sweep as the last error of the module.
    fn sweep(&mut self) {
        if let Err(error) = self.log.sweep() {
            self.last_error = Some(error);
        }
    }

    /// Writes the heartbeat for the volumes in the state.
    fn beat(&mut self, volumes: &[(VolumeInfo, AbsPath)], state: RunState) {
        let stamp = self.clock.stamp();
        self.seq += 1;
        let heartbeat = Heartbeat::new(self.pid, self.seq, &stamp, state);
        self.last_round = Some((stamp.boot, stamp.since_boot_with_suspend));
        for (_, dir) in volumes {
            match heartbeat::write(self.fs.as_ref(), dir, &heartbeat) {
                Err(error) if error.kind != FsErrorKind::NotFound => {
                    self.last_error = Some(error.into());
                }
                _ => {}
            }
        }
    }

    /// Calibrates the cost model of `volume` unless this module did so
    /// before. A failed calibration is not repeated: the reclaim then uses
    /// the initial model of the medium.
    fn calibrate_once(&mut self, volume: &VolumeInfo, dir: &AbsPath) {
        if self.calibrated.contains(&volume.id) {
            return;
        }
        self.calibrated.push(volume.id.clone());
        let scratch = match dir.join_name(&format!("{CALIBRATION_DIR}{TMP_SUFFIX}")) {
            Ok(scratch) => scratch,
            Err(error) => {
                self.last_error = Some(error.into());
                return;
            }
        };
        if let Err(error) = self.worker.calibrate(volume, &scratch) {
            self.last_error = Some(error);
        }
    }
}

impl<J: LogMaintenance + ?Sized> SpaceService for SpaceModule<J> {
    /// Starts the service unless it runs: probes the volumes, recovers the log, marks the service as running and writes the first heartbeat.
    ///
    /// # Errors
    ///
    /// Returns the error of the log recovery.
    fn start(&mut self) -> Result<()> {
        if self.running {
            return Ok(());
        }
        // The probe runs first: recovery then leaves out the volumes that did
        // not answer, so it does not wait for them. A volume that did not
        // answer is not asked again at once, so the second round is quick.
        self.volumes();
        self.log.recover()?;
        let volumes = self.volumes();
        self.running = true;
        self.beat(&volumes, RunState::Running);
        Ok(())
    }

    /// Runs one cycle and returns the time until the next one.
    fn tick(&mut self) -> Duration {
        if !self.running {
            return Self::millis(self.config.poll_ms).max(MIN_POLL_PERIOD);
        }
        let volumes = self.volumes();
        let due = self.heartbeat_due();
        if due {
            self.sweep();
        }
        let budget = Self::millis(self.config.heartbeat_ms);
        let mut pressed = false;
        for (volume, dir) in &volumes {
            if self.worker.state(volume) == VolumeState::Normal {
                continue;
            }
            pressed = true;
            self.calibrate_once(volume, dir);
            if let Err(error) = self.worker.reclaim(&volume.id, budget) {
                self.last_error = Some(error);
            }
        }
        if due {
            self.beat(&volumes, RunState::Running);
        }
        let period = if pressed {
            Self::millis(self.config.poll_fast_ms)
        } else {
            Self::millis(self.config.poll_ms)
        };
        period.max(MIN_POLL_PERIOD)
    }

    /// Returns the liveness of the service.
    fn ping(&self) -> ServiceLiveness {
        let stamp = self.clock.stamp();
        let max_age = Self::millis(self.config.heartbeat_max_age_ms);
        let fresh = self.last_round.as_ref().is_some_and(|(boot, at)| {
            *boot == stamp.boot && stamp.since_boot_with_suspend.saturating_sub(*at) <= max_age
        });
        if self.running && fresh {
            ServiceLiveness::Alive
        } else {
            ServiceLiveness::Down
        }
    }

    /// Stops the service.
    fn stop(&mut self) {
        if !self.running {
            return;
        }
        let volumes = self.volumes();
        self.beat(&volumes, RunState::Stopped);
        self.running = false;
    }
}

/// Runs a space module on the calling thread until the token is cancelled.
/// The loop starts the module, runs iterations separated by the delay each
/// one returns, and stops the module.
///
/// With a virtual clock the waits complete at once, so tests run the module
/// in process.
///
/// # Errors
///
/// Fails with the error of the method [`SpaceService::start`]. No iteration
/// runs then.
pub fn run(service: &mut dyn SpaceService, clock: &dyn Clock, cancel: &CancelToken) -> Result<()> {
    service.start()?;
    while !cancel.is_cancelled() {
        let delay = service.tick();
        if clock.sleep(delay, cancel).is_err() {
            break;
        }
    }
    service.stop();
    Ok(())
}

/// Facts about the space service and the volume registry for admission,
/// read from the registry and the heartbeats. Command processes and the
/// service process use it as their [`ServiceLink`].
pub struct RegistryLink {
    fs: Arc<dyn Fs>,
    clock: Arc<dyn Clock>,
    trash: NurtTrashConfig,
    space: SpaceConfig,
    registry: Registry,
    probe: Arc<dyn ServiceProbe>,
    volumes: Arc<VolumeProbe>,
}

impl RegistryLink {
    /// Link over a file system, a clock, the `[nurt-trash]` and `[space]`
    /// configuration, the registry of the account and the transport to the
    /// service.
    #[must_use]
    pub fn new(
        fs: Arc<dyn Fs>,
        clock: Arc<dyn Clock>,
        trash: NurtTrashConfig,
        space: SpaceConfig,
        registry: Registry,
        probe: Arc<dyn ServiceProbe>,
    ) -> Self {
        let volumes = Arc::new(VolumeProbe::new(fs.clone(), &space));
        Self {
            fs,
            clock,
            trash,
            space,
            registry,
            probe,
            volumes,
        }
    }

    /// Replaces the probe of the recorded volumes, for example by the one of
    /// the space module.
    #[must_use]
    pub fn with_volume_probe(mut self, volumes: Arc<VolumeProbe>) -> Self {
        self.volumes = volumes;
        self
    }

    /// Returns the records of the registered volumes.
    fn records(&self) -> Vec<VolumeRecord> {
        self.registry.load(self.fs.as_ref()).unwrap_or_default()
    }
}

impl ServiceLink for RegistryLink {
    /// Returns whether the volume is eligible for the service, judged from the state of its trash directory.
    fn eligibility(&self, volume: &VolumeInfo) -> Eligibility {
        evaluate_eligibility(volume, &self.trash)
    }

    /// Returns the liveness of the service, judged from the heartbeats in the log directories of the registered volumes.
    fn liveness(&self) -> ServiceLiveness {
        let dirs: Vec<AbsPath> = self
            .records()
            .into_iter()
            .map(|record| record.log)
            .collect();
        liveness(
            self.fs.as_ref(),
            self.clock.as_ref(),
            &dirs,
            &self.space,
            self.probe.as_ref(),
        )
    }

    /// Returns the volumes that were scanned.
    fn volumes(&self) -> Vec<VolumeInfo> {
        self.volumes
            .scan(self.records(), self.clock.monotonic())
            .mounted
            .into_iter()
            .map(|(volume, _)| volume)
            .collect()
    }

    /// Wakes the volume with the state.
    fn wake(&self, volume: &VolumeId, state: VolumeState) {
        self.probe.wake(volume, state);
    }
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    use nurt_contracts::config::{NurtTrashConfig, SpaceConfig};
    use nurt_contracts::env::Clock;
    use nurt_contracts::error::{Error, ErrorCode, Result};
    use nurt_contracts::fs::{AbsPath, Fs, FsError, FsErrorKind, FsWrite, VolumeId, VolumeInfo};
    use nurt_contracts::log::{
        Eligibility, InactiveReason, RecoveryReport, ServiceLiveness, SweepReport, VolumeState,
    };
    use nurt_contracts::stage::{CancelReason, CancelToken};
    use nurt_fs::clock::VirtualClock;
    use nurt_fs::mem::{MemFault, MemFs, VolumeSpec};
    use nurt_trash::volumes::{TrashPlace, Registry, resolve};

    use super::{
        LogMaintenance, RegistryLink, SpaceModule, SpaceService, SpaceWorker, liveness, run,
    };
    use crate::admission::ServiceLink;
    use crate::heartbeat::{self, RunState, testing::TestProbe};
    use crate::measure::MIN_POLL_PERIOD;
    use crate::probe::{SkipReason, VolumeProbe};
    use nurt_trash::volumes::VolumeAvailability;

    type Events = Arc<Mutex<Vec<String>>>;

    /// Creates the absolute path for the tests.
    fn abs(path: &str) -> AbsPath {
        AbsPath::for_test(path)
    }

    /// Two volumes (`/home`, `/mnt/data`) with log directories recorded
    /// in the registry of `/home/user/.local/state/nurt`, a virtual clock and
    /// the log directories.
    struct World {
        fs: MemFs,
        clock: Arc<VirtualClock>,
        registry: Registry,
        dirs: Vec<AbsPath>,
        probe: Arc<TestProbe>,
    }

    impl World {
        /// Creates the two volumes, the registry and the log directories.
        fn new() -> Self {
            let clock = Arc::new(VirtualClock::default());
            let fs = MemFs::builder()
                .clock(clock.clone())
                .volume(VolumeSpec::posix(abs("/home")).with_uuid("home"))
                .volume(VolumeSpec::posix(abs("/mnt/data")).with_uuid("data"))
                .build()
                .unwrap();
            fs.seed_dir(&abs("/home/user")).unwrap();
            let registry = Registry::new(abs("/home/user/.local/state/nurt"));
            let config = NurtTrashConfig::default();
            let dirs = ["/home/user/notes.txt", "/mnt/data/file"]
                .into_iter()
                .map(|target| {
                    match resolve(&fs, &config, &registry, &abs(target))
                        .unwrap()
                        .place
                    {
                        TrashPlace::Active { dir, .. } => dir,
                        TrashPlace::Inactive(reason) => panic!("{}", reason.as_str()),
                    }
                })
                .collect();
            Self {
                fs,
                clock,
                registry,
                dirs,
                probe: Arc::new(TestProbe::alive()),
            }
        }

        /// Returns the liveness as the caller sees it.
        fn caller_view(&self) -> ServiceLiveness {
            liveness(
                &self.fs,
                &*self.clock,
                &self.dirs,
                &SpaceConfig::default(),
                &*self.probe,
            )
        }

        /// Creates a space module over the world with the test log `log` and the worker `worker`, using the default space configuration.
        fn module(
            &self,
            log: Arc<TestLog>,
            worker: Arc<TestWorker>,
        ) -> SpaceModule<TestLog> {
            SpaceModule::new(
                Arc::new(self.fs.clone()),
                self.clock.clone(),
                log,
                worker,
                self.registry.clone(),
                SpaceConfig::default(),
            )
        }

        /// Returns the sequence number of the heartbeat.
        fn seq(&self) -> Option<u64> {
            heartbeat::read(&self.fs, &self.dirs[0]).map(|heartbeat| heartbeat.seq)
        }
    }

    /// Log that records its calls together with what a caller saw at
    /// that moment.
    struct TestLog {
        events: Events,
        view: Box<dyn Fn() -> ServiceLiveness + Send + Sync>,
        fail_recover: AtomicBool,
        fail_sweep: AtomicBool,
    }

    impl TestLog {
        /// Creates the object of the tests from the world and the events.
        fn new(world: &World, events: &Events) -> Arc<Self> {
            let fs = world.fs.clone();
            let clock = world.clock.clone();
            let dirs = world.dirs.clone();
            let probe = world.probe.clone();
            Arc::new(Self {
                events: events.clone(),
                view: Box::new(move || {
                    liveness(&fs, &*clock, &dirs, &SpaceConfig::default(), &*probe)
                }),
                fail_recover: AtomicBool::new(false),
                fail_sweep: AtomicBool::new(false),
            })
        }

        /// Records the call with the liveness at that moment.
        fn note(&self, call: &str) {
            let view = match (self.view)() {
                ServiceLiveness::Alive => "alive",
                ServiceLiveness::Down => "down",
            };
            self.events.lock().unwrap().push(format!("{call} {view}"));
        }
    }

    impl LogMaintenance for TestLog {
        /// Recovers the volumes and records the call.
        fn recover(&self) -> Result<RecoveryReport> {
            self.note("recover");
            if self.fail_recover.load(Ordering::SeqCst) {
                return Err(Error::new(
                    ErrorCode::Io,
                    "log directory cannot be read",
                ));
            }
            Ok(RecoveryReport::default())
        }

        /// Sweeps the volumes and records the call.
        fn sweep(&self) -> Result<SweepReport> {
            self.note("sweep");
            if self.fail_sweep.load(Ordering::SeqCst) {
                return Err(Error::new(ErrorCode::Io, "log index cannot be read"));
            }
            Ok(SweepReport::default())
        }
    }

    /// Worker with scripted volume states that records its calls; cancels
    /// `cancel` after `limit` state queries.
    struct TestWorker {
        events: Events,
        states: Mutex<VecDeque<VolumeState>>,
        fail: AtomicBool,
        cancel: Option<(CancelToken, usize)>,
        queries: Mutex<usize>,
    }

    impl TestWorker {
        /// Creates the object with the events and the states.
        fn new(events: &Events, states: &[VolumeState]) -> Arc<Self> {
            Arc::new(Self {
                events: events.clone(),
                states: Mutex::new(states.iter().copied().collect()),
                fail: AtomicBool::new(false),
                cancel: None,
                queries: Mutex::new(0),
            })
        }

        /// Pushes the event.
        fn push(&self, event: String) {
            self.events.lock().unwrap().push(event);
        }
    }

    impl SpaceWorker for TestWorker {
        /// Records the calibration of the volume.
        fn calibrate(&self, volume: &VolumeInfo, scratch: &AbsPath) -> Result<()> {
            self.push(format!("calibrate {} {scratch}", volume.mount));
            if self.fail.load(Ordering::SeqCst) {
                return Err(Error::new(ErrorCode::Io, "calibration failed"));
            }
            Ok(())
        }

        /// Returns the next state of the volume.
        fn state(&self, _volume: &VolumeInfo) -> VolumeState {
            let mut queries = self.queries.lock().unwrap();
            *queries += 1;
            if let Some((token, limit)) = &self.cancel
                && *queries >= *limit
            {
                token.cancel(CancelReason::Shutdown);
            }
            self.states
                .lock()
                .unwrap()
                .pop_front()
                .unwrap_or(VolumeState::Normal)
        }

        /// Records the reclaiming of the volume.
        fn reclaim(&self, volume: &VolumeId, budget: Duration) -> Result<()> {
            self.push(format!("reclaim {} {}ms", volume.dev, budget.as_millis()));
            if self.fail.load(Ordering::SeqCst) {
                return Err(Error::new(ErrorCode::Io, "reclaim failed"));
            }
            Ok(())
        }
    }

    /// Takes the recorded events.
    fn events_of(events: &Events) -> Vec<String> {
        std::mem::take(&mut *events.lock().unwrap())
    }

    /// Checks that start recovers before the first heartbeat and calibrates nothing.
    #[test]
    fn start_recovers_before_the_first_heartbeat_and_calibrates_nothing() {
        let world = World::new();
        let events = Events::default();
        let mut module = world.module(
            TestLog::new(&world, &events),
            TestWorker::new(&events, &[]),
        );
        assert_eq!(module.ping(), ServiceLiveness::Down);
        module.start().unwrap();
        let recorded = events_of(&events);
        assert_eq!(recorded, ["recover down"]);
        assert_eq!(world.caller_view(), ServiceLiveness::Alive);
        assert_eq!(module.ping(), ServiceLiveness::Alive);
        assert_eq!(world.seq(), Some(1));

        module.start().unwrap();
        assert!(events_of(&events).is_empty());
        assert_eq!(world.seq(), Some(1));
    }

    /// Checks that failed recovery keeps the module stopped without heartbeat.
    #[test]
    fn failed_recovery_keeps_the_module_stopped_without_heartbeat() {
        let world = World::new();
        let events = Events::default();
        let log = TestLog::new(&world, &events);
        log.fail_recover.store(true, Ordering::SeqCst);
        let mut module = world.module(log, TestWorker::new(&events, &[]));
        assert_eq!(module.start().unwrap_err().code(), ErrorCode::Io);
        assert_eq!(world.seq(), None);
        assert_eq!(module.ping(), ServiceLiveness::Down);
        assert_eq!(module.tick(), Duration::from_millis(250));
        assert_eq!(events_of(&events), ["recover down"]);
        module.stop();
        assert_eq!(world.seq(), None);
    }

    /// Checks that restart after forty minutes expires before new data is kept.
    #[test]
    fn restart_after_forty_minutes_expires_before_new_data_is_kept() {
        let world = World::new();
        let events = Events::default();
        let mut first = world.module(
            TestLog::new(&world, &events),
            TestWorker::new(&events, &[]),
        );
        first.start().unwrap();
        drop(first);
        world.clock.advance(Duration::from_mins(40));
        assert_eq!(world.caller_view(), ServiceLiveness::Down);
        events_of(&events);

        let mut second = world.module(
            TestLog::new(&world, &events),
            TestWorker::new(&events, &[]),
        );
        second.start().unwrap();
        assert_eq!(events_of(&events)[0], "recover down");
        assert_eq!(world.caller_view(), ServiceLiveness::Alive);
    }

    /// Checks that heartbeat round runs every heartbeat period and sweeps first.
    #[test]
    fn heartbeat_round_runs_every_heartbeat_period_and_sweeps_first() {
        let world = World::new();
        let events = Events::default();
        let mut module = world.module(
            TestLog::new(&world, &events),
            TestWorker::new(&events, &[]),
        );
        module.start().unwrap();
        events_of(&events);
        let mut sequence = Vec::new();
        for _ in 0..4 {
            world.clock.advance(Duration::from_millis(250));
            assert_eq!(module.tick(), Duration::from_millis(250));
            sequence.push(world.seq().unwrap());
        }
        assert_eq!(sequence, [1, 2, 2, 3]);
        assert_eq!(events_of(&events), ["sweep alive", "sweep alive"]);
        assert_eq!(world.caller_view(), ServiceLiveness::Alive);
    }

    /// Checks that tick interval follows the state of the volumes.
    #[test]
    fn tick_interval_follows_the_state_of_the_volumes() {
        let world = World::new();
        let events = Events::default();
        let states = [
            VolumeState::Normal,
            VolumeState::Normal,
            VolumeState::Soft,
            VolumeState::Normal,
            VolumeState::Normal,
            VolumeState::Hard,
            VolumeState::Emergency,
            VolumeState::Normal,
        ];
        let mut module = world.module(
            TestLog::new(&world, &events),
            TestWorker::new(&events, &states),
        );
        module.start().unwrap();
        events_of(&events);
        let delays: Vec<Duration> = (0..4).map(|_| module.tick()).collect();
        assert_eq!(delays, [250, 50, 50, 50].map(Duration::from_millis));
        let reclaims: Vec<String> = events_of(&events)
            .into_iter()
            .filter(|event| event.starts_with("reclaim"))
            .collect();
        assert_eq!(
            reclaims,
            ["reclaim 1 500ms", "reclaim 2 500ms", "reclaim 1 500ms"]
        );
    }

    /// Checks that tick delay is never shorter than the minimum period.
    #[test]
    fn tick_delay_is_never_shorter_than_the_minimum_period() {
        let world = World::new();
        let events = Events::default();
        let mut config = SpaceConfig::default();
        config.poll_ms = 0;
        config.poll_fast_ms = 0;
        let mut module = SpaceModule::new(
            Arc::new(world.fs.clone()),
            world.clock.clone(),
            TestLog::new(&world, &events),
            TestWorker::new(&events, &[VolumeState::Hard]),
            world.registry.clone(),
            config,
        );
        assert_eq!(module.tick(), MIN_POLL_PERIOD);
        module.start().unwrap();
        assert_eq!(module.tick(), MIN_POLL_PERIOD);
        assert_eq!(module.tick(), MIN_POLL_PERIOD);
    }

    /// Checks that resume after two hours of suspend expires before the fresh heartbeat.
    #[test]
    fn resume_after_two_hours_of_suspend_expires_before_the_fresh_heartbeat() {
        let world = World::new();
        let events = Events::default();
        let mut module = world.module(
            TestLog::new(&world, &events),
            TestWorker::new(&events, &[]),
        );
        module.start().unwrap();
        events_of(&events);
        world.clock.suspend(Duration::from_hours(2));
        assert_eq!(world.caller_view(), ServiceLiveness::Down);
        assert_eq!(module.ping(), ServiceLiveness::Down);
        module.tick();
        assert_eq!(events_of(&events), ["sweep down"]);
        assert_eq!(world.caller_view(), ServiceLiveness::Alive);
        assert_eq!(module.ping(), ServiceLiveness::Alive);
    }

    /// Checks that heartbeat round starts again after reboot.
    #[test]
    fn heartbeat_round_starts_again_after_reboot() {
        let world = World::new();
        let events = Events::default();
        let mut module = world.module(
            TestLog::new(&world, &events),
            TestWorker::new(&events, &[]),
        );
        module.start().unwrap();
        world.clock.reboot(Duration::from_secs(5));
        assert_eq!(module.ping(), ServiceLiveness::Down);
        module.tick();
        assert_eq!(module.ping(), ServiceLiveness::Alive);
        assert_eq!(world.seq(), Some(2));
    }

    /// Checks that stop runs after the reclaim step and marks the heartbeat stopped.
    #[test]
    fn stop_runs_after_the_reclaim_step_and_marks_the_heartbeat_stopped() {
        let world = World::new();
        let events = Events::default();
        let mut module = world.module(
            TestLog::new(&world, &events),
            TestWorker::new(&events, &[VolumeState::Hard]),
        );
        module.start().unwrap();
        events_of(&events);
        world.clock.advance(Duration::from_millis(500));
        module.tick();
        module.stop();
        let holder = if cfg!(target_os = "macos") {
            format!("{}.noindex", nurt_trash::volumes::location::FALLBACK_NAME)
        } else {
            nurt_trash::volumes::location::FALLBACK_NAME.to_owned()
        };
        let calibrate = format!(
            "calibrate {home} {home}/{holder}/{trash}/calibration.tmp",
            home = nurt_testkit::paths::abs("/home"),
            trash = nurt_trash::volumes::location::TRASH_NAME
        );
        assert_eq!(
            events_of(&events),
            ["sweep alive", calibrate.as_str(), "reclaim 1 500ms"]
        );
        let last = heartbeat::read(&world.fs, &world.dirs[1]).unwrap();
        assert_eq!(last.state, RunState::Stopped);
        assert_eq!(world.caller_view(), ServiceLiveness::Down);
        assert_eq!(module.ping(), ServiceLiveness::Down);
        module.stop();
        assert_eq!(world.seq(), Some(last.seq));
    }

    /// Checks that a pressed volume is calibrated once before its first reclaim.
    #[test]
    fn a_pressed_volume_is_calibrated_once_before_its_first_reclaim() {
        let world = World::new();
        let events = Events::default();
        let mut module = world.module(
            TestLog::new(&world, &events),
            TestWorker::new(&events, &[VolumeState::Soft; 4]),
        );
        module.start().unwrap();
        events_of(&events);
        module.tick();
        module.tick();
        let recorded = events_of(&events);
        let steps: Vec<&str> = recorded
            .iter()
            .filter_map(|event| event.split(' ').next())
            .filter(|step| matches!(*step, "calibrate" | "reclaim"))
            .collect();
        assert_eq!(
            steps,
            [
                "calibrate",
                "reclaim",
                "calibrate",
                "reclaim",
                "reclaim",
                "reclaim"
            ],
            "{recorded:?}"
        );
    }

    /// Checks that the tested code keeps errors of steps without stopping.
    #[test]
    fn keeps_errors_of_steps_without_stopping() {
        let world = World::new();
        let events = Events::default();
        let log = TestLog::new(&world, &events);
        let worker = TestWorker::new(&events, &[VolumeState::Soft]);
        worker.fail.store(true, Ordering::SeqCst);
        log.fail_sweep.store(true, Ordering::SeqCst);
        let mut module = world.module(log, worker);
        module.start().unwrap();
        assert!(module.last_error().is_none());
        module.tick();
        assert_eq!(module.last_error().unwrap().message, "reclaim failed");
        assert_eq!(module.ping(), ServiceLiveness::Alive);

        world.clock.advance(Duration::from_secs(1));
        world
            .fs
            .inject(MemFault::persistent(
                world.dirs[0].clone(),
                Some("create_temp_in"),
                FsErrorKind::Io,
            ))
            .unwrap();
        module.tick();
        assert_eq!(module.last_error().unwrap().code(), ErrorCode::Io);
        assert!(
            module
                .last_error()
                .unwrap()
                .message
                .contains("create_temp_in")
        );
        assert_eq!(world.caller_view(), ServiceLiveness::Alive);
    }

    /// Checks that the tested code ignores trash directories of volumes that are gone.
    #[test]
    fn ignores_trash_directories_of_volumes_that_are_gone() {
        let world = World::new();
        let events = Events::default();
        let mut module = world.module(
            TestLog::new(&world, &events),
            TestWorker::new(&events, &[]),
        );
        world
            .fs
            .inject(MemFault::persistent(
                world.dirs[1].clone(),
                Some("create_temp_in"),
                FsErrorKind::NotFound,
            ))
            .unwrap();
        module.start().unwrap();
        assert!(module.last_error().is_none());

        world
            .fs
            .inject(MemFault::persistent(
                abs("/home/user/.local/state/nurt/volumes.json"),
                Some("open_read"),
                FsErrorKind::Io,
            ))
            .unwrap();
        world.clock.advance(Duration::from_secs(1));
        module.tick();
        assert_eq!(module.last_error().unwrap().code(), ErrorCode::Io);
    }

    /// Checks that host loop runs until cancelled and stops the module.
    #[test]
    fn host_loop_runs_until_cancelled_and_stops_the_module() {
        let world = World::new();
        let events = Events::default();
        let cancel = CancelToken::new();
        let worker = Arc::new(TestWorker {
            events: events.clone(),
            states: Mutex::new(VecDeque::new()),
            fail: AtomicBool::new(false),
            cancel: Some((cancel.clone(), 8)),
            queries: Mutex::new(0),
        });
        let mut module = world.module(TestLog::new(&world, &events), worker);
        let started = world.clock.monotonic();
        run(&mut module, &*world.clock, &cancel).unwrap();
        assert_eq!(
            world.clock.monotonic().saturating_sub(started),
            Duration::from_millis(3 * 250)
        );
        let last = heartbeat::read(&world.fs, &world.dirs[0]).unwrap();
        assert_eq!(last.state, RunState::Stopped);
        assert_eq!(module.ping(), ServiceLiveness::Down);

        let failing = TestLog::new(&world, &events);
        failing.fail_recover.store(true, Ordering::SeqCst);
        let mut module = world.module(failing, TestWorker::new(&events, &[]));
        assert!(run(&mut module, &*world.clock, &CancelToken::new()).is_err());
    }

    /// Checks that the registry link reports volumes, eligibility and liveness, and wakes the service.
    #[test]
    fn registry_link_reports_volumes_eligibility_liveness_and_wakes() {
        let world = World::new();
        let link = RegistryLink::new(
            Arc::new(world.fs.clone()),
            world.clock.clone(),
            NurtTrashConfig::default(),
            SpaceConfig::default(),
            world.registry.clone(),
            world.probe.clone(),
        );
        let volumes = link.volumes();
        let mounts: Vec<String> = volumes
            .iter()
            .map(|volume| volume.mount.to_string())
            .collect();
        assert_eq!(mounts, ["/home", "/mnt/data"].map(nurt_testkit::paths::abs));
        assert_eq!(link.eligibility(&volumes[0]), Eligibility::Eligible);
        let mut memory = volumes[0].clone();
        memory.fs_type = "tmpfs".to_owned();
        assert_eq!(
            link.eligibility(&memory),
            Eligibility::Inactive(InactiveReason::MemoryVolume)
        );
        assert_eq!(link.liveness(), ServiceLiveness::Down);

        let events = Events::default();
        let mut module = world.module(
            TestLog::new(&world, &events),
            TestWorker::new(&events, &[]),
        );
        module.start().unwrap();
        assert_eq!(link.liveness(), ServiceLiveness::Alive);

        link.wake(&volumes[1].id, VolumeState::Hard);
        assert_eq!(
            world.probe.wakes.lock().unwrap().as_slice(),
            [(volumes[1].id.clone(), VolumeState::Hard)]
        );
    }

    /// Checks that liveness down means no preservation through the link.
    #[test]
    fn liveness_down_means_no_preservation_through_the_link() {
        let world = World::new();
        let link = RegistryLink::new(
            Arc::new(world.fs.clone()),
            world.clock.clone(),
            NurtTrashConfig::default(),
            SpaceConfig::default(),
            world.registry.clone(),
            world.probe.clone(),
        );
        let fs: Arc<dyn FsWrite> = Arc::new(world.fs.clone());
        assert!(fs.can_write_dir(&abs("/home/user")).unwrap());
        assert_eq!(link.liveness(), ServiceLiveness::Down);
        world.probe.answers.store(false, Ordering::SeqCst);
        let events = Events::default();
        let mut module = world.module(
            TestLog::new(&world, &events),
            TestWorker::new(&events, &[]),
        );
        module.start().unwrap();
        assert_eq!(link.liveness(), ServiceLiveness::Down);
        world.probe.answers.store(true, Ordering::SeqCst);
        assert_eq!(link.liveness(), ServiceLiveness::Alive);
    }

    /// Returns the configuration with probing used by the tests.
    fn probing_config() -> SpaceConfig {
        let mut config = SpaceConfig::default();
        config.volume_probe_ms = 100;
        config
    }

    /// Probe over the file system of the world in which the volume
    /// `/mnt/data` blocks for three seconds while `hang` is set.
    fn hanging_probe(
        world: &World,
        hang: &Arc<AtomicBool>,
        calls: &Arc<AtomicUsize>,
    ) -> Arc<VolumeProbe> {
        let fs = world.fs.clone();
        let slow = abs("/mnt/data");
        let hang = hang.clone();
        let calls = calls.clone();
        let lookup = move |mount: &AbsPath| {
            if *mount == slow {
                calls.fetch_add(1, Ordering::SeqCst);
                if hang.load(Ordering::SeqCst) {
                    std::thread::sleep(Duration::from_secs(3));
                }
            }
            fs.volume(mount)
        };
        Arc::new(VolumeProbe::with_lookup(
            Arc::new(lookup),
            &probing_config(),
        ))
    }

    /// Creates a space module over the world with the given volume probe, a new test log and a worker without volumes, using the probing configuration.
    fn module_with(
        world: &World,
        probe: Arc<VolumeProbe>,
        events: &Events,
    ) -> SpaceModule<TestLog> {
        SpaceModule::new(
            Arc::new(world.fs.clone()),
            world.clock.clone(),
            TestLog::new(world, events),
            TestWorker::new(events, &[]),
            world.registry.clone(),
            probing_config(),
        )
        .with_volume_probe(probe)
    }

    /// Covers the case: start skips a volume that does not answer and keeps the others.
    #[test]
    fn start_skips_a_volume_that_does_not_answer_and_keeps_the_others() {
        let world = World::new();
        let events = Events::default();
        let hang = Arc::new(AtomicBool::new(true));
        let calls = Arc::new(AtomicUsize::new(0));
        let probe = hanging_probe(&world, &hang, &calls);
        let mut module = module_with(&world, probe.clone(), &events);
        let began = Instant::now();
        module.start().unwrap();
        assert!(began.elapsed() < Duration::from_secs(2));
        let recorded = events_of(&events);
        assert_eq!(recorded.len(), 1, "{recorded:?}");
        assert!(heartbeat::read(&world.fs, &world.dirs[0]).is_some());
        assert!(heartbeat::read(&world.fs, &world.dirs[1]).is_none());
        assert_eq!(module.ping(), ServiceLiveness::Alive);
        let skipped = probe.skipped();
        assert_eq!(skipped.len(), 1);
        assert_eq!(skipped[0].mount, abs("/mnt/data"));
        assert!(matches!(skipped[0].reason, SkipReason::NoAnswer { .. }));
        let note = module.volume_note().unwrap();
        assert!(note.contains(&abs("/mnt/data").to_string()));
        assert_eq!(world.registry.load(&world.fs).unwrap().len(), 2);
    }

    /// Covers the case: target on a skipped volume fails with a hint.
    #[test]
    fn target_on_a_skipped_volume_fails_with_a_hint() {
        let world = World::new();
        let events = Events::default();
        let hang = Arc::new(AtomicBool::new(true));
        let calls = Arc::new(AtomicUsize::new(0));
        let probe = hanging_probe(&world, &hang, &calls);
        let mut module = module_with(&world, probe.clone(), &events);
        module.start().unwrap();
        let error = probe.check_target(&abs("/mnt/data/file")).unwrap_err();
        assert_eq!(error.code(), ErrorCode::Timeout);
        assert_eq!(error.problem.as_deref(), Some("volume_unavailable"));
        assert!(error.message.contains("unavailable"));
        assert!(error.message.contains("Mount it"));
        assert!(probe.check_target(&abs("/home/user/notes.txt")).is_ok());
    }

    /// Covers the case: skipped volume is not asked again before the retry period.
    #[test]
    fn skipped_volume_is_not_asked_again_before_the_retry_period() {
        let world = World::new();
        let events = Events::default();
        let hang = Arc::new(AtomicBool::new(true));
        let calls = Arc::new(AtomicUsize::new(0));
        let probe = hanging_probe(&world, &hang, &calls);
        let mut module = module_with(&world, probe.clone(), &events);
        module.start().unwrap();
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        world.clock.advance(Duration::from_millis(250));
        let began = Instant::now();
        module.tick();
        assert!(began.elapsed() < Duration::from_millis(50));
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        assert_eq!(probe.skipped().len(), 1);

        hang.store(false, Ordering::SeqCst);
        world.clock.advance(Duration::from_mins(2));
        module.tick();
        assert_eq!(calls.load(Ordering::SeqCst), 2);
        assert!(probe.skipped().is_empty());
        assert!(module.volume_note().is_none());
        assert_eq!(world.registry.load(&world.fs).unwrap().len(), 2);
    }

    /// Covers the case: volume that fails is skipped with an io error for its targets.
    #[test]
    fn volume_that_fails_is_skipped_with_an_io_error_for_its_targets() {
        let world = World::new();
        let events = Events::default();
        let fs = world.fs.clone();
        let bad = abs("/mnt/data");
        let lookup = move |mount: &AbsPath| {
            if *mount == bad {
                return Err(FsError::new(
                    FsErrorKind::Io,
                    "volume",
                    Some(mount.as_path()),
                ));
            }
            fs.volume(mount)
        };
        let probe = Arc::new(VolumeProbe::with_lookup(
            Arc::new(lookup),
            &probing_config(),
        ));
        let mut module = module_with(&world, probe.clone(), &events);
        module.start().unwrap();
        assert!(matches!(
            probe.skipped()[0].reason,
            SkipReason::Failed { .. }
        ));
        let error = probe.check_target(&abs("/mnt/data/file")).unwrap_err();
        assert_eq!(error.code(), ErrorCode::Io);
        assert_eq!(module.ping(), ServiceLiveness::Alive);
    }

    /// Checks that link lists only the volumes that answer.
    #[test]
    fn link_lists_only_the_volumes_that_answer() {
        let world = World::new();
        let hang = Arc::new(AtomicBool::new(true));
        let calls = Arc::new(AtomicUsize::new(0));
        let probe = hanging_probe(&world, &hang, &calls);
        let link = RegistryLink::new(
            Arc::new(world.fs.clone()),
            world.clock.clone(),
            NurtTrashConfig::default(),
            probing_config(),
            world.registry.clone(),
            world.probe.clone(),
        )
        .with_volume_probe(probe);
        let began = Instant::now();
        let volumes = link.volumes();
        assert!(began.elapsed() < Duration::from_secs(2));
        assert_eq!(volumes.len(), 1);
        assert_eq!(volumes[0].mount, abs("/home"));
    }

    /// Log that records how many volumes were skipped when recovery ran.
    struct ProbeAwareLog {
        probe: Arc<VolumeProbe>,
        seen: Mutex<Option<usize>>,
    }

    impl LogMaintenance for ProbeAwareLog {
        /// Recovers the volumes and records the state seen by the probe.
        fn recover(&self) -> Result<RecoveryReport> {
            *self.seen.lock().unwrap() = Some(self.probe.skipped().len());
            Ok(RecoveryReport::default())
        }

        /// Returns an empty sweep report.
        fn sweep(&self) -> Result<SweepReport> {
            Ok(SweepReport::default())
        }
    }

    /// Checks that recovery runs after the probe so it can leave out silent volumes.
    #[test]
    fn recovery_runs_after_the_probe_so_it_can_leave_out_silent_volumes() {
        let world = World::new();
        let events = Events::default();
        let hang = Arc::new(AtomicBool::new(true));
        let calls = Arc::new(AtomicUsize::new(0));
        let probe = hanging_probe(&world, &hang, &calls);
        let log = Arc::new(ProbeAwareLog {
            probe: probe.clone(),
            seen: Mutex::new(None),
        });
        let mut module = SpaceModule::new(
            Arc::new(world.fs.clone()),
            world.clock.clone(),
            log.clone(),
            TestWorker::new(&events, &[]),
            world.registry.clone(),
            probing_config(),
        )
        .with_volume_probe(probe);
        let began = Instant::now();
        module.start().unwrap();
        assert!(began.elapsed() < Duration::from_secs(2));
        assert_eq!(*log.seen.lock().unwrap(), Some(1));
    }

    /// Checks that a volume mounted below a silent one is not refused.
    #[test]
    fn a_volume_mounted_below_a_silent_one_is_not_refused() {
        let clock = Arc::new(VirtualClock::default());
        let fs = MemFs::builder()
            .clock(clock)
            .volume(VolumeSpec::posix(abs("/home")).with_uuid("home"))
            .volume(VolumeSpec::posix(abs("/mnt/data")).with_uuid("data"))
            .volume(VolumeSpec::posix(abs("/mnt/data/sub")).with_uuid("sub"))
            .build()
            .unwrap();
        fs.seed_dir(&abs("/home/user")).unwrap();
        let registry = Registry::new(abs("/home/user/.local/state/nurt"));
        for target in ["/home/user/a", "/mnt/data/a", "/mnt/data/sub/b"] {
            resolve(&fs, &NurtTrashConfig::default(), &registry, &abs(target)).unwrap();
        }
        let records = registry.load(&fs).unwrap();
        assert_eq!(records.len(), 3);
        let slow = abs("/mnt/data");
        let lookup_fs = fs.clone();
        let probe = VolumeProbe::with_lookup(
            Arc::new(move |mount: &AbsPath| {
                if *mount == slow {
                    std::thread::sleep(Duration::from_secs(3));
                }
                lookup_fs.volume(mount)
            }),
            &probing_config(),
        );
        let scan = probe.scan(records, Duration::ZERO);
        assert_eq!(scan.skipped.len(), 1);
        assert_eq!(scan.mounted.len(), 2);
        assert!(probe.check_target(&abs("/mnt/data/a")).is_err());
        assert!(probe.check_target(&abs("/mnt/data/sub/b")).is_ok());
        assert!(probe.unavailable(&abs("/mnt/data/a")));
        assert!(!probe.unavailable(&abs("/mnt/data/sub/b")));
        assert!(!probe.unavailable(&abs("/home/user/a")));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
