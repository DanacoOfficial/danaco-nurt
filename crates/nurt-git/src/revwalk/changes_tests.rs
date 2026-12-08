// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-git/src/revwalk/changes_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (changes_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;
use crate::revwalk::fixture::Fixture;

const TEXT: &str = "one\ntwo\nthree\nfour\nfive\nsix\nseven\neight\n";

#[test]
fn copy_search_stops_above_the_square_of_the_rename_limit() {
    assert!(copy_search_allowed(1000, 1000));
    assert!(!copy_search_allowed(1001, 1000));
    assert!(!copy_search_allowed(usize::MAX, 2));
    assert!(copy_search_allowed(0, usize::MAX));
}
#[test]
fn lists_added_modified_deleted_and_renamed_files() {
    let mut fixture = Fixture::new();
    let first = fixture.commit(
        "first",
        &[
            ("a.txt", Some(TEXT)),
            ("b.txt", Some("b\n")),
            ("d/x", Some("x\n")),
        ],
    );
    let second = fixture.commit(
        "second",
        &[
            ("a.txt", None),
            ("z.txt", Some(TEXT)),
            ("b.txt", Some("b2\n")),
            ("d/x", None),
            ("n.txt", Some("n\n")),
        ],
    );
    let repo = fixture.open();
    let old = repo.tree_of(first).unwrap();
    let new = repo.tree_of(second).unwrap();
    let changes = tree_changes(&repo, Some(old), new, Detect::Renames, None).unwrap();
    let summary: Vec<(GitFileState, String, Option<String>)> = changes
        .iter()
        .map(|c| {
            (
                c.status,
                c.path.to_string(),
                c.old_path.as_ref().map(ToString::to_string),
            )
        })
        .collect();
    assert_eq!(
        summary,
        vec![
            (GitFileState::Modified, "b.txt".to_owned(), None),
            (GitFileState::Deleted, "d/x".to_owned(), None),
            (GitFileState::Added, "n.txt".to_owned(), None),
            (
                GitFileState::Renamed,
                "z.txt".to_owned(),
                Some("a.txt".to_owned())
            ),
        ]
    );
    assert_eq!(changes[3].source_path(), "a.txt");
    let plain = tree_changes(&repo, Some(old), new, Detect::Nothing, None).unwrap();
    assert_eq!(plain.len(), 5);
    let limited = tree_changes(
        &repo,
        Some(old),
        new,
        Detect::Renames,
        Some(&PathFilter::new(vec!["z.txt".into()])),
    )
    .unwrap();
    assert_eq!(limited.len(), 1);
    assert_eq!(limited[0].status, GitFileState::Added);
}

#[test]
fn finds_the_origin_of_copied_files() {
    let mut fixture = Fixture::new();
    let first = fixture.commit("first", &[("a.txt", Some(TEXT))]);
    let second = fixture.commit("copy", &[("b.txt", Some(TEXT))]);
    let repo = fixture.open();
    let old = repo.tree_of(first).unwrap();
    let new = repo.tree_of(second).unwrap();
    let origin = origin_of(&repo, Some(old), new, "b.txt".into())
        .unwrap()
        .unwrap();
    assert_eq!(origin.status, GitFileState::Copied);
    assert_eq!(origin.source_path(), "a.txt");
    assert!(
        origin_of(&repo, None, new, "b.txt".into())
            .unwrap()
            .is_none()
    );
    assert!(
        origin_of(&repo, Some(old), new, "a.txt".into())
            .unwrap()
            .is_none()
    );
}

#[test]
fn a_change_of_the_executable_bit_is_a_modification() {
    let id = ObjectId::empty_blob(gix::hash::Kind::Sha1);
    let chmod = modification(
        "x".into(),
        EntryKind::Blob.into(),
        id,
        EntryKind::BlobExecutable.into(),
        id,
    )
    .unwrap();
    assert_eq!(chmod.status, GitFileState::Modified);
    let link = modification(
        "x".into(),
        EntryKind::BlobExecutable.into(),
        id,
        EntryKind::Link.into(),
        id,
    )
    .unwrap();
    assert_eq!(link.status, GitFileState::TypeChanged);
}

#[test]
fn reports_type_changes() {
    let mut fixture = Fixture::new();
    let first = fixture.commit("first", &[("t", Some("target\n"))]);
    let second = fixture.commit_link("link", "t", "elsewhere");
    let repo = fixture.open();
    let changes = tree_changes(
        &repo,
        Some(repo.tree_of(first).unwrap()),
        repo.tree_of(second).unwrap(),
        Detect::Nothing,
        None,
    )
    .unwrap();
    assert_eq!(changes[0].status, GitFileState::TypeChanged);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
