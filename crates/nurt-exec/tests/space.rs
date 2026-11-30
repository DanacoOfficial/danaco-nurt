// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-exec/tests/space.rs
// Responsibility:   Refusal of a write that does not fit on its volume, before the first change.
// Dependencies:     nurt_contracts, nurt_exec, nurt_testkit
// Author:           Danaco Official
// Version:          0.1.5, 2026-11-30
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Refusal of a write that does not fit on its volume, before the first
//! change.
//!
//! The volume of the tests holds 1000 bytes and every file of the world has
//! 8 bytes, so a world with three files has 976 bytes free. The effect of the
//! tests writes `size` bytes into each file of its input and declares the
//! sizes of its changes.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "tests fail by panicking"
)]

mod common;

use std::sync::Arc;

use common::{ORIGINAL, SizedWrite, Source, World, entry, error_of, sized_plan};
use nurt_contracts::error::ErrorCode;
use nurt_contracts::value::{Record, Value};
use nurt_exec::{Executor, Outcome};

const LIST: &str = "mock.list";
const CAPACITY: u64 = 1000;

fn world_with_files(names: &[&str]) -> (World, Vec<String>) {
    let world = World::with_capacity(CAPACITY);
    let files = names.iter().map(|name| world.file(name)).collect();
    (world, files)
}

fn write_of(file: &str, size: i64) -> Record {
    entry(file, size).with("before", Value::Int(ORIGINAL.len() as i64))
}

fn run(world: &World, records: Vec<Record>) -> Outcome {
    let env = world.env(
        &[LIST, common::SIZED],
        vec![Arc::new(Source::new(LIST, records)), Arc::new(SizedWrite)],
    );
    Executor::new().run(&sized_plan(LIST), &env)
}

#[test]
fn a_write_that_fits_is_applied() {
    let (world, files) = world_with_files(&["a.txt", "b.txt", "c.txt"]);
    let records = files.iter().map(|file| write_of(file, 300)).collect();
    let outcome = run(&world, records);
    assert!(outcome.is_ok(), "{:?}", outcome.error);
    for file in &files {
        assert_eq!(world.content(file).len(), 300);
    }
}

#[test]
fn a_write_that_does_not_fit_is_refused_before_the_first_change() {
    let (world, files) = world_with_files(&["a.txt", "b.txt", "c.txt"]);
    let records = files.iter().map(|file| write_of(file, 400)).collect();
    let outcome = run(&world, records);
    let error = error_of(&outcome);
    assert_eq!(error.code(), ErrorCode::NoSpace);
    for file in &files {
        assert_eq!(world.content(file), ORIGINAL, "{file}");
    }
    assert_eq!(world.begins(), 0, "the journal was not asked to begin");
    assert!(world.journal.committed().is_empty());
}

#[test]
fn the_refusal_names_the_numbers_and_the_first_target() {
    let (world, files) = world_with_files(&["a.txt", "b.txt", "c.txt"]);
    let records = files.iter().map(|file| write_of(file, 400)).collect();
    let outcome = run(&world, records);
    let error = error_of(&outcome);
    // 3 files grow by 392 bytes each; the volume has 1000 - 3 * 8 free.
    assert_eq!(error.details["needed"], 1176);
    assert_eq!(error.details["available"], 976);
    assert_eq!(error.details["missing"], 200);
    assert_eq!(
        error.details["path"],
        nurt_testkit::paths::abs(&files[0]).as_str()
    );
    assert!(error.details["volume"].is_string(), "{error:?}");
    assert!(error.message.contains("1176 bytes"), "{}", error.message);
    assert!(error.message.contains("976 bytes"), "{}", error.message);
    assert!(
        error.message.contains("nothing was changed"),
        "{}",
        error.message
    );
}

#[test]
fn an_overwrite_needs_only_its_growth() {
    let (world, files) = world_with_files(&["a.txt"]);
    // The new content (900 bytes) is larger than the 8 bytes it replaces by
    // 892, and the volume has 992 bytes free.
    let outcome = run(&world, vec![write_of(&files[0], 900)]);
    assert!(outcome.is_ok(), "{:?}", outcome.error);
    assert_eq!(world.content(&files[0]).len(), 900);
}

#[test]
fn a_shrinking_write_is_never_refused() {
    let (world, files) = world_with_files(&["a.txt"]);
    let big = world.file("big.txt");
    let record = entry(&big, 2).with("before", Value::Int(ORIGINAL.len() as i64));
    let outcome = run(&world, vec![record]);
    assert!(outcome.is_ok(), "{:?}", outcome.error);
    assert_eq!(world.content(&big).len(), 2);
    assert_eq!(world.content(&files[0]), ORIGINAL);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
