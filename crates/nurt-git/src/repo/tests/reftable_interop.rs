// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-git::repo::tests::reftable_interop
// Responsibility:   Tests of the reftable storage against the program `git`: the tables of Git are read and the tables written here are read by Git.
// Dependencies:     crate::testutil
// Author:           Danaco Official
// Version:          0.1.11, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Tests of the reftable storage against the program `git`.
//!
//! A test is skipped when `git` is not installed or is too old to create a
//! repository with the reftable storage (`git init --ref-format=reftable`).

#![allow(clippy::unwrap_used, reason = "a failed step must fail the test")]

use std::path::Path;
use std::process::Command;

use crate::repo::GitRepo;
use crate::testutil::test_ctx;

/// Runs `git` in `dir`; `None` when the program cannot be started or fails.
#[allow(
    clippy::disallowed_methods,
    reason = "the interoperability test runs the git program itself"
)]
fn git(dir: &Path, args: &[&str]) -> Option<String> {
    let output = Command::new("git")
        .args([
            "-c",
            "user.name=Danaco",
            "-c",
            "user.email=support@danaco-group.pl",
        ])
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .output()
        .ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

/// A repository that `git` made with the reftable storage and two commits,
/// the branch `topic` and an annotated tag; `None` when `git` cannot.
fn git_repository() -> Option<tempfile::TempDir> {
    let dir = tempfile::tempdir().unwrap();
    git(
        dir.path(),
        &["init", "-q", "-b", "main", "--ref-format=reftable", "."],
    )?;
    git(dir.path(), &["config", "user.name", "Danaco"])?;
    git(
        dir.path(),
        &["config", "user.email", "support@danaco-group.pl"],
    )?;
    std::fs::write(dir.path().join("a.txt"), "1\n").unwrap();
    git(dir.path(), &["add", "a.txt"])?;
    git(dir.path(), &["commit", "-q", "-m", "one"])?;
    git(dir.path(), &["branch", "topic"])?;
    git(dir.path(), &["tag", "-a", "v1", "-m", "tag"])?;
    std::fs::write(dir.path().join("a.txt"), "2\n").unwrap();
    git(dir.path(), &["commit", "-q", "-a", "-m", "two"])?;
    Some(dir)
}

/// The tables of Git are read: the head, a branch, an annotated tag; and
/// what is written here is read by Git: a branch made through the repository
/// library is listed by `git for-each-ref`, and `git fsck` finds no fault.
#[test]
fn the_tables_of_git_are_read_and_the_tables_written_here_are_read_by_git() {
    let Some(dir) = git_repository() else {
        return;
    };
    let tip = git(dir.path(), &["rev-parse", "HEAD"]).unwrap();
    let ctx = test_ctx();
    {
        let repo = GitRepo::open(dir.path(), &ctx).unwrap();
        assert_eq!(repo.head_id().unwrap().unwrap().to_string(), tip);
        let topic = repo.gix().find_reference("refs/heads/topic").unwrap();
        assert_eq!(
            topic.id().to_string(),
            git(dir.path(), &["rev-parse", "topic"]).unwrap()
        );
        let tag = repo.gix().find_reference("refs/tags/v1").unwrap();
        assert_eq!(
            tag.id().to_string(),
            git(dir.path(), &["rev-parse", "v1"]).unwrap()
        );
        repo.gix()
            .reference(
                "refs/heads/ours",
                repo.head_id().unwrap().unwrap(),
                gix::refs::transaction::PreviousValue::MustNotExist,
                "branch: Created from HEAD",
            )
            .unwrap();
    }
    let listed = git(
        dir.path(),
        &["for-each-ref", "--format=%(refname) %(objectname)"],
    )
    .unwrap();
    assert!(
        listed.contains(&format!("refs/heads/ours {tip}")),
        "{listed}"
    );
    assert!(listed.contains("refs/heads/topic "), "{listed}");
    assert!(git(dir.path(), &["fsck", "--no-dangling"]).is_some());
    assert_eq!(git(dir.path(), &["rev-parse", "HEAD"]).unwrap(), tip);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
