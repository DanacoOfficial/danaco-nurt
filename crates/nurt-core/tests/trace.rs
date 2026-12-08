// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-core/tests/trace.rs
// Responsibility:   The trace of the execution: the call option `trace` and the block `with trace: true`.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The trace of the execution end to end: the report member `trace` that the
//! call option `trace` and the block `with trace: true { … }` switch on.

// Tests stop at the first unexpected value by unwrapping or panicking.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::path::Path;
use std::sync::Arc;

use nurt_contracts::envelope::{Request, RequestOptions, Response};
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

    fn run(&self, program: &str, trace: bool) -> Response {
        let options = RequestOptions {
            trace: trace.then_some(true),
            ..RequestOptions::default()
        };
        let response = self
            .engine
            .run(&Request::program(program).with_options(options));
        response.validate().unwrap();
        response
    }
}

#[test]
fn the_call_option_traces_every_statement_and_iteration() {
    let world = world();
    let program = format!(
        "each 1..2 as n {{\n    write \"{}\" \"x\" mode: overwrite\n}}\n",
        world.at("f.txt")
    );
    let response = world.run(&program, true);
    assert_eq!(
        response.report.status,
        ReportStatus::Ok,
        "{:?}",
        response.report.error
    );
    let trace = &response.report.trace;
    assert_eq!(trace[0], "+ L1  each 1..2 as n {");
    assert_eq!(trace[1], "+ L1  iteration 1");
    assert!(trace[2].starts_with("++ L2  write "), "{trace:?}");
    assert_eq!(trace[3], "+ L1  iteration 2");
    assert_eq!(trace.len(), 5, "{trace:?}");
}

#[test]
fn a_run_without_the_option_has_no_trace() {
    let world = world();
    let response = world.run("evaluate 1 + 1\n", false);
    assert!(response.report.trace.is_empty());
}

#[test]
fn the_decision_of_a_when_is_traced() {
    let world = world();
    let program = "when 1 > 2 {\n    evaluate 1\n} otherwise {\n    evaluate 2\n}\n";
    let response = world.run(program, true);
    let trace = &response.report.trace;
    assert_eq!(trace[0], "+ L1  when 1 > 2 {");
    assert_eq!(trace[1], "+ L1  when: otherwise");
    assert_eq!(trace[2], "++ L4  evaluate 2");
}

#[test]
fn a_block_traces_only_its_statements() {
    let world = world();
    let program = "let a = evaluate 1 + 1\nwith trace: true {\n    let b = evaluate 2 + 2\n}\nlet c = evaluate 3 + 3\n";
    let response = world.run(program, false);
    assert_eq!(
        response.report.status,
        ReportStatus::Ok,
        "{:?}",
        response.report.error
    );
    let trace = &response.report.trace;
    assert_eq!(trace[0], "++ L3  let b = evaluate 2 + 2");
    assert!(trace[1].starts_with("++ L3  let b = "), "{trace:?}");
    assert_eq!(trace.len(), 2, "{trace:?}");
}

#[test]
fn a_block_can_switch_the_trace_off() {
    let world = world();
    let program = "with trace: false {\n    evaluate 1\n}\nevaluate 2\n";
    let response = world.run(program, true);
    let trace = &response.report.trace;
    assert_eq!(trace[0], "+ L1  with trace: false {");
    assert_eq!(trace[1], "+ L4  evaluate 2");
    assert_eq!(trace.len(), 2, "{trace:?}");
}

#[test]
fn a_block_with_a_trace_that_is_not_a_boolean_is_refused() {
    let world = world();
    let response = world.run("with trace: 1 {\n    evaluate 1\n}\n", false);
    assert_ne!(response.report.status, ReportStatus::Ok);
}
