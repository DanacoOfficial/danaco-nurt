// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-verify::stage::test::tests::reuse
// Responsibility:   Tests of the reuse of a stored run that passed (`test.run cache: true`).
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Tests of the reuse of a stored run that passed (`test.run cache: true`).

use super::super::launch::{Modes, Prepared, Request, prepare, with_reuse};
use super::super::reuse::find;
use super::*;
use crate::fingerprint;

/// Request of a project in `dir` that runs `make test` as a custom command.
fn request(dir: &Path, cache: bool) -> Request {
    Request {
        dir: dir.to_path_buf(),
        framework: None,
        targets: Vec::new(),
        filter: None,
        bail: false,
        only: Vec::new(),
        command: Some(vec!["make".to_owned(), "test".to_owned()]),
        coverage: false,
        coverage_file: None,
        timeout: std::time::Duration::from_secs(60),
        wait: None,
        shape: SHAPE,
        retry_of: None,
        modes: Modes {
            cache,
            ..Modes::default()
        },
    }
}

/// Prepared run of the request.
fn prepared(request: Request) -> Prepared {
    prepare(request).unwrap()
}

/// Stores a run of the custom command in `dir` with the fingerprint of the
/// code now in it, the given status and the given extra header fields.
fn store(state: &Path, id: &str, dir: &Path, status: &str, extra: &[(&str, Value)]) {
    let ctx = ctx(state);
    let code = fingerprint::compute(&ctx, dir, &[]).unwrap().id;
    let mut header = Record::from(TestRun {
        id: id.to_owned(),
        framework: TestFramework::Custom,
        cwd: PathValue::from(dir.to_string_lossy().as_ref()),
        command: vec!["make".to_owned(), "test".to_owned()],
        fingerprint: Some(code),
        ..TestRun::default()
    });
    header.set("status", Value::Text(status.to_owned()));
    for (name, value) in extra {
        header.set(name, value.clone());
    }
    let entry = StoredEntry {
        id: id.to_owned(),
        header,
        items: vec![Record::from(result(id, "t1", TestStatus::Passed, None))],
    };
    DirStore::new(state, 50)
        .save(EntryKind::TestRun, &entry)
        .unwrap();
}

/// A passed run of the same code and command is reused, and the answer names
/// it.
#[test]
fn a_passed_run_of_the_same_code_and_command_is_reused() {
    let state = tempfile::tempdir().unwrap();
    let project = tempfile::tempdir().unwrap();
    write(project.path(), "a.txt", "one");
    store(state.path(), "run-1", project.path(), "passed", &[]);
    let ctx = ctx(state.path());
    let found = find(&ctx, &prepared(request(project.path(), true)))
        .unwrap()
        .unwrap();
    assert_eq!(found.id, "run-1");
    assert_eq!(field(&found.header, "reused_from"), Some("run-1"));
    assert_eq!(found.items.len(), 1);
    let launched = with_reuse(&ctx, prepared(request(project.path(), true))).unwrap();
    assert!(launched.reuse.is_some());
}

/// Without `cache`, or when the code changed, nothing is reused.
#[test]
fn another_code_or_no_cache_reuses_nothing() {
    let state = tempfile::tempdir().unwrap();
    let project = tempfile::tempdir().unwrap();
    write(project.path(), "a.txt", "one");
    store(state.path(), "run-1", project.path(), "passed", &[]);
    let ctx = ctx(state.path());
    let plain = find(&ctx, &prepared(request(project.path(), false))).unwrap();
    assert!(plain.is_none());
    write(project.path(), "a.txt", "two");
    let changed = find(&ctx, &prepared(request(project.path(), true))).unwrap();
    assert!(changed.is_none());
}

/// A run that did not pass, a run with coverage and a run repeated more than
/// once are never reused.
#[test]
fn failed_covered_and_repeated_runs_are_not_reused() {
    let project = tempfile::tempdir().unwrap();
    write(project.path(), "a.txt", "one");
    let covered = Value::Map(Default::default());
    type Case<'a> = (&'a str, &'a str, Vec<(&'a str, Value)>);
    let cases: [Case<'_>; 3] = [
        ("run-1", "failed", Vec::new()),
        ("run-2", "passed", vec![("coverage", covered)]),
        ("run-3", "passed", vec![("repetitions", Value::Int(3))]),
    ];
    for (id, status, extra) in cases {
        let state = tempfile::tempdir().unwrap();
        store(state.path(), id, project.path(), status, &extra);
        let found = find(&ctx(state.path()), &prepared(request(project.path(), true))).unwrap();
        assert!(found.is_none(), "{id}");
    }
}

/// A call with another command, a filter or coverage finds nothing.
#[test]
fn another_command_filter_or_coverage_reuses_nothing() {
    let state = tempfile::tempdir().unwrap();
    let project = tempfile::tempdir().unwrap();
    write(project.path(), "a.txt", "one");
    store(state.path(), "run-1", project.path(), "passed", &[]);
    let ctx = ctx(state.path());
    let mut other = request(project.path(), true);
    other.command = Some(vec!["make".to_owned(), "check".to_owned()]);
    assert!(find(&ctx, &prepared(other)).unwrap().is_none());
    let mut filtered = request(project.path(), true);
    filtered.filter = Some("x".to_owned());
    assert!(find(&ctx, &prepared(filtered)).unwrap().is_none());
    let mut covered = request(project.path(), true);
    covered.coverage = true;
    assert!(find(&ctx, &prepared(covered)).unwrap().is_none());
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
