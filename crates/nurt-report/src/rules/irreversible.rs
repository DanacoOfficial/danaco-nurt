// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-report::rules::irreversible
// Responsibility:   Collection of the reasons that make an effect irreversible.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Collection of the reasons that make an effect irreversible.
//!
//! Reasons come from three places: the `irreversible` field of each change,
//! the entries reported by commands and the entries recorded by the log
//! for the operation. The report lists each reason once per target; the
//! field is absent when no reason was collected.

use nurt_contracts::report::{Irreversible, IrreversibleEntry};

use super::hits::{Collected, Hits, combine_counts, many_targets, raw_paths};
use crate::assemble::TargetChange;

/// Collects the irreversible effects of an operation.
///
/// Changes that carry a reason produce one entry per target; a reason shared
/// by more than [`ENTRIES_PER_CODE`](super::ENTRIES_PER_CODE) targets
/// produces one entry with the number of targets and their common directory.
/// Entries with the same reason and path are merged into one with the sum
/// of their counts when their description is the same or only one of them has
/// one; entries with different descriptions stay separate. The result follows the declaration order of the
/// reasons, then the path, then the detail; it is empty when the effect is
/// fully reversible.
#[must_use]
pub fn collect_irreversible(
    changes: &[TargetChange],
    reported: impl IntoIterator<Item = IrreversibleEntry>,
) -> Vec<IrreversibleEntry> {
    let mut by_reason: Vec<(Irreversible, Hits)> = Vec::new();
    for target in changes {
        let Some(reason) = target.change.irreversible else {
            continue;
        };
        let entry = match by_reason.iter().position(|(known, _)| *known == reason) {
            Some(index) => by_reason.get_mut(index),
            None => {
                by_reason.push((reason, Hits::default()));
                by_reason.last_mut()
            }
        };
        if let Some((_, hits)) = entry {
            hits.push(target.change.path.as_str(), None, || None);
        }
    }
    let mut entries: Vec<IrreversibleEntry> = by_reason
        .into_iter()
        .flat_map(|(reason, hits)| entries_for(reason, hits))
        .collect();
    let raw = raw_paths(changes);
    if !raw.is_empty() {
        for entry in &mut entries {
            entry.raw_path = entry
                .path
                .as_deref()
                .and_then(|path| raw.get(path))
                .map(|bytes| (*bytes).clone());
        }
    }
    entries.extend(reported);
    entries.sort_by(|left, right| merge_key(left).cmp(&merge_key(right)));
    let mut merged: Vec<IrreversibleEntry> = Vec::with_capacity(entries.len());
    for entry in entries {
        match merged.last_mut() {
            Some(last) if same_effect(last, &entry) => {
                last.count = combine_counts(last.count, entry.count);
                if last.detail.is_none() {
                    last.detail = entry.detail;
                }
                if last.raw_path.is_none() {
                    last.raw_path = entry.raw_path;
                }
            }
            _ => merged.push(entry),
        }
    }
    drop_covered_totals(&mut merged);
    merged
}

/// Removes the entry of a reason that gives only a number of targets when the
/// entries with a path of the same reason already name that many targets: the
/// target of `erase` is described by the plan as a whole and by the log
/// one by one, and the report keeps the description of each target.
fn drop_covered_totals(entries: &mut Vec<IrreversibleEntry>) {
    let named = |reason: Irreversible, entries: &[IrreversibleEntry]| -> u64 {
        entries
            .iter()
            .filter(|entry| entry.reason == reason && entry.path.is_some())
            .map(|entry| entry.count.unwrap_or(1))
            .fold(0, u64::saturating_add)
    };
    let covered: Vec<bool> = entries
        .iter()
        .map(|entry| {
            entry.path.is_none()
                && entry
                    .count
                    .is_some_and(|count| named(entry.reason, entries) >= count)
        })
        .collect();
    let mut flags = covered.into_iter();
    entries.retain(|_| !flags.next().unwrap_or(false));
}

/// Whether two entries describe the same effect: the same reason and path,
/// and either the same description or a description on one of them only. The
/// entry of a change names the target without a description while the entry
/// of the log describes it, so that one target is reported once.
fn same_effect(left: &IrreversibleEntry, right: &IrreversibleEntry) -> bool {
    left.reason == right.reason
        && left.path == right.path
        && (left.detail.is_none() || right.detail.is_none() || left.detail == right.detail)
}

/// Returns the entries of an irreversible reason from the collected hits.
fn entries_for(reason: Irreversible, hits: Hits) -> Vec<IrreversibleEntry> {
    match hits.collect() {
        Collected::Each(list) => list
            .into_iter()
            .map(|hit| IrreversibleEntry {
                path: Some(hit.path),
                ..IrreversibleEntry::new(reason)
            })
            .collect(),
        Collected::Many { total, ancestor } => vec![IrreversibleEntry {
            path: ancestor,
            count: Some(total),
            detail: Some(many_targets(total)),
            ..IrreversibleEntry::new(reason)
        }],
    }
}

/// Returns the key that orders and merges the entries.
fn merge_key(entry: &IrreversibleEntry) -> (usize, Option<&str>, Option<&str>) {
    (
        reason_rank(entry.reason),
        entry.path.as_deref(),
        entry.detail.as_deref(),
    )
}

/// Returns the position of the reason in the order of reasons.
fn reason_rank(reason: Irreversible) -> usize {
    Irreversible::ALL
        .iter()
        .position(|candidate| *candidate == reason)
        .unwrap_or(Irreversible::ALL.len())
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
