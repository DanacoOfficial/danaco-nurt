// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-trash::undo::strict_merge
// Responsibility:   The strict merge of on_conflict merge and the report of the files an undo merged.
// Dependencies:     nurt_contracts, sha2
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-19
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The strict merge of `on_conflict: merge` and the report of a merge.
//!
//! `on_conflict: force` merges the text of a file that changed after the
//! operation and overwrites every other difference. `on_conflict: merge`
//! accepts only the differences that the merge resolves: a text file whose
//! later changes do not touch the changes of the operation, or a later entry
//! that left the content as the log recorded it. Every other difference (a
//! removed or replaced entry, a later change of attributes, a later rename)
//! refuses the undo and nothing changes.

use std::collections::HashSet;

use nurt_contracts::error::Result;
use nurt_contracts::fs::ContentHash;
use nurt_contracts::log::{Conflict, ConflictKind, HunkInfo, MergedItem, OpId, TargetPath};
use sha2::{Digest, Sha256};

use super::{MergeReport, Plan, View, later_changes, plan_merge};
use crate::conflict::{Refusal, Refused, TargetProbe};
use crate::merge::Detailed;

/// Largest number of hunks a merged file lists per side.
const LISTED_HUNKS: usize = 50;

/// Conflict behaviour offered by the fixes of a conflict.
const FORCE: &str = "on_conflict: force";

/// Conflict behaviour of the strict merge.
const MERGE: &str = "on_conflict: merge";

/// Describes the merge of one file: the hunks undone and kept and the hashes
/// of the content before and after it.
pub(super) fn merged_item(
    op: OpId,
    path: &TargetPath,
    current: &[u8],
    content: &[u8],
    detailed: Detailed,
) -> MergedItem {
    let mut truncated = false;
    let mut listed = |mut hunks: Vec<HunkInfo>| {
        if hunks.len() > LISTED_HUNKS {
            hunks.truncate(LISTED_HUNKS);
            truncated = true;
        }
        hunks
    };
    let undone = listed(detailed.undone);
    let kept = listed(detailed.kept);
    MergedItem {
        op,
        path: path.clone(),
        encoding: Some("utf-8".to_owned()),
        line_ending: line_ending(current),
        undone,
        kept,
        skipped: Vec::new(),
        truncated,
        hash_before: Some(hash(current)),
        hash_after: Some(hash(content)),
    }
}

/// The files of the plan whose changes are merged, in the order of the plan.
pub(super) fn items(plan: &Plan) -> Vec<MergedItem> {
    plan.items
        .iter()
        .filter_map(|planned| plan.merged.get(&(planned.op, planned.item.target.index)))
        .map(|merged| merged.item.clone())
        .collect()
}

/// The differences that `on_conflict: merge` refuses beyond those the merge
/// itself refused: a later entry that did more than change the content, and
/// any difference that is no change of text content which the merge resolved.
pub(super) fn strict_gate<S>(
    store: &S,
    view: &View,
    plan: &Plan,
    conflicts: &[Conflict],
    report: &MergeReport,
) -> Result<Vec<Refused>>
where
    S: TargetProbe + ?Sized,
{
    let later = later_changes(store, view, plan)?;
    let refused: HashSet<(OpId, &TargetPath)> = report
        .refused
        .iter()
        .map(|found| (found.op, &found.path))
        .collect();
    let mut seen: HashSet<(OpId, &TargetPath)> = HashSet::new();
    let mut found = Vec::new();
    for difference in conflicts {
        let place = (difference.op, &difference.path);
        if refused.contains(&place) || !seen.insert(place) {
            continue;
        }
        let refuse = |reason| Refused {
            op: difference.op,
            path: difference.path.clone(),
            reason,
        };
        if matches!(difference.kind, ConflictKind::LaterEntry { .. }) {
            let key = store.item_key(&difference.path)?;
            if let Some(&beyond) = later
                .beyond_content
                .get(&key)
                .filter(|&&beyond| beyond > difference.op)
            {
                found.push(refuse(Refusal::LaterEntryBeyondContent(beyond)));
                continue;
            }
            if difference.actual == difference.expected {
                continue;
            }
        }
        if !merged_at(plan, report, difference.op, &difference.path) {
            found.push(refuse(Refusal::NotContentChange(difference.kind.clone())));
        }
    }
    Ok(found)
}

/// The fixes of a conflict with the strict merge offered first, when the
/// merge resolves every difference of the plan; the fixes unchanged
/// otherwise, also when the content cannot be read.
pub(super) fn offer_merge<S>(
    store: &S,
    view: &View,
    plan: &Plan,
    conflicts: &[Conflict],
) -> Vec<String>
where
    S: TargetProbe + ?Sized,
{
    let resolved = plan_merge(store, plan, conflicts).is_ok_and(|report| {
        !report.merged.is_empty()
            && report.refused.is_empty()
            && strict_gate(store, view, plan, conflicts, &report)
                .is_ok_and(|refused| refused.is_empty())
    });
    if !resolved {
        return plan.fixes.clone();
    }
    plan.fixes
        .iter()
        .filter(|fix| fix.contains(FORCE))
        .map(|fix| fix.replace(FORCE, MERGE))
        .chain(plan.fixes.iter().cloned())
        .collect()
}

/// Whether the merge resolved the item `path` of the entry `op`.
fn merged_at(plan: &Plan, report: &MergeReport, op: OpId, path: &TargetPath) -> bool {
    plan.items.iter().any(|planned| {
        planned.op == op
            && &planned.item.target.path == path
            && report.merged.contains_key(&(op, planned.item.target.index))
    })
}

/// Line endings of a text: `lf`, `crlf` or `mixed`; none without a line end.
fn line_ending(text: &[u8]) -> Option<String> {
    let ends = text.iter().filter(|&&byte| byte == b'\n').count();
    let crlf = text.windows(2).filter(|pair| pair == b"\r\n").count();
    let name = match (ends, crlf) {
        (0, _) => return None,
        (_, 0) => "lf",
        (all, crlf) if all == crlf => "crlf",
        _ => "mixed",
    };
    Some(name.to_owned())
}

/// SHA-256 of a content.
fn hash(bytes: &[u8]) -> ContentHash {
    ContentHash(Sha256::digest(bytes).into())
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
