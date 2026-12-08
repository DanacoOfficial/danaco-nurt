// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-git-ops/src/restore/stage_tests.rs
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

fn fixture() -> Fixture {
    RepoBuilder::new()
        .file("a.txt", "one\n")
        .file("b.txt", "b\n")
        .commit("first")
        .file("a.txt", "two\n")
        .commit("second")
        .worktree_file("a.txt", "local\n")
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

fn paths(items: &[&str]) -> Value {
    Value::List(
        items
            .iter()
            .map(|item| Value::Path((*item).to_owned()))
            .collect(),
    )
}

fn run(args: &BoundArgs, journal: &RecordingJournal) -> Result<(Vec<Record>, usize)> {
    let ctx = test_ctx();
    let stage = RestoreCommand;
    let effect = stage.as_effect().expect("effect stage");
    let plan = effect.plan(args, StageInput::none(), &ctx)?;
    let mut tx = journal.begin();
    let outcome = effect.apply(args, plan, &mut tx, &ctx)?;
    let changes = outcome.changes.len();
    let records = match outcome.output.data {
        StageData::Records(stream) => stream.collect::<Result<Vec<_>>>()?,
        _ => Vec::new(),
    };
    Box::new(tx).commit()?;
    Ok((records, changes))
}

fn read(root: &Path, path: &str) -> Option<String> {
    std::fs::read_to_string(root.join(path)).ok()
}

#[test]
fn stage_restores_worktree_file_and_undo_brings_back_the_local_change() {
    let fixture = fixture();
    let root = fixture.path();
    let before = tree_state(root);
    let journal = RecordingJournal::new();
    let (records, changes) =
        run(&args(root, &[("paths", paths(&["a.txt"]))]), &journal).expect("restore");
    assert_eq!(records.len(), 1);
    assert_eq!(changes, 1);
    assert_eq!(read(root, "a.txt").as_deref(), Some("two\n"));
    journal.undo_last();
    assert_eq!(tree_state(root), before);
}

#[test]
fn stage_accepts_absolute_paths_and_a_source_revision() {
    let fixture = fixture();
    let root = fixture.path();
    let absolute = root.join("a.txt").display().to_string();
    let journal = RecordingJournal::new();
    run(
        &args(
            root,
            &[
                ("paths", paths(&[absolute.as_str()])),
                ("source", Value::Text("HEAD~1".into())),
            ],
        ),
        &journal,
    )
    .expect("restore");
    assert_eq!(read(root, "a.txt").as_deref(), Some("one\n"));
}

#[test]
fn stage_refuses_a_stale_state_token_and_accepts_the_current_one() {
    let fixture = fixture();
    let root = fixture.path();
    let journal = RecordingJournal::new();
    let stale = args(
        root,
        &[
            ("paths", paths(&["a.txt"])),
            ("expect_state", Value::Text("0".repeat(64))),
        ],
    );
    let error = run(&stale, &journal).expect_err("stale");
    assert_eq!(error.code(), ErrorCode::Stale);
    assert_eq!(read(root, "a.txt").as_deref(), Some("local\n"));
    let token = state_token(root).expect("token");
    let current = args(
        root,
        &[
            ("paths", paths(&["a.txt"])),
            ("expect_state", Value::Text(token)),
        ],
    );
    run(&current, &journal).expect("restore");
    assert_eq!(read(root, "a.txt").as_deref(), Some("two\n"));
}

#[test]
fn stage_checkpoint_keeps_the_discarded_change() {
    let fixture = fixture();
    let root = fixture.path();
    let before = tree_state(root);
    let journal = RecordingJournal::new();
    run(
        &args(
            root,
            &[
                ("paths", paths(&["a.txt"])),
                ("checkpoint", Value::Bool(true)),
            ],
        ),
        &journal,
    )
    .expect("restore");
    let reference = read(root, ".git/refs/nurt/checkpoints/cp-1").expect("checkpoint");
    let repo = fixture.open();
    let commit = gix::ObjectId::from_hex(reference.trim().as_bytes()).expect("object id");
    let tree = repo
        .find_commit(commit)
        .expect("commit")
        .tree()
        .expect("tree");
    let entry = tree
        .lookup_entry_by_path("a.txt")
        .expect("lookup")
        .expect("entry");
    let blob = repo.find_blob(entry.object_id()).expect("blob");
    assert_eq!(blob.data.as_slice(), b"local\n");
    journal.undo_last();
    assert_eq!(tree_state(root), before);
}

#[test]
fn stage_restores_selected_hunk() {
    let fixture = RepoBuilder::new()
        .file("a.txt", "1\n2\n3\n4\n5\n6\n7\n8\n9\n10\n")
        .commit("first")
        .worktree_file("a.txt", "one\n2\n3\n4\n5\n6\n7\n8\n9\nten\n")
        .build();
    let root = fixture.path();
    let journal = RecordingJournal::new();
    run(
        &args(
            root,
            &[
                ("paths", paths(&["a.txt"])),
                ("hunks", Value::List(vec![Value::Text("a.txt#1".into())])),
            ],
        ),
        &journal,
    )
    .expect("restore");
    assert_eq!(
        read(root, "a.txt").as_deref(),
        Some("1\n2\n3\n4\n5\n6\n7\n8\n9\nten\n")
    );
}

#[test]
fn worktree_is_restored_unless_turned_off() {
    let root = Path::new("/r");
    let defaults = request_of(&args(root, &[("paths", paths(&["a"]))]), root).expect("request");
    assert!(defaults.worktree);
    assert!(!defaults.staged);
    let staged = request_of(
        &args(
            root,
            &[
                ("paths", paths(&["a"])),
                ("staged", Value::Bool(true)),
                ("worktree", Value::Bool(false)),
            ],
        ),
        root,
    )
    .expect("request");
    assert!(staged.staged);
    assert!(!staged.worktree);
}

#[test]
fn staged_alone_leaves_the_working_tree_alone() {
    let root = Path::new("/r");
    let only_index = request_of(
        &args(
            root,
            &[("paths", paths(&["a"])), ("staged", Value::Bool(true))],
        ),
        root,
    )
    .expect("request");
    assert!(only_index.staged);
    assert!(!only_index.worktree);
    let both = request_of(
        &args(
            root,
            &[
                ("paths", paths(&["a"])),
                ("staged", Value::Bool(true)),
                ("worktree", Value::Bool(true)),
            ],
        ),
        root,
    )
    .expect("request");
    assert!(both.staged && both.worktree);
}

#[test]
fn absolute_paths_outside_the_root_are_refused() {
    let root = &nurt_testkit::paths::abs_path("/r/repo");
    assert_eq!(
        relative_path(root, nurt_testkit::paths::abs("/r/repo/src/a.txt").as_str())
            .expect("inside"),
        "src/a.txt"
    );
    assert_eq!(
        relative_path(root, nurt_testkit::paths::abs("/r/repo").as_str()).expect("root"),
        "."
    );
    assert_eq!(relative_path(root, "*.txt").expect("pattern"), "*.txt");
    let error = relative_path(root, nurt_testkit::paths::abs("/elsewhere/a.txt").as_str())
        .expect_err("outside");
    assert_eq!(error.code(), ErrorCode::InvalidValue);
    assert_eq!(error.data().problem.as_deref(), Some("outside_repository"));
}

#[test]
fn parent_components_of_absolute_paths_are_resolved_not_dropped() {
    let root = &nurt_testkit::paths::abs_path("/r/repo");
    assert_eq!(
        relative_path(
            root,
            nurt_testkit::paths::abs("/r/repo/sub/../a.txt").as_str()
        )
        .expect("inside"),
        "a.txt"
    );
    let error = relative_path(
        root,
        nurt_testkit::paths::abs("/r/repo/../other/a.txt").as_str(),
    )
    .expect_err("outside");
    assert_eq!(error.data().problem.as_deref(), Some("outside_repository"));
}

#[test]
fn descriptor_names_the_command() {
    let stage = RestoreCommand;
    assert_eq!(stage.descriptor().command, COMMAND);
    assert!(stage.as_effect().is_some());
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
