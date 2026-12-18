// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-core/tests/doc_fixes.rs
// Responsibility:   `exit_code` after a program run by its own statement and the result of a reading `each`.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The behaviour that the language page describes: `exit_code` in a condition
//! after a program that was run by a statement of its own, and the result of an
//! `each` that only reads.

// Tests stop at the first unexpected value by unwrapping or panicking.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::Path;
use std::sync::Arc;

use nurt_contracts::envelope::{Request, Response};
use nurt_contracts::report::ReportStatus;
use nurt_core::config::ConfigSources;
use nurt_core::{Engine, EngineConfig, LanguageFrontend};

fn engine(state: &Path) -> Engine {
    let frontend = LanguageFrontend::new().expect("embedded front end");
    Engine::open(
        EngineConfig::system()
            .with_sources(
                ConfigSources::isolated().with_embedded(
                    nurt_core::config::toml_table("[run]\ndenied_shells = []\n", "test")
                        .expect("the configuration of the test is a table"),
                ),
            )
            .with_state_dir(state)
            .with_frontend(Arc::new(frontend)),
    )
    .expect("engine opens in a temporary directory")
}

fn run(program: &str) -> Response {
    let temp = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let engine = engine(&temp.path().join("state"));
    let response = engine.run(&Request::program(program).with_options(
        nurt_contracts::envelope::RequestOptions {
            script: Some(true),
            ..nurt_contracts::envelope::RequestOptions::default()
        },
    ));
    response.validate().unwrap();
    response
}

#[test]
fn an_each_that_reads_returns_the_records_of_every_iteration() {
    let response = run("each 1..3 as n {\n    evaluate 7\n}\n");
    assert_eq!(
        response.report.status,
        ReportStatus::Ok,
        "{:?}",
        response.report.error
    );
    let rows = response.report.records.as_ref().map(|page| page.rows.len());
    assert_eq!(rows, Some(3));
}

/// Runs `sh`, which only Unix systems carry.
#[cfg(unix)]
#[test]
fn exit_code_is_known_after_a_program_run_by_its_own_statement() {
    let response =
        run("run [\"sh\", \"-c\", \"exit 3\"]\nwhen exit_code == 3 {\n    evaluate 1\n}\n");
    assert_eq!(
        response.report.status,
        ReportStatus::Ok,
        "{:?}",
        response.report.error
    );
}

/// Runs one statement and returns the answer; `{dir}` in the program is a new
/// directory, the working directory of the programs that the statement runs.
#[cfg(unix)]
fn run_one(program: &str) -> Response {
    let temp = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let work = temp.path().join("work");
    std::fs::create_dir(&work).unwrap();
    let engine = engine(&temp.path().join("state"));
    let dir = work.display().to_string().replace('\\', "/");
    let response = engine.run(&Request::program(program.replace("{dir}", &dir)));
    response.validate().unwrap();
    response
}

/// Covers the case: a loop that ends by the exit code its condition waits for
/// lists the program among its records and does not take that exit code as the
/// outcome of the program; a loop that ends by another condition still does.
/// Runs `sh`, which only Unix systems carry.
#[cfg(unix)]
#[test]
fn a_loop_that_waits_for_an_exit_code_does_not_fail_by_it() {
    let body = "{\n    run [\"sh\", \"-c\", \"exit 3\"] cwd: \"{dir}\"\n}\n";
    let waited = run_one(&format!("repeat until: exit_code == 3 limit: 3 {body}"));
    let report = &waited.report;
    assert_eq!(report.status, ReportStatus::Ok, "{:?}", report.error);
    assert!(report.error.is_none(), "{:?}", report.error);
    assert!(report.exec.is_none(), "{:?}", report.exec);
    let rows = report.records.as_ref().map(|page| page.rows.len());
    assert_eq!(rows, Some(1));

    let other = run_one(&format!("repeat until: exists \"{{dir}}\" limit: 3 {body}"));
    let exec = other.report.exec.as_ref().expect("the program of the loop");
    assert_eq!(
        exec.get("exit_code"),
        Some(&nurt_contracts::value::Value::Int(3))
    );

    // A loop that waits for the exit code 0 keeps the usual shape: the
    // program stays in `exec`.
    let body = "{\n    run [\"sh\", \"-c\", \"exit 0\"] cwd: \"{dir}\"\n}\n";
    let zero = run_one(&format!("repeat until: exit_code == 0 limit: 3 {body}"));
    assert_eq!(
        zero.report.status,
        ReportStatus::Ok,
        "{:?}",
        zero.report.error
    );
    let exec = zero.report.exec.as_ref().expect("the program of the loop");
    assert_eq!(
        exec.get("exit_code"),
        Some(&nurt_contracts::value::Value::Int(0))
    );
}
