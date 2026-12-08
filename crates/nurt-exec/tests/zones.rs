// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-exec/tests/zones.rs
// Responsibility:   Approval by the zones of risk: the free zone, the zone that needs approval and the data that decide.
// Dependencies:     nurt_contracts, nurt_exec, nurt_plan, nurt_testkit
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Approval by the zones of risk.
//!
//! The effect of the tests writes `size` bytes into each file of its input.
//! The project of the calls is `/data`; the temporary directory of the host is
//! `/tmp` and its home directory `/home/user`. The class of the effect (its
//! effect kind and its reversibility) is changed on the planned stage, as the
//! catalog does for a real command.
//!
//! The host of the tests is a Linux host and the rule compares the paths of
//! the changes with its POSIX directories. On Windows the virtual file system
//! needs a drive letter, so the paths of the changes (`C:/data/a.txt`) and the
//! directories of the host (`/data`, `/home/user`, `/etc`) cannot agree; the
//! tests run on Unix. The rule reads the host as data and has no code of its
//! own for Windows; its Windows directories are covered by the tests of
//! `nurt-report` and of `nurt_exec::zones`.

#![cfg(unix)]
#![allow(
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "tests fail by panicking"
)]

mod common;

use std::sync::Arc;

use common::{ORIGINAL, SizedWrite, Source, World, entry, error_of, sized_plan};
use nurt_contracts::bound::{BoundArg, BoundExpr};
use nurt_contracts::config::Config;
use nurt_contracts::envelope::{Privilege, RequestOptions};
use nurt_contracts::error::{ErrorCode, Result};
use nurt_contracts::journal::MutationTx;
use nurt_contracts::kinds::{EffectKind, Reversibility};
use nurt_contracts::report::{Irreversible, IrreversibleEntry, ReportStatus};
use nurt_contracts::stage::{
    BoundArgs, EffectOutcome, EffectPlan, EffectStage, ElevatedRun, ExecCtx, StageDescriptor,
    StageImpl, StageInput,
};
use nurt_contracts::value::Record;
use nurt_exec::{ExecEnv, Executor, Outcome, ProjectRoots};
use nurt_plan::{Plan, PlanStatement, PlannedStage};
use nurt_testkit::vfs::test_path;

const LIST: &str = "mock.list";
const PROJECT: &str = "/data";

fn put(world: &World, path: &str) -> String {
    let dir = path.rsplit_once('/').map_or("/", |(dir, _)| dir);
    world.vfs.create_dir_all(&test_path(dir).unwrap()).unwrap();
    world
        .vfs
        .write_file(&test_path(path).unwrap(), ORIGINAL)
        .unwrap();
    path.to_owned()
}

fn record(path: &str) -> Record {
    entry(path, 5)
}

fn options(base: Option<&str>) -> RequestOptions {
    RequestOptions {
        base: base.map(str::to_owned),
        ..RequestOptions::default()
    }
}

/// Plan of the effect with its class changed by `tweak`.
fn plan_with(tweak: impl FnOnce(&mut PlannedStage)) -> Plan {
    let mut plan = sized_plan(LIST);
    let Some(PlanStatement::Operation(operation)) = plan.statements.first_mut() else {
        panic!("the plan has one operation");
    };
    let effect = operation.pipeline.stages.last_mut().unwrap();
    tweak(effect);
    plan
}

fn env(world: &World, records: Vec<Record>, config: Config, options: RequestOptions) -> ExecEnv {
    world
        .env(
            &[LIST, common::SIZED],
            vec![Arc::new(Source::new(LIST, records)), Arc::new(SizedWrite)],
        )
        .with_config(Arc::new(config))
        .with_options(Arc::new(options))
}

fn run(env: &ExecEnv, plan: &Plan) -> Outcome {
    Executor::new().run(plan, env)
}

fn run_plain(world: &World, path: &str, config: Config, options: RequestOptions) -> Outcome {
    let env = env(world, vec![record(path)], config, options);
    run(&env, &sized_plan(LIST))
}

fn approved() -> RequestOptions {
    RequestOptions {
        approve: Some(true),
        ..options(Some(PROJECT))
    }
}

fn assert_applied(outcome: &Outcome, world: &World, path: &str) -> bool {
    assert!(outcome.is_ok(), "{:?}", outcome.error);
    assert_eq!(outcome.status, ReportStatus::Ok);
    assert_eq!(world.content(path).len(), 5, "{path}");
    true
}

fn assert_held_back(outcome: &Outcome, world: &World, path: &str) -> nurt_contracts::error::Error {
    assert_eq!(outcome.status, ReportStatus::Planned);
    let error = error_of(outcome).clone();
    assert_eq!(error.code(), ErrorCode::ApprovalRequired);
    assert_eq!(error.problem.as_deref(), Some("approval_required"));
    assert_eq!(error.details["zone"], "approval");
    assert_eq!(world.content(path), ORIGINAL, "{path} was not changed");
    assert_eq!(world.begins(), 0, "the journal was not asked to begin");
    error
}

#[test]
fn a_write_in_the_project_needs_no_approval() {
    let world = World::new();
    let path = world.file("a.txt");
    let outcome = run_plain(&world, &path, Config::default(), options(Some(PROJECT)));
    assert!(assert_applied(&outcome, &world, &path));
}

#[test]
fn a_write_in_the_temporary_directory_needs_no_approval() {
    let world = World::new();
    let path = put(&world, "/tmp/work/a.txt");
    let outcome = run_plain(&world, &path, Config::default(), options(Some(PROJECT)));
    assert!(assert_applied(&outcome, &world, &path));
}

#[test]
fn a_write_outside_the_project_needs_approval() {
    let world = World::new();
    let path = put(&world, "/srv/other/a.txt");
    let outcome = run_plain(&world, &path, Config::default(), options(Some(PROJECT)));
    let error = assert_held_back(&outcome, &world, &path);
    assert!(
        error.message.contains("(zone: approval)"),
        "{}",
        error.message
    );
    assert!(
        error
            .message
            .contains("outside the free zone `/srv/other/a.txt`"),
        "{}",
        error.message
    );
    assert_eq!(error.details["outside"], 1);
    assert_eq!(error.details["approve"]["flag"], "--approve");
}

#[test]
fn the_report_gives_the_zone_and_the_reason_in_one_line() {
    let world = World::new();
    let path = put(&world, "/srv/other/a.txt");
    let outcome = run_plain(&world, &path, Config::default(), options(Some(PROJECT)));
    let error = error_of(&outcome);
    assert!(!error.message.contains('\n'), "{}", error.message);
    assert_eq!(
        error.details["reason"],
        "outside the free zone `/srv/other/a.txt`"
    );
}

#[test]
fn a_write_in_the_home_directory_outside_the_project_needs_approval() {
    let world = World::new();
    let path = put(&world, "/home/user/notes.txt");
    let outcome = run_plain(&world, &path, Config::default(), options(Some(PROJECT)));
    let error = assert_held_back(&outcome, &world, &path);
    assert!(
        error
            .message
            .contains("home directory outside the project `/home/user/notes.txt`"),
        "{}",
        error.message
    );
}

#[test]
fn a_project_below_the_home_directory_is_free() {
    let world = World::new();
    let path = put(&world, "/home/user/project/src/a.txt");
    let outcome = run_plain(
        &world,
        &path,
        Config::default(),
        options(Some("/home/user/project")),
    );
    assert!(assert_applied(&outcome, &world, &path));
}

#[test]
fn a_write_in_a_system_directory_needs_approval_even_without_a_project() {
    let world = World::new();
    let path = put(&world, "/etc/app/app.conf");
    let outcome = run_plain(&world, &path, Config::default(), options(None));
    let error = assert_held_back(&outcome, &world, &path);
    assert!(
        error
            .message
            .contains("system directory `/etc/app/app.conf`"),
        "{}",
        error.message
    );
}

#[test]
fn without_a_project_a_path_elsewhere_is_free_and_the_home_directory_is_not() {
    let world = World::new();
    let path = put(&world, "/srv/other/a.txt");
    let outcome = run_plain(&world, &path, Config::default(), options(None));
    assert!(assert_applied(&outcome, &world, &path));

    let world = World::new();
    let home = put(&world, "/home/user/notes.txt");
    let outcome = run_plain(&world, &home, Config::default(), options(None));
    assert_held_back(&outcome, &world, &home);
}

#[test]
fn approval_applies_a_write_outside_the_project() {
    let world = World::new();
    let path = put(&world, "/srv/other/a.txt");
    let outcome = run_plain(&world, &path, Config::default(), approved());
    assert!(assert_applied(&outcome, &world, &path));
}

#[test]
fn an_external_effect_needs_approval() {
    let world = World::new();
    let path = world.file("a.txt");
    let plan = plan_with(|stage| stage.stage.effect = EffectKind::External);
    let env = env(
        &world,
        vec![record(&path)],
        Config::default(),
        options(Some(PROJECT)),
    );
    let error = assert_held_back(&run(&env, &plan), &world, &path);
    assert!(
        error.message.contains("external effect"),
        "{}",
        error.message
    );
    assert_eq!(error.details["outside"], 0);
}

#[test]
fn an_irreversible_effect_needs_approval_and_approval_applies_it() {
    let world = World::new();
    let path = world.file("a.txt");
    let plan = plan_with(|stage| stage.reversibility = Reversibility::Irreversible);
    let held = env(
        &world,
        vec![record(&path)],
        Config::default(),
        options(Some(PROJECT)),
    );
    let error = assert_held_back(&run(&held, &plan), &world, &path);
    assert!(
        error.message.contains("irreversible effect"),
        "{}",
        error.message
    );

    let granted = env(&world, vec![record(&path)], Config::default(), approved());
    assert_applied(&run(&granted, &plan), &world, &path);
}

#[test]
fn the_reasons_of_an_effect_are_listed_together() {
    let world = World::new();
    let path = world.file("a.txt");
    let plan = plan_with(|stage| {
        stage.stage.effect = EffectKind::External;
        stage.reversibility = Reversibility::Irreversible;
    });
    let env = env(
        &world,
        vec![record(&path)],
        Config::default(),
        options(Some(PROJECT)),
    );
    let outcome = run(&env, &plan);
    assert_eq!(
        error_of(&outcome).details["reason"],
        "external effect; irreversible effect"
    );
}

/// Delegates to [`SizedWrite`] and states what the effect reaches, as the
/// stages of a fetch, a pull and a stop of an own job do.
static SIZED_WRITE: SizedWrite = SizedWrite;

struct Confined(Vec<String>);

impl StageImpl for Confined {
    fn descriptor(&self) -> StageDescriptor {
        SIZED_WRITE.descriptor()
    }

    fn as_effect(&self) -> Option<&dyn EffectStage> {
        Some(self)
    }
}

impl EffectStage for Confined {
    fn plan<'a>(
        &'a self,
        args: &'a BoundArgs,
        input: StageInput<'a>,
        ctx: &'a ExecCtx,
    ) -> Result<EffectPlan> {
        Ok(SIZED_WRITE
            .plan(args, input, ctx)?
            .confined_to(self.0.clone()))
    }

    fn apply<'a>(
        &'a self,
        args: &'a BoundArgs,
        plan: EffectPlan,
        tx: &mut dyn MutationTx,
        ctx: &'a ExecCtx,
    ) -> Result<EffectOutcome<'a>> {
        SIZED_WRITE.apply(args, plan, tx, ctx)
    }
}

/// Delegates to [`SizedWrite`] and announces an irreversible effect in its
/// plan, as `run` does for a program that the catalog marks.
struct Announcing;

impl StageImpl for Announcing {
    fn descriptor(&self) -> StageDescriptor {
        SIZED_WRITE.descriptor()
    }

    fn as_effect(&self) -> Option<&dyn EffectStage> {
        Some(self)
    }
}

impl EffectStage for Announcing {
    fn plan<'a>(
        &'a self,
        args: &'a BoundArgs,
        input: StageInput<'a>,
        ctx: &'a ExecCtx,
    ) -> Result<EffectPlan> {
        let mut plan = SIZED_WRITE.plan(args, input, ctx)?;
        plan.irreversible
            .push(IrreversibleEntry::new(Irreversible::ExternalEffect));
        Ok(plan)
    }

    fn apply<'a>(
        &'a self,
        args: &'a BoundArgs,
        plan: EffectPlan,
        tx: &mut dyn MutationTx,
        ctx: &'a ExecCtx,
    ) -> Result<EffectOutcome<'a>> {
        SIZED_WRITE.apply(args, plan, tx, ctx)
    }
}

#[test]
fn an_irreversible_effect_announced_in_the_plan_needs_approval() {
    let world = World::new();
    let path = world.file("a.txt");
    let build = |options: RequestOptions| {
        world
            .env(
                &[LIST, common::SIZED],
                vec![
                    Arc::new(Source::new(LIST, vec![record(&path)])),
                    Arc::new(Announcing),
                ],
            )
            .with_config(Arc::new(Config::default()))
            .with_options(Arc::new(options))
    };
    let plan = sized_plan(LIST);
    let error = assert_held_back(&run(&build(options(Some(PROJECT))), &plan), &world, &path);
    assert!(
        error.message.contains("irreversible effect"),
        "{}",
        error.message
    );
    assert_applied(&run(&build(approved()), &plan), &world, &path);
}

/// Runs the effect that states `reach` with the class of a remote command that
/// cannot be undone, over one file.
fn run_confined(world: &World, path: &str, reach: &[&str]) -> Outcome {
    let plan = plan_with(|stage| {
        stage.stage.effect = EffectKind::External;
        stage.reversibility = Reversibility::Irreversible;
    });
    let reach = reach.iter().map(|path| (*path).to_owned()).collect();
    let env = world
        .env(
            &[LIST, common::SIZED],
            vec![
                Arc::new(Source::new(LIST, vec![record(path)])),
                Arc::new(Confined(reach)),
            ],
        )
        .with_config(Arc::new(Config::default()))
        .with_options(Arc::new(options(Some(PROJECT))));
    run(&env, &plan)
}

#[test]
fn an_effect_that_states_what_it_reaches_is_not_judged_by_its_class() {
    let world = World::new();
    let path = world.file("a.txt");
    let outcome = run_confined(&world, &path, &[PROJECT]);
    assert!(assert_applied(&outcome, &world, &path));
}

#[test]
fn an_effect_that_reaches_nothing_needs_no_approval_in_the_project() {
    let world = World::new();
    let path = world.file("a.txt");
    let outcome = run_confined(&world, &path, &[]);
    assert!(assert_applied(&outcome, &world, &path));
}

#[test]
fn a_path_that_a_confined_effect_reaches_outside_the_project_needs_approval() {
    let world = World::new();
    let path = world.file("a.txt");
    let outcome = run_confined(&world, &path, &["/srv/other/repo"]);
    let error = assert_held_back(&outcome, &world, &path);
    assert!(
        error
            .message
            .contains("outside the free zone `/srv/other/repo`"),
        "{}",
        error.message
    );
    assert!(
        !error.message.contains("external effect"),
        "{}",
        error.message
    );
}

#[test]
fn a_change_of_a_confined_effect_outside_the_project_needs_approval() {
    let world = World::new();
    let path = put(&world, "/srv/other/a.txt");
    let outcome = run_confined(&world, &path, &[PROJECT]);
    assert!(!format!("{:?}", assert_held_back(&outcome, &world, &path)).is_empty());
}

#[test]
fn elevated_rights_need_approval() {
    let world = World::new();
    let path = world.file("a.txt");
    let elevated = RequestOptions {
        privilege: Some(Privilege::Elevated),
        ..options(Some(PROJECT))
    };
    let outcome = run_plain(&world, &path, Config::default(), elevated);
    let error = assert_held_back(&outcome, &world, &path);
    assert!(
        error.message.contains("elevated rights"),
        "{}",
        error.message
    );

    // The call parameter written on the stage counts the same.
    let plan = plan_with(|stage| {
        stage.stage.args.push(BoundArg::given(
            "privilege",
            BoundExpr::Enum {
                v: "elevated".to_owned(),
            },
        ));
    });
    let env_stage = env(
        &world,
        vec![record(&path)],
        Config::default(),
        options(Some(PROJECT)),
    );
    assert_held_back(&run(&env_stage, &plan), &world, &path);

    // So does the elevated run of `privilege: auto`.
    let marked = env(
        &world,
        vec![record(&path)],
        Config::default(),
        options(Some(PROJECT)),
    )
    .with_extension(Arc::new(ElevatedRun {
        backend: "sudo".to_owned(),
    }));
    assert_held_back(&run(&marked, &sized_plan(LIST)), &world, &path);
}

#[test]
fn elevated_rights_with_approval_run() {
    let world = World::new();
    let path = world.file("a.txt");
    let elevated = RequestOptions {
        privilege: Some(Privilege::Elevated),
        approve: Some(true),
        ..options(Some(PROJECT))
    };
    let outcome = run_plain(&world, &path, Config::default(), elevated);
    assert!(assert_applied(&outcome, &world, &path));
}

#[test]
fn the_switch_turns_the_rule_off() {
    let world = World::new();
    let path = put(&world, "/srv/other/a.txt");
    let mut config = Config::default();
    config.scope.zones = false;
    let outcome = run_plain(&world, &path, config, options(Some(PROJECT)));
    assert_applied(&outcome, &world, &path);

    let plan = plan_with(|stage| stage.stage.effect = EffectKind::External);
    let mut config = Config::default();
    config.scope.zones = false;
    let env = env(&world, vec![record(&path)], config, options(Some(PROJECT)));
    assert!(run(&env, &plan).is_ok());
}

#[test]
fn a_listed_directory_belongs_to_the_free_zone() {
    let world = World::new();
    let path = put(&world, "/srv/other/a.txt");
    let mut config = Config::default();
    config.scope.free_dirs = vec!["/srv/other/".to_owned()];
    let outcome = run_plain(&world, &path, config, options(Some(PROJECT)));
    assert!(assert_applied(&outcome, &world, &path));
}

#[test]
fn the_roots_that_the_host_trusts_belong_to_the_free_zone() {
    let world = World::new();
    let path = put(&world, "/srv/other/b.txt");
    let env = env(
        &world,
        vec![record(&path)],
        Config::default(),
        options(Some(PROJECT)),
    )
    .with_extension(Arc::new(ProjectRoots::new(["/srv/other"])));
    assert!(run(&env, &sized_plan(LIST)).is_ok());
    assert_eq!(world.content(&path).len(), 5);
}

#[test]
fn the_project_roots_of_the_configuration_alone_do_not_widen_the_free_zone() {
    // The engine passes the roots that a project file did not set; the
    // executor does not read `scope.project_roots` itself, so that a value
    // that came from a repository cannot free a path.
    let world = World::new();
    let path = put(&world, "/srv/other/a.txt");
    let mut config = Config::default();
    config.scope.project_roots = vec!["/srv/other".to_owned()];
    config.scope.base = Some("/srv/other".to_owned());
    let outcome = run_plain(&world, &path, config, options(Some(PROJECT)));
    assert!(!format!("{:?}", assert_held_back(&outcome, &world, &path)).is_empty());
}

#[test]
fn a_directory_that_only_starts_like_the_project_is_outside() {
    let world = World::new();
    let path = put(&world, "/database/a.txt");
    let outcome = run_plain(&world, &path, Config::default(), options(Some(PROJECT)));
    assert!(!format!("{:?}", assert_held_back(&outcome, &world, &path)).is_empty());
}

#[test]
fn the_thresholds_still_apply_in_the_free_zone() {
    let world = World::new();
    let files: Vec<String> = (0..3).map(|n| world.file(&format!("f{n}.txt"))).collect();
    let mut config = Config::default();
    config.scope.approve_targets = 3;
    let records = files.iter().map(|file| record(file)).collect();
    let env = env(&world, records, config, options(Some(PROJECT)));
    let outcome = run(&env, &sized_plan(LIST));
    assert_eq!(outcome.status, ReportStatus::Planned);
    let error = error_of(&outcome);
    assert_eq!(error.code(), ErrorCode::ApprovalRequired);
    assert_eq!(error.details["zone"], "free");
    assert!(error.message.contains("(zone: free)"), "{}", error.message);
}

#[test]
fn a_reading_program_is_never_held_back() {
    use common::{count_stage, pipeline, single, stage};
    use nurt_contracts::bound::Phase;

    let world = World::new();
    let path = put(&world, "/etc/app/app.conf");
    let env = env(
        &world,
        vec![record(&path)],
        Config::default(),
        options(Some(PROJECT)),
    );
    let plan = single(pipeline(
        None,
        vec![stage(LIST, Phase::Source, Vec::new()), count_stage()],
    ));
    assert!(run(&env, &plan).is_ok());
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
