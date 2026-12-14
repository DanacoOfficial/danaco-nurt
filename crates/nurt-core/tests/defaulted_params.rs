// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-core/tests/defaulted_params.rs
// Responsibility:   Parameters of changing commands that took their default, as the engine reports them.
// Dependencies:     nurt_contracts, nurt_core, nurt_fs, tempfile
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

// Tests stop at the first unexpected value by unwrapping or panicking.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Parameters of changing commands that took their default, as the engine
//! reports them: listed for a changing program, absent for a reading one.

use std::path::Path;
use std::sync::Arc;

use nurt_contracts::envelope::Request;
use nurt_contracts::report::{DefaultedParam, Report, ReportStatus};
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
        .with_system_log()
        .with_system_services()
        .with_frontend(Arc::new(LanguageFrontend::new().unwrap()));
    Engine::open(config).unwrap()
}

fn run(engine: &Engine, program: &str) -> Report {
    engine.run(&Request::program(program)).report
}

/// `path` in quotes, with `/` separators, so that a Windows path in quotes
/// holds no escape.
fn quoted(path: &Path) -> String {
    format!("\"{}\"", path.to_string_lossy().replace('\\', "/"))
}

#[test]
fn a_changing_program_reports_the_default_that_decides_its_effect() {
    let temp = tempfile::tempdir().unwrap();
    let file = temp.path().join("new.txt");
    let engine = engine(temp.path(), "");
    let report = run(&engine, &format!("write {} \"hello\"", quoted(&file)));
    assert_eq!(report.status, ReportStatus::Ok, "{report:?}");
    assert_eq!(
        report.defaulted,
        [DefaultedParam {
            command: "write".to_owned(),
            param: "mode".to_owned(),
            value: "auto".to_owned(),
        }]
    );

    let other = temp.path().join("other.txt");
    let given = run(
        &engine,
        &format!("write {} \"hello\" mode: create", quoted(&other)),
    );
    assert_eq!(given.status, ReportStatus::Ok, "{given:?}");
    assert!(given.defaulted.is_empty());
}

#[test]
fn a_failed_program_reports_no_defaults() {
    let temp = tempfile::tempdir().unwrap();
    let engine = engine(temp.path(), "");
    let missing = temp.path().join("missing.txt");
    let target = temp.path().join("b.txt");
    let failed = run(
        &engine,
        &format!("copy {} to: {}", quoted(&missing), quoted(&target)),
    );
    assert_eq!(failed.status, ReportStatus::Failed, "{failed:?}");
    assert!(failed.defaulted.is_empty(), "{:?}", failed.defaulted);

    let source = temp.path().join("a.txt");
    std::fs::write(&source, "a").unwrap();
    let copied = run(
        &engine,
        &format!("copy {} to: {}", quoted(&source), quoted(&target)),
    );
    assert_eq!(copied.status, ReportStatus::Ok, "{copied:?}");
    assert_eq!(
        copied.defaulted,
        [DefaultedParam {
            command: "copy".to_owned(),
            param: "on_conflict".to_owned(),
            value: "error".to_owned(),
        }]
    );
}

#[test]
fn copy_and_move_over_an_existing_file_warn_about_the_overwrite() {
    let temp = tempfile::tempdir().unwrap();
    let engine = engine(temp.path(), "");
    let target = temp.path().join("b.txt");
    std::fs::write(&target, "old content").unwrap();
    let source = temp.path().join("a.txt");
    std::fs::write(&source, "a").unwrap();
    let copied = engine.run(&Request::program(format!(
        "copy {} to: {} on_conflict: overwrite",
        quoted(&source),
        quoted(&target)
    )));
    assert_eq!(
        copied.report.status,
        ReportStatus::Ok,
        "{:?}",
        copied.report
    );
    let text = copied.rendered.as_ref().unwrap().text.as_str();
    let first = text.lines().next().unwrap();
    assert!(first.starts_with("OK copy · "), "{text}");
    assert!(first.contains(" · warn: overwrote_existing"), "{text}");
    assert!(text.contains("replaced 11 bytes"), "{text}");

    let moved_source = temp.path().join("c.txt");
    std::fs::write(&moved_source, "c").unwrap();
    let moved = engine.run(&Request::program(format!(
        "move {} to: {} on_conflict: overwrite",
        quoted(&moved_source),
        quoted(&target)
    )));
    assert_eq!(moved.report.status, ReportStatus::Ok, "{:?}", moved.report);
    let text = moved.rendered.as_ref().unwrap().text.as_str();
    let first = text.lines().next().unwrap();
    assert!(first.starts_with("OK move · "), "{text}");
    assert!(first.contains(" · warn: overwrote_existing"), "{text}");
}

#[test]
fn a_reading_program_reports_no_defaults() {
    let temp = tempfile::tempdir().unwrap();
    let engine = engine(temp.path(), "");
    let report = run(&engine, &format!("list {}", quoted(temp.path())));
    assert_eq!(report.status, ReportStatus::Ok, "{report:?}");
    assert!(report.defaulted.is_empty());
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
