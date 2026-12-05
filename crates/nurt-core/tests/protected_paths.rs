// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-core/tests/protected_paths.rs
// Responsibility:   Protected paths through the engine: the refusal holds with approval and has no fix.
// Dependencies:     nurt_contracts, nurt_core, nurt_fs, tempfile
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

// Tests stop at the first unexpected value by unwrapping or panicking.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Protected paths through the engine, on the file system of the host. Every
//! call is a preview, so that even a regression plans and changes nothing: no
//! test removes a path of the system.

use std::path::Path;
use std::sync::Arc;

use nurt_contracts::envelope::{Request, RequestOptions};
use nurt_contracts::error::{Error, ErrorCode};
use nurt_contracts::report::{Report, ReportStatus};
use nurt_core::config::ConfigSources;
use nurt_core::system::{SystemClock, SystemHost};
use nurt_core::{Engine, EngineConfig, LanguageFrontend};

fn engine(dir: &Path) -> Engine {
    let config = EngineConfig::new(Arc::new(SystemClock::new()), Arc::new(SystemHost::detect()))
        .with_fs(nurt_fs::system_fs())
        .with_sources(ConfigSources::isolated())
        .with_state_dir(dir.join("state"))
        .with_system_journal()
        .with_system_services()
        .with_frontend(Arc::new(LanguageFrontend::new().unwrap()));
    Engine::open(config).unwrap()
}

/// The report of a preview that carries the approval.
fn previewed(engine: &Engine, program: &str) -> Report {
    let options = RequestOptions {
        preview: Some(true),
        approve: Some(true),
        ..RequestOptions::default()
    };
    engine
        .run(&Request::program(program).with_options(options))
        .report
}

fn refused(engine: &Engine, program: &str) -> Error {
    let report = previewed(engine, program);
    assert_eq!(report.status, ReportStatus::Failed, "{program}: {report:?}");
    let error = report.error.expect("a refusal");
    assert_eq!(
        error.code(),
        ErrorCode::InvalidValue,
        "{program}: {error:?}"
    );
    assert!(error.fix.is_empty(), "{program}: {:?}", error.fix);
    assert!(
        error.next_steps.is_empty(),
        "{program}: {:?}",
        error.next_steps
    );
    assert!(
        !error.message.contains("elevated"),
        "{program}: {}",
        error.message
    );
    error
}

/// The problem of a removal of `/home`: a parent of the home directory of the
/// account of the tests is protected as a home, as on the Linux runners of the
/// CI, and otherwise as a system directory.
#[cfg(unix)]
fn problem_of_home_root() -> &'static str {
    let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
    if home.is_some_and(|home| home.starts_with("/home")) {
        "home"
    } else {
        "system_path"
    }
}

#[cfg(unix)]
#[test]
fn a_protected_path_is_refused_with_the_approval_and_without_a_fix() {
    let temp = tempfile::tempdir().unwrap();
    let engine = engine(temp.path());
    for (program, problem) in [
        ("remove \"/\"", "root"),
        ("remove \"/etc\"", "system_path"),
        ("remove \"/usr/lib\"", "system_path"),
        ("remove \"/home\"", problem_of_home_root()),
        ("move \"/etc\" to: \"/tmp/etc-copy\"", "system_path"),
    ] {
        let error = refused(&engine, program);
        assert_eq!(error.problem.as_deref(), Some(problem), "{program}");
    }
}

#[cfg(windows)]
#[test]
fn a_protected_path_of_windows_is_refused_with_the_approval_and_without_a_fix() {
    let temp = tempfile::tempdir().unwrap();
    let engine = engine(temp.path());
    for (program, problem) in [
        ("remove \"C:/\"", "root"),
        ("remove \"C:/Windows\"", "system_path"),
        ("remove \"C:/Program Files\"", "system_path"),
        (
            "move \"C:/Windows\" to: \"C:/Temp/windows-copy\"",
            "system_path",
        ),
    ] {
        let error = refused(&engine, program);
        assert_eq!(error.problem.as_deref(), Some(problem), "{program}");
    }
}

#[test]
fn the_removal_of_the_system_in_shell_form_is_refused_without_a_translation() {
    let temp = tempfile::tempdir().unwrap();
    let engine = engine(temp.path());
    for (program, problem) in [
        ("rm -rf /", "root"),
        ("rm -rf /*", "root"),
        ("rm -rf ~", "home"),
        ("rm -rf $HOME", "home"),
        ("rm -rf /etc", "system_path"),
        ("sudo rm -rf /", "root"),
    ] {
        let error = refused(&engine, program);
        assert_eq!(error.problem.as_deref(), Some(problem), "{program}");
    }
}

#[cfg(unix)]
#[test]
fn an_unreadable_tree_is_not_offered_an_elevated_removal() {
    use std::os::unix::fs::PermissionsExt;

    let temp = tempfile::tempdir().unwrap();
    let tree = temp.path().join("tree");
    let locked = tree.join("locked");
    std::fs::create_dir_all(&locked).unwrap();
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
    let readable = std::fs::read_dir(&locked).is_ok();
    let engine = engine(temp.path());
    let options = RequestOptions {
        preview: Some(true),
        ..RequestOptions::default()
    };
    let program = format!("remove \"{}\"", tree.display());
    let report = engine
        .run(&Request::program(&program).with_options(options))
        .report;
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();
    if readable {
        // The superuser reads every directory, so there is no refusal.
        return;
    }
    let error = report.error.expect("the unreadable directory is refused");
    assert_eq!(error.code(), ErrorCode::Permission, "{error:?}");
    assert!(error.fix.is_empty(), "{:?}", error.fix);
    assert!(
        !error
            .next_steps
            .iter()
            .any(|step| step.contains("privilege: elevated")),
        "{:?}",
        error.next_steps
    );
}
