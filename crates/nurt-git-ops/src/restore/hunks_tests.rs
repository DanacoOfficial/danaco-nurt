// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-git-ops/src/restore/hunks_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (hunks_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use nurt_contracts::journal::MutationTx;
use nurt_git::apply::apply_plan;
use nurt_git::apply::testjournal::{RecordingJournal, tree_state};
use nurt_git::testutil::{Fixture, RepoBuilder};

use super::super::plan_restore;
use super::*;

/// Ten numbered lines; a change of the first and of the last line gives
/// two hunks of the canonical difference.
const LINES: &str = "1\n2\n3\n4\n5\n6\n7\n8\n9\n10\n";
const CHANGED: &str = "one\n2\n3\n4\n5\n6\n7\n8\n9\nten\n";

fn request(paths: &[&str], hunks: &[&str]) -> RestoreRequest {
    RestoreRequest {
        paths: paths.iter().map(|path| BString::from(*path)).collect(),
        source: None,
        staged: false,
        worktree: true,
        hunks: hunks.iter().map(|hunk| (*hunk).to_owned()).collect(),
    }
}

fn staged(paths: &[&str], hunks: &[&str]) -> RestoreRequest {
    let mut request = request(paths, hunks);
    request.staged = true;
    request.worktree = false;
    request
}

fn restore(fixture: &Fixture, journal: &RecordingJournal, request: &RestoreRequest) -> Result<()> {
    let repo = fixture.open();
    let ctx = ApplyContext::open(&repo)?;
    let plan = plan_restore(&ctx, request)?;
    let mut tx = journal.begin();
    apply_plan(&mut tx, &ctx, plan)?;
    Box::new(tx).commit()?;
    Ok(())
}

fn plan_error(fixture: &Fixture, request: &RestoreRequest) -> Error {
    let repo = fixture.open();
    let ctx = ApplyContext::open(&repo).expect("context");
    plan_restore(&ctx, request).expect_err("refused")
}

fn read(fixture: &Fixture, path: &str) -> Option<String> {
    std::fs::read_to_string(fixture.path().join(path)).ok()
}

fn index_text(fixture: &Fixture, path: &str) -> Option<String> {
    let repo = fixture.open();
    let index = repo.open_index().expect("index");
    let entry = index.entry_by_path(path.as_bytes().as_bstr())?;
    let blob = repo.find_blob(entry.id).expect("blob");
    Some(String::from_utf8_lossy(&blob.data).into_owned())
}

fn worktree_fixture() -> Fixture {
    RepoBuilder::new()
        .file("a.txt", LINES)
        .file("b.txt", "b\n")
        .commit("first")
        .worktree_file("a.txt", CHANGED)
        .build()
}

/// `HEAD` has [`CHANGED`]; the index and the working tree have
/// [`LINES`], so both hunks are staged changes of the index.
fn staged_fixture(journal: &RecordingJournal) -> Fixture {
    let fixture = RepoBuilder::new()
        .file("a.txt", LINES)
        .commit("first")
        .file("a.txt", CHANGED)
        .commit("second")
        .worktree_file("a.txt", LINES)
        .build();
    let mut older = request(&["a.txt"], &[]);
    older.source = Some("HEAD~1".to_owned());
    older.staged = true;
    restore(&fixture, journal, &older).expect("stage the older content");
    fixture
}

#[test]
fn worktree_hunk_is_taken_back_and_other_hunk_stays() {
    let fixture = worktree_fixture();
    let journal = RecordingJournal::new();
    restore(&fixture, &journal, &request(&["a.txt"], &["a.txt#2"])).expect("restore");
    assert_eq!(
        read(&fixture, "a.txt").as_deref(),
        Some("one\n2\n3\n4\n5\n6\n7\n8\n9\n10\n")
    );
    assert_eq!(index_text(&fixture, "a.txt").as_deref(), Some(LINES));
}

#[test]
fn all_worktree_hunks_restore_the_index_content() {
    let fixture = worktree_fixture();
    let journal = RecordingJournal::new();
    restore(
        &fixture,
        &journal,
        &request(&["."], &["a.txt#1", "a.txt#2"]),
    )
    .expect("restore");
    assert_eq!(read(&fixture, "a.txt").as_deref(), Some(LINES));
}

#[test]
fn deleted_worktree_file_comes_back_from_its_hunk() {
    let fixture = worktree_fixture();
    std::fs::remove_file(fixture.path().join("b.txt")).expect("remove");
    let journal = RecordingJournal::new();
    restore(&fixture, &journal, &request(&["b.txt"], &["b.txt#1"])).expect("restore");
    assert_eq!(read(&fixture, "b.txt").as_deref(), Some("b\n"));
}

#[test]
fn staged_hunk_is_taken_out_of_the_index_and_worktree_stays() {
    let journal = RecordingJournal::new();
    let fixture = staged_fixture(&journal);
    assert_eq!(index_text(&fixture, "a.txt").as_deref(), Some(LINES));
    restore(&fixture, &journal, &staged(&["a.txt"], &["a.txt#1"])).expect("restore");
    assert_eq!(
        index_text(&fixture, "a.txt").as_deref(),
        Some("one\n2\n3\n4\n5\n6\n7\n8\n9\n10\n")
    );
    assert_eq!(read(&fixture, "a.txt").as_deref(), Some(LINES));
}

#[test]
fn staged_new_file_leaves_the_index_when_its_hunk_is_taken_back() {
    let journal = RecordingJournal::new();
    let fixture = RepoBuilder::new()
        .file("a.txt", "a\n")
        .commit("first")
        .file("n.txt", "new\n")
        .commit("second")
        .reference("refs/heads/main", "HEAD~1")
        .build();
    restore(&fixture, &journal, &staged(&["n.txt"], &["n.txt#1"])).expect("restore");
    assert_eq!(index_text(&fixture, "n.txt"), None);
    assert_eq!(read(&fixture, "n.txt").as_deref(), Some("new\n"));
}

#[test]
fn hunks_refuse_a_source_and_both_sides() {
    let fixture = worktree_fixture();
    let mut with_source = request(&["a.txt"], &["a.txt#1"]);
    with_source.source = Some("HEAD".to_owned());
    let error = plan_error(&fixture, &with_source);
    assert_eq!(error.code(), ErrorCode::GitUnsupported);
    assert_eq!(error.data().problem.as_deref(), Some("hunks_source"));
    let mut both = request(&["a.txt"], &["a.txt#1"]);
    both.staged = true;
    let error = plan_error(&fixture, &both);
    assert_eq!(error.data().problem.as_deref(), Some("hunks_both"));
}

#[test]
fn hunk_outside_paths_is_refused() {
    let fixture = worktree_fixture();
    let error = plan_error(&fixture, &request(&["src", "a"], &["a.txt#1"]));
    assert_eq!(error.code(), ErrorCode::Arg);
    assert_eq!(error.data().problem.as_deref(), Some("hunk_outside_paths"));
    assert!(ensure_selected(&[BString::from("dir/")], BStr::new("dir/a.txt")).is_ok());
    assert!(ensure_selected(&[BString::from("dir")], BStr::new("dirx/a.txt")).is_err());
}

#[test]
fn missing_hunks_and_files_without_changes_are_reported() {
    let fixture = worktree_fixture();
    let error = plan_error(&fixture, &request(&["a.txt"], &["a.txt#3"]));
    assert_eq!(error.data().problem.as_deref(), Some("not_found"));
    let error = plan_error(&fixture, &request(&["b.txt"], &["b.txt#1"]));
    assert_eq!(error.data().problem.as_deref(), Some("not_found"));
    assert!(!error.data().next_steps.is_empty());
    let error = plan_error(&fixture, &request(&["new.txt"], &["new.txt#1"]));
    assert_eq!(error.data().problem.as_deref(), Some("not_found"));
    let error = plan_error(&fixture, &request(&["a.txt"], &["a.txt"]));
    assert_eq!(error.code(), ErrorCode::Arg);
}

#[test]
fn stale_fingerprint_stops_the_restoration() {
    let fixture = worktree_fixture();
    let error = plan_error(&fixture, &request(&["a.txt"], &["a.txt#1:000000"]));
    assert_eq!(error.data().problem.as_deref(), Some("changed"));
}

#[test]
fn undo_of_hunk_restoration_restores_the_local_change() {
    let fixture = worktree_fixture();
    let before = tree_state(fixture.path());
    let journal = RecordingJournal::new();
    restore(&fixture, &journal, &request(&["a.txt"], &["a.txt#1"])).expect("restore");
    assert_ne!(tree_state(fixture.path()), before);
    journal.undo_last();
    assert_eq!(tree_state(fixture.path()), before);
}

#[test]
fn index_modes_map_to_tree_kinds() {
    assert_eq!(kind_of(MODE_FILE), Some(EntryKind::Blob));
    assert_eq!(kind_of(MODE_EXECUTABLE), Some(EntryKind::BlobExecutable));
    assert_eq!(kind_of(MODE_LINK), Some(EntryKind::Link));
    assert_eq!(kind_of(0o160_000), None);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
