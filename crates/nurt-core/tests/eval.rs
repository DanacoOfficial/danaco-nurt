// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-core/tests/eval.rs
// Responsibility:   The command `eval`: text run as a program that only reads.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The command `eval` end to end: the text goes through the front end, the
//! binder, the planner and the executor, and only a program that reads runs.

// Tests stop at the first unexpected value by unwrapping or panicking.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::path::Path;
use std::sync::Arc;

use nurt_contracts::envelope::{Request, Response};
use nurt_contracts::error::ErrorCode;
use nurt_contracts::report::ReportStatus;
use nurt_core::config::ConfigSources;
use nurt_core::{Engine, EngineConfig, LanguageFrontend};

fn engine(state: &Path) -> Engine {
    let frontend = LanguageFrontend::new().expect("embedded front end");
    Engine::open(
        EngineConfig::system()
            .with_sources(ConfigSources::isolated())
            .with_state_dir(state)
            .with_frontend(Arc::new(frontend)),
    )
    .expect("engine opens in a temporary directory")
}

struct World {
    _temp: tempfile::TempDir,
    root: std::path::PathBuf,
    engine: Engine,
}

fn world() -> World {
    let temp = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let root = temp.path().canonicalize().unwrap().join("work");
    fs::create_dir_all(&root).unwrap();
    let engine = engine(&temp.path().join("state"));
    World {
        _temp: temp,
        root,
        engine,
    }
}

impl World {
    fn at(&self, name: &str) -> String {
        self.root.join(name).to_string_lossy().replace('\\', "/")
    }

    fn run(&self, program: &str) -> Response {
        let response = self.engine.run(&Request::program(program));
        response.validate().unwrap();
        response
    }
}

fn code(response: &Response) -> Option<ErrorCode> {
    response.report.error.as_ref().map(|error| error.code)
}

#[test]
fn eval_returns_the_records_of_a_reading_program() {
    let world = world();
    let response = world.run("eval \"evaluate 6 * 7\"\n");
    assert_eq!(
        response.report.status,
        ReportStatus::Ok,
        "{:?}",
        response.report.error
    );
    let rows = response.report.records.as_ref().map(|page| page.rows.len());
    assert_eq!(rows, Some(1));
}

#[test]
fn eval_feeds_the_stages_after_it() {
    let world = world();
    let response = world.run("eval \"evaluate 6 * 7\" |> count\n");
    assert_eq!(
        response.report.status,
        ReportStatus::Ok,
        "{:?}",
        response.report.error
    );
}

#[test]
fn eval_refuses_a_program_that_changes_the_world() {
    let world = world();
    let target = world.at("out.txt");
    let program = format!("eval \"write \\\"{target}\\\" \\\"x\\\" mode: overwrite\"\n");
    let response = world.run(&program);
    assert_ne!(response.report.status, ReportStatus::Ok);
    assert_eq!(code(&response), Some(ErrorCode::Arg));
    assert!(!world.root.join("out.txt").exists());
}

#[test]
fn eval_refuses_a_program_that_calls_eval() {
    let world = world();
    let response = world.run("eval \"eval \\\"evaluate 1\\\"\"\n");
    assert_ne!(response.report.status, ReportStatus::Ok);
    assert_eq!(code(&response), Some(ErrorCode::Arg));
}

#[test]
fn eval_reports_the_syntax_error_of_the_text() {
    let world = world();
    let response = world.run("eval \"when {\"\n");
    assert_ne!(response.report.status, ReportStatus::Ok);
    assert_eq!(code(&response), Some(ErrorCode::Syntax));
}

#[test]
fn eval_text_is_built_from_a_value() {
    let world = world();
    let response = world.run("eval \"evaluate \" + \"1 + 1\"\n");
    assert_eq!(
        response.report.status,
        ReportStatus::Ok,
        "{:?}",
        response.report.error
    );
}
