// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-exec/tests/approval.rs
// Responsibility:   Approval of changes that reach the thresholds of a large change.
// Dependencies:     nurt_contracts, nurt_exec, nurt_testkit
// Author:           Danaco Official
// Version:          0.1.5, 2026-11-30
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Approval of changes that reach the thresholds of a large change.
//!
//! The effect of the tests writes `size` bytes into each file of its input
//! and declares the sizes of its changes. A change of three or more targets
//! or of 500 or more bytes needs approval in these tests.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "tests fail by panicking"
)]

mod common;

use std::sync::Arc;

use common::{
    ORIGINAL, SIZED, SizedWrite, Source, World, count_stage, entry, error_of, pipeline, registry,
    single, sized_plan, stage,
};
use nurt_contracts::bound::Phase;
use nurt_contracts::config::{Config, SizeSetting};
use nurt_contracts::envelope::RequestOptions;
use nurt_contracts::error::ErrorCode;
use nurt_contracts::report::ReportStatus;
use nurt_contracts::value::{Record, Value};
use nurt_exec::{APPROVAL_ENV, ApprovalPolicy, ExecEnv, Executor, Outcome};
use nurt_testkit::host::TestHost;

const LIST: &str = "mock.list";

fn config(targets: u32, bytes: u64) -> Arc<Config> {
    let mut config = Config::default();
    config.scope.approve_targets = targets;
    config.scope.approve_bytes = SizeSetting::from_bytes(bytes);
    Arc::new(config)
}

fn new_files(world: &World, count: usize) -> Vec<String> {
    (0..count)
        .map(|index| world.file(&format!("f{index}.txt")))
        .collect()
}

fn records(files: &[String], size: i64) -> Vec<Record> {
    files
        .iter()
        .map(|file| entry(file, size).with("before", Value::Int(ORIGINAL.len() as i64)))
        .collect()
}

fn env(world: &World, records: Vec<Record>, host: TestHost, config: Arc<Config>) -> ExecEnv {
    ExecEnv::new(
        registry(
            &[LIST, SIZED],
            vec![Arc::new(Source::new(LIST, records)), Arc::new(SizedWrite)],
        ),
        world.vfs.clone(),
        world.journal.clone(),
        world.clock.clone(),
        Arc::new(host),
    )
    .with_config(config)
}

fn run(env: &ExecEnv) -> Outcome {
    Executor::new().run(&sized_plan(LIST), env)
}

fn untouched(world: &World, files: &[String]) {
    for file in files {
        assert_eq!(world.content(file), ORIGINAL, "{file}");
    }
    assert_eq!(world.begins(), 0, "the journal was not asked to begin");
    assert!(world.journal.committed().is_empty());
}

#[test]
fn a_change_below_both_thresholds_is_applied() {
    let world = World::new();
    let files = new_files(&world, 2);
    let env = env(
        &world,
        records(&files, 100),
        TestHost::linux(),
        config(3, 500),
    );
    let outcome = run(&env);
    assert!(outcome.is_ok(), "{:?}", outcome.error);
    assert_eq!(outcome.status, ReportStatus::Ok);
    assert_eq!(world.content(&files[0]).len(), 100);
}

#[test]
fn a_change_that_reaches_the_target_threshold_returns_its_plan() {
    let world = World::new();
    let files = new_files(&world, 3);
    let env = env(
        &world,
        records(&files, 100),
        TestHost::linux(),
        config(3, 0),
    );
    let outcome = run(&env);
    assert_eq!(outcome.status, ReportStatus::Planned);
    let error = error_of(&outcome);
    assert_eq!(error.code(), ErrorCode::Limit);
    assert_eq!(error.problem.as_deref(), Some("approval_required"));
    let effect = outcome.last().unwrap().effect.as_ref().unwrap();
    assert!(!effect.applied);
    assert_eq!(effect.changes.len(), 3);
    untouched(&world, &files);
}

#[test]
fn the_refusal_gives_the_numbers_and_the_way_to_approve() {
    let world = World::new();
    let files = new_files(&world, 3);
    let env = env(
        &world,
        records(&files, 100),
        TestHost::linux(),
        config(3, 0),
    );
    let outcome = run(&env);
    let error = error_of(&outcome);
    assert_eq!(error.details["targets"], 3);
    assert_eq!(error.details["bytes"], 300);
    assert_eq!(error.details["approve_targets"], 3);
    assert_eq!(error.details["approve_bytes"], 0);
    assert_eq!(error.details["approve"]["env"][APPROVAL_ENV], "1");
    assert!(
        error.message.contains("NURT_APPROVE=1"),
        "{}",
        error.message
    );
    assert!(
        error.message.contains("nothing was changed"),
        "{}",
        error.message
    );
}

#[test]
fn a_change_that_reaches_the_size_threshold_returns_its_plan() {
    let world = World::new();
    let files = new_files(&world, 1);
    let env = env(
        &world,
        records(&files, 600),
        TestHost::linux(),
        config(0, 500),
    );
    let outcome = run(&env);
    assert_eq!(outcome.status, ReportStatus::Planned);
    assert_eq!(
        error_of(&outcome).problem.as_deref(),
        Some("approval_required")
    );
    untouched(&world, &files);
}

#[test]
fn the_larger_of_the_sizes_before_and_after_counts() {
    let world = World::new();
    let big = world.file("big.txt");
    let record = entry(&big, 2).with("before", Value::Int(900));
    let env = env(&world, vec![record], TestHost::linux(), config(0, 500));
    let outcome = run(&env);
    assert_eq!(outcome.status, ReportStatus::Planned);
    assert_eq!(world.content(&big), ORIGINAL);
}

#[test]
fn the_host_variable_approves_the_call() {
    let world = World::new();
    let files = new_files(&world, 3);
    let host = TestHost::linux().with_var(APPROVAL_ENV, "1");
    let env = env(&world, records(&files, 100), host, config(3, 0));
    let outcome = run(&env);
    assert!(outcome.is_ok(), "{:?}", outcome.error);
    assert_eq!(outcome.status, ReportStatus::Ok);
    assert_eq!(world.content(&files[2]).len(), 100);
}

#[test]
fn a_false_value_of_the_variable_does_not_approve() {
    let world = World::new();
    let files = new_files(&world, 3);
    for value in ["0", "no", "later"] {
        let host = TestHost::linux().with_var(APPROVAL_ENV, value);
        let env = env(&world, records(&files, 100), host, config(3, 0));
        assert_eq!(run(&env).status, ReportStatus::Planned, "{value}");
    }
    untouched(&world, &files);
}

#[test]
fn the_extension_of_the_host_wins_over_the_variable() {
    let world = World::new();
    let files = new_files(&world, 3);
    let granted = env(
        &world,
        records(&files, 100),
        TestHost::linux(),
        config(3, 0),
    )
    .with_extension(Arc::new(ApprovalPolicy::Granted));
    assert!(run(&granted).is_ok());

    let world = World::new();
    let files = new_files(&world, 3);
    let host = TestHost::linux().with_var(APPROVAL_ENV, "1");
    let required = env(&world, records(&files, 100), host, config(3, 0))
        .with_extension(Arc::new(ApprovalPolicy::Required));
    assert_eq!(run(&required).status, ReportStatus::Planned);
    untouched(&world, &files);
}

#[test]
fn zero_turns_a_threshold_off() {
    let world = World::new();
    let files = new_files(&world, 4);
    let env = env(
        &world,
        records(&files, 1000),
        TestHost::linux(),
        config(0, 0),
    );
    let outcome = run(&env);
    assert!(outcome.is_ok(), "{:?}", outcome.error);
    assert_eq!(world.content(&files[3]).len(), 1000);
}

#[test]
fn a_preview_is_never_stopped() {
    let world = World::new();
    let files = new_files(&world, 3);
    let options = RequestOptions {
        preview: Some(true),
        ..RequestOptions::default()
    };
    let env = env(
        &world,
        records(&files, 100),
        TestHost::linux(),
        config(3, 0),
    )
    .with_options(Arc::new(options));
    let outcome = run(&env);
    assert!(outcome.is_ok(), "{:?}", outcome.error);
    assert_eq!(outcome.status, ReportStatus::Planned);
    untouched(&world, &files);
}

#[test]
fn a_program_that_only_reads_is_never_stopped() {
    // The thresholds of one target and one byte stop every change, and still
    // a program of the class `read` runs: it has no effect to approve.
    let world = World::new();
    let files = new_files(&world, 5);
    let env = env(
        &world,
        records(&files, 100),
        TestHost::linux(),
        config(1, 1),
    );
    let plan = single(pipeline(
        None,
        vec![stage(LIST, Phase::Source, Vec::new()), count_stage()],
    ));
    let outcome = Executor::new().run(&plan, &env);
    assert!(outcome.is_ok(), "{:?}", outcome.error);
    assert_eq!(outcome.status, ReportStatus::Ok);
    assert_eq!(world.begins(), 0, "a reading program opens no transaction");
}

#[test]
fn an_effect_without_planned_changes_is_never_stopped() {
    // A change that plans no target (an empty input) has an extent of zero.
    let world = World::new();
    let env = env(&world, Vec::new(), TestHost::linux(), config(1, 1));
    let outcome = run(&env);
    assert!(outcome.is_ok(), "{:?}", outcome.error);
    assert_eq!(outcome.status, ReportStatus::Ok);
}

#[test]
fn the_defaults_leave_ordinary_calls_alone() {
    let defaults = Config::default();
    assert_eq!(defaults.scope.approve_targets, 5000);
    assert_eq!(defaults.scope.approve_bytes, SizeSetting::from_gib(10));
    let world = World::new();
    let files = new_files(&world, 20);
    let env = env(
        &world,
        records(&files, 100),
        TestHost::linux(),
        Arc::new(defaults),
    );
    let outcome = run(&env);
    assert!(outcome.is_ok(), "{:?}", outcome.error);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
