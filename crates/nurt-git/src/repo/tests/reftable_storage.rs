// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-git::repo::tests::reftable_storage
// Responsibility:   Tests of a repository with the reftable storage: reading, changing and writing back of its references.
// Dependencies:     crate::reftable, crate::testutil
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Tests of a repository with the reftable storage.
//!
//! The repository of a test is made with the files storage and turned into
//! the layout that `git init --ref-format=reftable` leaves: a table with the
//! references, a stub in place of `HEAD` and of `refs/heads`, and the
//! extension in the configuration.

#![allow(clippy::unwrap_used, reason = "a failed step must fail the test")]

use std::path::Path;

use crate::reftable::model::{RefRecord, RefValue};
use crate::reftable::shadow::read_refs;
use crate::reftable::stack::Stack;
use crate::reftable::write::{DEFAULT_BLOCK_SIZE, write_table};
use crate::repo::GitRepo;
use crate::testutil::{RepoBuilder, test_ctx};

/// Turns the repository directory `git_dir` from the files storage to the
/// reftable storage.
fn convert(git_dir: &Path) {
    let records: Vec<RefRecord> = read_refs(git_dir)
        .unwrap()
        .into_iter()
        .map(|(name, value)| RefRecord {
            name,
            update_index: 1,
            value,
        })
        .collect();
    let table = git_dir.join("reftable");
    std::fs::create_dir(&table).unwrap();
    let name = "0x000000000001-0x000000000001-fixture.ref";
    let bytes = write_table(1, 1, &records, &[], DEFAULT_BLOCK_SIZE).unwrap();
    std::fs::write(table.join(name), bytes).unwrap();
    std::fs::write(table.join("tables.list"), format!("{name}\n")).unwrap();
    std::fs::remove_dir_all(git_dir.join("refs")).unwrap();
    std::fs::create_dir(git_dir.join("refs")).unwrap();
    std::fs::write(
        git_dir.join("refs/heads"),
        "this repository uses the reftable format\n",
    )
    .unwrap();
    std::fs::write(git_dir.join("HEAD"), "ref: refs/heads/.invalid\n").unwrap();
    let mut config = std::fs::read_to_string(git_dir.join("config")).unwrap();
    config
        .push_str("[core]\n\trepositoryformatversion = 1\n[extensions]\n\trefStorage = reftable\n");
    std::fs::write(git_dir.join("config"), config).unwrap();
}

/// A repository with the reftable storage is read through its tables, a new
/// branch made with the repository library lands in a new table with its log,
/// the stub of the files storage stays, and no shadow directory is left.
#[test]
fn a_reftable_repository_is_read_changed_and_written_back() {
    let fixture = RepoBuilder::new()
        .config("user.name", "Danaco")
        .config("user.email", "support@danaco-group.pl")
        .file("a.txt", "1\n")
        .commit("one")
        .build();
    let ctx = test_ctx();
    let tip = GitRepo::open(fixture.path(), &ctx)
        .unwrap()
        .head_id()
        .unwrap()
        .unwrap();
    convert(&fixture.git_dir());
    {
        let repo = GitRepo::open(fixture.path(), &ctx).unwrap();
        assert_eq!(repo.head_id().unwrap(), Some(tip));
        let head = repo
            .head_ref()
            .unwrap()
            .map(|name| name.as_bstr().to_string());
        assert_eq!(head.as_deref(), Some("refs/heads/main"));
        repo.gix()
            .reference(
                "refs/heads/topic",
                tip,
                gix::refs::transaction::PreviousValue::MustNotExist,
                "branch: Created from main",
            )
            .unwrap();
    }
    let stack = Stack::open(&fixture.git_dir().join("reftable")).unwrap();
    let id: [u8; 20] = tip.as_bytes().try_into().unwrap();
    let refs = stack.refs().unwrap();
    assert!(
        refs.iter()
            .any(|record| record.name == "refs/heads/topic" && record.value == RefValue::Id(id))
    );
    assert!(refs.iter().any(|record| record.name == "refs/heads/main"));
    assert!(
        stack
            .logs()
            .unwrap()
            .iter()
            .any(|log| log.name == "refs/heads/topic")
    );
    assert!(fixture.git_dir().join("refs/heads").is_file());
    let left: Vec<String> = std::fs::read_dir(fixture.git_dir())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name.starts_with("nurt-reftable-"))
        .collect();
    assert!(left.is_empty(), "{left:?}");
    let again = GitRepo::open(fixture.path(), &ctx).unwrap();
    assert!(again.gix().find_reference("refs/heads/topic").is_ok());
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
