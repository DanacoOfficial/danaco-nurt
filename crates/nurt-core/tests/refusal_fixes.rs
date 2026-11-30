// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-core/tests/refusal_fixes.rs
// Responsibility:   Refusals of the engine that carry a program to send again.
// Dependencies:     nurt_contracts, nurt_core, nurt_fs, tempfile
// Author:           Danaco Official
// Version:          0.1.0, 2026-11-30
// License:          see the LICENSE file or https://www.danaco-group.pl

// Tests stop at the first unexpected value by unwrapping or panicking.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Refusals of the engine that carry a program to send again: `E_EXISTS` and
//! `E_NOT_FOUND` with the same program and the parameter or the path that
//! resolves them, with the language front end and the file system of the host
//! in a temporary directory.

use std::path::Path;
use std::sync::Arc;

use nurt_contracts::envelope::Request;
use nurt_contracts::error::ErrorCode;
use nurt_contracts::report::{Report, ReportStatus};
use nurt_core::config::{ConfigSources, toml_table};
use nurt_core::system::{SystemClock, SystemHost};
use nurt_core::{Engine, EngineConfig, LanguageFrontend};

fn engine(dir: &Path, overrides: &str) -> Engine {
    let config = EngineConfig::new(Arc::new(SystemClock::new()), Arc::new(SystemHost::detect()))
        .with_fs(nurt_fs::system_fs())
        .with_sources(
            ConfigSources::isolated().with_overrides(toml_table(overrides, "test").unwrap()),
        )
        .with_state_dir(dir.join("state"))
        .with_system_journal()
        .with_system_services()
        .with_frontend(Arc::new(LanguageFrontend::new().unwrap()));
    Engine::open(config).unwrap()
}

fn run(engine: &Engine, program: &str) -> Report {
    engine.run(&Request::program(program)).report
}

fn quoted(path: &Path) -> String {
    format!("\"{}\"", path.display())
}

#[test]
fn an_existing_target_offers_overwrite_and_append() {
    let temp = tempfile::tempdir().unwrap();
    let file = temp.path().join("a.txt");
    std::fs::write(&file, "old").unwrap();
    let engine = engine(temp.path(), "");
    let report = run(
        &engine,
        &format!("write {} \"new\" mode: create", quoted(&file)),
    );
    assert_eq!(report.status, ReportStatus::Failed, "{report:?}");
    let error = report.error.unwrap();
    assert_eq!(error.code(), ErrorCode::Exists);
    assert_eq!(error.fix.len(), 2, "{error:?}");
    assert!(
        error.fix[0].ends_with("mode: overwrite"),
        "{}",
        error.fix[0]
    );
    assert!(error.fix[1].ends_with("mode: append"), "{}", error.fix[1]);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "old");

    let fixed = run(&engine, &error.fix[0]);
    assert_eq!(fixed.status, ReportStatus::Ok, "{fixed:?}");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "new");
}

#[test]
fn a_missing_parent_directory_offers_parents() {
    let temp = tempfile::tempdir().unwrap();
    let file = temp.path().join("sub").join("b.txt");
    let engine = engine(temp.path(), "");
    let report = run(
        &engine,
        &format!("write {} \"x\" parents: false", quoted(&file)),
    );
    let error = report.error.unwrap();
    assert_eq!(error.code(), ErrorCode::NotFound);
    assert_eq!(error.fix.len(), 1, "{error:?}");
    assert!(error.fix[0].ends_with("parents: true"), "{}", error.fix[0]);
    assert!(!file.exists());

    let fixed = run(&engine, &error.fix[0]);
    assert_eq!(fixed.status, ReportStatus::Ok, "{fixed:?}");
    assert!(file.exists());
}

#[test]
fn a_missing_name_offers_the_nearest_entry_of_the_directory() {
    let temp = tempfile::tempdir().unwrap();
    for name in ["config.toml", "configs.toml", "notes.txt"] {
        std::fs::write(temp.path().join(name), "x").unwrap();
    }
    let engine = engine(temp.path(), "");
    let missing = temp.path().join("CONFIG.toml");
    let target = temp.path().join("out.toml");
    let report = run(
        &engine,
        &format!("copy {} to: {}", quoted(&missing), quoted(&target)),
    );
    let error = report.error.unwrap();
    assert_eq!(error.code(), ErrorCode::NotFound, "{error:?}");
    assert_eq!(error.fix.len(), 1, "{error:?}");
    assert!(
        error.fix[0].contains(&format!("{}/config.toml", temp.path().display())),
        "{}",
        error.fix[0]
    );
}

#[test]
fn a_missing_name_without_a_similar_entry_has_no_fix() {
    let temp = tempfile::tempdir().unwrap();
    std::fs::write(temp.path().join("notes.txt"), "x").unwrap();
    let engine = engine(temp.path(), "");
    let missing = temp.path().join("zzzzzz.toml");
    let target = temp.path().join("out.toml");
    let report = run(
        &engine,
        &format!("copy {} to: {}", quoted(&missing), quoted(&target)),
    );
    let error = report.error.unwrap();
    assert_eq!(error.code(), ErrorCode::NotFound, "{error:?}");
    assert!(error.fix.is_empty(), "{error:?}");
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
