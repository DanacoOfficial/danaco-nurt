// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-git::init::tests
// Responsibility:   Tests of `git.init`: a new and an existing directory, a bare repository, the initial branch, the refusals and the rollback.
// Dependencies:     gix, nurt_contracts
// Author:           Danaco Official
// Version:          0.1.0, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

use std::path::{Path, PathBuf};

use nurt_contracts::error::{Error, ErrorCode};
use nurt_contracts::journal::RollbackReason;

use super::*;
use crate::testutil::{RecordingJournal, TestHost, open_isolated, test_ctx, test_ctx_with};

/// Runs the command in a transaction that commits on success and rolls back
/// on failure.
fn run_with(request: &InitRequest, ctx: &ExecCtx) -> Result<InitOutcome, Error> {
    let journal = RecordingJournal::new();
    let mut tx = journal.begin();
    let result = init(request, &mut *tx, ctx);
    match &result {
        Ok(_) => {
            tx.commit().expect("transaction commits");
        }
        Err(_) => {
            tx.rollback(RollbackReason::TargetFailed).expect("rollback");
        }
    }
    result
}

fn run(request: &InitRequest) -> Result<InitOutcome, Error> {
    run_with(request, &test_ctx())
}

/// Runs the command and rolls the transaction back, as undo does.
fn run_and_roll_back(request: &InitRequest) -> InitOutcome {
    let journal = RecordingJournal::new();
    let mut tx = journal.begin();
    let outcome = init(request, &mut *tx, &test_ctx()).expect("initialization succeeds");
    tx.rollback(RollbackReason::TargetFailed).expect("rollback");
    outcome
}

fn read(git_dir: &Path, relative: &str) -> String {
    std::fs::read_to_string(git_dir.join(relative))
        .unwrap_or_else(|failure| panic!("{relative}: {failure}"))
}

fn request_in(dir: &tempfile::TempDir) -> InitRequest {
    InitRequest::new(dir.path().join("repo"))
}

#[test]
fn new_directory_becomes_a_repository_with_a_working_tree() {
    let dir = tempfile::tempdir().expect("temporary directory");
    let request = request_in(&dir);
    let outcome = run(&request).expect("initialization succeeds");
    assert_eq!(outcome.git_dir, request.path.join(".git"));
    assert_eq!(outcome.created, request.path);
    assert_eq!(outcome.branch, "master");
    assert_eq!(read(&outcome.git_dir, "HEAD"), "ref: refs/heads/master\n");
    let config = read(&outcome.git_dir, "config");
    assert!(config.contains("bare = false"), "{config}");
    let repo = open_isolated(&request.path).expect("the repository opens");
    assert!(repo.workdir().is_some());
    assert!(repo.head().expect("HEAD reads").is_unborn());
}

#[test]
fn initial_branch_names_the_branch_of_head() {
    let dir = tempfile::tempdir().expect("temporary directory");
    let mut request = request_in(&dir);
    request.initial_branch = Some("main".to_owned());
    let outcome = run(&request).expect("initialization succeeds");
    assert_eq!(outcome.branch, "main");
    assert_eq!(read(&outcome.git_dir, "HEAD"), "ref: refs/heads/main\n");
}

#[test]
fn the_default_branch_comes_from_the_global_configuration() {
    let home = tempfile::tempdir().expect("temporary directory");
    std::fs::write(
        home.path().join(".gitconfig"),
        "[init]\n\tdefaultBranch = trunk\n",
    )
    .expect("configuration written");
    let ctx = test_ctx_with(TestHost::new(home.path()));
    let dir = tempfile::tempdir().expect("temporary directory");
    let outcome = run_with(&request_in(&dir), &ctx).expect("initialization succeeds");
    assert_eq!(outcome.branch, "trunk");
    assert_eq!(read(&outcome.git_dir, "HEAD"), "ref: refs/heads/trunk\n");
}

#[test]
fn the_requested_branch_wins_over_the_configuration() {
    let home = tempfile::tempdir().expect("temporary directory");
    std::fs::write(
        home.path().join(".gitconfig"),
        "[init]\n\tdefaultBranch = trunk\n",
    )
    .expect("configuration written");
    let ctx = test_ctx_with(TestHost::new(home.path()));
    let dir = tempfile::tempdir().expect("temporary directory");
    let mut request = request_in(&dir);
    request.initial_branch = Some("main".to_owned());
    let outcome = run_with(&request, &ctx).expect("initialization succeeds");
    assert_eq!(outcome.branch, "main");
}

#[test]
fn invalid_branch_names_are_refused_before_anything_is_created() {
    for name in ["HEAD", "-x", "a..b", "a b", "a~1"] {
        let dir = tempfile::tempdir().expect("temporary directory");
        let mut request = request_in(&dir);
        request.initial_branch = Some(name.to_owned());
        let error = run(&request).expect_err(name);
        assert_eq!(error.code(), ErrorCode::InvalidValue, "{name}");
        assert_eq!(
            error.problem.as_deref(),
            Some("invalid_branch_name"),
            "{name}"
        );
        assert!(!request.path.exists(), "{name}");
    }
}

#[test]
fn bare_repository_has_no_working_tree() {
    let dir = tempfile::tempdir().expect("temporary directory");
    let mut request = request_in(&dir);
    request.bare = true;
    request.initial_branch = Some("main".to_owned());
    let outcome = run(&request).expect("initialization succeeds");
    assert_eq!(outcome.git_dir, request.path);
    assert_eq!(outcome.created, request.path);
    assert_eq!(read(&request.path, "HEAD"), "ref: refs/heads/main\n");
    assert!(read(&request.path, "config").contains("bare = true"));
    assert!(!request.path.join(".git").exists());
    let repo = open_isolated(&request.path).expect("the repository opens");
    assert!(repo.workdir().is_none());
}

#[test]
fn bare_repository_is_refused_in_an_existing_path() {
    let dir = tempfile::tempdir().expect("temporary directory");
    let mut request = request_in(&dir);
    request.bare = true;
    std::fs::create_dir(&request.path).expect("directory created");
    let error = run(&request).expect_err("an existing path is refused");
    assert_eq!(error.code(), ErrorCode::Exists);
    assert_eq!(error.problem.as_deref(), Some("destination_exists"));
    assert_eq!(
        std::fs::read_dir(&request.path)
            .expect("directory reads")
            .count(),
        0
    );
}

#[test]
fn existing_directory_keeps_its_files_and_gets_a_repository() {
    let dir = tempfile::tempdir().expect("temporary directory");
    let request = request_in(&dir);
    std::fs::create_dir(&request.path).expect("directory created");
    std::fs::write(request.path.join("notes.txt"), "keep\n").expect("file written");
    let outcome = run(&request).expect("initialization succeeds");
    assert_eq!(outcome.git_dir, request.path.join(".git"));
    assert_eq!(outcome.created, request.path.join(".git"));
    assert_eq!(read(&request.path, "notes.txt"), "keep\n");
    assert_eq!(read(&outcome.git_dir, "HEAD"), "ref: refs/heads/master\n");
    let config = read(&outcome.git_dir, "config");
    assert!(config.contains("bare = false"), "{config}");
    assert!(config.contains("logallrefupdates = true"), "{config}");
    let repo = open_isolated(&request.path).expect("the repository opens");
    assert!(repo.workdir().is_some());
}

#[test]
fn existing_empty_directory_gets_a_repository() {
    let dir = tempfile::tempdir().expect("temporary directory");
    let request = request_in(&dir);
    std::fs::create_dir(&request.path).expect("directory created");
    let outcome = run(&request).expect("initialization succeeds");
    assert_eq!(outcome.created, request.path.join(".git"));
    assert!(open_isolated(&request.path).is_ok());
}

#[test]
fn directory_with_a_repository_is_refused() {
    let dir = tempfile::tempdir().expect("temporary directory");
    let request = request_in(&dir);
    run(&request).expect("the first initialization succeeds");
    let before = read(&request.path.join(".git"), "HEAD");
    let mut again = request.clone();
    again.initial_branch = Some("other".to_owned());
    let error = run(&again).expect_err("a second initialization is refused");
    assert_eq!(error.code(), ErrorCode::Exists);
    assert_eq!(error.problem.as_deref(), Some("already_repository"));
    assert_eq!(read(&request.path.join(".git"), "HEAD"), before);
}

#[test]
fn bare_repository_in_the_path_is_refused() {
    let dir = tempfile::tempdir().expect("temporary directory");
    let mut request = request_in(&dir);
    request.bare = true;
    run(&request).expect("the first initialization succeeds");
    request.bare = false;
    let error = run(&request).expect_err("a bare repository is a repository");
    assert_eq!(error.code(), ErrorCode::Exists);
    assert_eq!(error.problem.as_deref(), Some("already_repository"));
}

#[test]
fn missing_parent_is_not_found() {
    let dir = tempfile::tempdir().expect("temporary directory");
    let request = InitRequest::new(dir.path().join("missing").join("repo"));
    let error = run(&request).expect_err("a missing parent is refused");
    assert_eq!(error.code(), ErrorCode::NotFound);
    assert_eq!(error.problem.as_deref(), Some("parent_missing"));
}

#[test]
fn a_file_is_not_a_destination() {
    let dir = tempfile::tempdir().expect("temporary directory");
    let request = request_in(&dir);
    std::fs::write(&request.path, "file\n").expect("file written");
    let error = run(&request).expect_err("a file is refused");
    assert_eq!(error.code(), ErrorCode::Exists);
    assert_eq!(error.problem.as_deref(), Some("destination_not_directory"));
}

#[test]
fn rolling_back_removes_a_new_directory() {
    let dir = tempfile::tempdir().expect("temporary directory");
    let request = request_in(&dir);
    let outcome = run_and_roll_back(&request);
    assert_eq!(outcome.created, request.path);
    assert!(!request.path.exists());
}

#[test]
fn rolling_back_removes_only_the_repository_of_an_existing_directory() {
    let dir = tempfile::tempdir().expect("temporary directory");
    let request = request_in(&dir);
    std::fs::create_dir(&request.path).expect("directory created");
    std::fs::write(request.path.join("notes.txt"), "keep\n").expect("file written");
    let outcome = run_and_roll_back(&request);
    assert_eq!(outcome.created, request.path.join(".git"));
    assert!(!request.path.join(".git").exists());
    assert_eq!(read(&request.path, "notes.txt"), "keep\n");
}

#[test]
fn request_defaults_to_a_repository_with_a_working_tree() {
    let request = InitRequest::new(PathBuf::from("/work/app"));
    assert!(!request.bare);
    assert_eq!(request.initial_branch, None);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
