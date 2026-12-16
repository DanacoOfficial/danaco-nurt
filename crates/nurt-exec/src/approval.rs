// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-exec::approval
// Responsibility:   Approval of critical commands and elevated rights; thresholds of a large change.
// Dependencies:     nurt_contracts, serde_json
// Author:           Danaco Official
// Version:          0.1.11, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Approval of critical commands and of elevated rights, and the thresholds of
//! a large change.
//!
//! An effect that the rule of the zones ([`crate::zones`]) holds back is not
//! applied unless the call is approved: it stops after its plan, as a preview
//! does, with the status `planned` and the error `E_APPROVAL_REQUIRED`, which
//! carries the way to repeat the program with the approval. Effects of the
//! program that were applied before it stay applied, except in a control
//! construct, which is rolled back as a whole.
//!
//! The executor counts the targets and the bytes of every effect of the
//! program or script ([`ApprovalTotals`]). When the sum reaches
//! `scope.approve_targets` targets or `scope.approve_bytes` bytes, the change
//! is applied and the report gets the entry `target_count_high`.
//!
//! A change whose previous content the trash would not keep (the forecast of
//! the trash, [`crate::forecast`]) is held back as well, so that the content
//! is not lost without the consent of the caller.
//!
//! The approval is, in this order: the extension [`ApprovalPolicy`] of the
//! execution context, the request option `approve`, the host variable
//! [`APPROVAL_ENV`] set to a true value. The command `erase` is a critical
//! command ([`crate::critical`]): a call without `preview` needs the approval,
//! and its optional token `confirm` only binds the call to a known set of
//! targets.

use std::sync::{Mutex, PoisonError};

use nurt_contracts::error::{Error, ErrorCode};
use nurt_contracts::record::Change;
use nurt_contracts::report::tree_counts;
use nurt_contracts::report::{IrreversibleEntry, Notable, NotableEntry};
use nurt_contracts::stage::{EffectPlan, ExecCtx};
use nurt_plan::PlannedStage;
use serde_json::json;

use crate::space::size_text;
use crate::zones::{self, Reason, Verdict};

/// Zone of an effect that the rule of the zones holds back.
const ZONE_APPROVAL: &str = "approval";

use nurt_contracts::approval::policy_of;
pub use nurt_contracts::approval::{APPROVAL_ENV, ApprovalPolicy};

/// Size of an effect: the targets it reaches and the bytes it moves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Extent {
    pub(crate) targets: u64,
    pub(crate) bytes: u64,
}

impl Extent {
    const NONE: Self = Self {
        targets: 0,
        bytes: 0,
    };

    /// Returns the sum of the two counts.
    fn plus(self, other: Self) -> Self {
        Self {
            targets: self.targets.saturating_add(other.targets),
            bytes: self.bytes.saturating_add(other.bytes),
        }
    }
}

/// Sum of the extents of the effects that the executor let through in one
/// program or script.
///
/// The sum is shared by the parts of a control construct, also those that run
/// on other threads, so that the threshold applies to the program and not to
/// each effect.
#[derive(Debug, Default)]
pub(crate) struct ApprovalTotals(Mutex<Option<Extent>>);

/// Size of the planned changes.
///
/// A change counts as one target plus the files and directories below it
/// that it removes or restores with its content, when it says so; its bytes
/// are the larger of the size before and the size after.
pub(crate) fn extent(changes: &[Change]) -> Extent {
    let mut extent = Extent {
        targets: 0,
        bytes: 0,
    };
    for change in changes {
        let inside = change
            .flags
            .as_deref()
            .and_then(tree_counts)
            .map_or(0, |(files, directories)| files.saturating_add(directories));
        extent.targets = extent.targets.saturating_add(1).saturating_add(inside);
        let before = change.size_before.map_or(0, |size| size.bytes());
        let after = change.size_after.map_or(0, |size| size.bytes());
        extent.bytes = extent.bytes.saturating_add(before.max(after));
    }
    extent
}

/// The error that stops a change which the rule of the zones
/// ([`crate::zones`]) holds back and which is not approved; otherwise the
/// change may be applied and is added to the sum of the program.
///
/// The thresholds of a large change do not stop a change: when the sum reaches
/// one, the report of the operation gets an entry `target_count_high`.
///
/// The check and the addition are one step under the lock, so effects that
/// run on several threads are summed together.
pub(crate) fn required(
    ctx: &ExecCtx,
    totals: &ApprovalTotals,
    stage: &PlannedStage,
    plan: &EffectPlan,
) -> Option<Error> {
    let command = stage.command();
    let scope = &ctx.config().scope;
    let limits = Limits {
        targets: u64::from(scope.approve_targets),
        bytes: scope.approve_bytes.bytes(),
    };
    let verdict = zones::review_effect(ctx, stage, plan);
    if verdict.is_none() && limits.targets == 0 && limits.bytes == 0 {
        return None;
    }
    let own = extent(&plan.changes);
    let mut sum = totals.0.lock().unwrap_or_else(PoisonError::into_inner);
    let total = sum.unwrap_or(Extent::NONE).plus(own);
    let by_targets = limits.targets > 0 && total.targets >= limits.targets;
    let by_bytes = limits.bytes > 0 && total.bytes >= limits.bytes;
    if let Some(verdict) = verdict.as_ref()
        && !policy_of(ctx).is_granted()
    {
        let error = refusal(command, Sizes { total, own }, limits, verdict);
        return Some(with_irreversible(error, &plan.irreversible));
    }
    *sum = Some(total);
    if by_targets || by_bytes {
        ctx.note(threshold_note(total, limits));
    }
    None
}

/// The entry of the report that tells that the program reached a threshold of
/// a large change; the change is applied and the entry only shows the size.
fn threshold_note(total: Extent, limits: Limits) -> NotableEntry {
    NotableEntry {
        count: Some(total.targets),
        detail: Some(format!(
            "the program reaches {} targets and {}, at or above the threshold of {}",
            total.targets,
            size_text(total.bytes),
            limits.text(),
        )),
        ..NotableEntry::new(Notable::TargetCountHigh)
    }
}

/// Thresholds of a large change, `0` for one that is off.
#[derive(Debug, Clone, Copy)]
struct Limits {
    targets: u64,
    bytes: u64,
}

impl Limits {
    /// The thresholds as a phrase.
    fn text(self) -> String {
        match (self.targets, self.bytes) {
            (0, bytes) => size_text(bytes),
            (targets, 0) => format!("{targets} targets"),
            (targets, bytes) => format!("{targets} targets or {}", size_text(bytes)),
        }
    }
}

/// The sum of the program with the effect and the size of the effect.
#[derive(Debug, Clone, Copy)]
struct Sizes {
    total: Extent,
    own: Extent,
}

/// The error of an effect that needs an approval.
///
/// The message is one line that names the zone and the reason.
fn refusal(command: &str, sizes: Sizes, limits: Limits, verdict: &Verdict) -> Error {
    let Sizes { total, own } = sizes;
    let zone = ZONE_APPROVAL;
    let reasons: Vec<String> = verdict.reasons.iter().map(Reason::text).collect();
    let reason = reasons.join("; ");
    let irreversible = is_critical(verdict);
    let cannot_undo = if irreversible {
        "; the change cannot be undone"
    } else {
        ""
    };
    Error::new(
        ErrorCode::ApprovalRequired,
        format!(
            "`{command}` needs approval (zone: {zone}): {reason}{cannot_undo}; nothing was changed by this effect and its plan is shown; repeat the same program with the call option approve: true (a field of the request or the argument `approve` of the MCP tool; command line: --approve; not a parameter written inside the program) to apply it",
        ),
    )
    .with_problem("approval_required")
    .with_detail("command", json!(command))
    .with_detail("zone", json!(zone))
    .with_detail("reason", json!(reason))
    .with_detail("irreversible", json!(irreversible))
    .with_detail("targets", json!(total.targets))
    .with_detail("bytes", json!(total.bytes))
    .with_detail("effect_targets", json!(own.targets))
    .with_detail("effect_bytes", json!(own.bytes))
    .with_detail("approve_targets", json!(limits.targets))
    .with_detail("approve_bytes", json!(limits.bytes))
    .with_detail(
        "approve",
        json!({
            "option": { "approve": true },
            "flag": "--approve",
            "env": { (APPROVAL_ENV): "1" },
        }),
    )
}

/// The note of a preview whose change needs an approval that the call does not
/// give: a critical command, a run with elevated rights or content that the
/// trash would not keep. The call that applies it needs `approve: true`.
pub(crate) fn needed_in_preview(
    ctx: &ExecCtx,
    stage: &PlannedStage,
    plan: &EffectPlan,
) -> Option<NotableEntry> {
    let verdict = zones::review_effect(ctx, stage, plan)?;
    if policy_of(ctx).is_granted() {
        return None;
    }
    let reasons: Vec<String> = verdict.reasons.iter().map(Reason::text).collect();
    Some(NotableEntry {
        detail: Some(reasons.join("; ")),
        ..NotableEntry::new(Notable::ApprovalNeeded)
    })
}

/// Whether the verdict names a change that `undo` does not restore: a critical
/// command, or content that the trash would not keep; the other reasons
/// concern with which rights a change runs.
fn is_critical(verdict: &Verdict) -> bool {
    verdict
        .reasons
        .iter()
        .any(|reason| matches!(reason, Reason::Critical(_) | Reason::NotKept(_)))
}

/// Names the irreversible effects of the plan in the refusal, so that the
/// caller sees what cannot be undone before it approves.
fn with_irreversible(mut error: Error, entries: &[IrreversibleEntry]) -> Error {
    if entries.is_empty() {
        return error;
    }
    let named: Vec<String> = entries
        .iter()
        .map(|entry| match &entry.detail {
            Some(detail) => format!("{}: {detail}", entry.reason),
            None => entry.reason.to_string(),
        })
        .collect();
    error.message = format!("{}; cannot be undone: {}", error.message, named.join("; "));
    error.with_detail("irreversible", json!(entries))
}

#[cfg(test)]
#[path = "tests/approval.rs"]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
