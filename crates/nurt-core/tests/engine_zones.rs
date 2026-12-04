// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-core/tests/engine_zones.rs
// Responsibility:   Approval by the zones of risk through the engine: the free zone, the zone that needs approval and the call option.
// Dependencies:     nurt_contracts, nurt_testkit, serde_json, support
// Author:           Danaco Official
// Version:          0.1.5, 2026-11-30
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Approval by the zones of risk through the engine.
//!
//! The commands `find` and `remove` are test stages on a virtual file system
//! that holds three files under `/data`; `git.push` and `journal.purge` are
//! stages that change nothing, so that the class that the catalog gives them
//! (an external and an irreversible effect) is what the rule judges. The
//! configuration of the tests sets no project: the project is the `base` of
//! the call.

// Tests stop at the first unexpected value by unwrapping or panicking.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use std::sync::Arc;

use nurt_contracts::envelope::{Request, RequestOptions, Response};
use nurt_contracts::error::{ErrorCode, Result};
use nurt_contracts::report::ReportStatus;
use nurt_contracts::stage::{
    BoundArgs, EffectOutcome, EffectPlan, EffectStage, ExecCtx, InputKinds, RecordStream,
    StageDescriptor, StageImpl, StageInput, StageOutput,
};
use nurt_contracts::value::{Record, RecordKind, Value};
use nurt_core::config::ConfigSources;
use nurt_core::{Engine, EngineConfig};
use nurt_testkit::clock::VirtualClock;
use nurt_testkit::host::TestHost;
use nurt_testkit::journal::RecordingJournal;
use nurt_testkit::vfs::{VirtualFs, test_path};
use serde_json::json;
use support::{FILES, Find, Programs, Remove, find_stage, program, remove_stage};

const REMOVE_ALL: &str = "find /data |> remove";
const PUSH: &str = "git.push";
const PURGE: &str = "journal.purge";

/// A stage that changes nothing and reports its name.
struct Quiet(&'static str);

impl StageImpl for Quiet {
    fn descriptor(&self) -> StageDescriptor {
        StageDescriptor {
            command: self.0.to_owned(),
            source: true,
            input: InputKinds::None,
        }
    }

    fn as_effect(&self) -> Option<&dyn EffectStage> {
        Some(self)
    }
}

impl EffectStage for Quiet {
    fn plan<'a>(
        &'a self,
        _args: &'a BoundArgs,
        _input: StageInput<'a>,
        _ctx: &'a ExecCtx,
    ) -> Result<EffectPlan> {
        Ok(EffectPlan::new())
    }

    fn apply<'a>(
        &'a self,
        _args: &'a BoundArgs,
        _plan: EffectPlan,
        _tx: &mut dyn nurt_contracts::journal::MutationTx,
        _ctx: &'a ExecCtx,
    ) -> Result<EffectOutcome<'a>> {
        let record = Record::new(RecordKind::Effect)
            .with("status", Value::Enum("ok".to_owned()))
            .with("kind", Value::Text(self.0.to_owned()));
        Ok(EffectOutcome::new(StageOutput::records(
            RecordStream::once(record),
        )))
    }
}

fn external(name: &str) -> serde_json::Value {
    json!({
        "t": "stage", "name": name, "effect": "external", "phase": "mutate", "args": []
    })
}

fn local(name: &str) -> serde_json::Value {
    json!({
        "t": "stage", "name": name, "effect": "local", "phase": "mutate", "args": []
    })
}

struct World {
    engine: Engine,
    vfs: Arc<VirtualFs>,
    journal: Arc<RecordingJournal>,
}

fn world() -> World {
    let frontend = Programs::default()
        .with(REMOVE_ALL, program(find_stage(), vec![remove_stage()]))
        .with(PUSH, program(external(PUSH), Vec::new()))
        .with(PURGE, program(local(PURGE), Vec::new()));
    let clock = Arc::new(VirtualClock::new());
    let vfs = Arc::new(VirtualFs::new(clock.clone()));
    vfs.create_dir_all(&test_path("/data").unwrap()).unwrap();
    for (path, size) in FILES {
        let content = vec![b'x'; usize::try_from(size).unwrap()];
        vfs.write_file(&test_path(path).unwrap(), &content).unwrap();
    }
    let journal = Arc::new(RecordingJournal::keeping(vfs.clone()));
    let config = EngineConfig::new(clock, Arc::new(TestHost::linux()))
        .with_sources(ConfigSources::isolated())
        .without_state_dir()
        .with_fs(vfs.clone())
        .with_journal(journal.clone())
        .with_frontend(Arc::new(frontend))
        .with_stage(Arc::new(Find))
        .with_stage(Arc::new(Remove))
        .with_stage(Arc::new(Quiet(PUSH)))
        .with_stage(Arc::new(Quiet(PURGE)));
    World {
        engine: Engine::open(config).unwrap(),
        vfs,
        journal,
    }
}

fn call(world: &World, text: &str, base: Option<&str>, approve: Option<bool>) -> Response {
    let options = RequestOptions {
        base: base.map(nurt_testkit::paths::abs),
        approve,
        ..RequestOptions::default()
    };
    let response = world
        .engine
        .run(&Request::program(text).with_options(options));
    response.validate().unwrap();
    response
}

fn exists_in(world: &World, path: &str) -> bool {
    world.vfs.exists(&test_path(path).unwrap())
}

fn files_remain(world: &World) -> bool {
    FILES.iter().all(|(path, _)| exists_in(world, path))
}

#[test]
fn a_change_in_the_project_is_applied_without_approval() {
    let world = world();
    let response = call(&world, REMOVE_ALL, Some("/data"), None);
    assert_eq!(
        response.report.status,
        ReportStatus::Ok,
        "{:?}",
        response.report.error
    );
    assert!(!exists_in(&world, FILES[0].0));
}

#[test]
fn a_change_outside_the_project_returns_the_plan_and_the_error_with_its_fix() {
    let world = world();
    let response = call(&world, REMOVE_ALL, Some("/proj"), None);
    let report = &response.report;
    assert_eq!(report.status, ReportStatus::Planned, "{:?}", report.error);
    let error = report.error.as_ref().unwrap();
    assert_eq!(error.code(), ErrorCode::ApprovalRequired);
    assert_eq!(error.details["zone"], "approval");
    assert_eq!(error.details["outside"], 3);
    assert_eq!(error.fix, vec![REMOVE_ALL.to_owned()]);
    assert_eq!(report.changes.len(), 3, "the plan lists the changes");
    assert!(files_remain(&world));
    assert!(world.journal.committed().is_empty());
}

#[test]
fn the_same_program_with_the_approval_is_applied() {
    let world = world();
    let response = call(&world, REMOVE_ALL, Some("/proj"), Some(true));
    assert_eq!(
        response.report.status,
        ReportStatus::Ok,
        "{:?}",
        response.report.error
    );
    assert!(!exists_in(&world, FILES[2].0));
    assert_eq!(world.journal.committed().len(), 1);
}

#[test]
fn a_push_needs_approval_whatever_the_project() {
    let world = world();
    let response = call(&world, PUSH, Some("/data"), None);
    let report = &response.report;
    assert_eq!(report.status, ReportStatus::Planned, "{:?}", report.error);
    let error = report.error.as_ref().unwrap();
    assert_eq!(error.code(), ErrorCode::ApprovalRequired);
    assert!(
        error.message.contains("external effect"),
        "{}",
        error.message
    );
    assert!(
        error.message.contains("irreversible effect"),
        "{}",
        error.message
    );
    assert_eq!(error.fix, vec![PUSH.to_owned()]);

    let approved = call(&world, PUSH, Some("/data"), Some(true));
    assert_eq!(
        approved.report.status,
        ReportStatus::Ok,
        "{:?}",
        approved.report.error
    );
}

#[test]
fn a_purge_of_the_journal_needs_approval() {
    let world = world();
    let response = call(&world, PURGE, Some("/data"), None);
    let error = response.report.error.as_ref().unwrap();
    assert_eq!(response.report.status, ReportStatus::Planned);
    assert_eq!(error.code(), ErrorCode::ApprovalRequired);
    assert!(
        error.message.contains("irreversible effect"),
        "{}",
        error.message
    );
    assert!(
        !error.message.contains("external effect"),
        "{}",
        error.message
    );

    let approved = call(&world, PURGE, Some("/data"), Some(true));
    assert_eq!(
        approved.report.status,
        ReportStatus::Ok,
        "{:?}",
        approved.report.error
    );
}

#[test]
fn the_switch_of_the_rule_leaves_the_thresholds_only() {
    // The call of `a_change_outside_the_project_...`, with the rule off, is
    // applied.
    let table = nurt_core::config::toml_table("[scope]\nzones = false\n", "test").unwrap();
    let clock = Arc::new(VirtualClock::new());
    let vfs = Arc::new(VirtualFs::new(clock.clone()));
    vfs.create_dir_all(&test_path("/data").unwrap()).unwrap();
    for (path, size) in FILES {
        let content = vec![b'x'; usize::try_from(size).unwrap()];
        vfs.write_file(&test_path(path).unwrap(), &content).unwrap();
    }
    let journal = Arc::new(RecordingJournal::keeping(vfs.clone()));
    let frontend =
        Programs::default().with(REMOVE_ALL, program(find_stage(), vec![remove_stage()]));
    let engine = Engine::open(
        EngineConfig::new(clock, Arc::new(TestHost::linux()))
            .with_sources(ConfigSources::isolated().with_overrides(table))
            .without_state_dir()
            .with_fs(vfs.clone())
            .with_journal(journal)
            .with_frontend(Arc::new(frontend))
            .with_stage(Arc::new(Find))
            .with_stage(Arc::new(Remove)),
    )
    .unwrap();
    let options = RequestOptions {
        base: Some("/proj".to_owned()),
        ..RequestOptions::default()
    };
    let response = engine.run(&Request::program(REMOVE_ALL).with_options(options));
    assert_eq!(
        response.report.status,
        ReportStatus::Ok,
        "{:?}",
        response.report.error
    );
    assert!(!vfs.exists(&test_path(FILES[0].0).unwrap()));
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
