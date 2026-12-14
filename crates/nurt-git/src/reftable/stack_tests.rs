// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-git::reftable::stack_tests
// Responsibility:   Tests of the stack of reftables: merging of the changes, deletions, locking and compaction.
// Dependencies:     crate::reftable, tempfile
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Tests of the stack of reftables, in a temporary directory.

#![allow(clippy::unwrap_used, reason = "a failed step must fail the test")]

use super::model::{RefRecord, RefValue};
use super::stack::Stack;

/// A record that sets the reference `name` to the object made of `byte`.
fn set(name: &str, byte: u8) -> RefRecord {
    RefRecord {
        name: name.to_owned(),
        update_index: 0,
        value: RefValue::Id([byte; 20]),
    }
}

/// A record that deletes the reference `name`.
fn delete(name: &str) -> RefRecord {
    RefRecord {
        name: name.to_owned(),
        update_index: 0,
        value: RefValue::Deleted,
    }
}

/// A later table replaces and deletes the references of an earlier one, a
/// stack that is read again gives the same result, and the update index grows.
#[test]
fn the_newest_record_of_a_reference_wins_and_a_deletion_hides_it() {
    let dir = tempfile::tempdir().unwrap();
    let mut stack = Stack::open(dir.path()).unwrap();
    assert_eq!(stack.next_update_index(), 1);
    stack
        .commit(
            vec![set("refs/heads/main", 1), set("refs/heads/topic", 2)],
            Vec::new(),
        )
        .unwrap();
    stack
        .commit(
            vec![set("refs/heads/main", 3), delete("refs/heads/topic")],
            Vec::new(),
        )
        .unwrap();
    assert_eq!(stack.next_update_index(), 3);
    let reread = Stack::open(dir.path()).unwrap();
    let refs = reread.refs().unwrap();
    assert_eq!(refs.len(), 1);
    assert_eq!(refs[0].name, "refs/heads/main");
    assert_eq!(refs[0].value, RefValue::Id([3; 20]));
    assert_eq!(refs[0].update_index, 2);
}

/// Many small changes leave a short stack, with every reference, and the list
/// names exactly the tables that exist; a lock file that stays blocks a change.
#[test]
fn tables_of_a_similar_size_are_merged_and_a_lock_blocks_a_change() {
    let dir = tempfile::tempdir().unwrap();
    let mut stack = Stack::open(dir.path()).unwrap();
    for number in 0..20_u8 {
        let name = format!("refs/tags/t{number:02}");
        stack.commit(vec![set(&name, number)], Vec::new()).unwrap();
    }
    assert!(stack.len() <= 3, "{} tables", stack.len());
    let reread = Stack::open(dir.path()).unwrap();
    assert_eq!(reread.refs().unwrap().len(), 20);
    let tables = std::fs::read_dir(dir.path())
        .unwrap()
        .filter(|entry| {
            entry
                .as_ref()
                .unwrap()
                .file_name()
                .to_string_lossy()
                .ends_with(".ref")
        })
        .count();
    assert_eq!(tables, stack.len());
    std::fs::write(dir.path().join("tables.list.lock"), "").unwrap();
    assert!(
        stack
            .commit(vec![set("refs/heads/late", 9)], Vec::new())
            .is_err()
    );
    assert_eq!(Stack::open(dir.path()).unwrap().refs().unwrap().len(), 20);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
