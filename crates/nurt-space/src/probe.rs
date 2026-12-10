// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-space::probe
// Responsibility:   Time-limited probing of the volumes recorded in the registry.
// Dependencies:     nurt_contracts, nurt_trash
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Time-limited probing of the volumes recorded in the registry.
//!
//! A recorded volume can be unreachable: an unmounted share, a stalled NFS or
//! SMB server. Asking such a volume for its identity can block for minutes, so
//! the question never runs on the calling thread. [`VolumeProbe`] asks every
//! recorded volume on its own helper thread and waits for the answers no longer
//! than the setting `space.volume_probe_ms` in total. A volume that did not
//! answer in time, or answered with an error, is skipped: it is reported as a
//! [`SkippedVolume`] and the other volumes work as usual.
//!
//! A helper thread whose question never returns is abandoned; it holds no lock
//! and ends by itself when the question returns. A volume that timed out is not
//! asked again for [`RETRY_AFTER`], so no more than one abandoned thread per
//! such volume appears in that period. The registry is never changed: the
//! volume is asked again at the next start and after the period.

use std::collections::HashMap;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use nurt_contracts::config::SpaceConfig;
use nurt_contracts::error::{Error, ErrorCode};
use nurt_contracts::fs::{AbsPath, Fs, FsError, FsErrorKind, FsResult, VolumeInfo};
use nurt_trash::volumes::{VolumeAvailability, VolumeRecord};

/// Shortest time limit of a probe, whatever the setting `space.volume_probe_ms`
/// says.
pub const MIN_PROBE_LIMIT: Duration = Duration::from_millis(10);

/// Time after which a volume that did not answer is asked again.
pub const RETRY_AFTER: Duration = Duration::from_mins(1);

/// Question about the volume mounted at a path.
type Lookup = Arc<dyn Fn(&AbsPath) -> FsResult<VolumeInfo> + Send + Sync>;

/// Why a volume was skipped.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum SkipReason {
    /// The volume did not answer within the limit.
    NoAnswer {
        /// Limit the volume exceeded.
        limit: Duration,
    },
    /// The volume answered with an error.
    Failed {
        /// Message of the error.
        message: String,
    },
}

/// Recorded volume that is left out for the current session.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct SkippedVolume {
    /// Mount point recorded in the registry.
    pub mount: AbsPath,
    /// Why the volume was skipped.
    pub reason: SkipReason,
}

impl SkippedVolume {
    /// Volume mounted at `mount` that is left out for the reason `reason`.
    #[must_use]
    pub fn new(mount: AbsPath, reason: SkipReason) -> Self {
        Self { mount, reason }
    }

    /// Error of an operation whose target lies on the skipped volume. The code
    /// is `E_TIMEOUT` when the volume did not answer and `E_IO` otherwise; the
    /// message names the volume and says what to do.
    #[must_use]
    pub fn error(&self) -> Error {
        let (code, cause) = match &self.reason {
            SkipReason::NoAnswer { limit } => (
                ErrorCode::Timeout,
                format!("it did not answer within {} ms", limit.as_millis()),
            ),
            SkipReason::Failed { message } => (ErrorCode::Io, message.clone()),
        };
        Error::new(
            code,
            format!(
                "volume {} is unavailable: {cause}. Mount it or check the network share; \
                 it is asked again at the next start.",
                self.mount
            ),
        )
        .with_problem("volume_unavailable")
        .with_detail("mount", serde_json::Value::String(self.mount.to_string()))
    }
}

/// One concise note about the skipped volumes, or `None` when none was
/// skipped.
#[must_use]
pub fn note(skipped: &[SkippedVolume]) -> Option<String> {
    let first = skipped.first()?;
    let more = skipped.len() - 1;
    let named = if more == 0 {
        format!("volume {}", first.mount)
    } else {
        format!("volume {} and {more} more", first.mount)
    };
    Some(format!(
        "{named} did not answer or failed; it is skipped for this session and changes on it \
         run without preservation."
    ))
}

/// Result of probing the recorded volumes.
#[derive(Debug, Clone, Default)]
pub struct VolumeScan {
    /// Volumes that are mounted where recorded, with their log
    /// directories.
    pub mounted: Vec<(VolumeInfo, AbsPath)>,
    /// Volumes left out for the current session.
    pub skipped: Vec<SkippedVolume>,
}

#[derive(Default)]
struct ProbeState {
    /// Volumes that timed out, with the monotonic time of the timeout.
    silent: HashMap<AbsPath, Duration>,
    /// Volumes skipped by the latest scan.
    skipped: Vec<SkippedVolume>,
    /// Mount points of the volumes that answered in the latest scan.
    mounted: Vec<AbsPath>,
}

enum Slot {
    Cooling,
    Waiting,
    Done(FsResult<VolumeInfo>),
}

/// Probe of the recorded volumes with a hard time limit. One instance can be
/// shared, so a volume that did not answer is asked about once per period.
pub struct VolumeProbe {
    lookup: Lookup,
    limit: Duration,
    retry: Duration,
    state: Mutex<ProbeState>,
}

/// Locks the mutex and recovers it after a poisoned lock.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl VolumeProbe {
    /// Probe that asks the file system `fs`, with the limit of the setting
    /// `space.volume_probe_ms`.
    #[must_use]
    pub fn new(fs: Arc<dyn Fs>, config: &SpaceConfig) -> Self {
        Self::with_lookup(Arc::new(move |mount| fs.volume(mount)), config)
    }

    /// Probe that asks `lookup` for the volume mounted at a path.
    #[must_use]
    pub fn with_lookup(lookup: Lookup, config: &SpaceConfig) -> Self {
        Self {
            lookup,
            limit: Duration::from_millis(u64::from(config.volume_probe_ms)).max(MIN_PROBE_LIMIT),
            retry: RETRY_AFTER,
            state: Mutex::new(ProbeState::default()),
        }
    }

    /// Replaces the time after which a volume that timed out is asked again.
    #[must_use]
    pub fn with_retry_after(mut self, retry: Duration) -> Self {
        self.retry = retry;
        self
    }

    /// Probe that starts with the volumes already known to be unavailable,
    /// until the next scan replaces them.
    #[must_use]
    pub fn with_skipped(self, skipped: Vec<SkippedVolume>) -> Self {
        lock(&self.state).skipped = skipped;
        self
    }

    /// Time limit of one scan.
    #[must_use]
    pub fn limit(&self) -> Duration {
        self.limit
    }

    /// Asks the recorded volumes at the monotonic time `now` and waits no
    /// longer than the limit for all of them together.
    ///
    /// A volume is mounted when it answers and still sits where recorded; a
    /// volume that answers elsewhere is left out without a note, as it was
    /// unmounted.
    #[must_use]
    pub fn scan(&self, records: Vec<VolumeRecord>, now: Duration) -> VolumeScan {
        let previous = lock(&self.state).silent.clone();
        let (sender, receiver) = mpsc::channel();
        let mut slots = Vec::with_capacity(records.len());
        let mut pending = 0_usize;
        for (index, record) in records.iter().enumerate() {
            let cooling = previous
                .get(&record.mount)
                .is_some_and(|at| now.saturating_sub(*at) < self.retry);
            if cooling {
                slots.push(Slot::Cooling);
                continue;
            }
            let lookup = Arc::clone(&self.lookup);
            let sender = sender.clone();
            let mount = record.mount.clone();
            let spawned = thread::Builder::new()
                .name("nurt-volume-probe".to_owned())
                .spawn(move || {
                    sender.send((index, lookup(&mount))).ok();
                });
            match spawned {
                Ok(_) => {
                    pending += 1;
                    slots.push(Slot::Waiting);
                }
                Err(_) => slots.push(Slot::Done(Err(FsError::new(
                    FsErrorKind::Io,
                    "probe thread start",
                    Some(record.mount.as_path()),
                )))),
            }
        }
        drop(sender);
        let deadline = Instant::now().checked_add(self.limit);
        while pending > 0 {
            let remaining = deadline.map_or(self.limit, |end| {
                end.saturating_duration_since(Instant::now())
            });
            match receiver.recv_timeout(remaining) {
                Ok((index, result)) => {
                    if let Some(slot) = slots.get_mut(index) {
                        *slot = Slot::Done(result);
                    }
                    pending -= 1;
                }
                Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => break,
            }
        }
        self.settle(records, slots, &previous, now)
    }

    /// Turns the answers of the volume probes into a scan: volumes that did not answer are skipped and remembered as silent, answered volumes whose mount and subvolume still match are mounted, and failed probes are skipped with their message.
    fn settle(
        &self,
        records: Vec<VolumeRecord>,
        slots: Vec<Slot>,
        previous: &HashMap<AbsPath, Duration>,
        now: Duration,
    ) -> VolumeScan {
        let mut scan = VolumeScan::default();
        let mut silent = HashMap::new();
        for (record, slot) in records.into_iter().zip(slots) {
            match slot {
                Slot::Cooling => {
                    let at = previous.get(&record.mount).copied().unwrap_or(now);
                    silent.insert(record.mount.clone(), at);
                    scan.skipped.push(self.no_answer(record.mount));
                }
                Slot::Waiting => {
                    silent.insert(record.mount.clone(), now);
                    scan.skipped.push(self.no_answer(record.mount));
                }
                Slot::Done(Ok(volume)) => {
                    if volume.mount == record.mount && volume.id.subvolume == record.id.subvolume {
                        scan.mounted.push((volume, record.log));
                    }
                }
                Slot::Done(Err(error)) => scan.skipped.push(SkippedVolume {
                    mount: record.mount,
                    reason: SkipReason::Failed {
                        message: error.to_string(),
                    },
                }),
            }
        }
        let mut state = lock(&self.state);
        state.silent = silent;
        state.skipped.clone_from(&scan.skipped);
        state.mounted = scan
            .mounted
            .iter()
            .map(|(volume, _)| volume.mount.clone())
            .collect();
        scan
    }

    /// Creates the record of a volume that gave no answer.
    fn no_answer(&self, mount: AbsPath) -> SkippedVolume {
        SkippedVolume {
            mount,
            reason: SkipReason::NoAnswer { limit: self.limit },
        }
    }

    /// Volumes skipped by the latest scan.
    #[must_use]
    pub fn skipped(&self) -> Vec<SkippedVolume> {
        lock(&self.state).skipped.clone()
    }

    /// Concise note about the volumes skipped by the latest scan, or `None`.
    #[must_use]
    pub fn note(&self) -> Option<String> {
        note(&lock(&self.state).skipped)
    }

    /// Error for an operation whose target is `path`, when the path lies on a
    /// volume skipped by the latest scan. A path that lies on a volume mounted
    /// below the skipped one, which answered, is not refused: an operation on
    /// an available volume is never refused because of another volume.
    ///
    /// # Errors
    ///
    /// Fails with `E_TIMEOUT` or `E_IO` and the problem `volume_unavailable`.
    pub fn check_target(&self, path: &AbsPath) -> Result<(), Error> {
        let state = lock(&self.state);
        let depth = |mount: &AbsPath| mount.to_string().len();
        let holder = state
            .skipped
            .iter()
            .filter(|skipped| path.starts_with(&skipped.mount))
            .max_by_key(|skipped| depth(&skipped.mount));
        let Some(holder) = holder else {
            return Ok(());
        };
        let nested = state
            .mounted
            .iter()
            .any(|mount| path.starts_with(mount) && depth(mount) > depth(&holder.mount));
        if nested { Ok(()) } else { Err(holder.error()) }
    }
}

impl VolumeAvailability for VolumeProbe {
    /// Reports whether the path is unavailable.
    fn unavailable(&self, path: &AbsPath) -> bool {
        self.check_target(path).is_err()
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use nurt_contracts::fs::AbsPath;

    use super::{SkipReason, SkippedVolume, note};

    /// Creates a skipped volume for the mount point for the tests.
    fn skipped(mount: &str) -> SkippedVolume {
        SkippedVolume {
            mount: AbsPath::for_test(mount),
            reason: SkipReason::NoAnswer {
                limit: Duration::from_millis(1500),
            },
        }
    }

    /// Covers the case: note is absent without skipped volumes.
    #[test]
    fn note_is_absent_without_skipped_volumes() {
        assert!(note(&[]).is_none());
    }

    /// Covers the case: note names the first volume and counts the rest.
    #[test]
    fn note_names_the_first_volume_and_counts_the_rest() {
        let one = note(&[skipped("/mnt/a")]).unwrap();
        assert!(one.contains("/mnt/a"));
        assert!(!one.contains("more"));
        let many = note(&[skipped("/mnt/a"), skipped("/mnt/b"), skipped("/mnt/c")]).unwrap();
        assert!(many.contains("and 2 more"));
    }

    /// Covers the case: error of a silent volume is a timeout that tells what to do.
    #[test]
    fn error_of_a_silent_volume_is_a_timeout_that_tells_what_to_do() {
        let error = skipped("/mnt/a").error();
        assert_eq!(error.code(), nurt_contracts::error::ErrorCode::Timeout);
        assert!(error.message.contains("1500 ms"));
        assert!(error.message.contains("Mount it"));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
