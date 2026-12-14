// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-files/tests/diff_stat.rs
// Responsibility:   `diff stat: true` and `diff ignore_moved: true` on the virtual file system.
// Dependencies:     nurt_contracts, nurt_testkit
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! `diff stat: true` and `diff ignore_moved: true` on the virtual file system.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "tests report failures by panicking"
)]

use nurt_contracts::fs::AbsPath;
use nurt_contracts::record::{Change, ChangeAction};
use nurt_contracts::stage::{ArgValue, BoundArgs, StageData, StageInput};
use nurt_contracts::value::{Record, RecordKind, Value};
use nurt_testkit::ctx::TestContext;
use nurt_testkit::vfs::test_path;

fn abs(text: &str) -> AbsPath {
    test_path(text).unwrap()
}

fn path(text: &str) -> Value {
    Value::Path(abs(text).to_language_string())
}

/// Context with the files written.
fn with_files(files: &[(&str, &str)]) -> TestContext {
    let test = TestContext::new();
    for (name, content) in files {
        test.fs()
            .write_file(&abs(name), content.as_bytes())
            .unwrap();
    }
    test
}

/// Records of `diff from to` with the extra parameters.
fn diff(test: &TestContext, from: &str, to: &str, extra: &[(&str, Value)]) -> Vec<Record> {
    let mut args = BoundArgs::new("diff");
    args.insert("from", ArgValue::Value(path(from)), false);
    args.insert("to", ArgValue::Value(path(to)), false);
    for (name, value) in extra {
        args.insert(*name, ArgValue::Value(value.clone()), false);
    }
    let stage = nurt_files::stages()
        .into_iter()
        .find(|stage| stage.descriptor().command == "diff")
        .expect("diff is registered");
    let ctx = test.ctx();
    let output = stage
        .as_read()
        .expect("diff is a read stage")
        .execute(&args, StageInput::none(), &ctx)
        .unwrap();
    let StageData::Records(stream) = output.data else {
        panic!("records expected");
    };
    stream.collect::<Result<Vec<_>, _>>().unwrap()
}

/// Lines `prefix1` to `prefixN`, one per line.
fn numbered(prefix: &str, count: usize) -> String {
    (1..=count).map(|n| format!("{prefix}{n}\n")).collect()
}

/// One `change` record per file gives the numbers of added and removed lines.
#[test]
fn stat_gives_one_change_record_with_the_numbers_of_lines() {
    let test = with_files(&[
        ("/p/old.txt", "one\ntwo\nthree\n"),
        ("/p/new.txt", "one\nTWO\nthree\nfour\n"),
    ]);
    let records = diff(
        &test,
        "/p/old.txt",
        "/p/new.txt",
        &[("stat", Value::Bool(true))],
    );
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].kind, RecordKind::Change);
    let change = Change::try_from(records[0].clone()).unwrap();
    assert_eq!(change.action, ChangeAction::Modify);
    assert!(change.from.is_none());
    assert_eq!((change.added, change.removed), (Some(2), Some(1)));
    assert_eq!(change.path.as_str(), abs("/p/new.txt").to_language_string());
}

/// Equal files give no record with `stat`, as without it.
#[test]
fn stat_of_equal_files_gives_nothing() {
    let test = with_files(&[("/p/a.txt", "x\n"), ("/q/a.txt", "x\n")]);
    let records = diff(
        &test,
        "/p/a.txt",
        "/q/a.txt",
        &[("stat", Value::Bool(true))],
    );
    assert!(records.is_empty());
}

/// A block moved within a file is not a difference with `ignore_moved`.
#[test]
fn ignore_moved_leaves_out_a_moved_block() {
    let block = "move1\nmove2\nmove3\nmove4\n";
    let old = format!("{block}{}", numbered("keep", 30));
    let new = format!("{}{block}", numbered("keep", 30));
    let test = with_files(&[("/p/old.txt", &old), ("/p/new.txt", &new)]);
    let plain = diff(
        &test,
        "/p/old.txt",
        "/p/new.txt",
        &[("context", Value::Int(0))],
    );
    assert_eq!(plain.len(), 2);
    let ignored = diff(
        &test,
        "/p/old.txt",
        "/p/new.txt",
        &[
            ("context", Value::Int(0)),
            ("ignore_moved", Value::Bool(true)),
        ],
    );
    assert!(ignored.is_empty());
}

/// A real change next to a move stays, and `stat` counts what is left.
#[test]
fn a_change_that_is_not_a_move_stays() {
    let block = "move1\nmove2\nmove3\nmove4\n";
    let old = format!("{block}{}", numbered("keep", 30));
    let new = format!("{}{block}tail\n", numbered("keep", 30));
    let test = with_files(&[("/p/old.txt", &old), ("/p/new.txt", &new)]);
    let both = [
        ("context", Value::Int(0)),
        ("ignore_moved", Value::Bool(true)),
    ];
    let records = diff(&test, "/p/old.txt", "/p/new.txt", &both);
    assert!(!records.is_empty());
    let mut stat = both.to_vec();
    stat.push(("stat", Value::Bool(true)));
    let counted = diff(&test, "/p/old.txt", "/p/new.txt", &stat);
    assert_eq!(counted.len(), 1);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
