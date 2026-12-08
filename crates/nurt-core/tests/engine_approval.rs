// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-core/tests/engine_approval.rs
// Responsibility:   Approval of large changes through the engine: the plan is returned, nothing changes, the approved call applies.
// Dependencies:     nurt_contracts, nurt_testkit, serde_json, support
// Author:           Danaco Official
// Version:          0.1.8, 2026-11-30
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Approval of large changes through the engine.
//!
//! The configuration of the tests lowers `scope.approve_targets` to three
//! targets. A call that removes three files is returned as a plan, with the
//! error `E_APPROVAL_REQUIRED`, and changes nothing; the same call with the
//! option `approve` applies it.

// Tests stop at the first unexpected value by unwrapping or panicking.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use nurt_contracts::bound::BoundDocument;
use nurt_contracts::envelope::RequestOptions;
use nurt_contracts::error::ErrorCode;
use nurt_contracts::report::ReportStatus;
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

fn nothing_changed(world: &support::World) {
    for (path, _) in FILES {
        assert!(exists(world, path), "{path}");
    }
    assert!(world.journal.committed().is_empty());
}

#[test]
fn a_large_change_is_returned_as_a_plan_and_changes_nothing() {
    let world = world_configured(standard_programs(), THRESHOLD);
    let response = run_with(&world, REMOVE_ALL, approving(None));
    let report = &response.report;
    assert_eq!(report.status, ReportStatus::Planned, "{:?}", report.error);
    let error = report.error.as_ref().expect("the plan carries the error");
    assert_eq!(error.code(), ErrorCode::ApprovalRequired);
    assert_eq!(error.problem.as_deref(), Some("approval_required"));
    assert_eq!(error.details["approve"]["option"]["approve"], true);
    assert_eq!(error.details["approve"]["flag"], "--approve");
    assert_eq!(report.changes.len(), 3, "the plan lists the changes");
    assert!(report.op.is_none());
    nothing_changed(&world);
}

#[test]
fn the_error_holds_the_same_program_as_the_fix() {
    let world = world_configured(standard_programs(), THRESHOLD);
    let response = run_with(&world, REMOVE_ALL, approving(None));
    let error = response.report.error.as_ref().unwrap();
    assert_eq!(error.fix, vec![REMOVE_ALL.to_owned()]);
}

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
    assert_eq!(world.journal.committed().len(), 1);
}

#[test]
fn an_explicit_refusal_of_the_approval_returns_the_plan() {
    let world = world_configured(standard_programs(), THRESHOLD);
    let response = run_with(&world, REMOVE_ALL, approving(Some(false)));
    assert_eq!(response.report.status, ReportStatus::Planned);
    nothing_changed(&world);
}

#[test]
fn a_change_below_the_threshold_is_applied_without_approval() {
    let world = world_configured(
        standard_programs(),
        "[scope]\napprove_targets = 4\napprove_bytes = 0\n",
    );
    let response = run_with(&world, REMOVE_ALL, approving(None));
    assert_eq!(response.report.status, ReportStatus::Ok);
    assert!(!exists(&world, FILES[0].0));
}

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
    let error = response
        .report
        .error
        .as_ref()
        .expect("the third effect needs approval");
    assert_eq!(error.code(), ErrorCode::ApprovalRequired);
    assert_eq!(error.details["targets"], 3);
    assert!(!exists(&world, FILES[0].0), "the first effect was applied");
    assert!(!exists(&world, FILES[1].0), "the second effect was applied");
    assert!(exists(&world, FILES[2].0), "the third was only planned");
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
