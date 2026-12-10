// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-verify::stage::test::details
// Responsibility:   Fields of the header of a test run that depend on the comparison with earlier runs and on the output limits.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Fields of the header of a test run that are set when they have a value:
//! the comparison with an earlier run and the slowest tests.

use std::collections::HashMap;

use nurt_contracts::record::{TestResult, TestStatus};
use nurt_contracts::stage::ExecCtx;
use nurt_contracts::value::{Record, Value};

use super::launch::Shape;
use crate::iface::{EntryKind, StoredEntry, VerifyStore};

/// Runs of the same project that a run is compared with.
const COMPARE_DEPTH: usize = 20;

/// Comparison of a run with an earlier run of the same project.
#[derive(Debug, Default)]
pub(super) struct Comparison {
    /// Earlier run that shared the largest number of tests.
    pub(super) baseline: Option<String>,
    /// Tests that passed in the baseline and fail now.
    pub(super) regressions: Vec<String>,
    /// Tests that failed in the baseline and pass now.
    pub(super) fixed: Vec<String>,
}

/// Sets `baseline`, `regressions`, `fixed` and `slowest` of the header of a
/// run; a field without a value is not set.
pub(super) fn add_details(
    record: &mut Record,
    comparison: &Comparison,
    results: &[TestResult],
    shape: Shape,
) {
    if let Some(baseline) = &comparison.baseline {
        record.set("baseline", Value::Text(baseline.clone()));
    }
    if !comparison.regressions.is_empty() {
        record.set("regressions", text_list(&comparison.regressions));
    }
    if !comparison.fixed.is_empty() {
        record.set("fixed", text_list(&comparison.fixed));
    }
    if shape.slowest > 0 {
        let slowest = super::output::slowest(results, shape.slowest);
        if !slowest.is_empty() {
            record.set("slowest", text_list(&slowest));
        }
    }
}

/// Earlier runs of the same project, newest first.
pub(super) fn previous_runs(ctx: &ExecCtx, store: &dyn VerifyStore, dir: &str) -> Vec<StoredEntry> {
    let Ok(ids) = store.ids(ctx, EntryKind::TestRun) else {
        return Vec::new();
    };
    let mut runs = Vec::new();
    for id in ids {
        if runs.len() >= COMPARE_DEPTH {
            break;
        }
        if let Ok(Some(entry)) = store.load(ctx, EntryKind::TestRun, &id)
            && entry.header.get("cwd").and_then(Value::as_str) == Some(dir)
        {
            runs.push(entry);
        }
    }
    runs
}

/// Compares each result with the latest earlier result of the same test.
/// The baseline is the earlier run that shared the largest number of tests.
pub(super) fn compare(previous: &[StoredEntry], current: &[TestResult]) -> Comparison {
    let mut comparison = Comparison::default();
    let mut hits: HashMap<&str, usize> = HashMap::new();
    let statuses: Vec<HashMap<&str, Option<&str>>> = previous
        .iter()
        .map(|entry| {
            let mut known: HashMap<&str, Option<&str>> = HashMap::new();
            for record in &entry.items {
                if let Some(id) = record.get("id").and_then(Value::as_str) {
                    known
                        .entry(id)
                        .or_insert_with(|| record.get("status").and_then(Value::as_str));
                }
            }
            known
        })
        .collect();
    for case in current {
        for (entry, known) in previous.iter().zip(&statuses) {
            let Some(&earlier) = known.get(case.id.as_str()) else {
                continue;
            };
            *hits.entry(entry.id.as_str()).or_default() += 1;
            let now_failed = matches!(case.status, TestStatus::Failed | TestStatus::Error);
            if earlier == Some("passed") && now_failed {
                comparison.regressions.push(case.id.clone());
            }
            if matches!(earlier, Some("failed" | "error")) && case.status == TestStatus::Passed {
                comparison.fixed.push(case.id.clone());
            }
            break;
        }
    }
    comparison.baseline = previous
        .iter()
        .map(|entry| {
            (
                entry.id.as_str(),
                hits.get(entry.id.as_str()).copied().unwrap_or(0),
            )
        })
        .filter(|(_, count)| *count > 0)
        .max_by_key(|(_, count)| *count)
        .map(|(id, _)| id.to_owned());
    comparison
}

/// List of texts as a value.
fn text_list(items: &[String]) -> Value {
    Value::List(items.iter().cloned().map(Value::Text).collect())
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
