// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-core/tests/call_arguments.rs
// Responsibility:   A call of a function of the program in an argument of a stage.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.7, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! A call of a function of the program in an argument of a stage runs once,
//! before the stage, and its value is the argument.

// Tests stop at the first unexpected value by unwrapping or panicking.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::path::Path;
use std::sync::Arc;

use nurt_contracts::envelope::{Request, Response};
use nurt_contracts::report::ReportStatus;
use nurt_core::config::ConfigSources;
use nurt_core::{Engine, EngineConfig, LanguageFrontend};

/// The engine over `state`, with `project` declared as the project and a
/// reserve of 1 MiB, so that a write there is neither a write in the home
/// directory outside the project nor left without a journal, whatever the
/// place of the target directory of the build and the free space of its
/// volume.
fn engine(state: &Path, project: &Path) -> Engine {
    let frontend = LanguageFrontend::new().expect("embedded front end");
    let scope = nurt_core::config::toml_table(
        &format!(
            "[scope]\nproject_roots = [{:?}]\n[space]\nreserve = \"1mib\"\n",
            project.to_string_lossy()
        ),
        "test",
    )
    .expect("the scope of the test is a table");
    Engine::open(
        EngineConfig::system()
            .with_sources(ConfigSources::isolated().with_embedded(scope))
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
    let engine = engine(&temp.path().join("state"), &root);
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

    fn read(&self, name: &str) -> Option<String> {
        fs::read_to_string(self.root.join(name)).ok()
    }

    fn run(&self, program: &str) -> Response {
        let response = self.engine.run(&Request::program(program));
        response.validate().unwrap();
        response
    }
}

fn assert_ok(response: &Response) {
    assert_eq!(
        response.report.status,
        ReportStatus::Ok,
        "{:?}",
        response.report.error
    );
}

#[test]
fn a_call_gives_the_text_that_a_stage_writes() {
    let world = world();
    let response = world.run(&format!(
        "define greeting(name: text): text {{\n    return \"hello \" + @name\n}}\nwrite \"{out}\" greeting(\"ada\") mode: overwrite\n",
        out = world.at("out"),
    ));
    assert_ok(&response);
    assert_eq!(world.read("out").as_deref(), Some("hello ada"));
}

#[test]
fn a_call_is_an_operand_of_an_expression_in_an_argument() {
    let world = world();
    let response =
        world.run("define twice(n: int): int {\n    return @n * 2\n}\nevaluate twice(20) + 2\n");
    assert_ok(&response);
    let rows = response.report.records.as_ref().map(|page| page.rows.len());
    assert_eq!(rows, Some(1));
}

#[test]
fn a_call_nested_in_a_call_runs_inside_out() {
    let world = world();
    let response = world.run(&format!(
        "define twice(n: int): int {{\n    return @n * 2\n}}\ndefine label(n: int): text {{\n    return \"n=\" + \"x\"\n}}\nwrite \"{out}\" label(twice(3)) mode: overwrite\n",
        out = world.at("out"),
    ));
    assert_ok(&response);
    assert_eq!(world.read("out").as_deref(), Some("n=x"));
}

#[test]
fn a_function_that_changes_the_world_is_not_called_in_an_argument() {
    let world = world();
    let response = world.run(&format!(
        "define touch(): text {{\n    write \"{marker}\" \"x\" mode: overwrite\n}}\nwrite \"{out}\" touch() mode: overwrite\n",
        marker = world.at("marker"),
        out = world.at("out"),
    ));
    assert_ne!(response.report.status, ReportStatus::Ok);
    assert!(world.read("marker").is_none());
}
