// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-space::heartbeat
// Responsibility:   Heartbeat of the space service (`service.hb`) and liveness of the service as seen by callers.
// Dependencies:     nurt_contracts, nurt_fs, nurt_trash, serde
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Heartbeat of the space service (`service.hb`) and liveness of the service
//! as seen by callers.
//!
//! The service writes a heartbeat into the log directory of every
//! recorded volume. A caller treats the service as alive only when one
//! heartbeat is intact (checksum), comes from the current boot, reports a
//! running service, is not older than `space.heartbeat_max_age_ms` by the
//! suspend-inclusive monotonic clock, names a live process, and the service
//! answers a ping within [`PING_TIMEOUT`]. Otherwise the log keeps no new
//! data.
//!
//! The file is one line of JSON followed by one line with the CRC-32 of the
//! JSON line in eight lower-case hexadecimal digits. It is replaced by
//! renaming a temporary file. It is not flushed: after a crash a heartbeat is
//! stale or torn, and both are reported as a stopped service.

use std::io::{Read, Write};
use std::time::Duration;

use nurt_contracts::config::SpaceConfig;
use nurt_contracts::env::{Clock, ClockStamp};
use nurt_contracts::fs::{
    AbsPath, Fs, FsError, FsErrorKind, FsResult, FsWrite, RenameMode, VolumeId,
};
use nurt_contracts::log::{ServiceLiveness, VolumeState};
use nurt_trash::layout::HEARTBEAT_FILE;
use serde::{Deserialize, Serialize};

use crate::reclaim::maintenance_scope;

/// Version of the heartbeat format.
const FORMAT_VERSION: u32 = 1;

/// Longest wait for the answer of the service to a ping.
pub const PING_TIMEOUT: Duration = Duration::from_millis(50);

/// Largest heartbeat file that is read; a larger file is not a heartbeat.
const MAX_HEARTBEAT_BYTES: u64 = 4096;

/// Whether the service that wrote a heartbeat was running.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum RunState {
    /// The service runs and keeps writing heartbeats.
    Running,
    /// The service stopped; the heartbeat is its last one.
    Stopped,
}

/// Content of a heartbeat file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Heartbeat {
    /// Format version.
    pub(crate) version: u32,
    /// Process id of the service.
    pub(crate) pid: u32,
    /// Number of the heartbeat round, from 1 at service start.
    pub(crate) seq: u64,
    /// Boot identifier of the computer.
    pub(crate) boot: String,
    /// Suspend-inclusive monotonic time since boot, nanoseconds.
    pub(crate) monotonic_ns: u64,
    /// State of the service.
    pub(crate) state: RunState,
}

impl Heartbeat {
    /// Heartbeat of process `pid` for round `seq` at the instant `stamp`.
    pub(crate) fn new(pid: u32, seq: u64, stamp: &ClockStamp, state: RunState) -> Self {
        Self {
            version: FORMAT_VERSION,
            pid,
            seq,
            boot: stamp.boot.0.clone(),
            monotonic_ns: nanos(stamp.since_boot_with_suspend),
            state,
        }
    }

    /// File content: the JSON line and the checksum line.
    pub(crate) fn encode(&self) -> FsResult<Vec<u8>> {
        let json = serde_json::to_string(self)
            .map_err(|_| FsError::new(FsErrorKind::Io, "encode", None))?;
        let crc = crc32fast::hash(json.as_bytes());
        Ok(format!("{json}\n{crc:08x}\n").into_bytes())
    }

    /// Heartbeat read from file content; `None` for content that is torn,
    /// fails the checksum or has another format version.
    pub(crate) fn decode(bytes: &[u8]) -> Option<Self> {
        let text = std::str::from_utf8(bytes).ok()?;
        let (json, crc) = text.strip_suffix('\n')?.split_once('\n')?;
        let crc = u32::from_str_radix(crc, 16).ok()?;
        if crc32fast::hash(json.as_bytes()) != crc {
            return None;
        }
        let heartbeat: Self = serde_json::from_str(json).ok()?;
        (heartbeat.version == FORMAT_VERSION).then_some(heartbeat)
    }

    /// Whether the heartbeat proves a running service at the instant `stamp`.
    fn is_fresh(&self, stamp: &ClockStamp, max_age: Duration) -> bool {
        let now = nanos(stamp.since_boot_with_suspend);
        self.state == RunState::Running
            && self.boot == stamp.boot.0
            && self.monotonic_ns <= now
            && now - self.monotonic_ns <= nanos(max_age)
    }
}

/// Converts the duration into nanoseconds.
fn nanos(duration: Duration) -> u64 {
    u64::try_from(duration.as_nanos()).unwrap_or(u64::MAX)
}

/// Replaces the heartbeat in the log directory `dir`.
pub(crate) fn write(fs: &dyn FsWrite, dir: &AbsPath, heartbeat: &Heartbeat) -> FsResult<()> {
    let scope = maintenance_scope();
    let bytes = heartbeat.encode()?;
    let target = dir.join_name(HEARTBEAT_FILE)?;
    let mut handle = fs.create_temp_in(&scope, dir, HEARTBEAT_FILE)?;
    let temp = handle.path().clone();
    let written = handle.write_all(&bytes).map_err(|error| {
        let mut failure = FsError::new(FsErrorKind::Io, "write", Some(temp.as_path()));
        failure.os_code = error.raw_os_error();
        failure
    });
    drop(handle);
    let result = written.and_then(|()| fs.rename(&scope, &temp, &target, RenameMode::Replace));
    if result.is_err() {
        // The temporary file carries no state; the write error explains the
        // outcome, so a failed removal is not reported.
        fs.remove_file(&scope, &temp).ok();
    }
    result
}

/// Heartbeat in the log directory `dir`; `None` when it is missing,
/// unreadable or invalid.
pub(crate) fn read(fs: &dyn Fs, dir: &AbsPath) -> Option<Heartbeat> {
    let path = dir.join_name(HEARTBEAT_FILE).ok()?;
    let handle = fs.open_read(&path).ok()?;
    let mut bytes = Vec::new();
    handle
        .take(MAX_HEARTBEAT_BYTES + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() as u64 > MAX_HEARTBEAT_BYTES {
        return None;
    }
    Heartbeat::decode(&bytes)
}

/// Transport between callers and the service process, provided by the
/// service host.
///
/// Production implementations check processes with
/// `nurt_fs::clock::process_alive` and reach the service through its local
/// socket or named pipe.
pub trait ServiceProbe: Send + Sync {
    /// Whether a process with this id exists.
    fn process_alive(&self, pid: u32) -> bool;

    /// Sends a ping to the service and waits no longer than `timeout`; true
    /// when the service answered that it is alive.
    fn ping(&self, timeout: Duration) -> bool;

    /// Asks the service to reclaim on a volume now, because an operation left
    /// it in `state`. Delivery is best effort.
    fn wake(&self, volume: &VolumeId, state: VolumeState);
}

/// Liveness of the space service as seen by a caller.
///
/// The service is alive when a heartbeat in one of `trash_dirs` is intact,
/// comes from the current boot, reports a running service and is not older
/// than `space.heartbeat_max_age_ms`, its process exists and the service
/// answers a ping within [`PING_TIMEOUT`]. Without log directories the
/// service counts as down.
pub fn liveness(
    fs: &dyn Fs,
    clock: &dyn Clock,
    trash_dirs: &[AbsPath],
    config: &SpaceConfig,
    probe: &dyn ServiceProbe,
) -> ServiceLiveness {
    let stamp = clock.stamp();
    let max_age = Duration::from_millis(u64::from(config.heartbeat_max_age_ms));
    let fresh = trash_dirs
        .iter()
        .filter_map(|dir| read(fs, dir))
        .find(|heartbeat| heartbeat.is_fresh(&stamp, max_age));
    match fresh {
        Some(heartbeat) if probe.process_alive(heartbeat.pid) && probe.ping(PING_TIMEOUT) => {
            ServiceLiveness::Alive
        }
        _ => ServiceLiveness::Down,
    }
}

#[cfg(test)]
pub(crate) mod testing {
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    use nurt_contracts::fs::VolumeId;
    use nurt_contracts::log::VolumeState;

    use super::ServiceProbe;

    /// Probe with switchable answers that records wake requests.
    pub(crate) struct TestProbe {
        pub(crate) process: AtomicBool,
        pub(crate) answers: AtomicBool,
        pub(crate) wakes: Mutex<Vec<(VolumeId, VolumeState)>>,
    }

    impl TestProbe {
        /// Probe of a live, answering service.
        pub(crate) fn alive() -> Self {
            Self {
                process: AtomicBool::new(true),
                answers: AtomicBool::new(true),
                wakes: Mutex::new(Vec::new()),
            }
        }
    }

    impl ServiceProbe for TestProbe {
        /// Reports whether the process is alive, as set by the tests.
        fn process_alive(&self, _pid: u32) -> bool {
            self.process.load(Ordering::SeqCst)
        }

        /// Answers a ping, as set by the tests.
        fn ping(&self, timeout: Duration) -> bool {
            assert_eq!(timeout, super::PING_TIMEOUT);
            self.answers.load(Ordering::SeqCst)
        }

        /// Records that the volume was woken with the state.
        fn wake(&self, volume: &VolumeId, state: VolumeState) {
            self.wakes.lock().unwrap().push((volume.clone(), state));
        }
    }
}

#[cfg(test)]
#[path = "tests/heartbeat.rs"]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
