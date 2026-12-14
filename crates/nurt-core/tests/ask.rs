// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-core/tests/ask.rs
// Responsibility:   The command `ask` in a call that has no terminal for the user.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The command `ask` end to end in a call without a terminal: the question
//! has nobody to ask, so it ends with `E_INTERACTIVE` and the form that works
//! without a terminal. The conversation itself is tested in the module of the
//! command, over in-memory streams.

// Tests stop at the first unexpected value by unwrapping or panicking.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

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

fn run(program: &str) -> Response {
    let temp = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let engine = engine(&temp.path().join("state"));
    let response = engine.run(&Request::program(program));
    response.validate().unwrap();
    response
}

#[test]
fn a_question_without_a_terminal_is_refused_with_the_parameter_form() {
    let response = run("ask \"Name: \"\n");
    assert_ne!(response.report.status, ReportStatus::Ok);
    let error = response.report.error.as_ref().unwrap();
    assert_eq!(error.code, ErrorCode::Interactive);
    assert!(
        error.message.contains("a parameter of the script"),
        "{}",
        error.message
    );
}

#[test]
fn a_menu_without_a_terminal_names_the_enumeration() {
    let response = run("ask \"Colour? \" choices: [\"red\", \"green\"]\n");
    let error = response.report.error.as_ref().unwrap();
    assert_eq!(error.code, ErrorCode::Interactive);
    assert!(
        error.message.contains("enum(red, green)"),
        "{}",
        error.message
    );
}
