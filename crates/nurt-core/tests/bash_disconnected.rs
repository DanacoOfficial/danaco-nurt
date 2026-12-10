// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-core/tests/bash_disconnected.rs
// Responsibility:   Bash is disconnected from Nurt: a line of bash runs as its translation, other forms of bash are not started.
// Dependencies:     nurt_contracts, nurt_core, nurt_fs, tempfile
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

// Tests stop at the first unexpected value by unwrapping or panicking.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! With the default configuration (`run.allow_bash = false`) a program that is
//! one `run` of a bash line runs as the translation of the line into a program
//! of Nurt, without bash, and its report names the program that ran; a command
//! that starts bash in another way fails with `E_UNSUPPORTED` and nothing runs.

use std::path::Path;
use std::sync::Arc;

use nurt_contracts::envelope::{Request, Response};
use nurt_contracts::error::ErrorCode;
use nurt_core::config::ConfigSources;
use nurt_core::system::{SystemClock, SystemHost};
use nurt_core::{Engine, EngineConfig, LanguageFrontend};

/// The engine of the test, with its state in `dir`.
fn engine(dir: &Path) -> Engine {
    let space = nurt_core::config::toml_table("[space]\nreserve = \"1mib\"\n", "test")
        .expect("the space of the test is a table");
    let config = EngineConfig::new(Arc::new(SystemClock::new()), Arc::new(SystemHost::detect()))
        .with_fs(nurt_fs::system_fs())
        .with_sources(ConfigSources::isolated().with_embedded(space))
        .with_state_dir(dir.join("state"))
        .with_system_log()
        .with_system_services()
        .with_frontend(Arc::new(LanguageFrontend::new().unwrap()));
    Engine::open(config).unwrap()
}

/// Runs the program and checks the form of the response.
fn run(engine: &Engine, program: &str) -> Response {
    let response = engine.run(&Request::program(program));
    response.validate().unwrap();
    response
}

/// A line of bash runs natively: the directory is created and `ran` holds the program of Nurt.
#[test]
fn a_bash_line_runs_as_its_translation() {
    let temp = tempfile::tempdir().unwrap();
    let engine = engine(temp.path());
    let target = temp.path().join("made");
    let program = format!("run [\"bash\", \"-c\", \"mkdir -p {}\"]", target.display());
    let response = run(&engine, &program);
    assert!(
        response.report.error.is_none(),
        "{:?}",
        response.report.error
    );
    assert!(target.is_dir());
    let ran = response.report.ran.clone().unwrap_or_default();
    assert!(ran.starts_with("create "), "{ran}");
    assert!(!ran.contains("bash"), "{ran}");
}

/// Bash behind another program is not started.
#[test]
fn bash_behind_another_program_is_not_started() {
    let temp = tempfile::tempdir().unwrap();
    let engine = engine(temp.path());
    let marker = temp.path().join("marker");
    let program = format!(
        "run [\"nohup\", \"bash\", \"-c\", \"touch {}\"]",
        marker.display()
    );
    let response = run(&engine, &program);
    assert_eq!(
        response.report.error.as_ref().map(|error| error.code),
        Some(ErrorCode::Unsupported)
    );
    assert!(!marker.exists());
}

/// Other shells keep working.
#[test]
fn other_shells_keep_working() {
    let temp = tempfile::tempdir().unwrap();
    let engine = engine(temp.path());
    let response = run(&engine, "run [\"sh\", \"-c\", \"exit 0\"]");
    assert!(
        response.report.error.is_none(),
        "{:?}",
        response.report.error
    );
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
