// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-core/tests/engine_approval.rs
// Responsibility:   Thresholds of a large change through the engine: the change is applied and the report shows the threshold.
// Dependencies:     nurt_contracts, nurt_testkit, serde_json, support
// Author:           Danaco Official
// Version:          0.1.10, 2026-11-30
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Thresholds of a large change through the engine.
//!
//! The configuration of the tests lowers `scope.approve_targets` to three
//! targets. A call that removes three files is applied without approval and
//! its report gets the entry `target_count_high`.

// Tests stop at the first unexpected value by unwrapping or panicking.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use nurt_contracts::bound::BoundDocument;
use nurt_contracts::envelope::RequestOptions;
use nurt_contracts::report::{Notable, Report, ReportStatus};
use serde_json::json;
use support::{
    FILES, Programs, exists, find_stage, remove_stage, run_with, standard_programs,
    world_configured,
};

const THRESHOLD: &str = "[scope]\napprove_targets = 3\n";
const REMOVE_ALL: &str = "find /data |> remove";

fn approving(approve: Option<bool>) -> RequestOptions {
    RequestOptions {
        approve,
        ..RequestOptions::default()
    }
}

/// Whether the report has the entry `target_count_high`.
fn reports_the_threshold(report: &Report) -> bool {
    report
        .notable
        .iter()
        .any(|note| note.code == Notable::TargetCountHigh)
}

/// A large change is applied without approval and the report shows it.
#[test]
fn a_large_change_is_applied_and_reported() {
    let world = world_configured(standard_programs(), THRESHOLD);
    let response = run_with(&world, REMOVE_ALL, approving(None));
    let report = &response.report;
    assert_eq!(report.status, ReportStatus::Ok, "{:?}", report.error);
    assert!(report.error.is_none());
    assert!(reports_the_threshold(report), "{:?}", report.notable);
    for (path, _) in FILES {
        assert!(!exists(&world, path), "{path}");
    }
}

/// The call option `approve` changes nothing for a large change.
#[test]
fn the_call_with_the_approval_applies_the_change() {
    let world = world_configured(standard_programs(), THRESHOLD);
    let response = run_with(&world, REMOVE_ALL, approving(Some(true)));
    let report = &response.report;
    assert_eq!(report.status, ReportStatus::Ok, "{:?}", report.error);
    assert!(report.error.is_none());
    assert!(report.op.is_some());
    for (path, _) in FILES {
        assert!(!exists(&world, path), "{path}");
    }
    assert_eq!(world.log.committed().len(), 1);
}

/// A change below the threshold has no entry of the threshold.
#[test]
fn a_change_below_the_threshold_is_applied_without_approval() {
    let world = world_configured(
        standard_programs(),
        "[scope]\napprove_targets = 4\napprove_bytes = 0\n",
    );
    let response = run_with(&world, REMOVE_ALL, approving(None));
    assert_eq!(response.report.status, ReportStatus::Ok);
    assert!(!exists(&world, FILES[0].0));
    assert!(!reports_the_threshold(&response.report));
}

/// The effects of a script are summed; the third reaches the threshold.
#[test]
fn the_effects_of_a_script_are_summed() {
    // Three pipelines remove one file each: no effect reaches three targets,
    // the script does with the third.
    const SCRIPT: &str = "three removals in a script";
    let pipelines: Vec<_> = FILES
        .iter()
        .map(|(_, size)| {
            json!({"t": "pipeline", "head": find_stage(),
                   "stages": [{
                       "t": "stage", "name": "filter", "effect": "read", "phase": "transform",
                       "args": [{"name": "condition", "value": {
                           "t": "bin", "op": "==",
                           "l": {"t": "field", "name": "size"},
                           "r": {"t": "int", "v": size}
                       }}]
                   }, remove_stage()]})
        })
        .collect();
    let bound: BoundDocument = serde_json::from_value(json!({
        "nurt": "1.0", "bound": "1.0", "catalog_rev": "cat-1", "corr_rev": "corr-1",
        "program": {"statements": pipelines}
    }))
    .unwrap();
    let world = world_configured(Programs::default().with(SCRIPT, bound), THRESHOLD);
    let options = RequestOptions {
        script: Some(true),
        ..RequestOptions::default()
    };
    let response = run_with(&world, SCRIPT, options);
    let report = &response.report;
    assert_eq!(report.status, ReportStatus::Ok, "{:?}", report.error);
    assert!(reports_the_threshold(report), "{:?}", report.notable);
    for (path, _) in FILES {
        assert!(!exists(&world, path), "{path}");
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
