// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-exec::approval
// Responsibility:   Approval of changes that reach the thresholds of a large change.
// Dependencies:     nurt_contracts, serde_json
// Author:           Danaco Official
// Version:          0.1.5, 2026-11-30
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Approval of changes that reach the thresholds of a large change.
//!
//! A program whose effects reach `scope.approve_targets` targets or
//! `scope.approve_bytes` bytes together are not applied unless the call is
//! approved: the executor counts the targets and the bytes of every effect of
//! the program or script ([`ApprovalTotals`]), and the effect that brings the
//! sum to a threshold stops after its plan, as a preview does. The operation
//! then ends with the status `planned` and the error `E_APPROVAL_REQUIRED`,
//! which carries the way to repeat the program with the approval. The effect
//! that was stopped changes nothing and the journal is not asked to begin
//! for it; effects of the program that were applied before it stay applied,
//! except in a control construct, which is rolled back as a whole.
//!
//! The approval is, in this order: the extension [`ApprovalPolicy`] of the
//! execution context, the request option `approve`, the host variable
//! [`APPROVAL_ENV`] set to a true value. A call below both thresholds, a call
//! with the request option `preview` and a configuration that sets both
//! thresholds to `0` are never stopped. The command `erase` has its own
//! confirmation and is not counted.

use std::sync::{Mutex, PoisonError};

use nurt_contracts::error::{Error, ErrorCode};
use nurt_contracts::record::Change;
use nurt_contracts::report::tree_counts;
use nurt_contracts::stage::{EffectPlan, ExecCtx};
use nurt_plan::PlannedStage;
use serde_json::json;

use crate::space::size_text;
use crate::zones::{self, Reason, Verdict};

/// Zone of an effect that the rule of the zones lets run without approval and
/// that needs one only because of a threshold of the size.
const ZONE_FREE: &str = "free";
/// Zone of an effect that the rule of the zones holds back.
const ZONE_APPROVAL: &str = "approval";

/// Commands that confirm their own effect with a token of their preview
/// (`E_CONFIRM`); the approval of a large change does not apply to them and
/// they are not counted in the sum of the program.
const OWN_CONFIRMATION: &[&str] = &["erase"];

/// Name of the host variable that approves a large change for the call: `1`,
/// `true` or `yes` approves, `0`, `false` or `no` does not.
pub const APPROVAL_ENV: &str = "NURT_APPROVE";

/// Whether a change that reaches the thresholds of a large change is applied.
///
/// A host sets it as an extension of the execution environment; without one,
/// the variable [`APPROVAL_ENV`] decides, and without the variable the
/// approval is required.
///
/// # Examples
///
/// ```
/// use nurt_exec::ApprovalPolicy;
///
/// assert_eq!(ApprovalPolicy::default(), ApprovalPolicy::Required);
/// assert_eq!(ApprovalPolicy::parse(" Yes "), Some(ApprovalPolicy::Granted));
/// assert_eq!(ApprovalPolicy::parse("0"), Some(ApprovalPolicy::Required));
/// assert_eq!(ApprovalPolicy::parse("maybe"), None);
/// assert!(ApprovalPolicy::Granted.is_granted());
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum ApprovalPolicy {
    /// A large change is not applied; the plan is returned.
    #[default]
    Required,
    /// A large change is applied like any other.
    Granted,
}

impl ApprovalPolicy {
    /// Reads the value of the variable [`APPROVAL_ENV`]; `None` for a value
    /// that is neither true nor false.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        match text.trim().to_ascii_lowercase().as_str() {
            "1" | "true" | "yes" => Some(Self::Granted),
            "0" | "false" | "no" => Some(Self::Required),
            _ => None,
        }
    }

    /// Whether a large change is applied.
    #[must_use]
    pub fn is_granted(self) -> bool {
        self == Self::Granted
    }
}

/// Policy of the call: the extension of the execution context when the host
/// set one, otherwise the request option `approve`, otherwise the variable
/// [`APPROVAL_ENV`], and [`ApprovalPolicy::Required`] when none is set.
fn policy_of(ctx: &ExecCtx) -> ApprovalPolicy {
    if let Some(policy) = ctx.extensions().get::<ApprovalPolicy>() {
        return *policy;
    }
    if let Some(approve) = ctx.options().approve {
        return if approve {
            ApprovalPolicy::Granted
        } else {
            ApprovalPolicy::Required
        };
    }
    ctx.host()
        .env_var(APPROVAL_ENV)
        .and_then(|value| value.to_str().and_then(ApprovalPolicy::parse))
        .unwrap_or_default()
}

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

/// The error that stops a large change, or `None` when the change may be
/// applied: the program stays below both thresholds with it, both thresholds
/// are off, or the call is approved. A change that may be applied is added to
/// the sum of the program; a change that is stopped is not.
///
/// The check and the addition are one step under the lock, so effects that
/// run on several threads cannot pass the threshold together.
///
/// The rule of the zones ([`crate::zones`]) is judged first and stops an
/// effect whatever its size; the thresholds then apply to the sum.
pub(crate) fn required(
    ctx: &ExecCtx,
    totals: &ApprovalTotals,
    stage: &PlannedStage,
    plan: &EffectPlan,
) -> Option<Error> {
    let command = stage.command();
    if OWN_CONFIRMATION.contains(&command) {
        return None;
    }
    let scope = &ctx.config().scope;
    let limits = Limits {
        targets: u64::from(scope.approve_targets),
        bytes: scope.approve_bytes.bytes(),
    };
    let verdict = zones::review(ctx, stage, plan);
    if verdict.is_none() && limits.targets == 0 && limits.bytes == 0 {
        return None;
    }
    let own = extent(&plan.changes);
    let mut sum = totals.0.lock().unwrap_or_else(PoisonError::into_inner);
    let total = sum.unwrap_or(Extent::NONE).plus(own);
    let by_targets = limits.targets > 0 && total.targets >= limits.targets;
    let by_bytes = limits.bytes > 0 && total.bytes >= limits.bytes;
    if (by_targets || by_bytes || verdict.is_some()) && !policy_of(ctx).is_granted() {
        return Some(refusal(
            command,
            Sizes { total, own },
            limits,
            by_targets || by_bytes,
            verdict.as_ref(),
        ));
    }
    *sum = Some(total);
    None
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
/// The message is one line that names the zone and the reason; `reached`
/// tells that a threshold of the size was reached.
fn refusal(
    command: &str,
    sizes: Sizes,
    limits: Limits,
    reached: bool,
    verdict: Option<&Verdict>,
) -> Error {
    let Sizes { total, own } = sizes;
    let zone = if verdict.is_some() {
        ZONE_APPROVAL
    } else {
        ZONE_FREE
    };
    let mut reasons: Vec<String> = verdict
        .map(|verdict| verdict.reasons.iter().map(Reason::text).collect())
        .unwrap_or_default();
    if reached {
        reasons.push(format!(
            "the program reaches {} targets and {}, from {} a change needs approval",
            total.targets,
            size_text(total.bytes),
            limits.text(),
        ));
    }
    let reason = reasons.join("; ");
    Error::new(
        ErrorCode::ApprovalRequired,
        format!(
            "`{command}` needs approval (zone: {zone}): {reason}; nothing was changed by this effect and its plan is shown; repeat the same program with the call option approve: true (a field of the request or the argument `approve` of the MCP tool; command line: --approve; not a parameter written inside the program) to apply it",
        ),
    )
    .with_problem("approval_required")
    .with_detail("command", json!(command))
    .with_detail("zone", json!(zone))
    .with_detail("reason", json!(reason))
    .with_detail("outside", json!(verdict.map_or(0, |verdict| verdict.outside)))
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

#[cfg(test)]
mod tests {
    use nurt_contracts::record::ChangeAction;
    use nurt_contracts::value::Size;

    use super::*;

    fn change(before: Option<u64>, after: Option<u64>) -> Change {
        let mut change = Change::new("/data/a.txt", ChangeAction::Modify);
        change.size_before = before.map(Size::from_bytes);
        change.size_after = after.map(Size::from_bytes);
        change
    }

    #[test]
    fn the_extent_counts_targets_and_the_larger_size_of_each() {
        let changes = [
            change(Some(10), Some(50)),
            change(Some(70), Some(20)),
            change(None, None),
        ];
        assert_eq!(
            extent(&changes),
            Extent {
                targets: 3,
                bytes: 120
            }
        );
    }

    #[test]
    fn no_changes_have_no_extent() {
        assert_eq!(
            extent(&[]),
            Extent {
                targets: 0,
                bytes: 0
            }
        );
    }

    #[test]
    fn the_policy_reads_true_and_false_values_in_any_case() {
        for text in ["1", "true", "TRUE", " yes "] {
            assert_eq!(ApprovalPolicy::parse(text), Some(ApprovalPolicy::Granted));
        }
        for text in ["0", "false", "No"] {
            assert_eq!(ApprovalPolicy::parse(text), Some(ApprovalPolicy::Required));
        }
        for text in ["", "2", "on", "bulk"] {
            assert_eq!(ApprovalPolicy::parse(text), None, "{text}");
        }
    }

    #[test]
    fn the_refusal_names_the_way_to_approve() {
        let error = refusal(
            "remove",
            Sizes {
                total: Extent {
                    targets: 6000,
                    bytes: 3 << 30,
                },
                own: Extent {
                    targets: 10,
                    bytes: 20,
                },
            },
            Limits {
                targets: 5000,
                bytes: 0,
            },
            true,
            None,
        );
        assert_eq!(error.code(), ErrorCode::ApprovalRequired);
        assert_eq!(error.problem.as_deref(), Some("approval_required"));
        assert!(error.message.contains("(zone: free)"), "{}", error.message);
        assert!(
            error
                .message
                .contains("from 5000 targets a change needs approval")
        );
        assert!(error.message.contains("--approve"));
        assert_eq!(error.details["zone"], "free");
        assert_eq!(error.details["approve"]["env"]["NURT_APPROVE"], "1");
        assert_eq!(error.details["approve"]["option"]["approve"], true);
        assert_eq!(error.details["approve"]["flag"], "--approve");
        assert_eq!(error.details["targets"], 6000);
        assert_eq!(error.details["effect_targets"], 10);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
