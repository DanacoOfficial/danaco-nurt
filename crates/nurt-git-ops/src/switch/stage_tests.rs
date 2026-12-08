// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-git-ops/src/switch/stage_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (stage_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use nurt_contracts::stage::{ArgValue, StageData};
use nurt_contracts::value::{Record, Value};
use nurt_git::apply::testjournal::{RecordingJournal, tree_state};
use nurt_git::testutil::{Fixture, RepoBuilder, test_ctx};

use super::*;

struct Run {
    records: Vec<Record>,
    changes: usize,
    notable: Vec<NotableEntry>,
}

fn fixture() -> Fixture {
    RepoBuilder::new()
        .file("a.txt", "one\n")
        .commit("first")
        .reference("refs/heads/side", "HEAD")
        .file("a.txt", "two\n")
        .file("b.txt", "b\n")
        .commit("second")
        .build()
}

fn args(root: &Path, pairs: &[(&str, Value)]) -> BoundArgs {
    let mut args = BoundArgs::new(COMMAND).with(
        "repo",
        ArgValue::Value(Value::Path(root.display().to_string())),
        false,
    );
    for (name, value) in pairs {
        args = args.with(*name, ArgValue::Value(value.clone()), false);
    }
    args
}

fn run(args: &BoundArgs, journal: &RecordingJournal) -> Result<Run> {
    let ctx = test_ctx();
    let stage = SwitchCommand;
    let effect = stage.as_effect().expect("effect stage");
    let plan = effect.plan(args, StageInput::none(), &ctx)?;
    let mut tx = journal.begin();
    let outcome = effect.apply(args, plan, &mut tx, &ctx)?;
    let changes = outcome.changes.len();
    let notable = outcome.notable.clone();
    let records = match outcome.output.data {
        StageData::Records(stream) => stream.collect::<Result<Vec<_>>>()?,
        _ => Vec::new(),
    };
    Box::new(tx).commit()?;
    Ok(Run {
        records,
        changes,
        notable,
    })
}

fn read(root: &Path, path: &str) -> Option<String> {
    std::fs::read_to_string(root.join(path)).ok()
}

#[test]
fn stage_switches_branch_and_undo_restores_the_state() {
    let fixture = fixture();
    let root = fixture.path();
    let before = tree_state(root);
    let journal = RecordingJournal::new();
    let done = run(
        &args(root, &[("branch", Value::Text("side".into()))]),
        &journal,
    )
    .expect("switch");
    assert_eq!(done.records.len(), 1);
    assert_eq!(done.changes, 2);
    assert_eq!(
        read(root, ".git/HEAD").as_deref(),
        Some("ref: refs/heads/side\n")
    );
    assert_eq!(read(root, "a.txt").as_deref(), Some("one\n"));
    assert_eq!(read(root, "b.txt"), None);
    journal.undo_last();
    assert_eq!(tree_state(root), before);
}

#[test]
fn stage_checkpoint_keeps_untracked_file_in_a_reference_undone_with_the_switch() {
    let fixture = fixture();
    let root = fixture.path();
    std::fs::write(root.join("notes.txt"), "draft\n").expect("write");
    let before = tree_state(root);
    let journal = RecordingJournal::new();
    run(
        &args(
            root,
            &[
                ("branch", Value::Text("side".into())),
                ("checkpoint", Value::Bool(true)),
            ],
        ),
        &journal,
    )
    .expect("switch");
    let reference = read(root, ".git/refs/nurt/checkpoints/cp-1").expect("checkpoint");
    let repo = fixture.open();
    let commit = ObjectId::from_hex(reference.trim().as_bytes()).expect("object id");
    let tree = repo
        .find_commit(commit)
        .expect("commit")
        .tree()
        .expect("tree");
    assert!(
        tree.lookup_entry_by_path("notes.txt")
            .expect("lookup")
            .is_some()
    );
    assert_eq!(read(root, "notes.txt").as_deref(), Some("draft\n"));
    journal.undo_last();
    assert_eq!(tree_state(root), before);
}

#[test]
fn stage_creates_branch_at_start_point_and_reports_detached_head() {
    let fixture = fixture();
    let root = fixture.path();
    let journal = RecordingJournal::new();
    run(
        &args(
            root,
            &[
                ("branch", Value::Text("topic".into())),
                ("create", Value::Bool(true)),
                ("start_point", Value::Text("side".into())),
            ],
        ),
        &journal,
    )
    .expect("create");
    assert_eq!(
        read(root, ".git/refs/heads/topic"),
        read(root, ".git/refs/heads/side")
    );
    let detached = run(
        &args(
            root,
            &[
                ("branch", Value::Text("main".into())),
                ("detach", Value::Bool(true)),
            ],
        ),
        &journal,
    )
    .expect("detach");
    assert!(
        detached
            .notable
            .iter()
            .any(|entry| entry.code == NotableCode::DetachedHead)
    );
    assert_eq!(read(root, ".git/HEAD"), read(root, ".git/refs/heads/main"));
}

#[test]
fn stage_rejects_start_point_without_create() {
    let fixture = fixture();
    let root = fixture.path();
    let ctx = test_ctx();
    let bound = args(
        root,
        &[
            ("branch", Value::Text("side".into())),
            ("start_point", Value::Text("main".into())),
        ],
    );
    let error = SwitchCommand
        .plan(&bound, StageInput::none(), &ctx)
        .expect_err("start point without create");
    assert_eq!(error.code(), ErrorCode::Arg);
    assert_eq!(
        error.data().problem.as_deref(),
        Some("start_point_without_create")
    );
}

#[test]
fn stage_refuses_local_change_before_anything_is_written() {
    let fixture = fixture();
    let root = fixture.path();
    std::fs::write(root.join("a.txt"), "local\n").expect("write");
    let before = tree_state(root);
    let journal = RecordingJournal::new();
    let error = run(
        &args(root, &[("branch", Value::Text("side".into()))]),
        &journal,
    )
    .err()
    .expect("dirty");
    assert_eq!(error.code(), ErrorCode::GitDirty);
    assert_eq!(tree_state(root), before);
}

#[test]
fn notable_kinds_become_report_entries() {
    let entries = notable_entries(&[
        Notable::at("filter_not_applied", "a.txt"),
        Notable {
            kind: "no_such_code".to_owned(),
            path: None,
        },
    ]);
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].code, NotableCode::FilterNotApplied);
    assert_eq!(entries[0].path.as_deref(), Some("a.txt"));
}

#[test]
fn descriptor_names_the_command() {
    let stage = SwitchCommand;
    assert_eq!(stage.descriptor().command, COMMAND);
    assert!(stage.as_effect().is_some());
    assert!(stage.as_read().is_none());
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
