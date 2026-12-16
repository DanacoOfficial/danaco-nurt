// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-exec/tests/approval.rs
// Responsibility:   Thresholds of a large change and the sources of an approval.
// Dependencies:     nurt_contracts, nurt_exec, nurt_testkit
// Author:           Danaco Official
// Version:          0.1.11, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Thresholds of a large change and the sources of an approval.
//!
//! The effect of the tests writes `size` bytes into each file of its input
//! and declares the sizes of its changes. A change of three or more targets
//! or of 500 or more bytes reaches a threshold in these tests: it is applied
//! and the report gets the entry `target_count_high`. The sources of an
//! approval are tested on a call with elevated rights, which the rule of the
//! zones holds back.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "tests fail by panicking"
)]

mod common;

use std::sync::Arc;

use common::{
    ORIGINAL, SIZED, SizedWrite, Source, World, count_stage, entry, error_of, pipeline, plan,
    registry, single, sized_plan, stage,
};
use nurt_contracts::bound::{BoundArg, BoundExpr, BoundHead, BoundPipeline, Phase};
use nurt_contracts::config::{Config, SizeSetting};
use nurt_contracts::envelope::{Privilege, RequestOptions};
use nurt_contracts::error::ErrorCode;
use nurt_contracts::report::{Notable, NotableEntry, ReportStatus};
use nurt_contracts::value::{Record, Value};
use nurt_exec::{APPROVAL_ENV, ApprovalPolicy, ExecEnv, Executor, Outcome};
use nurt_plan::{OperationPlan, PlanStatement};
use nurt_testkit::host::TestHost;
use nurt_testkit::vfs::test_path;

const LIST: &str = "mock.list";
const SECOND: &str = "mock.second";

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
        .map(|file| {
            entry(file, size).with(
                "before",
                Value::Int(num_traits::AsPrimitive::<i64>::as_(ORIGINAL.len())),
            )
        })
        .collect()
}

fn env(world: &World, records: Vec<Record>, host: TestHost, config: Arc<Config>) -> ExecEnv {
    ExecEnv::new(
        registry(
            &[LIST, SIZED],
            vec![Arc::new(Source::new(LIST, records)), Arc::new(SizedWrite)],
        ),
        world.vfs.clone(),
        world.log.clone(),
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
    assert_eq!(world.begins(), 0, "the log was not asked to begin");
    assert!(world.log.committed().is_empty());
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

/// The entry `target_count_high` of the last operation, if the report has one.
fn threshold_entry(outcome: &Outcome) -> Option<NotableEntry> {
    outcome
        .last()
        .unwrap()
        .notable
        .iter()
        .find(|note| note.code == Notable::TargetCountHigh)
        .cloned()
}

/// A change that reaches the threshold of targets is applied and reported.
#[test]
fn a_change_that_reaches_the_target_threshold_is_applied_and_reported() {
    let world = World::new();
    let files = new_files(&world, 3);
    let env = env(
        &world,
        records(&files, 100),
        TestHost::linux(),
        config(3, 0),
    );
    let outcome = run(&env);
    assert!(outcome.is_ok(), "{:?}", outcome.error);
    assert_eq!(outcome.status, ReportStatus::Ok);
    assert_eq!(world.content(&files[2]).len(), 100);
    let entry = threshold_entry(&outcome).expect("the entry of the threshold");
    assert_eq!(entry.count, Some(3));
    let detail = entry.detail.unwrap_or_default();
    assert!(detail.contains("threshold of 3 targets"), "{detail}");
}

/// A refusal of elevated rights gives the numbers and the ways to approve.
#[test]
fn the_refusal_gives_the_numbers_and_the_way_to_approve() {
    let world = World::new();
    let files = new_files(&world, 3);
    let env = with_option(
        env(
            &world,
            records(&files, 100),
            TestHost::linux(),
            config(3, 0),
        ),
        None,
    );
    let outcome = run(&env);
    assert_eq!(outcome.status, ReportStatus::Planned);
    let error = error_of(&outcome);
    assert_eq!(error.code(), ErrorCode::ApprovalRequired);
    assert_eq!(error.problem.as_deref(), Some("approval_required"));
    assert_eq!(error.details["zone"], "approval");
    assert_eq!(error.details["targets"], 3);
    assert_eq!(error.details["bytes"], 300);
    assert_eq!(error.details["approve_targets"], 3);
    assert_eq!(error.details["approve_bytes"], 0);
    assert_eq!(error.details["effect_targets"], 3);
    assert_eq!(error.details["approve"]["env"][APPROVAL_ENV], "1");
    assert_eq!(error.details["approve"]["option"]["approve"], true);
    assert_eq!(error.details["approve"]["flag"], "--approve");
    names_the_ways_to_approve(&error.message);
    untouched(&world, &files);
}

/// Checks that the message of a refusal names the ways to approve and says
/// that nothing was changed.
fn names_the_ways_to_approve(message: &str) {
    assert!(message.contains("--approve"), "{message}");
    assert!(message.contains("call option approve: true"), "{message}");
    assert!(
        message.contains("not a parameter written inside the program"),
        "{message}"
    );
    assert!(message.contains("nothing was changed"), "{message}");
}

/// A change that reaches the threshold of bytes is applied and reported.
#[test]
fn a_change_that_reaches_the_size_threshold_is_applied_and_reported() {
    let world = World::new();
    let files = new_files(&world, 1);
    let env = env(
        &world,
        records(&files, 600),
        TestHost::linux(),
        config(0, 500),
    );
    let outcome = run(&env);
    assert!(outcome.is_ok(), "{:?}", outcome.error);
    assert_eq!(world.content(&files[0]).len(), 600);
    assert!(threshold_entry(&outcome).is_some());
}

#[test]
fn the_larger_of_the_sizes_before_and_after_counts() {
    let world = World::new();
    let big = world.file("big.txt");
    let record = entry(&big, 2).with("before", Value::Int(900));
    let env = env(&world, vec![record], TestHost::linux(), config(0, 500));
    let outcome = run(&env);
    assert!(outcome.is_ok(), "{:?}", outcome.error);
    assert!(threshold_entry(&outcome).is_some());
}

#[test]
fn the_host_variable_approves_the_call() {
    let world = World::new();
    let files = new_files(&world, 3);
    let host = TestHost::linux().with_var(APPROVAL_ENV, "1");
    let env = with_option(env(&world, records(&files, 100), host, config(3, 0)), None);
    let outcome = run(&env);
    assert!(outcome.is_ok(), "{:?}", outcome.error);
    assert_eq!(outcome.status, ReportStatus::Ok);
    assert_eq!(world.content(&files[2]).len(), 100);
}

/// The environment of a call with elevated rights, which the rule of the zones
/// holds back, and with the given call option `approve`.
fn with_option(env: ExecEnv, approve: Option<bool>) -> ExecEnv {
    env.with_options(Arc::new(RequestOptions {
        approve,
        privilege: Some(Privilege::Elevated),
        ..RequestOptions::default()
    }))
}

#[test]
fn the_call_option_approves_the_call() {
    let world = World::new();
    let files = new_files(&world, 3);
    let env = with_option(
        env(
            &world,
            records(&files, 100),
            TestHost::linux(),
            config(3, 0),
        ),
        Some(true),
    );
    let outcome = run(&env);
    assert!(outcome.is_ok(), "{:?}", outcome.error);
    assert_eq!(outcome.status, ReportStatus::Ok);
    assert_eq!(world.content(&files[2]).len(), 100);
}

#[test]
fn the_call_option_wins_over_the_variable_and_the_extension_wins_over_both() {
    let world = World::new();
    let files = new_files(&world, 3);
    let host = TestHost::linux().with_var(APPROVAL_ENV, "1");
    let withheld = with_option(
        env(&world, records(&files, 100), host, config(3, 0)),
        Some(false),
    );
    assert_eq!(run(&withheld).status, ReportStatus::Planned);
    untouched(&world, &files);

    let granted = with_option(
        env(
            &world,
            records(&files, 100),
            TestHost::linux(),
            config(3, 0),
        ),
        Some(false),
    )
    .with_extension(Arc::new(ApprovalPolicy::Granted));
    assert!(run(&granted).is_ok());
}

#[test]
fn an_absent_call_option_leaves_the_decision_to_the_variable() {
    let world = World::new();
    let files = new_files(&world, 3);
    let host = TestHost::linux().with_var(APPROVAL_ENV, "1");
    let env = with_option(env(&world, records(&files, 100), host, config(3, 0)), None);
    assert!(run(&env).is_ok());
}

/// A script of two operations, each with its own source of `count` files.
fn two_operations(
    world: &World,
    first: usize,
    second: usize,
) -> (ExecEnv, Vec<String>, Vec<String>) {
    let one = new_files(world, first);
    let two: Vec<String> = (0..second)
        .map(|index| world.file(&format!("g{index}.txt")))
        .collect();
    let registry = registry(
        &[LIST, SECOND, SIZED],
        vec![
            Arc::new(Source::new(LIST, records(&one, 100))),
            Arc::new(Source::new(SECOND, records(&two, 100))),
            Arc::new(SizedWrite),
        ],
    );
    let env = ExecEnv::new(
        registry,
        world.vfs.clone(),
        world.log.clone(),
        world.clock.clone(),
        Arc::new(TestHost::linux()),
    )
    .with_config(config(3, 0));
    (env, one, two)
}

fn script_of_two() -> nurt_plan::Plan {
    let operation = |index: u32, source: &str| {
        PlanStatement::Operation(OperationPlan {
            index,
            pipeline: pipeline(
                None,
                vec![
                    stage(source, Phase::Source, Vec::new()),
                    stage(SIZED, Phase::Mutate, Vec::new()),
                ],
            ),
        })
    };
    plan(vec![operation(0, LIST), operation(1, SECOND)])
}

/// The sum of a script reaches the threshold with its second effect, which is
/// applied and reported.
#[test]
fn the_sum_of_the_effects_of_a_script_reaches_the_threshold() {
    // Two targets and then two more: neither effect reaches three targets,
    // the program does with the second.
    let world = World::new();
    let (env, one, two) = two_operations(&world, 2, 2);
    let outcome = Executor::new().run(&script_of_two(), &env);
    assert!(outcome.is_ok(), "{:?}", outcome.error);
    assert_eq!(world.content(&one[0]).len(), 100);
    assert_eq!(world.content(&two[0]).len(), 100);
    let entry = threshold_entry(&outcome).expect("the entry of the threshold");
    assert_eq!(entry.count, Some(4));
}

#[test]
fn an_approved_script_applies_every_effect() {
    let world = World::new();
    let (env, one, two) = two_operations(&world, 2, 2);
    let env = with_option(env, Some(true));
    let outcome = Executor::new().run(&script_of_two(), &env);
    assert!(outcome.is_ok(), "{:?}", outcome.error);
    assert_eq!(world.content(&one[1]).len(), 100);
    assert_eq!(world.content(&two[1]).len(), 100);
}

#[test]
fn a_script_below_the_threshold_in_total_is_applied() {
    let world = World::new();
    let (env, _, two) = two_operations(&world, 1, 1);
    let outcome = Executor::new().run(&script_of_two(), &env);
    assert!(outcome.is_ok(), "{:?}", outcome.error);
    assert_eq!(world.content(&two[0]).len(), 100);
    assert!(threshold_entry(&outcome).is_none());
}

#[test]
fn a_false_value_of_the_variable_does_not_approve() {
    let world = World::new();
    let files = new_files(&world, 3);
    for value in ["0", "no", "later"] {
        let host = TestHost::linux().with_var(APPROVAL_ENV, value);
        let env = with_option(env(&world, records(&files, 100), host, config(3, 0)), None);
        assert_eq!(run(&env).status, ReportStatus::Planned, "{value}");
    }
    untouched(&world, &files);
}

#[test]
fn the_extension_of_the_host_wins_over_the_variable() {
    let world = World::new();
    let files = new_files(&world, 3);
    let granted = with_option(
        env(
            &world,
            records(&files, 100),
            TestHost::linux(),
            config(3, 0),
        ),
        None,
    )
    .with_extension(Arc::new(ApprovalPolicy::Granted));
    assert!(run(&granted).is_ok());

    let world = World::new();
    let files = new_files(&world, 3);
    let host = TestHost::linux().with_var(APPROVAL_ENV, "1");
    let required = with_option(env(&world, records(&files, 100), host, config(3, 0)), None)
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

/// The plan of `LIST |> SIZED |> verify check: (SECOND |> SIZED)`: the effect
/// in the check is the effect of a pipeline argument.
fn verified_plan() -> nurt_plan::Plan {
    let check = BoundPipeline {
        head: BoundHead::Stage(stage(SECOND, Phase::Source, Vec::new())),
        stages: vec![stage(SIZED, Phase::Mutate, Vec::new())],
        span: None,
    };
    single(pipeline(
        None,
        vec![
            stage(LIST, Phase::Source, Vec::new()),
            stage(SIZED, Phase::Mutate, Vec::new()),
            stage(
                "verify",
                Phase::Verify,
                vec![BoundArg::given("check", BoundExpr::Sub { p: check })],
            ),
        ],
    ))
}

/// An environment whose main pipeline writes `main` and whose check writes
/// `nested`.
fn nested_env(
    world: &World,
    main: Vec<Record>,
    nested: Vec<Record>,
    config: Arc<Config>,
    options: RequestOptions,
) -> ExecEnv {
    let registry = registry(
        &[LIST, SECOND, SIZED],
        vec![
            Arc::new(Source::new(LIST, main)),
            Arc::new(Source::new(SECOND, nested)),
            Arc::new(SizedWrite),
        ],
    );
    ExecEnv::new(
        registry,
        world.vfs.clone(),
        world.log.clone(),
        world.clock.clone(),
        Arc::new(TestHost::linux()),
    )
    .with_config(config)
    .with_options(Arc::new(options))
}

fn approving(approve: bool) -> RequestOptions {
    RequestOptions {
        approve: Some(approve),
        base: Some(nurt_testkit::paths::abs("/data")),
        ..RequestOptions::default()
    }
}

fn nested_files(world: &World, count: usize) -> Vec<String> {
    (0..count)
        .map(|index| world.file(&format!("n{index}.txt")))
        .collect()
}

/// The effects of a pipeline argument count in the sum of the program.
#[test]
fn the_effects_of_a_pipeline_argument_count_in_the_sum_of_the_program() {
    // Two targets in the main pipeline and two in the check: neither reaches
    // three targets alone, the program does with the check.
    let world = World::new();
    let main = new_files(&world, 2);
    let nested = nested_files(&world, 2);
    let env = nested_env(
        &world,
        records(&main, 100),
        records(&nested, 100),
        config(3, 0),
        approving(false),
    );
    let outcome = Executor::new().run(&verified_plan(), &env);
    assert!(outcome.is_ok(), "{:?}", outcome.error);
    for file in main.iter().chain(&nested) {
        assert_eq!(world.content(file).len(), 100, "{file}");
    }
    let entry = threshold_entry(&outcome).expect("the entry of the threshold");
    assert_eq!(entry.count, Some(4));
}

#[test]
fn an_approved_call_applies_the_effects_of_a_pipeline_argument() {
    let world = World::new();
    let main = new_files(&world, 2);
    let nested = nested_files(&world, 2);
    let env = nested_env(
        &world,
        records(&main, 100),
        records(&nested, 100),
        config(3, 0),
        approving(true),
    );
    let outcome = Executor::new().run(&verified_plan(), &env);
    assert!(outcome.is_ok(), "{:?}", outcome.error);
    for file in main.iter().chain(&nested) {
        assert_eq!(world.content(file).len(), 100, "{file}");
    }
}

/// An effect of a pipeline argument outside the project needs no approval.
#[test]
fn an_effect_of_a_pipeline_argument_outside_the_project_needs_no_approval() {
    let world = World::new();
    let main = new_files(&world, 1);
    let outside = "/srv/other/n.txt";
    world
        .vfs
        .create_dir_all(&test_path("/srv/other").unwrap())
        .unwrap();
    world
        .vfs
        .write_file(&test_path(outside).unwrap(), ORIGINAL)
        .unwrap();
    let plain = nested_env(
        &world,
        records(&main, 100),
        vec![entry(outside, 100)],
        Arc::new(Config::default()),
        approving(false),
    );
    let outcome = Executor::new().run(&verified_plan(), &plain);
    assert!(outcome.is_ok(), "{:?}", outcome.error);
    assert_eq!(world.content(outside).len(), 100);

    let world_approved = World::new();
    let main = new_files(&world_approved, 1);
    world_approved
        .vfs
        .create_dir_all(&test_path("/srv/other").unwrap())
        .unwrap();
    world_approved
        .vfs
        .write_file(&test_path(outside).unwrap(), ORIGINAL)
        .unwrap();
    let approved = nested_env(
        &world_approved,
        records(&main, 100),
        vec![entry(outside, 100)],
        Arc::new(Config::default()),
        approving(true),
    );
    let outcome = Executor::new().run(&verified_plan(), &approved);
    assert!(outcome.is_ok(), "{:?}", outcome.error);
    assert_eq!(world_approved.content(outside).len(), 100);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
