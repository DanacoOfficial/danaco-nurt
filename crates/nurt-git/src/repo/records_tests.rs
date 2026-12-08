// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-git/src/repo/records_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (records_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;
use crate::testutil::{RepoBuilder, test_ctx};

#[test]
fn commit_record_has_identity_message_and_trailers() {
    let fixture = RepoBuilder::new()
        .file("a.txt", "one\n")
        .commit("Add a\n\nBody line.\n\nSigned-off-by: Ada <ada@example.com>\n")
        .build();
    let repo = GitRepo::open(fixture.path(), &test_ctx()).unwrap();
    let head = repo.head_id().unwrap().unwrap();
    let record = commit_by_id(&repo, head).unwrap();
    assert_eq!(record.id, head.to_string());
    assert_eq!(record.short_id.len(), 7);
    assert_eq!(record.subject, "Add a");
    assert_eq!(record.author, RepoBuilder::AUTHOR_NAME);
    assert_eq!(
        record.author_email.as_deref(),
        Some(RepoBuilder::AUTHOR_EMAIL)
    );
    assert_eq!(
        record.time,
        Instant::from_unix_seconds(RepoBuilder::EPOCH).unwrap()
    );
    assert!(record.parents.is_empty());
    let trailers = record.trailers.unwrap();
    assert_eq!(trailers["Signed-off-by"], "Ada <ada@example.com>");
}

#[test]
fn branch_record_reports_upstream_distance() {
    let fixture = RepoBuilder::new()
        .file("a.txt", "1\n")
        .commit("one")
        .reference("refs/remotes/origin/main", "HEAD")
        .file("a.txt", "2\n")
        .commit("two")
        .config("branch.main.remote", "origin")
        .config("branch.main.merge", "refs/heads/main")
        .config("remote.origin.fetch", "+refs/heads/*:refs/remotes/origin/*")
        .build();
    let repo = GitRepo::open(fixture.path(), &test_ctx()).unwrap();
    let record = branch(&repo, "refs/heads/main", true).unwrap();
    assert_eq!(record.name, "main");
    assert!(record.current);
    assert_eq!(record.upstream.as_deref(), Some("origin/main"));
    assert_eq!((record.ahead, record.behind), (Some(1), Some(0)));
    assert_eq!(record.subject.as_deref(), Some("two"));
}

#[test]
fn missing_upstream_is_reported_as_gone() {
    let fixture = RepoBuilder::new()
        .file("a.txt", "1\n")
        .commit("one")
        .config("branch.main.remote", "origin")
        .config("branch.main.merge", "refs/heads/main")
        .build();
    let repo = GitRepo::open(fixture.path(), &test_ctx()).unwrap();
    let record = branch(&repo, "refs/heads/main", true).unwrap();
    assert_eq!(record.upstream_gone, Some(true));
}

#[test]
fn lightweight_and_annotated_tags_are_distinguished() {
    let fixture = RepoBuilder::new()
        .file("a.txt", "1\n")
        .commit("one")
        .reference("refs/tags/light", "HEAD")
        .annotated_tag("v1", "HEAD", "release 1\n")
        .build();
    let repo = GitRepo::open(fixture.path(), &test_ctx()).unwrap();
    let light = tag(&repo, "refs/tags/light").unwrap();
    assert_eq!(light.kind, GitTagKind::Lightweight);
    let annotated = tag(&repo, "refs/tags/v1").unwrap();
    assert_eq!(annotated.kind, GitTagKind::Annotated);
    assert_eq!(annotated.message.as_deref(), Some("release 1\n"));
    assert_eq!(
        annotated.target,
        repo.head_id().unwrap().unwrap().to_string()
    );
}

#[test]
fn conflict_kinds_follow_git_status_codes() {
    assert_eq!(conflict_kind(0b111), Some(GitConflictKind::BothModified));
    assert_eq!(conflict_kind(0b110), Some(GitConflictKind::BothAdded));
    assert_eq!(conflict_kind(0b001), Some(GitConflictKind::BothDeleted));
    assert_eq!(conflict_kind(0b011), Some(GitConflictKind::DeletedByThem));
    assert_eq!(conflict_kind(0b101), Some(GitConflictKind::DeletedByUs));
    assert_eq!(conflict_kind(0b010), Some(GitConflictKind::AddedByUs));
    assert_eq!(conflict_kind(0b100), Some(GitConflictKind::AddedByThem));
    assert_eq!(conflict_kind(0), None);
}

#[test]
fn refspec_mapping_handles_globs_and_exact_names() {
    assert_eq!(
        map_refspec("refs/heads/*", "refs/remotes/o/*", "refs/heads/x/y"),
        Some("refs/remotes/o/x/y".to_owned())
    );
    assert_eq!(
        map_refspec("refs/heads/main", "refs/remotes/o/trunk", "refs/heads/main"),
        Some("refs/remotes/o/trunk".to_owned())
    );
    assert_eq!(
        map_refspec("refs/tags/*", "refs/tags/*", "refs/heads/main"),
        None
    );
}

#[test]
fn short_names_drop_known_prefixes() {
    assert_eq!(short_ref_name("refs/heads/a/b"), "a/b");
    assert_eq!(short_ref_name("refs/remotes/o/a"), "o/a");
    assert_eq!(short_ref_name("refs/notes/x"), "refs/notes/x");
}

#[test]
fn status_record_uses_the_repository_root() {
    let fixture = RepoBuilder::new().build();
    let repo = GitRepo::open(fixture.path(), &test_ctx()).unwrap();
    let record = status(
        &repo,
        "a.txt",
        GitFileState::Added,
        GitFileState::Unmodified,
        GitStatusKind::Tracked,
    );
    assert_eq!(
        record.repo.as_str(),
        fixture.path().to_string_lossy().replace('\\', "/")
    );
}

#[test]
fn mode_text_is_six_octal_digits() {
    assert_eq!(mode_text(gix::index::entry::Mode::FILE), "100644");
    assert_eq!(mode_text(gix::index::entry::Mode::DIR), "040000");
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
