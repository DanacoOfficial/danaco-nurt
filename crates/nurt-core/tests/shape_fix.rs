// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-core/tests/shape_fix.rs
// Responsibility:   The fix of a field that belongs to another shape of the records of a command.
// Dependencies:     nurt_contracts, nurt_core, nurt_fs, tempfile
// Author:           Danaco Official
// Version:          0.1.0, 2026-11-30
// License:          see the LICENSE file or https://www.danaco-group.pl

// Tests stop at the first unexpected value by unwrapping or panicking.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! The fix of a field that belongs to another shape of the records of a
//! command: `git.show` returns hunks, so `select subject` fails, and the
//! refusal carries the program with `hunks: false`, which returns the fields
//! of a commit.

use std::path::Path;
use std::process::Command;
use std::sync::Arc;

use nurt_contracts::envelope::Request;
use nurt_contracts::error::ErrorCode;
use nurt_contracts::report::{Report, ReportStatus};
use nurt_contracts::value::Value;
use nurt_core::config::{ConfigSources, toml_table};
use nurt_core::system::{SystemClock, SystemHost};
use nurt_core::{Engine, EngineConfig, LanguageFrontend};

fn engine(dir: &Path) -> Engine {
    let config = EngineConfig::new(Arc::new(SystemClock::new()), Arc::new(SystemHost::detect()))
        .with_fs(nurt_fs::system_fs())
        .with_sources(ConfigSources::isolated().with_overrides(toml_table("", "test").unwrap()))
        .with_state_dir(dir.join("state"))
        .with_system_journal()
        .with_system_services()
        .with_frontend(Arc::new(LanguageFrontend::new().unwrap()));
    Engine::open(config).unwrap()
}

fn run(engine: &Engine, program: &str) -> Report {
    engine.run(&Request::program(program)).report
}

fn git(repo: &Path, args: &[&str]) {
    let status = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(["-c", "user.name=Test", "-c", "user.email=test@example.com"])
        .args(["-c", "commit.gpgsign=false"])
        .args(args)
        .status()
        .unwrap();
    assert!(status.success(), "git {args:?}");
}

fn repository(dir: &Path) -> std::path::PathBuf {
    let repo = dir.join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q"]);
    std::fs::write(repo.join("a.txt"), "one\n").unwrap();
    git(&repo, &["add", "a.txt"]);
    git(&repo, &["commit", "-q", "-m", "feat: first commit"]);
    repo
}

#[test]
fn a_commit_field_of_a_stream_of_hunks_offers_hunks_false() {
    let temp = tempfile::tempdir().unwrap();
    let repo = repository(temp.path());
    let engine = engine(temp.path());
    let program = format!("git.show \"{}\" \"HEAD\" |> select subject", repo.display());
    let report = run(&engine, &program);
    assert_eq!(report.status, ReportStatus::Failed, "{report:?}");
    let error = report.error.unwrap();
    assert_eq!(error.code(), ErrorCode::UnknownField, "{error:?}");
    assert_eq!(error.fix.len(), 1, "{error:?}");
    assert!(error.fix[0].contains("hunks: false"), "{}", error.fix[0]);
    assert!(error.fix[0].contains("select subject"), "{}", error.fix[0]);
    let shape = error.details.get("shape").unwrap();
    assert_eq!(shape["command"], "git.show");
    assert_eq!(shape["param"], "hunks");
    assert_eq!(shape["value"], "false");
    let expected = error.expected.clone().unwrap();
    assert!(
        expected
            .as_array()
            .unwrap()
            .iter()
            .any(|name| name == "path"),
        "the fields of the current shape: {expected}"
    );

    let fixed = run(&engine, &error.fix[0]);
    assert_eq!(fixed.status, ReportStatus::Ok, "{fixed:?}");
    let rows = fixed.records.unwrap().rows;
    assert_eq!(rows.len(), 1);
    assert_eq!(
        rows[0].get("subject"),
        Some(&Value::Text("feat: first commit".to_owned()))
    );
}

#[test]
fn a_field_that_no_shape_has_gets_no_fix() {
    let temp = tempfile::tempdir().unwrap();
    let repo = repository(temp.path());
    let engine = engine(temp.path());
    let program = format!(
        "git.show \"{}\" \"HEAD\" |> select nonsense",
        repo.display()
    );
    let report = run(&engine, &program);
    let error = report.error.unwrap();
    assert_eq!(error.code(), ErrorCode::UnknownField, "{error:?}");
    assert!(error.fix.is_empty(), "{error:?}");
    assert!(error.details.get("shape").is_none());
}

#[test]
fn a_field_of_the_shape_in_use_gets_no_fix() {
    let temp = tempfile::tempdir().unwrap();
    let repo = repository(temp.path());
    let engine = engine(temp.path());
    let program = format!(
        "git.show \"{}\" \"HEAD\" hunks: false |> select path",
        repo.display()
    );
    let report = run(&engine, &program);
    if let Some(error) = report.error {
        assert!(error.fix.is_empty(), "{error:?}");
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
