// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-exec::space
// Responsibility:   Check of the free space before the first change of an effect.
// Dependencies:     nurt_contracts, serde_json
// Author:           Danaco Official
// Version:          0.1.10, 2026-11-30
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Check of the free space before the first change of an effect.
//!
//! [`check`] adds up, per volume, the bytes that the planned changes add
//! (`size_after` minus `size_before` of a change that creates, modifies or
//! extends a file) and compares the sum with the space the volume offers to
//! the account. An effect that does not fit is refused with `E_NO_SPACE`
//! before the log transaction opens, so that a full volume does not stop
//! it half way.
//!
//! The space that the log needs to keep the previous content plays no
//! part here: the log gives way to the write, and an operation whose
//! previous content cannot be kept still runs and is marked irreversible (see
//! `nurt-space`). Only the write itself can be refused; a lack of space for
//! the log is never a reason to refuse or to stop an operation.
//!
//! A rename that crosses volumes (`move` between volumes copies the content
//! and removes the source) adds its `size_after` to the destination volume.
//!
//! A change that does not declare `size_after` adds nothing to the sum, so
//! an effect of a command that does not declare sizes is not checked. A
//! command declares the size only when it knows it before the write: the
//! output of a compressor, an archive or a clone of a remote repository has
//! no size that can be told in advance.
//!
//! A write that fits but leaves less free space than `space.warn_below` is
//! applied, and the report carries the note `low_space`.

use nurt_contracts::config::SizeOrPercent;
use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::fs::{AbsPath, Fs, SpaceInfo, VolumeInfo};
use nurt_contracts::record::{Change, ChangeAction};
use nurt_contracts::report::{Notable, NotableEntry};
use nurt_contracts::stage::ExecCtx;
use serde_json::json;

/// Bytes that the changes of an effect add on one volume.
struct Need {
    volume: VolumeInfo,
    /// First target on the volume, in the text form of the report.
    first: String,
    bytes: u64,
}

/// Refuses an effect whose changes add more bytes to a volume than the
/// volume has free.
///
/// A volume that cannot be identified or measured does not stop the effect:
/// the write itself reports a full volume then.
///
/// An effect that fits is let through; when it leaves less free space on a
/// volume than `space.warn_below`, the note `low_space` is recorded for the
/// report. An effect that is refused records no note.
///
/// # Errors
///
/// `E_NO_SPACE` naming the first target on the volume, the bytes needed and
/// the bytes available (`details.needed`, `details.available` and
/// `details.missing`); nothing has been changed.
pub(crate) fn check(ctx: &ExecCtx, changes: &[Change]) -> Result<()> {
    let Some(fs) = ctx.fs() else {
        return Ok(());
    };
    let config = &ctx.config().space;
    let mut low = Vec::new();
    for need in needs(fs, changes) {
        let Ok(space) = fs.space(&need.volume.id) else {
            continue;
        };
        if let Some(available) = shortfall_of(need.bytes, space, config.quota_aware) {
            return Err(refusal(&need, available));
        }
        let remaining = available_of(space, config.quota_aware).saturating_sub(need.bytes);
        let floor = floor_of(config.warn_below, space.total);
        if floor > 0 && remaining < floor {
            low.push(low_space_note(&need, remaining, floor));
        }
    }
    for note in low {
        ctx.note(note);
    }
    Ok(())
}

/// Bytes added on every volume the changes touch, in the order of the
/// targets.
fn needs(fs: &dyn Fs, changes: &[Change]) -> Vec<Need> {
    let mut needs: Vec<Need> = Vec::new();
    for change in changes {
        let growth = match change.action {
            ChangeAction::Rename => crossing_growth(fs, change),
            _ => growth(change),
        };
        if growth == 0 {
            continue;
        }
        let Ok(path) = AbsPath::new(change.path.as_str()) else {
            continue;
        };
        let Ok(volume) = fs.volume(&path) else {
            continue;
        };
        match needs.iter_mut().find(|need| need.volume.id == volume.id) {
            Some(need) => need.bytes = need.bytes.saturating_add(growth),
            None => needs.push(Need {
                volume,
                first: change.path.as_str().to_owned(),
                bytes: growth,
            }),
        }
    }
    needs
}

/// Bytes that one change adds to its volume.
fn growth(change: &Change) -> u64 {
    if !matches!(
        change.action,
        ChangeAction::Create | ChangeAction::Modify | ChangeAction::Truncate
    ) {
        return 0;
    }
    let after = change.size_after.map_or(0, |size| size.bytes());
    let before = change.size_before.map_or(0, |size| size.bytes());
    after.saturating_sub(before)
}

/// Bytes that a rename adds to its destination volume: the whole size of the
/// moved file when the source lies on another volume, nothing otherwise or
/// when the size or a volume is not known.
fn crossing_growth(fs: &dyn Fs, change: &Change) -> u64 {
    let (Some(from), Some(size)) = (change.from.as_ref(), change.size_after) else {
        return 0;
    };
    let (Ok(from), Ok(to)) = (
        AbsPath::new(from.as_str()),
        AbsPath::new(change.path.as_str()),
    ) else {
        return 0;
    };
    match (fs.volume(&from), fs.volume(&to)) {
        (Ok(source), Ok(destination)) if source.id != destination.id => size.bytes(),
        _ => 0,
    }
}

/// The bytes the account can write on a volume: the free space, limited by
/// the quota when the configuration asks for it.
fn available_of(space: SpaceInfo, quota_aware: bool) -> u64 {
    match space.quota_remaining {
        Some(quota) if quota_aware => quota.min(space.available),
        _ => space.available,
    }
}

/// The bytes available when `needed` does not fit in `space`; `None` when it
/// fits.
fn shortfall_of(needed: u64, space: SpaceInfo, quota_aware: bool) -> Option<u64> {
    let available = available_of(space, quota_aware);
    (needed > available).then_some(available)
}

/// Free bytes below which a write is reported as leaving little space; `0`
/// when the note is off. A percentage is taken of the capacity of the volume.
fn floor_of(setting: SizeOrPercent, total: u64) -> u64 {
    match setting {
        SizeOrPercent::Size(size) => size.bytes(),
        SizeOrPercent::Percent(percent) => {
            let bytes = u128::from(total) * u128::from(percent.hundredths()) / 10_000;
            u64::try_from(bytes).unwrap_or(u64::MAX)
        }
    }
}

/// Builds the note that warns that the free space is low.
fn low_space_note(need: &Need, remaining: u64, floor: u64) -> NotableEntry {
    let mut note = NotableEntry::new(Notable::LowSpace);
    note.path = Some(need.first.clone());
    note.detail = Some(format!(
        "{} would remain free on `{}`, below the {} of `space.warn_below`",
        size_text(remaining),
        need.volume.mount.to_language_string(),
        size_text(floor),
    ));
    note
}

/// Builds the error that refuses the operation for lack of space.
fn refusal(need: &Need, available: u64) -> Error {
    let mount = need.volume.mount.to_language_string();
    let missing = need.bytes - available;
    Error::new(
        ErrorCode::NoSpace,
        format!(
            "not enough space on `{mount}`: the change needs {} and {} is free, {} short; nothing was changed",
            size_text(need.bytes),
            size_text(available),
            size_text(missing),
        ),
    )
    .with_problem("not_enough_space")
    .with_found(need.first.clone())
    .with_detail("volume", json!(mount))
    .with_detail("path", json!(need.first))
    .with_detail("needed", json!(need.bytes))
    .with_detail("available", json!(available))
    .with_detail("missing", json!(missing))
}

/// A size for a message: the exact bytes and, from 1 KiB, the size in the
/// largest binary unit that keeps the number at or above one.
pub(crate) fn size_text(bytes: u64) -> String {
    const UNITS: [(&str, u64); 4] = [
        ("TiB", 1 << 40),
        ("GiB", 1 << 30),
        ("MiB", 1 << 20),
        ("KiB", 1 << 10),
    ];
    match UNITS.iter().find(|(_, factor)| bytes >= *factor) {
        Some((unit, factor)) => {
            let whole = bytes / factor;
            let tenth = (bytes % factor) * 10 / factor;
            format!("{whole}.{tenth} {unit} ({bytes} bytes)")
        }
        None => format!("{bytes} bytes"),
    }
}

#[cfg(test)]
#[path = "tests/space.rs"]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
