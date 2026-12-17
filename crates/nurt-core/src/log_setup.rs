// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-core::log_setup
// Responsibility:   Assembly of the log of the running process.
// Dependencies:     nurt_contracts, nurt_fs, nurt_trash, nurt_space, nurt_sys
// Author:           Danaco Official
// Version:          0.1.12, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Assembly of the log of the running process.
//!
//! The log is built over the system file system with space admission
//! control, the volume directories of the account and the retention limits of
//! the configuration layers. The space service runs inside the process: the
//! log starts its module, which recovers the log and writes the
//! heartbeats that admission requires before it preserves data.
//!
//! The start of the module never waits for an unreachable volume without
//! limit. The module asks the recorded volumes with the time limit
//! `space.volume_probe_ms` and skips those that do not answer, and the start
//! itself runs on a helper thread that the process waits for no longer than
//! [`START_WAIT_FACTOR`] times that limit. A start that does not finish in
//! time is reported as a problem of the log, as a failed start is, and
//! admission finds the service down until the helper thread finishes.
//!
//! A volume in memory (tmpfs) holds no trash, because its content does not
//! survive a restart. The volume of the state directory is the exception:
//! when the state itself lies in memory, a trash there lasts exactly as long
//! as the state, so it holds the trash unless the configuration names the
//! volume ([`trash_settings`]). A change is then undone the same way on every
//! host, instead of running without undo or waiting for an approval only
//! where the temporary directory is in memory.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError, TryLockError, Weak};
use std::thread;
use std::time::Duration;

use nurt_contracts::config::{ConfigLayer, NurtTrashConfig, VolumeOverride};
use nurt_contracts::env::Clock;
use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::fs::{AbsPath, FileLock, Follow, Fs, FsWrite, VolumeId, VolumeInfo};
use nurt_contracts::log::{
    Eligibility, ExpiredEntry, ExpiryReason, InactiveReason, LogStore, OpId, RecoveryReport,
    ServiceLiveness, SweepReport, VolumeState,
};
use nurt_fs::failpoint::NoFailpoints;
use nurt_space::admission::{ServiceLink, SpaceAdmission};
use nurt_space::probe::VolumeProbe;
use nurt_space::service::{
    LogMaintenance, RegistryLink, ServiceProbe, SpaceModule, SpaceService, SpaceWorker,
};
use nurt_sys::registry::RegistryProvider;
use nurt_trash::store::{EntryCatalog, EntrySummary, HeldItem, ReclaimPaths};
use nurt_trash::volumes::{Registry, TrashDirectories, evaluate_eligibility, log_dir};
use nurt_trash::{ConfiguredLimits, Log, LogBuilder};

use crate::config::LoadedConfig;
use crate::error::EngineError;

/// File of the user limits of the log in the state directory.
const USER_LIMITS_FILE: &str = "user-config.toml";

/// The process waits for the start of the space module this many times the
/// setting `space.volume_probe_ms`: the probe of the volumes, then recovery.
const START_WAIT_FACTOR: u32 = 4;

/// Shortest wait for the start of the space module.
const MIN_START_WAIT: Duration = Duration::from_millis(250);

/// Time after an expiry review during which the start of a program does not
/// repeat it: the review reads every entry of every log volume, so its
/// cost grows with the entries of all accounts that share the volume. The
/// space service reviews in its own period, and an operation of the account, a
/// change of the retention settings or a reboot make the next start review.
const REVIEW_INTERVAL: Duration = Duration::from_secs(60);

/// Space module hosted by this process.
type ProcessModule = Mutex<SpaceModule<LateCatalog>>;

/// Locks the mutex and recovers from poisoning.
fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Transport to the space module that runs inside this process.
struct ProcessProbe {
    module: Arc<ProcessModule>,
    starting: Arc<AtomicBool>,
}

impl ServiceProbe for ProcessProbe {
    /// Reports whether the process is the current process.
    fn process_alive(&self, pid: u32) -> bool {
        pid == std::process::id()
    }

    /// Reports whether the module answers within the timeout.
    fn ping(&self, _timeout: Duration) -> bool {
        match self.module.try_lock() {
            Ok(module) => module.ping() == ServiceLiveness::Alive,
            Err(TryLockError::Poisoned(poisoned)) => {
                poisoned.into_inner().ping() == ServiceLiveness::Alive
            }
            Err(TryLockError::WouldBlock) => !self.starting.load(Ordering::SeqCst),
        }
    }

    fn wake(&self, _volume: &VolumeId, _state: VolumeState) {}
}

/// Link to the space module of this process. Admission asks for the liveness
/// before the log directory of a volume is recorded, so the link answers
/// from the module itself after it refreshes the heartbeats.
struct ProcessLink {
    inner: RegistryLink,
    module: Arc<ProcessModule>,
    starting: Arc<AtomicBool>,
}

impl ServiceLink for ProcessLink {
    /// Returns the eligibility of the volume.
    fn eligibility(&self, volume: &VolumeInfo) -> Eligibility {
        self.inner.eligibility(volume)
    }

    /// Returns the liveness of the module.
    fn liveness(&self) -> ServiceLiveness {
        match self.module.try_lock() {
            Ok(mut module) => {
                module.refresh();
                module.ping()
            }
            Err(TryLockError::Poisoned(poisoned)) => {
                let mut module = poisoned.into_inner();
                module.refresh();
                module.ping()
            }
            Err(TryLockError::WouldBlock) if self.starting.load(Ordering::SeqCst) => {
                ServiceLiveness::Down
            }
            Err(TryLockError::WouldBlock) => ServiceLiveness::Alive,
        }
    }

    /// Returns the volumes known to the module.
    fn volumes(&self) -> Vec<VolumeInfo> {
        self.inner.volumes()
    }

    /// Wakes the volume into the state.
    fn wake(&self, volume: &VolumeId, state: VolumeState) {
        self.inner.wake(volume, state);
    }
}

/// Reclaim worker bound once the admission control is built.
#[derive(Default)]
struct LateWorker {
    admission: OnceLock<Weak<SpaceAdmission>>,
}

impl LateWorker {
    /// Returns the admission service.
    fn admission(&self) -> Result<Arc<SpaceAdmission>> {
        self.admission
            .get()
            .and_then(Weak::upgrade)
            .ok_or_else(|| Error::new(ErrorCode::ServiceNotRunning, "the trash is closed"))
    }
}

impl SpaceWorker for LateWorker {
    /// Calibrates the volume using the scratch directory.
    fn calibrate(&self, volume: &VolumeInfo, scratch: &AbsPath) -> Result<()> {
        SpaceWorker::calibrate(&*self.admission()?, volume, scratch)
    }

    /// Returns the state of the volume.
    fn state(&self, volume: &VolumeInfo) -> VolumeState {
        self.admission().map_or(VolumeState::Normal, |admission| {
            SpaceWorker::state(&*admission, volume)
        })
    }

    /// Reclaims space on the volume within the budget.
    fn reclaim(&self, volume: &VolumeId, budget: Duration) -> Result<()> {
        SpaceWorker::reclaim(&*self.admission()?, volume, budget)
    }
}

/// Catalog of the entries of the log, bound once the log is built
/// because admission control and the log refer to each other.
#[derive(Default)]
struct LateCatalog {
    log: OnceLock<Weak<Log>>,
}

impl LateCatalog {
    /// Binds the catalog to `log`, keeping only a weak reference; a later call has no effect.
    fn bind(&self, log: &Arc<Log>) {
        self.log.get_or_init(|| Arc::downgrade(log));
    }

    /// Returns the bound log.
    ///
    /// # Errors
    ///
    /// Returns `ServiceNotRunning` when the log was never bound or has been dropped.
    fn log(&self) -> Result<Arc<Log>> {
        self.log
            .get()
            .and_then(Weak::upgrade)
            .ok_or_else(|| Error::new(ErrorCode::ServiceNotRunning, "the trash is closed"))
    }
}

impl LogMaintenance for LateCatalog {
    /// Recovers the log and returns the report, by delegating to the bound log.
    ///
    /// # Errors
    ///
    /// Returns an error when the log is closed or the recovery fails.
    fn recover(&self) -> Result<RecoveryReport> {
        LogStore::recover(&*self.log()?)
    }

    /// Sweeps the log and returns the report, by delegating to the bound log.
    ///
    /// # Errors
    ///
    /// Returns an error when the log is closed or the sweep fails.
    fn sweep(&self) -> Result<SweepReport> {
        LogStore::sweep(&*self.log()?)
    }
}

impl EntryCatalog for LateCatalog {
    /// Locks the entry `op` on `volume` and returns the lock, by delegating to the bound log.
    ///
    /// # Errors
    ///
    /// Returns an error when the log is closed or the entry cannot be locked.
    fn lock_entry(&self, volume: &VolumeId, op: OpId) -> Result<Box<dyn FileLock>> {
        self.log()?.lock_entry(volume, op)
    }

    /// Lists the summaries of the entries of `volume` by delegating to the bound log.
    ///
    /// # Errors
    ///
    /// Returns an error when the log is closed or cannot list the entries.
    fn entries(&self, volume: &VolumeId) -> Result<Vec<EntrySummary>> {
        self.log()?.entries(volume)
    }

    /// Lists the items held by the entry `op` on `volume` by delegating to the bound log.
    ///
    /// # Errors
    ///
    /// Returns an error when the log is closed or cannot read the entry.
    fn held_items(&self, volume: &VolumeId, op: OpId) -> Result<Vec<HeldItem>> {
        self.log()?.held_items(volume, op)
    }

    /// Begins the reclaim of the entry `op` on `volume` for `reason` and returns its paths, by delegating to the bound log.
    ///
    /// # Errors
    ///
    /// Returns an error when the log is closed or cannot begin the reclaim.
    fn begin_reclaim(
        &self,
        volume: &VolumeId,
        op: OpId,
        reason: ExpiryReason,
    ) -> Result<ReclaimPaths> {
        self.log()?.begin_reclaim(volume, op, reason)
    }

    /// Completes the reclaim of the entry `op` on `volume` and returns the expired entry, by delegating to the bound log.
    ///
    /// # Errors
    ///
    /// Returns an error when the log is closed or cannot complete the reclaim.
    fn complete_reclaim(&self, volume: &VolumeId, op: OpId) -> Result<ExpiredEntry> {
        self.log()?.complete_reclaim(volume, op)
    }

    /// Marks the items `items` of the entry `op` on `volume` as released by delegating to the bound log.
    ///
    /// # Errors
    ///
    /// Returns an error when the log is closed or cannot mark the items.
    fn mark_released(&self, volume: &VolumeId, op: OpId, items: &[u32]) -> Result<()> {
        self.log()?.mark_released(volume, op, items)
    }

    /// Finishes the release of the entry `op` on `volume` by delegating to the bound log.
    ///
    /// # Errors
    ///
    /// Returns an error when the log is closed or cannot finish the release.
    fn finish_release(&self, volume: &VolumeId, op: OpId) -> Result<()> {
        self.log()?.finish_release(volume, op)
    }
}

/// Builds the log over the state directory `state_root`.
///
/// `problem` of the result is the error of the start of the space module,
/// when the start failed: the log is then open, and changes run without
/// preservation until a later start succeeds. `volumes` is the probe of the
/// recorded volumes: it names the volumes skipped in this session.
///
/// # Errors
///
/// Returns the error of the log when the state directory is not usable or
/// a configuration value of the retention limits is invalid.
pub(crate) fn open_log(
    layers: &[ConfigLayer],
    loaded: &LoadedConfig,
    project_trusted: bool,
    clock: Arc<dyn Clock>,
    state_root: &Path,
    registry: Option<Arc<RegistryProvider>>,
    account: Option<&crate::elevation::AccountLog>,
) -> std::result::Result<OpenedLog, EngineError> {
    build(
        layers,
        loaded,
        project_trusted,
        clock,
        state_root,
        registry,
        account,
    )
    .map(|(log, problem, volumes)| OpenedLog {
        log: log as Arc<dyn LogStore>,
        problem,
        volumes,
    })
    .map_err(|error| EngineError::log(&error))
}

/// The log of the process with what its start found.
pub(crate) struct OpenedLog {
    /// The log.
    pub(crate) log: Arc<dyn LogStore>,
    /// Error of the start of the space module, when it failed.
    pub(crate) problem: Option<Error>,
    /// Probe of the recorded volumes.
    pub(crate) volumes: Arc<VolumeProbe>,
}

/// The file system of the log: the system file system, or, for a process
/// that writes the log of an account with the rights of the administrator,
/// one that creates everything below the log with that account.
fn log_fs(account: Option<&crate::elevation::AccountLog>, _state_root: &Path) -> Arc<dyn FsWrite> {
    #[cfg(unix)]
    if let Some(account) = account
        && let Ok(state_dir) = AbsPath::new(account.state_dir.clone())
    {
        return Arc::new(nurt_fs::account::AccountFs::new(
            nurt_fs::system_fs(),
            nurt_fs::account::AccountIdentity {
                uid: account.uid,
                gid: account.gid,
                state_dir,
            },
        ));
    }
    let _ = account;
    nurt_fs::system_fs()
}

/// Refuses a state directory that belongs to another user than the one the
/// log writes as. A process of the administrator started with the state
/// directory of an account (for example `sudo env XDG_STATE_HOME=...`) would
/// otherwise write the sequence, the index and the entries of that account
/// as the administrator, and the account could no longer read its own
/// log. Such a process keeps the log of the account only through the
/// elevation of the account (`privilege: elevated`).
fn check_state_owner(fs: &dyn Fs, state_dir: &AbsPath) -> Result<()> {
    let Some(owner) = fs.log_owner() else {
        return Ok(());
    };
    let Ok(meta) = fs.metadata(state_dir, Follow::NoFollow) else {
        return Ok(());
    };
    match meta.uid {
        Some(uid) if uid != owner => Err(Error::new(
            ErrorCode::Permission,
            format!(
                "the state directory {state_dir} belongs to user {uid}, and this process \
                 writes as user {owner}; run the program as the owner of the state \
                 directory or give the process its own state directory"
            ),
        )),
        _ => Ok(()),
    }
}

/// Adds the registry provider to the log builder when a registry is available and returns the builder unchanged otherwise.
fn with_providers(builder: LogBuilder, registry: Option<Arc<RegistryProvider>>) -> LogBuilder {
    match registry {
        Some(registry) => builder.provider(registry),
        None => builder,
    }
}

/// The parts of the admission of the space that the log is built with: the late catalog and worker, the volume probe and the admission handle.
struct SpaceParts {
    catalog: Arc<LateCatalog>,
    worker: Arc<LateWorker>,
    volumes: Arc<VolumeProbe>,
    admission_handle: Arc<SpaceAdmission>,
    module: Arc<ProcessModule>,
    starting: Arc<AtomicBool>,
}

/// Builds the space module, its link to the registry and the admission of the space for the log.
fn space_admission(
    fs: &Arc<dyn FsWrite>,
    clock: &Arc<dyn Clock>,
    settings: &nurt_contracts::config::Config,
    trash: &NurtTrashConfig,
    state_dir: &AbsPath,
) -> SpaceParts {
    let reader: Arc<dyn Fs> = fs.clone();
    let catalog = Arc::new(LateCatalog::default());
    let worker = Arc::new(LateWorker::default());
    let module: Arc<ProcessModule> = Arc::new(Mutex::new(SpaceModule::new(
        fs.clone(),
        clock.clone(),
        catalog.clone(),
        worker.clone(),
        Registry::for_trash(state_dir.clone(), trash),
        settings.space.clone(),
    )));
    let starting = Arc::new(AtomicBool::new(false));
    let volumes = locked(&module).volume_probe();
    let link = Arc::new(ProcessLink {
        inner: RegistryLink::new(
            reader.clone(),
            clock.clone(),
            trash.clone(),
            settings.space.clone(),
            Registry::for_trash(state_dir.clone(), trash),
            Arc::new(ProcessProbe {
                module: module.clone(),
                starting: starting.clone(),
            }),
        )
        .with_volume_probe(volumes.clone()),
        module: module.clone(),
        starting: starting.clone(),
    });
    let admission_handle = Arc::new(SpaceAdmission::new(
        fs.clone(),
        clock.clone(),
        Arc::new(NoFailpoints),
        link,
        catalog.clone(),
        settings.space.clone(),
    ));
    SpaceParts {
        catalog,
        worker,
        volumes,
        admission_handle,
        module,
        starting,
    }
}

/// Builds the log of the engine from the configuration layers, together
/// with the volume probe of the space module.
///
/// # Errors
///
/// Returns an error when the state directory is not an absolute path or
/// belongs to another owner, and when the configured limits are invalid.
fn build(
    layers: &[ConfigLayer],
    loaded: &LoadedConfig,
    project_trusted: bool,
    clock: Arc<dyn Clock>,
    state_root: &Path,
    registry: Option<Arc<RegistryProvider>>,
    account: Option<&crate::elevation::AccountLog>,
) -> Result<(Arc<Log>, Option<Error>, Arc<VolumeProbe>)> {
    let state_dir = AbsPath::new(state_root.to_path_buf()).map_err(Error::from)?;
    let fs: Arc<dyn FsWrite> = log_fs(account, state_root);
    check_state_owner(fs.as_ref(), &state_dir)?;
    let reader: Arc<dyn Fs> = fs.clone();
    let settings = loaded.config();
    let trash = trash_settings(reader.as_ref(), &settings.nurt_trash, &state_dir);
    let admission = space_admission(&fs, &clock, settings, &trash, &state_dir);
    let SpaceParts {
        catalog,
        worker,
        volumes,
        admission_handle,
        module,
        starting,
    } = admission;
    let limits = ConfiguredLimits::new(layers, project_trusted, reader, &state_dir)?;
    let trash_registry = Registry::for_trash(state_dir.clone(), &trash);
    let logs = TrashDirectories::new(fs.clone(), trash, trash_registry, vec![state_dir.clone()])
        .with_availability(volumes.clone());
    let user_limits = state_dir.join_name(USER_LIMITS_FILE).map_err(Error::from)?;
    // The command log (`nurt.log`) lies in the system directory of the account
    // or next to the trash; a failure to select it keeps the state directory.
    let command_log_dir = select_command_log_dir(&fs, settings, &state_dir);
    let builder = LogBuilder::new(
        fs,
        admission_handle.clone(),
        clock,
        Arc::new(logs),
        Arc::new(limits),
        state_dir,
    )
    .log_dir(command_log_dir)
    .user_config(user_limits)
    .review_interval(REVIEW_INTERVAL)
    .review_in_background(true)
    .space_reporter(admission_handle.clone());
    let log = Arc::new(with_providers(builder, registry).build()?);
    catalog.bind(&log);
    worker.admission.set(Arc::downgrade(&admission_handle)).ok();
    let problem = start_module(settings, &module, &starting);
    Ok((log, problem, volumes))
}

/// The trash settings of the log: the configured ones, and, when the state
/// directory lies on a volume in memory that the configuration does not name,
/// that volume enabled for the trash (see the module documentation). An
/// explicit `nurt-trash.volume."<mount point>".enabled` and a disabled trash
/// keep their meaning; a volume that does not answer changes nothing.
fn trash_settings(
    fs: &dyn Fs,
    configured: &NurtTrashConfig,
    state_dir: &AbsPath,
) -> NurtTrashConfig {
    let mut settings = configured.clone();
    let Ok(volume) = fs.volume(state_dir) else {
        return settings;
    };
    // A volume that the configuration names, or a disabled trash, never gives
    // `MemoryVolume`: the setting decides before the class of the volume.
    if evaluate_eligibility(&volume, &settings)
        == Eligibility::Inactive(InactiveReason::MemoryVolume)
    {
        let mut enabled = VolumeOverride::default();
        enabled.enabled = Some(true);
        settings
            .volume
            .insert(volume.mount.to_language_string(), enabled);
    }
    settings
}

/// The directory of the command log (`nurt.log`): the system directory of the account or the place next to the trash; a failure to select it keeps the state directory.
fn select_command_log_dir(
    fs: &Arc<dyn FsWrite>,
    settings: &nurt_contracts::config::Config,
    state_dir: &AbsPath,
) -> AbsPath {
    log_dir(
        fs.as_ref(),
        &settings.nurt_trash,
        &Registry::for_trash(state_dir.clone(), &settings.nurt_trash),
        state_dir,
    )
    .unwrap_or_else(|_| state_dir.clone())
}

/// Starts the space module on a helper thread, bounded by a multiple of the probe time of the volumes; returns the error of a failed or too slow start.
///
/// A failed start leaves the module stopped, as the log documents for a
/// failed recovery: admission then finds the service down and every change
/// runs without preservation, reported as irreversible, while the entries
/// that could not be recovered are retried at the next start. The failure
/// must not end the process, so a program that only reads still runs. The
/// error is handed to the caller, which tells the person at the terminal.
///
/// The start is bounded: an unreachable volume must not hold the process.
fn start_module(
    settings: &nurt_contracts::config::Config,
    module: &Arc<ProcessModule>,
    starting: &Arc<AtomicBool>,
) -> Option<Error> {
    let wait = Duration::from_millis(u64::from(settings.space.volume_probe_ms))
        .saturating_mul(START_WAIT_FACTOR)
        .max(MIN_START_WAIT);
    let started = module.clone();
    start_within(starting, wait, move || locked(&started).start().err())
}

/// Runs `start` on a helper thread and waits for it no longer than `wait`.
///
/// While the helper thread runs, `starting` is set, so the link answers that
/// the service is down. A start that outlives the wait is reported as an error
/// with the code `E_TIMEOUT`; the helper thread then finishes by itself and
/// the module serves later calls of the process.
fn start_within(
    starting: &Arc<AtomicBool>,
    wait: Duration,
    start: impl FnOnce() -> Option<Error> + Send + 'static,
) -> Option<Error> {
    let (sender, receiver) = mpsc::channel();
    let flag = starting.clone();
    flag.store(true, Ordering::SeqCst);
    let spawned = thread::Builder::new()
        .name("nurt-trash-start".to_owned())
        .spawn(move || {
            let result = start();
            flag.store(false, Ordering::SeqCst);
            sender.send(result).ok();
        });
    if let Err(error) = spawned {
        starting.store(false, Ordering::SeqCst);
        return Some(Error::new(
            ErrorCode::Io,
            format!("the trash cannot start its thread: {error}"),
        ));
    }
    receiver.recv_timeout(wait).unwrap_or_else(|_| {
        Some(
            Error::new(
                ErrorCode::Timeout,
                format!(
                    "the log did not start within {} ms; a volume recorded in volumes.json \
                     may be unreachable. Changes run without preservation until it starts.",
                    wait.as_millis()
                ),
            )
            .with_problem("trash_start_timeout"),
        )
    })
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, mpsc};
    use std::time::{Duration, Instant};

    use nurt_contracts::error::{Error, ErrorCode};

    use super::start_within;

    /// Covers the case: start that finishes in time returns its result.
    #[test]
    fn start_that_finishes_in_time_returns_its_result() {
        let starting = Arc::new(AtomicBool::new(false));
        let problem = start_within(&starting, Duration::from_secs(5), || {
            Some(Error::new(ErrorCode::Io, "recovery failed"))
        });
        assert_eq!(problem.unwrap().code(), ErrorCode::Io);
        assert!(start_within(&starting, Duration::from_secs(5), || None).is_none());
    }

    /// Covers the case: start that hangs ends in the limit and keeps the service down.
    #[test]
    fn start_that_hangs_ends_in_the_limit_and_keeps_the_service_down() {
        let starting = Arc::new(AtomicBool::new(false));
        let (release, gate) = mpsc::channel::<()>();
        let problem = start_within(&starting, Duration::from_millis(100), move || {
            gate.recv_timeout(Duration::from_secs(30)).ok();
            None
        });
        let problem = problem.unwrap();
        assert_eq!(problem.code(), ErrorCode::Timeout);
        assert!(problem.message.contains("unreachable"));
        assert!(starting.load(Ordering::SeqCst));
        release.send(()).unwrap();
        let finished = Instant::now();
        while starting.load(Ordering::SeqCst) {
            assert!(finished.elapsed() < Duration::from_secs(30));
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
