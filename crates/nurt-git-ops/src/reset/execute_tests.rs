// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-git-ops/src/reset/execute_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (execute_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

fn entry(path: &str, action: EntryAction, kind: Option<EntryKind>) -> PlanEntry {
    PlanEntry {
        path: BString::from(path),
        action,
        expect: Expect::Unchecked,
        content: None,
        kind,
    }
}

#[test]
fn touched_separates_writes_from_removals() {
    let mut plan = empty_plan();
    plan.entries = vec![
        entry("gone.txt", EntryAction::Delete, None),
        entry("dir", EntryAction::Rmdir, None),
        entry("new", EntryAction::Mkdir, Some(EntryKind::Directory)),
        entry("new/a.txt", EntryAction::Create, Some(EntryKind::File)),
        entry(
            "was-file",
            EntryAction::TypeChange,
            Some(EntryKind::Directory),
        ),
        entry("link", EntryAction::TypeChange, Some(EntryKind::Symlink)),
        entry("run.sh", EntryAction::Chmod, Some(EntryKind::Executable)),
    ];
    let (written, removed) = touched(&plan);
    assert_eq!(written, vec!["new/a.txt", "link", "run.sh"]);
    assert_eq!(removed, vec!["gone.txt"]);
    assert!(!plan.is_empty());
    assert!(empty_plan().is_empty());
}

#[test]
fn removed_files_leave_no_empty_directory_behind() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("a/b")).unwrap();
    std::fs::write(dir.path().join("a/b/u.txt"), "u").unwrap();
    std::fs::write(dir.path().join("a/keep.txt"), "k").unwrap();
    let mut plan = empty_plan();
    plan.entries = vec![entry("x.txt", EntryAction::Delete, None)];
    remove_files(&mut plan, dir.path(), &[BString::from("a/b/u.txt")]).unwrap();
    let steps: Vec<(String, EntryAction)> = plan
        .entries
        .iter()
        .map(|entry| (entry.path.to_string(), entry.action))
        .collect();
    assert_eq!(
        steps,
        vec![
            ("x.txt".to_owned(), EntryAction::Delete),
            ("a/b/u.txt".to_owned(), EntryAction::Delete),
            ("a/b".to_owned(), EntryAction::Rmdir),
        ]
    );
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
