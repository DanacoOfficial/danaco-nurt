// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-exec::space
// Responsibility:   Check of the free space before the first change of an effect.
// Dependencies:     nurt_contracts, serde_json
// Author:           Danaco Official
// Version:          0.1.5, 2026-11-30
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Check of the free space before the first change of an effect.
//!
//! [`check`] adds up, per volume, the bytes that the planned changes add
//! (`size_after` minus `size_before` of a change that creates, modifies or
//! extends a file) and compares the sum with the space the volume offers to
//! the account. An effect that does not fit is refused with `E_NO_SPACE`
//! before the journal transaction opens, so that a full volume does not stop
//! it half way.
//!
//! The space that the journal needs to keep the previous content plays no
//! part here: the journal gives way to the write, and an operation whose
//! previous content cannot be kept still runs and is marked irreversible (see
//! `nurt-space`).
//!
//! A change that does not declare `size_after` adds nothing to the sum, so
//! an effect of a command that does not declare sizes is not checked.

use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::fs::{AbsPath, Fs, SpaceInfo, VolumeInfo};
use nurt_contracts::record::{Change, ChangeAction};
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
/// # Errors
///
/// `E_NO_SPACE` naming the first target on the volume, the bytes needed and
/// the bytes available (`details.needed`, `details.available` and
/// `details.missing`); nothing has been changed.
pub(crate) fn check(ctx: &ExecCtx, changes: &[Change]) -> Result<()> {
    let Some(fs) = ctx.fs() else {
        return Ok(());
    };
    let quota_aware = ctx.config().space.quota_aware;
    for need in needs(fs, changes) {
        let Ok(space) = fs.space(&need.volume.id) else {
            continue;
        };
        if let Some(available) = shortfall_of(need.bytes, space, quota_aware) {
            return Err(refusal(&need, available));
        }
    }
    Ok(())
}

/// Bytes added on every volume the changes touch, in the order of the
/// targets.
fn needs(fs: &dyn Fs, changes: &[Change]) -> Vec<Need> {
    let mut needs: Vec<Need> = Vec::new();
    for change in changes {
        let growth = growth(change);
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

/// The bytes available when `needed` does not fit in `space`; `None` when it
/// fits.
fn shortfall_of(needed: u64, space: SpaceInfo, quota_aware: bool) -> Option<u64> {
    let available = match space.quota_remaining {
        Some(quota) if quota_aware => quota.min(space.available),
        _ => space.available,
    };
    (needed > available).then_some(available)
}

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
mod tests {
    use nurt_contracts::value::Size;

    use super::*;

    fn change(action: ChangeAction, before: Option<u64>, after: Option<u64>) -> Change {
        let mut change = Change::new("/data/a.txt", action);
        change.size_before = before.map(Size::from_bytes);
        change.size_after = after.map(Size::from_bytes);
        change
    }

    fn space(available: u64, quota_remaining: Option<u64>) -> SpaceInfo {
        SpaceInfo {
            total: 1 << 30,
            available,
            quota_remaining,
            quota_limit: None,
            purgeable_system: None,
        }
    }

    #[test]
    fn a_change_adds_the_growth_of_the_file() {
        assert_eq!(growth(&change(ChangeAction::Create, None, Some(100))), 100);
        assert_eq!(
            growth(&change(ChangeAction::Modify, Some(30), Some(100))),
            70
        );
        assert_eq!(
            growth(&change(ChangeAction::Truncate, Some(10), Some(20))),
            10
        );
    }

    #[test]
    fn a_shrinking_change_and_other_actions_add_nothing() {
        assert_eq!(
            growth(&change(ChangeAction::Modify, Some(100), Some(30))),
            0
        );
        assert_eq!(growth(&change(ChangeAction::Delete, Some(100), None)), 0);
        assert_eq!(growth(&change(ChangeAction::Rename, Some(5), Some(500))), 0);
        assert_eq!(growth(&change(ChangeAction::Attributes, None, Some(9))), 0);
    }

    #[test]
    fn a_change_without_a_declared_size_adds_nothing() {
        assert_eq!(growth(&change(ChangeAction::Create, None, None)), 0);
        assert_eq!(growth(&change(ChangeAction::Modify, Some(10), None)), 0);
    }

    #[test]
    fn the_write_fits_up_to_the_free_space() {
        assert_eq!(shortfall_of(100, space(100, None), true), None);
        assert_eq!(shortfall_of(101, space(100, None), true), Some(100));
        assert_eq!(shortfall_of(0, space(0, None), true), None);
    }

    #[test]
    fn the_quota_limits_the_write_when_the_configuration_asks_for_it() {
        assert_eq!(shortfall_of(60, space(100, Some(50)), true), Some(50));
        assert_eq!(shortfall_of(60, space(100, Some(50)), false), None);
        assert_eq!(shortfall_of(60, space(40, Some(500)), true), Some(40));
    }

    #[test]
    fn sizes_in_a_message_give_the_exact_bytes() {
        assert_eq!(size_text(0), "0 bytes");
        assert_eq!(size_text(1023), "1023 bytes");
        assert_eq!(size_text(1536), "1.5 KiB (1536 bytes)");
        assert_eq!(size_text(3 << 30), "3.0 GiB (3221225472 bytes)");
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
