// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-report/src/tests/tree.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (tree).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.12, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use nurt_contracts::value::{RecordKind, Size};

use super::*;

fn entry(name: &str, depth: i64, directory: bool, size: u64) -> Record {
    let mut record = Record::new(RecordKind::Entry)
        .with(NAME_FIELD, Value::Text(name.to_owned()))
        .with(DEPTH_FIELD, Value::Int(depth))
        .with(SIZE_FIELD, Value::Size(Size::from_bytes(size)));
    if directory {
        record.set(TYPE_FIELD, Value::Enum(DIRECTORY.to_owned()));
    }
    record
}

#[test]
fn requires_a_depth_in_every_row() {
    let with = entry("a", 0, true, 0);
    let without = Record::new(RecordKind::Entry).with(NAME_FIELD, Value::Text("b".to_owned()));
    assert!(is_tree(std::slice::from_ref(&with)));
    assert!(!is_tree(&[with, without]));
    assert!(!is_tree(&[]));
}

#[test]
fn draws_nested_directories_with_guides() {
    let rows = [
        entry("app", 0, true, 0),
        entry("src", 1, true, 0),
        entry("a.go", 2, false, 1127),
        entry("b.go", 2, false, 8192),
        entry("README", 1, false, 12),
    ];
    assert_eq!(
        draw(&rows),
        [
            "app/",
            "|-- src/",
            "|   |-- a.go  1.1kib",
            "|   `-- b.go  8.0kib",
            "`-- README  12b",
        ]
    );
}

#[test]
fn leaves_no_guide_below_a_last_sibling() {
    let rows = [
        entry("root", 0, true, 0),
        entry("only", 1, true, 0),
        entry("leaf", 2, false, 1),
    ];
    assert_eq!(draw(&rows), ["root/", "`-- only/", "    `-- leaf  1b"]);
}

fn found(path: &str, depth: i64, directory: bool, size: u64) -> Record {
    let name = path.rsplit('/').next().unwrap_or(path);
    entry(name, depth, directory, size).with(PATH_FIELD, Value::Path(path.to_owned()))
}

#[test]
fn draws_the_directories_that_listed_matches_pass_through() {
    let rows = [
        found("/srv/app/src/a.go", 2, false, 1127),
        found("/srv/app/src/sub/b.go", 3, false, 8192),
    ];
    assert_eq!(
        draw(&rows),
        [
            "`-- src/",
            "    |-- a.go  1.1kib",
            "    `-- sub/",
            "        `-- b.go  8.0kib",
        ]
    );
}

#[test]
fn draws_a_directory_listed_after_its_content_once() {
    let rows = [
        found("/srv/app/a.txt", 1, false, 4),
        found("/srv/app/sub/deep", 2, true, 0),
        found("/srv/app/sub", 1, true, 0),
    ];
    assert_eq!(draw(&rows), ["|-- a.txt  4b", "`-- sub/", "    `-- deep/"]);
}

#[test]
fn draws_the_directories_that_no_row_lists() {
    let passed_through = |rows: &[Record]| draw(rows).len() - rows.len();
    let rows = [
        found("/srv/app/src/a.go", 2, false, 1127),
        found("/srv/app/src/sub/b.go", 3, false, 8192),
    ];
    assert_eq!(passed_through(&rows), 2);
    let listed = [
        found("/srv/app/src", 1, true, 0),
        found("/srv/app/src/a.go", 2, false, 1127),
    ];
    assert_eq!(passed_through(&listed), 0);
    // A directory listed after its content is drawn once and not counted.
    let after = [
        found("/srv/app/sub/deep", 2, true, 0),
        found("/srv/app/sub", 1, true, 0),
    ];
    assert_eq!(passed_through(&after), 0);
}

#[test]
fn files_sorted_across_directories_are_not_drawn_as_a_tree() {
    let sorted = [
        found("/srv/app/src/c.go", 2, false, 300),
        found("/srv/app/lib/x/a.go", 3, false, 200),
        found("/srv/app/src/d.go", 2, false, 100),
    ];
    assert!(!is_tree(&sorted));
    let one_directory = [
        found("/srv/app/src/c.go", 2, false, 300),
        found("/srv/app/src/d.go", 2, false, 100),
        found("/srv/app/src/a.go", 2, false, 50),
    ];
    assert!(is_tree(&one_directory));
    let directory_after_content = [
        found("/srv/app/a.txt", 1, false, 4),
        found("/srv/app/sub/deep", 2, true, 0),
        found("/srv/app/sub", 1, true, 0),
    ];
    assert!(is_tree(&directory_after_content));
}

#[test]
fn draws_matches_of_different_directories_under_each_directory() {
    let rows = [
        found("/srv/app/lib/x/a.go", 3, false, 1),
        found("/srv/app/lib/x/b.go", 3, false, 2),
        found("/srv/app/src/c.go", 2, false, 3),
    ];
    assert_eq!(
        draw(&rows),
        [
            "|-- lib/",
            "|   `-- x/",
            "|       |-- a.go  1b",
            "|       `-- b.go  2b",
            "`-- src/",
            "    `-- c.go  3b",
        ]
    );
}

#[test]
fn does_not_repeat_a_directory_that_the_rows_list() {
    let rows = [
        found("/srv/app/src", 1, true, 0),
        found("/srv/app/src/a.go", 2, false, 1),
    ];
    assert_eq!(draw(&rows), ["`-- src/", "    `-- a.go  1b"]);
}

#[test]
fn adds_no_directory_to_rows_without_a_path() {
    let rows = [entry("a.go", 2, false, 1)];
    assert_eq!(draw(&rows), ["`-- a.go  1b"]);
}

#[test]
fn writes_a_name_with_a_line_break_on_one_line() {
    let rows = [entry("root", 0, true, 0), entry("a\nb", 1, false, 1)];
    assert_eq!(draw(&rows), ["root/", "`-- a\\nb  1b"]);
}

#[test]
fn writes_each_root_without_a_connector() {
    let rows = [entry("one", 0, true, 0), entry("two", 0, true, 0)];
    assert_eq!(draw(&rows), ["one/", "two/"]);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
