// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-core/tests/form_candidates.rs
// Responsibility:   Form errors that offer the programs with an accepted value, and the run of an accepted one.
// Dependencies:     nurt_contracts, nurt_core, nurt_fs, tempfile
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

// Tests stop at the first unexpected value by unwrapping or panicking.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Form errors that offer the programs with an accepted value written in
//! place of the rejected one, with the language front end and the file
//! system of the host in a temporary directory.

use std::path::Path;
use std::sync::Arc;

use nurt_contracts::envelope::Request;
use nurt_contracts::error::ErrorCode;
use nurt_contracts::report::ReportStatus;
use nurt_core::config::{ConfigSources, toml_table};
use nurt_core::system::{SystemClock, SystemHost};
use nurt_core::{Engine, EngineConfig, LanguageFrontend};

/// The engine over `dir`, which is declared as the project.
fn engine(dir: &Path) -> Engine {
    let overrides = format!(
        "[scope]\nproject_roots = [{:?}]\n",
        dir.to_string_lossy().replace('\\', "/")
    );
    let config = EngineConfig::new(Arc::new(SystemClock::new()), Arc::new(SystemHost::detect()))
        .with_fs(nurt_fs::system_fs())
        .with_sources(
            ConfigSources::isolated().with_overrides(toml_table(&overrides, "test").unwrap()),
        )
        .with_state_dir(dir.join("state"))
        // The log and the trash of the state directory, which a changing
        // command needs.
        .with_system_log()
        .with_frontend(Arc::new(LanguageFrontend::new().unwrap()));
    Engine::open(config).unwrap()
}

#[test]
fn an_unknown_value_offers_a_program_for_every_accepted_value_and_accept_runs_it() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path().to_string_lossy().replace('\\', "/");
    let engine = engine(temp.path());
    let program = format!("list \"{dir}\" |> sort name order: sideways");
    let report = engine.run(&Request::program(&program)).report;
    let error = report.error.expect("an error");
    assert_eq!(error.code(), ErrorCode::UnknownValue, "{error:?}");
    assert!(error.fix.is_empty(), "{:?}", error.fix);
    let programs: Vec<&str> = error
        .candidates
        .iter()
        .map(|c| c.program.as_str())
        .collect();
    assert_eq!(programs.len(), 2, "{programs:?}");
    for value in ["asc", "desc"] {
        let expected = program.replace("sideways", value);
        assert!(programs.contains(&expected.as_str()), "{programs:?}");
    }
    let reference = error.candidates[0].reference.clone().expect("a reference");
    let accepted = engine.run(&Request::accept(reference)).report;
    assert_eq!(accepted.status, ReportStatus::Ok, "{accepted:?}");
}

#[test]
fn a_syntax_error_offers_the_expected_token_written_before_the_found_one() {
    let temp = tempfile::tempdir().unwrap();
    let engine = engine(temp.path());
    let program = "let a = [1, 2 3]\n@a";
    let report = engine.run(&Request::program(program)).report;
    let error = report.error.expect("an error");
    assert_eq!(error.code(), ErrorCode::Syntax, "{error:?}");
    let offered: Vec<&str> = error
        .fix
        .iter()
        .map(String::as_str)
        .chain(error.candidates.iter().map(|c| c.program.as_str()))
        .collect();
    assert!(offered.contains(&"let a = [1, 2 ,3]\n@a"), "{error:?}");
}

#[test]
fn a_program_with_a_line_break_in_a_raw_text_is_offered_on_one_line() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path().to_string_lossy().replace('\\', "/");
    let engine = engine(temp.path());
    let program = format!("write \"{dir}/a.txt\" r#\"say \"hi\"\nbye\"# mode: sideways");
    let report = engine.run(&Request::program(&program)).report;
    let error = report.error.expect("an error");
    assert_eq!(error.code(), ErrorCode::UnknownValue, "{error:?}");
    let offered: Vec<&str> = error
        .fix
        .iter()
        .map(String::as_str)
        .chain(error.candidates.iter().map(|c| c.program.as_str()))
        .collect();
    assert!(!offered.is_empty(), "{error:?}");
    for program in &offered {
        assert!(!program.contains('\n'), "{program:?}");
        assert!(program.contains(r#""say \"hi\"\nbye""#), "{program:?}");
    }
    let accepted = engine.run(&Request::program(offered[0])).report;
    assert_eq!(accepted.status, ReportStatus::Ok, "{accepted:?}");
    let written = std::fs::read_to_string(temp.path().join("a.txt")).unwrap();
    assert!(written.starts_with("say \"hi\"\nbye"), "{written:?}");
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
