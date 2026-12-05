// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-core/tests/auto_accept.rs
// Responsibility:   The key `correction.auto_accept` through the engine.
// Dependencies:     nurt_contracts, nurt_core, nurt_fs, tempfile
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

// Tests stop at the first unexpected value by unwrapping or panicking.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! The key `correction.auto_accept` through the engine: a program whose only
//! candidate differs by the case of a command name runs with `case_only` and
//! is refused with `none`.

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

/// `path` in quotes, with `/` separators, so that a Windows path in quotes
/// holds no escape.
fn quoted(path: &Path) -> String {
    format!("\"{}\"", path.to_string_lossy().replace('\\', "/"))
}

#[test]
fn a_case_change_runs_only_when_the_key_allows_it() {
    let temp = tempfile::tempdir().unwrap();
    let file = temp.path().join("case.txt");
    let program = format!("Write {} \"x\"", quoted(&file));

    let strict = engine(temp.path(), "[correction]\nmax_effect = 0\n");
    let refused = run(&strict, &program);
    let error = refused.error.unwrap();
    assert_eq!(error.code(), ErrorCode::Ambiguous, "{error:?}");
    assert_eq!(error.candidates.len(), 1);
    assert!(!file.exists());

    let accepting = engine(
        temp.path(),
        "[correction]\nmax_effect = 0\nauto_accept = \"case_only\"\n",
    );
    let report = run(&accepting, &program);
    assert_eq!(report.status, ReportStatus::Ok, "{report:?}");
    assert_eq!(report.corrections.len(), 1);
    assert_eq!(report.corrections[0].rule, "L03");
    assert_eq!(report.corrections[0].to, "write");
    assert!(
        report
            .ran
            .as_deref()
            .is_some_and(|ran| ran.starts_with("write "))
    );
    assert!(file.exists());
}

#[test]
fn a_typo_is_never_accepted_by_the_case_key() {
    let temp = tempfile::tempdir().unwrap();
    let file = temp.path().join("typo.txt");
    let accepting = engine(temp.path(), "[correction]\nauto_accept = \"case_only\"\n");
    let report = run(&accepting, &format!("Wrtie {} \"x\"", quoted(&file)));
    let error = report.error.unwrap();
    assert_eq!(error.code(), ErrorCode::Ambiguous, "{error:?}");
    assert!(!file.exists());
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
