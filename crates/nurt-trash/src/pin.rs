// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-trash::pin
// Responsibility:   Pinned entries (`trash.pin`).
// Dependencies:     nurt_contracts, serde
// Author:           Danaco Official
// Version:          0.1.12, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Pinned entries (`trash.pin`).
//!
//! A pin protects an entry from expiry by steps, age and size until a given
//! wall time; it never protects it from reclaim when the user needs space.
//! Pins are kept outside the manifest, in the pin file of the trash
//! directory of every volume that holds a part of the entry, so that pinning
//! changes neither the manifest hash nor the hash chain. Pinning creates no
//! entry and consumes no operation number and no step.
//!
//! The pin file is JSON: `{"v": 1, "crc32": C, "pins": [{"op": N, "until":
//! T}]}`, where `T` is the end of the pin in nanoseconds since the Unix epoch
//! and `C` is the CRC-32 (IEEE) of the serialized `pins` array. The end of a
//! pin is never part of a result.

use std::collections::BTreeMap;
use std::time::Duration;

use nurt_contracts::env::WallTime;
use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::fs::{FileLock, FsErrorKind, ScopePurpose, VolumeId};
use nurt_contracts::log::{OpId, PinOutcome, PinRequest};
use serde::{Deserialize, Serialize};

use crate::history::EntrySource;
use crate::layout::TrashLayout;
use crate::manifest;
use crate::retention;
use crate::retention::ctx::CtxStore;
use crate::store::{self, LogCtx};

/// Version of the pin file format.
pub(crate) const PIN_FILE_VERSION: u32 = 1;

/// Pin duration used when the request sets none (`nurt-trash.pin_max_age`).
pub(crate) const DEFAULT_PIN_MAX_AGE: Duration = Duration::from_hours(24);

/// Number of the scope of pin file writes, which belong to no entry.
const PIN_SCOPE_OP: OpId = OpId(0);

/// Pins of one volume, or of several volumes merged.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct PinSet {
    until: BTreeMap<OpId, WallTime>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PinFile {
    v: u32,
    crc32: u32,
    pins: Vec<PinRecord>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PinRecord {
    op: OpId,
    until: WallTime,
}

impl PinSet {
    /// Parses a pin file.
    ///
    /// Fails with `E_IO` when the file is not a pin file of a known version
    /// or its checksum does not match.
    pub(crate) fn parse(bytes: &[u8]) -> Result<Self> {
        let file: PinFile = serde_json::from_slice(bytes).map_err(|_| damaged())?;
        if file.v != PIN_FILE_VERSION {
            return Err(damaged().with_detail("version", serde_json::Value::from(file.v)));
        }
        if checksum(&file.pins)? != file.crc32 {
            return Err(damaged().with_problem("checksum"));
        }
        let until = file
            .pins
            .into_iter()
            .map(|record| (record.op, record.until))
            .collect();
        Ok(Self { until })
    }

    /// Serializes the pin file.
    ///
    /// Fails with `E_IO` only when serialization fails.
    pub(crate) fn to_bytes(&self) -> Result<Vec<u8>> {
        let pins: Vec<PinRecord> = self
            .until
            .iter()
            .map(|(op, until)| PinRecord {
                op: *op,
                until: *until,
            })
            .collect();
        let file = PinFile {
            v: PIN_FILE_VERSION,
            crc32: checksum(&pins)?,
            pins,
        };
        serde_json::to_vec(&file).map_err(|_| damaged())
    }

    /// Whether the entry is pinned at `now`.
    pub(crate) fn is_pinned(&self, op: OpId, now: WallTime) -> bool {
        self.until.get(&op).is_some_and(|until| *until > now)
    }

    /// Pins an entry until the given time, replacing an earlier pin.
    pub(crate) fn pin(&mut self, op: OpId, until: WallTime) {
        self.until.insert(op, until);
    }

    /// Removes the pin of an entry.
    pub(crate) fn release(&mut self, op: OpId) {
        self.until.remove(&op);
    }

    /// Removes pins that ended at or before `now`.
    pub(crate) fn prune(&mut self, now: WallTime) {
        self.until.retain(|_, until| *until > now);
    }

    /// Adds the pins of another volume; the later end wins.
    pub(crate) fn merge(&mut self, other: &Self) {
        for (op, until) in &other.until {
            let slot = self.until.entry(*op).or_insert(*until);
            *slot = (*slot).max(*until);
        }
    }
}

/// Returns the checksum of the pin records.
fn checksum(pins: &[PinRecord]) -> Result<u32> {
    let bytes = serde_json::to_vec(pins).map_err(|_| damaged())?;
    Ok(crc32fast::hash(&bytes))
}

/// Builds the error that reports that the pin file is damaged.
fn damaged() -> Error {
    Error::new(
        ErrorCode::Io,
        "the pin file of the trash is damaged; pin the entries again",
    )
}

/// Guard of the lock of a pin file; `None` when the backend needs no lock.
pub(crate) type PinGuard = Option<Box<dyn FileLock>>;

/// Storage of pins and the log services `trash.pin` relies on.
pub(crate) trait PinBackend: EntrySource {
    /// Takes the lock that serialises the changes of the pin file of
    /// `volume` across processes; it is held until the guard is dropped.
    fn lock_pins(&self, volume: &VolumeId) -> Result<PinGuard>;

    /// Pins of one volume; an absent pin file yields an empty set.
    fn read_pins(&self, volume: &VolumeId) -> Result<PinSet>;

    /// Replaces the pin file of one volume atomically.
    fn write_pins(&self, volume: &VolumeId, pins: &PinSet) -> Result<()>;

    /// Configured default pin duration (`nurt-trash.pin_max_age`).
    fn pin_max_age(&self) -> Duration;

    /// Expires every entry over a limit, now that a pin no longer protects
    /// it, and returns the entries the pass expired.
    fn expire_over_limits(&self) -> Result<Vec<OpId>>;
}

/// Pins of the trash directory of one volume; an absent or damaged pin
/// file yields the empty set, which the next pin replaces.
///
/// Fails with the file system error when the pin file cannot be read.
pub(crate) fn read_pin_file(ctx: &LogCtx, log: &TrashLayout) -> Result<PinSet> {
    match manifest::read_bytes(ctx.fs.as_ref(), &log.pins()?) {
        Ok(bytes) => Ok(PinSet::parse(&bytes).unwrap_or_default()),
        Err(error) if error.kind == FsErrorKind::NotFound => Ok(PinSet::default()),
        Err(error) => Err(error.into()),
    }
}

/// Active log of the volume, when there is one.
fn volume_trash(ctx: &LogCtx, volume: &VolumeId) -> Result<Option<TrashLayout>> {
    for log in ctx.active_logs() {
        if &ctx.fs.volume(log.root())?.id == volume {
            return Ok(Some(log));
        }
    }
    Ok(None)
}

/// Pin files in the trash directories of the log store. The default
/// pin duration is `nurt-trash.pin_max_age`, or [`DEFAULT_PIN_MAX_AGE`] when the
/// configuration is invalid; releasing runs an expiry pass.
impl PinBackend for LogCtx {
    /// Takes the maintenance lock of the trash of `volume`, so that a pin in
    /// another process does not write the file between this read and write,
    /// and a relocation of the trash does not move it meanwhile. A volume
    /// without a trash needs no lock: writing its pins fails.
    ///
    /// # Errors
    ///
    /// Returns `E_IN_USE` when another process holds the lock longer than
    /// the lock timeout, or the error of resolving the volume or of taking the lock.
    fn lock_pins(&self, volume: &VolumeId) -> Result<PinGuard> {
        let Some(log) = volume_trash(self, volume)? else {
            return Ok(None);
        };
        match self
            .fs
            .lock_exclusive(&log.log_lock()?, self.settings.lock_timeout)
        {
            Ok(guard) => Ok(Some(guard)),
            Err(error) if error.kind == FsErrorKind::InUse => Err(Error::new(
                ErrorCode::InUse,
                "another process is changing the trash of a volume of the entry; pin again",
            )),
            Err(error) => Err(error.into()),
        }
    }

    /// Reads the pin file of the trash of `volume`, and returns no pins when the volume has no trash.
    ///
    /// # Errors
    ///
    /// Returns the error of resolving the volume or of reading the pin file.
    fn read_pins(&self, volume: &VolumeId) -> Result<PinSet> {
        match volume_trash(self, volume)? {
            Some(log) => read_pin_file(self, &log),
            None => Ok(PinSet::default()),
        }
    }

    /// Writes `pins` to the pin file of the trash of `volume`.
    ///
    /// # Errors
    ///
    /// Returns an I/O error when the volume has no trash available, or the error of writing the file.
    fn write_pins(&self, volume: &VolumeId, pins: &PinSet) -> Result<()> {
        let log = volume_trash(self, volume)?.ok_or_else(|| {
            Error::new(
                ErrorCode::Io,
                "the trash of a volume of the entry is not available; mount the volume and pin again",
            )
        })?;
        let scope = store::scope(PIN_SCOPE_OP, ScopePurpose::Maintenance);
        manifest::write_atomic(
            self.fs.as_ref(),
            &scope,
            log.root(),
            &log.pins()?,
            &pins.to_bytes()?,
        )?;
        Ok(())
    }

    /// Default pin duration from `nurt-trash.pin_max_age`, or the built-in
    /// duration when the configuration cannot be resolved.
    fn pin_max_age(&self) -> Duration {
        retention::expiry::resolve_config(&CtxStore(self)).map_or(DEFAULT_PIN_MAX_AGE, |resolved| {
            resolved.config.nurt_trash.pin_max_age.as_std()
        })
    }

    /// Expires the entries that exceed the limits and returns their identifiers.
    fn expire_over_limits(&self) -> Result<Vec<OpId>> {
        let report = retention::expiry::sweep(self)?;
        Ok(report.expired.into_iter().map(|entry| entry.op).collect())
    }
}

/// Pins or releases entries of the log of the account.
///
/// Fails as [`pin_with`].
pub(crate) fn pin(ctx: &LogCtx, request: &PinRequest) -> Result<PinOutcome> {
    pin_with(ctx, request)
}

/// Pins or releases entries.
///
/// Entries that are not available (unknown, expired, undone or in a
/// transient state) are reported in `not_available` and left alone.
/// Releasing pins expires at once the entries that are over a limit; the
/// released entries among them are reported in `expired`. Entries the same
/// pass expires without a released pin are not reported, because the release
/// did not change their limits.
///
/// The pin file of each volume is read, changed and written under its lock,
/// so concurrent pins in several processes keep each other's changes.
///
/// Fails with `E_IO` when a pin file cannot be read or written, and with
/// `E_IN_USE` when another process holds the lock of a pin file too long.
pub(crate) fn pin_with<S>(store: &S, request: &PinRequest) -> Result<PinOutcome>
where
    S: PinBackend + ?Sized,
{
    let now = store.now();
    let until = now.saturating_add(request.until.unwrap_or_else(|| store.pin_max_age()));
    let mut changed = Vec::new();
    let mut not_available = Vec::new();
    let mut by_volume: BTreeMap<VolumeId, Vec<OpId>> = BTreeMap::new();
    for &op in &request.ids {
        if changed.contains(&op) || not_available.contains(&op) {
            continue;
        }
        match store.load(op)? {
            Some(entry) if entry.is_available() && !entry.volumes.is_empty() => {
                for volume in entry.volumes {
                    by_volume.entry(volume).or_default().push(op);
                }
                changed.push(op);
            }
            _ => not_available.push(op),
        }
    }
    for (volume, ops) in &by_volume {
        let _guard = store.lock_pins(volume)?;
        let mut pins = store.read_pins(volume)?;
        pins.prune(now);
        for &op in ops {
            if request.release {
                pins.release(op);
            } else {
                pins.pin(op, until);
            }
        }
        store.write_pins(volume, &pins)?;
    }
    let mut expired = Vec::new();
    if request.release && !changed.is_empty() {
        expired = store.expire_over_limits()?;
        expired.retain(|op| changed.contains(op));
    }
    Ok(PinOutcome {
        changed,
        not_available,
        expired,
    })
}

#[cfg(test)]
#[path = "tests/pin.rs"]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
