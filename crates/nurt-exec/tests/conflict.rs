// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-exec/tests/conflict.rs
// Responsibility:   Default detection of conflicts and the checks before the first change, with an effect that declares its targets without an expected state.
// Dependencies:     nurt_contracts, nurt_exec, nurt_testkit
// Author:           Danaco Official
// Version:          0.1.3, 2026-11-29
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Default detection of conflicts and the checks before the first change,
//! with an effect that declares its targets without an expected state.
//!
//! The effect of the tests chooses the change by the name of the file: a name
//! that starts with `rm-` is removed, one that starts with `new-` is created,
//! any other file is written. After the plan, another program rewrites every
//! file whose name contains `hot-`.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "tests fail by panicking"
)]

mod common;

use std::sync::Arc;

use common::{
    ORIGINAL, SABOTAGED, Source, World, descriptor, entry, error_of, path_of, pipeline, single,
    stage,
};
use nurt_contracts::bound::Phase;
use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::fs::AbsPath;
use nurt_contracts::journal::{ConflictPolicy, FileOp, MutationTx, apply_ops};
use nurt_contracts::record::{Change, ChangeAction};
use nurt_contracts::stage::{
    BoundArgs, EffectOutcome, EffectPlan, EffectStage, ExecCtx, InputKinds, RecordStream,
    StageDescriptor, StageImpl, StageInput, StageOutput,
};
use nurt_contracts::value::{Record, RecordKind, Value};
use nurt_exec::{ExecEnv, Executor, Outcome};
use nurt_testkit::host::TestHost;
use nurt_testkit::journal::TxState;
use nurt_testkit::vfs::VirtualFs;

const LIST: &str = "mock.list";
const BLIND: &str = "mock.blind";

/// Rewrite of the same length as `ORIGINAL`: size and, on the virtual clock,
/// the modification time stay the same.
const TAMPERED: &[u8] = b"tampered";

struct Targets(Vec<AbsPath>);

/// Changes the files of its input without having read them, so that it
/// declares no expected state. With `intruder` another program rewrites the
/// files whose name contains `hot-` after the plan and before the change.
struct Blind {
    intruder: Option<Arc<VirtualFs>>,
}

fn name_of(path: &AbsPath) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

impl StageImpl for Blind {
    fn descriptor(&self) -> StageDescriptor {
        descriptor(BLIND, false, InputKinds::Only(vec![RecordKind::Entry]))
    }

    fn as_effect(&self) -> Option<&dyn EffectStage> {
        Some(self)
    }
}

impl EffectStage for Blind {
    fn plan<'a>(
        &'a self,
        _args: &'a BoundArgs,
        input: StageInput<'a>,
        _ctx: &'a ExecCtx,
    ) -> Result<EffectPlan> {
        let mut plan = EffectPlan::new();
        let mut targets = Vec::new();
        for item in input.into_records()? {
            let text = path_of(&item?);
            plan.changes
                .push(Change::new(text.as_str(), ChangeAction::Modify));
            targets.push(AbsPath::new(&text)?);
        }
        plan.bulk = targets.len() > 1;
        Ok(plan.with_state(Targets(targets)))
    }

    fn apply<'a>(
        &'a self,
        _args: &'a BoundArgs,
        mut plan: EffectPlan,
        tx: &mut dyn MutationTx,
        _ctx: &'a ExecCtx,
    ) -> Result<EffectOutcome<'a>> {
        let Targets(targets) = plan
            .take_state::<Targets>()
            .ok_or_else(|| Error::new(ErrorCode::Internal, "the plan has no targets"))?;
        if let Some(vfs) = &self.intruder {
            for path in targets.iter().filter(|path| name_of(path).contains("hot-")) {
                let content: &[u8] = if name_of(path).contains("same") {
                    TAMPERED
                } else {
                    SABOTAGED
                };
                vfs.write_file(path, content)?;
            }
        }
        let ops = targets
            .into_iter()
            .map(|path| {
                let name = name_of(&path);
                if name.starts_with("rm-") {
                    FileOp::remove(path)
                } else if name.starts_with("new-") {
                    FileOp::create(path, b"new".to_vec())
                } else {
                    let content = format!("written {path}").into_bytes();
                    FileOp::write(path, content)
                }
            })
            .collect();
        apply_ops(tx, ops)?;
        let effect = Record::new(RecordKind::Effect)
            .with("status", Value::Enum("ok".to_owned()))
            .with("kind", Value::Text(BLIND.to_owned()));
        let mut outcome = EffectOutcome::new(StageOutput::records(RecordStream::once(effect)));
        outcome.changes = plan.changes;
        Ok(outcome)
    }
}

fn effect(world: &World, intrude: bool) -> Arc<Blind> {
    Arc::new(Blind {
        intruder: intrude.then(|| world.vfs.clone()),
    })
}

fn stages(files: &[&str], effect: Arc<Blind>) -> Vec<Arc<dyn StageImpl>> {
    let records = files.iter().map(|file| entry(file, 1)).collect();
    vec![Arc::new(Source::new(LIST, records)), effect]
}

fn env_with(world: &World, files: &[&str], intrude: bool) -> ExecEnv {
    world.env(&[LIST, BLIND], stages(files, effect(world, intrude)))
}

fn env_on_host(world: &World, files: &[&str], host: TestHost) -> ExecEnv {
    ExecEnv::new(
        common::registry(&[LIST, BLIND], stages(files, effect(world, true))),
        world.vfs.clone(),
        world.journal.clone(),
        world.clock.clone(),
        Arc::new(host),
    )
}

fn run(env: &ExecEnv) -> Outcome {
    Executor::new().run(
        &single(pipeline(
            None,
            vec![
                stage(LIST, Phase::Source, Vec::new()),
                stage(BLIND, Phase::Mutate, Vec::new()),
            ],
        )),
        env,
    )
}

fn written(path: &str) -> Vec<u8> {
    format!("written {}", nurt_testkit::paths::abs(path)).into_bytes()
}

#[test]
fn unchanged_target_is_overwritten() {
    let world = World::new();
    let file = world.file("hot-a.txt");
    let outcome = run(&env_with(&world, &[&file], false));
    assert!(outcome.is_ok(), "{:?}", outcome.error);
    assert_eq!(world.content(&file), written(&file));
}

#[test]
fn target_changed_after_planning_is_not_overwritten() {
    let world = World::new();
    let file = world.file("hot-a.txt");
    let outcome = run(&env_with(&world, &[&file], true));
    let error = error_of(&outcome);
    assert_eq!(error.code(), ErrorCode::Stale);
    assert!(error.message.contains("NURT_CONFLICT=force"), "{error:?}");
    assert!(error.message.contains(&nurt_testkit::paths::abs(&file)));
    assert_eq!(world.content(&file), SABOTAGED);
    assert!(world.journal.committed().is_empty());
}

#[test]
fn every_changed_target_is_named_in_one_error() {
    let world = World::new();
    let files = [
        world.file("hot-a.txt"),
        world.file("hot-b.txt"),
        world.file("calm.txt"),
    ];
    let outcome = run(&env_with(&world, &[&files[0], &files[1], &files[2]], true));
    let error = error_of(&outcome);
    assert_eq!(error.code(), ErrorCode::Stale);
    assert!(error.message.contains(&nurt_testkit::paths::abs(&files[0])));
    assert!(error.message.contains(&nurt_testkit::paths::abs(&files[1])));
    assert!(!error.message.contains(&nurt_testkit::paths::abs(&files[2])));
    assert_eq!(world.content(&files[2]), ORIGINAL);
}

#[test]
fn forced_policy_overwrites_a_changed_target() {
    let world = World::new();
    let file = world.file("hot-a.txt");
    let env = env_with(&world, &[&file], true).with_extension(Arc::new(ConflictPolicy::Force));
    let outcome = run(&env);
    assert!(outcome.is_ok(), "{:?}", outcome.error);
    assert_eq!(world.content(&file), written(&file));
}

#[test]
fn environment_variable_forces_the_overwrite() {
    let world = World::new();
    let file = world.file("hot-a.txt");
    let host = TestHost::linux().with_var("NURT_CONFLICT", "force");
    let outcome = run(&env_on_host(&world, &[&file], host));
    assert!(outcome.is_ok(), "{:?}", outcome.error);
    assert_eq!(world.content(&file), written(&file));
}

#[test]
fn policy_of_the_context_wins_over_the_environment() {
    let world = World::new();
    let file = world.file("hot-a.txt");
    let host = TestHost::linux().with_var("NURT_CONFLICT", "force");
    let env = env_on_host(&world, &[&file], host).with_extension(Arc::new(ConflictPolicy::Detect));
    let outcome = run(&env);
    assert_eq!(error_of(&outcome).code(), ErrorCode::Stale);
    assert_eq!(world.content(&file), SABOTAGED);
}

#[test]
fn unknown_value_of_the_variable_keeps_the_detection() {
    let world = World::new();
    let file = world.file("hot-a.txt");
    let host = TestHost::linux().with_var("NURT_CONFLICT", "yes");
    let outcome = run(&env_on_host(&world, &[&file], host));
    assert_eq!(error_of(&outcome).code(), ErrorCode::Stale);
}

#[test]
fn rewrite_of_the_same_length_within_the_same_instant_is_detected() {
    let world = World::new();
    let file = world.file("hot-same.txt");
    assert_eq!(TAMPERED.len(), ORIGINAL.len());
    let outcome = run(&env_with(&world, &[&file], true));
    assert_eq!(error_of(&outcome).code(), ErrorCode::Stale);
    assert_eq!(world.content(&file), TAMPERED);
}

#[test]
fn removal_of_a_changed_file_is_refused() {
    let world = World::new();
    let file = world.file("rm-hot-a.txt");
    let outcome = run(&env_with(&world, &[&file], true));
    assert_eq!(error_of(&outcome).code(), ErrorCode::Stale);
    assert!(world.exists(&file));
    assert_eq!(world.content(&file), SABOTAGED);
}

#[test]
fn file_created_by_another_process_after_planning_is_a_conflict() {
    let world = World::new();
    let file = "/data/hot-new.txt".to_owned();
    let outcome = run(&env_with(&world, &[&file], true));
    assert_eq!(error_of(&outcome).code(), ErrorCode::Stale);
    assert_eq!(world.content(&file), SABOTAGED);
}

#[test]
fn all_problems_of_the_targets_are_reported_together() {
    let world = World::new();
    let hot = world.file("hot-a.txt");
    let existing = world.file("new-exists.txt");
    let missing = "/data/rm-missing.txt".to_owned();
    let long = format!("/data/new-{}", "n".repeat(300));
    let outcome = run(&env_with(&world, &[&hot, &existing, &missing, &long], true));
    let error = error_of(&outcome);
    assert_eq!(error.code(), ErrorCode::NotFound);
    assert!(error.message.contains("4 problems"), "{error:?}");
    for path in [&hot, &existing, &missing] {
        assert!(
            error.message.contains(&nurt_testkit::paths::abs(path)),
            "{error:?}"
        );
    }
    assert!(error.message.contains("name longer than 255"), "{error:?}");
    assert_eq!(world.content(&existing), ORIGINAL);
    assert!(world.exists(&hot) && !world.exists(&missing));
    let record = &world.journal.transactions()[0];
    assert!(record.applied.is_empty());
    assert_eq!(record.state, TxState::RolledBack);
}

#[test]
fn single_problem_keeps_its_own_code() {
    let world = World::new();
    let existing = world.file("new-exists.txt");
    let outcome = run(&env_with(&world, &[&existing], false));
    let error = error_of(&outcome);
    assert_eq!(error.code(), ErrorCode::Exists);
    assert!(!error.message.contains("problems"));
}

#[test]
fn problems_are_listed_in_the_detail_of_the_error() {
    let world = World::new();
    let missing = "/data/rm-missing.txt".to_owned();
    let existing = world.file("new-exists.txt");
    let outcome = run(&env_with(&world, &[&missing, &existing], false));
    let error = error_of(&outcome);
    let problems = error.details.get("problems").unwrap().as_array().unwrap();
    assert_eq!(problems.len(), 2);
    assert_eq!(problems[0]["problem"], "missing");
    assert_eq!(problems[1]["problem"], "exists");
    assert_eq!(problems[1]["code"], "E_EXISTS");
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
