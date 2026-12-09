// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-trash::forecast
// Responsibility:   Forecast of the targets whose previous content the trash would not keep.
// Dependencies:     nurt_contracts, store
// Author:           Danaco Official
// Version:          0.1.9, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Forecast of the targets whose previous content the trash would not keep.
//!
//! The forecast applies the decisions that the transaction takes before it
//! copies anything, without changing the world: the class of the volume and
//! the volume that holds its trash, the state of the space service, and the
//! limits `nurt-trash.max_op_size` and `nurt-trash.max_size` with the handling
//! `nurt-trash.oversize = skip`. Failures that the cascade of preservation paths
//! can overcome (a full disk, a failed write) are not forecast, because the
//! cascade keeps the content in most of them. A volume without a trash is
//! forecast when no other volume takes its trash: the cascade then keeps the
//! content in a file, but no entry names it and `undo` cannot bring it back. A
//! journal disabled by the configuration is a decision and is not forecast.

use std::collections::BTreeMap;

use nurt_contracts::config::{ByteLimit, Oversize};
use nurt_contracts::fs::{AbsPath, VolumeId, VolumeInfo};
use nurt_contracts::journal::{
    EffectiveRetention, Eligibility, Forecast, ForecastTarget, InactiveReason, ServiceLiveness,
};
use nurt_contracts::report::{Irreversible, IrreversibleEntry};

use crate::store::{JournalCtx, JournalLocation};

/// Setting of the limit of a single operation.
const OP_SIZE_LIMIT: &str = "nurt-trash.max_op_size";
/// Setting of the size budget of a volume.
const SIZE_BUDGET: &str = "nurt-trash.max_size";

/// Bytes shown with a unit, for the description of a limit.
fn bytes_text(bytes: u64) -> String {
    const UNITS: [(&str, u64); 3] = [("GiB", 1 << 30), ("MiB", 1 << 20), ("KiB", 1 << 10)];
    for (unit, size) in UNITS {
        if bytes >= size {
            let tenths = bytes.saturating_mul(10) / size;
            return format!("{}.{} {unit}", tenths / 10, tenths % 10);
        }
    }
    format!("{bytes} B")
}

/// Targets of one volume and the bytes of their previous content.
struct Group {
    volume: VolumeInfo,
    near: AbsPath,
    paths: Vec<AbsPath>,
}

/// Forecast of the targets of a planned effect.
pub(crate) fn forecast(ctx: &JournalCtx, targets: &[ForecastTarget]) -> Forecast {
    let kept: Vec<&ForecastTarget> = targets.iter().filter(|t| t.keeps_previous).collect();
    if kept.is_empty() {
        return Forecast::default();
    }
    let op_size: u64 = kept.iter().map(|t| t.bytes).sum();
    let mut groups: BTreeMap<VolumeId, Group> = BTreeMap::new();
    for target in kept {
        let located = target
            .path
            .parent()
            .and_then(|parent| ctx.fs.volume(&parent).ok())
            .or_else(|| ctx.fs.volume(&target.path).ok());
        let Some(volume) = located else {
            continue;
        };
        groups
            .entry(volume.id.clone())
            .or_insert_with(|| Group {
                volume,
                near: target.path.clone(),
                paths: Vec::new(),
            })
            .paths
            .push(target.path.clone());
    }
    let mut not_kept = Vec::new();
    for group in groups.into_values() {
        if let Some((reason, detail)) = refusal(ctx, &group, op_size) {
            not_kept.push(entry(&group, reason, detail));
        }
    }
    Forecast { not_kept }
}

/// The entry of a group that would not be kept.
fn entry(group: &Group, reason: Irreversible, detail: String) -> IrreversibleEntry {
    let mut entry = IrreversibleEntry::new(reason);
    entry.path = group.paths.first().map(AbsPath::to_language_string);
    entry.count = Some(u64::try_from(group.paths.len()).unwrap_or(u64::MAX));
    entry.detail = Some(detail);
    entry
}

/// Why the trash would not keep the targets of a group, when it would not.
fn refusal(ctx: &JournalCtx, group: &Group, op_size: u64) -> Option<(Irreversible, String)> {
    let trash = match trash_volume(ctx, group) {
        Ok(trash) => trash,
        Err(reason) => {
            let detail = format!(
                "{}; the previous content of the targets cannot be kept, approve the change to run it without undo",
                crate::rescue::reason_text(reason),
            );
            return Some((reason, detail));
        }
    };
    let limits = ctx.limits.effective(&trash);
    too_large(&limits, op_size).map(|(limit, name)| {
        let remedy = if name == SIZE_BUDGET {
            "raise the limit with trash.limits or set nurt-trash.oversize to keep"
        } else {
            "raise the limit with trash.limits"
        };
        (
            Irreversible::TooLargeForTrash,
            format!(
                "the previous content ({}) exceeds {name} ({}); {remedy}, or approve the change to run it without undo",
                bytes_text(op_size),
                bytes_text(limit),
            ),
        )
    })
}

/// The limit that the operation exceeds, with its setting name.
fn too_large(limits: &EffectiveRetention, op_size: u64) -> Option<(u64, &'static str)> {
    if let ByteLimit::Bytes(limit) = limits.max_op_size.value
        && op_size > limit.bytes()
    {
        return Some((limit.bytes(), OP_SIZE_LIMIT));
    }
    let budget = limits.max_size_bytes?;
    (op_size > budget && limits.oversize.value == Oversize::Skip).then_some((budget, SIZE_BUDGET))
}

/// The volume that would hold the trash of the group, or the reason when no
/// volume would.
fn trash_volume(ctx: &JournalCtx, group: &Group) -> Result<VolumeInfo, Irreversible> {
    let volume = &group.volume;
    let inactive = match ctx.admission.eligibility(volume) {
        Eligibility::Inactive(reason) => Some(reason),
        Eligibility::Eligible => match ctx.journals.locate_near(volume, &group.near) {
            JournalLocation::Active(_) => None,
            JournalLocation::Inactive(reason) => Some(reason),
        },
    };
    // A volume below its reserve is a failure that the cascade of preservation
    // paths may overcome, and a disabled journal is a decision of the
    // configuration: neither is forecast.
    if matches!(
        inactive,
        Some(InactiveReason::BelowReserve | InactiveReason::Disabled)
    ) {
        return Ok(volume.clone());
    }
    if ctx.admission.liveness() == ServiceLiveness::Down {
        return Err(Irreversible::TrashInactive);
    }
    let Some(reason) = inactive else {
        return Ok(volume.clone());
    };
    let diverts = matches!(
        reason,
        InactiveReason::MemoryVolume
            | InactiveReason::NetworkVolume
            | InactiveReason::RemovableVolume
            | InactiveReason::NotDurable
            | InactiveReason::NoAnchor
    );
    if !diverts {
        return Err(reason.irreversible());
    }
    let fallback = ctx
        .journals
        .fallback(volume)
        .map(|(home, _)| home)
        .filter(|home| !matches!(ctx.admission.eligibility(home), Eligibility::Inactive(_)));
    // No trash on another volume: the cascade of preservation paths keeps the
    // previous content in a file that the report names, but no entry of the
    // journal can name it, so `undo` cannot bring it back.
    fallback.ok_or_else(|| reason.irreversible())
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
