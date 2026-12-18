// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-verify::stage::test::tests::selection
// Responsibility:   Tests of the choice of the affected packages of a test run.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Tests of the choice of the affected packages of a test run.

use super::super::launch::{Modes, Prepared, Request, prepare};
use super::super::selection::{Chosen, choose};
use super::*;
use crate::test::Framework;

/// Request of a project in `dir` with the given framework and options.
fn request(dir: &Path, framework: Framework, affected: bool) -> Request {
    Request {
        dir: dir.to_path_buf(),
        framework: Some(framework),
        targets: Vec::new(),
        filter: None,
        bail: false,
        only: Vec::new(),
        command: None,
        coverage: false,
        coverage_file: None,
        timeout: std::time::Duration::from_secs(60),
        wait: None,
        shape: SHAPE,
        retry_of: None,
        modes: Modes {
            affected,
            ..Modes::default()
        },
    }
}

/// Run prepared from a request that names its framework.
fn prepared(request: Request) -> Prepared {
    prepare(request).unwrap()
}

/// A run that did not ask for `affected` has no choice.
#[test]
fn a_run_without_affected_has_no_choice() {
    let state = tempfile::tempdir().unwrap();
    let project = tempfile::tempdir().unwrap();
    let run = prepared(request(project.path(), Framework::Cargo, false));
    assert_eq!(choose(&ctx(state.path()), &run).unwrap(), None);
}

/// A framework other than `cargo`, and a replaced command, run all the tests.
#[test]
fn other_frameworks_and_commands_run_all_the_tests() {
    let state = tempfile::tempdir().unwrap();
    let project = tempfile::tempdir().unwrap();
    let ctx = ctx(state.path());
    let go = choose(
        &ctx,
        &prepared(request(project.path(), Framework::Go, true)),
    )
    .unwrap()
    .unwrap();
    assert_eq!(go.reason.as_deref(), Some("framework_unsupported"));
    let mut with_command = request(project.path(), Framework::Cargo, true);
    with_command.command = Some(vec!["make".to_owned(), "test".to_owned()]);
    let custom = choose(&ctx, &prepared(with_command)).unwrap().unwrap();
    assert_eq!(custom.reason.as_deref(), Some("framework_unsupported"));
    let record = go.record();
    assert_eq!(record.mode, "all");
    assert!(record.packages.is_empty());
}

/// Without repository queries the changed files are unknown.
#[test]
fn a_context_without_repository_queries_runs_all_the_tests() {
    let state = tempfile::tempdir().unwrap();
    let project = tempfile::tempdir().unwrap();
    let run = prepared(request(project.path(), Framework::Cargo, true));
    let chosen = choose(&ctx(state.path()), &run).unwrap().unwrap();
    assert_eq!(chosen.reason.as_deref(), Some("not_a_repository"));
}

/// The header of a run records the choice of the packages.
#[test]
fn the_header_records_the_selected_packages() {
    let state = tempfile::tempdir().unwrap();
    let project = tempfile::tempdir().unwrap();
    let mut run = spec("run-1", "go", project.path());
    run.selection = Some(Chosen {
        packages: vec!["a".to_owned(), "b".to_owned()],
        skipped: 3,
        reason: None,
    });
    let outcome = tool_result(project.path(), 0, &go_output("pass"));
    let finished = finish(&ctx(state.path()), &run, &outcome).unwrap();
    let Some(Value::Map(selection)) = finished.header.get("selection") else {
        panic!("the header has a selection");
    };
    assert_eq!(selection.get("mode"), Some(&text("affected")));
    assert_eq!(selection.get("skipped_packages"), Some(&Value::Int(3)));
    assert_eq!(
        selection.get("packages"),
        Some(&Value::List(vec![text("a"), text("b")]))
    );
    assert!(selection.get("reason").is_none());
    let plain = spec("run-2", "go", project.path());
    let finished = finish(&ctx(state.path()), &plain, &outcome).unwrap();
    assert!(finished.header.get("selection").is_none());
}

/// The packages belong to the key of the history of times, and a stored spec
/// without them is read.
#[test]
fn the_packages_are_part_of_the_history_key() {
    let project = tempfile::tempdir().unwrap();
    let whole = spec("run-1", "cargo", project.path());
    let mut some = whole.clone();
    some.packages = vec!["a".to_owned()];
    let mut other = whole.clone();
    other.packages = vec!["b".to_owned()];
    assert_ne!(some.history_key(), whole.history_key());
    assert_ne!(some.history_key(), other.history_key());
    let mut stored = serde_json::to_value(&whole).unwrap();
    let fields = stored.as_object_mut().unwrap();
    fields.remove("packages");
    fields.remove("selection");
    let read: RunSpec = serde_json::from_value(stored).unwrap();
    assert!(read.packages.is_empty() && read.selection.is_none());
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
