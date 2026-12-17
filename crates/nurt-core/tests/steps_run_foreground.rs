// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-core/tests/steps_run_foreground.rs
// Responsibility:   A run that other stages depend on is waited for, not moved to the background.
// Dependencies:     nurt_contracts, nurt_core, nurt_fs, tempfile
// Author:           Danaco Official
// Version:          0.1.12, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! A `run` inside `steps`, in the check of `verify` or before a stage that
//! reads its result takes longer than the default `wait`. The engine waits for
//! it: the next step starts after it ends, a check that takes longer than the
//! wait passes, and a time limit of the program stops the processes of the run
//! before the changes are rolled back. The programs are shell scripts, so the
//! tests need a Unix system. The wait of the runs is lowered to 300 ms so that
//! the tests take a second or two.

// Tests stop at the first unexpected value by unwrapping or panicking.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#![cfg(unix)]

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use nurt_contracts::envelope::Request;
use nurt_contracts::error::ErrorCode;
use nurt_contracts::report::{Report, ReportStatus};
use nurt_core::config::{ConfigSources, toml_table};
use nurt_core::system::{SystemClock, SystemHost};
use nurt_core::{Engine, EngineConfig, LanguageFrontend};

/// The engine over `dir`, which is declared as the project, with a default
/// wait of 300 ms for the runs and a reserve of 1 MiB, so that the log
/// keeps the changes whatever the free space of the volume.
fn engine(dir: &Path) -> Engine {
    let root = dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf());
    let overrides = format!(
        "[run]\nwait = \"300ms\"\ndenied_shells = []\n[scope]\nproject_roots = [{:?}]\n[space]\nreserve = \"1mib\"\n",
        root.to_string_lossy()
    );
    let config = EngineConfig::new(Arc::new(SystemClock::new()), Arc::new(SystemHost::detect()))
        .with_fs(nurt_fs::system_fs())
        .with_sources(
            ConfigSources::isolated().with_overrides(toml_table(&overrides, "test").unwrap()),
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

fn run_within(engine: &Engine, program: &str, limit: &str) -> Report {
    let mut request = Request::program(program);
    request.options.timeout = Some(limit.to_owned());
    engine.run(&request).report
}

fn quoted(path: &Path) -> String {
    format!("\"{}\"", path.display())
}

#[test]
fn a_step_after_a_long_run_starts_when_the_run_has_ended() {
    let temp = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let work = temp.path().join("work");
    std::fs::create_dir(&work).unwrap();
    let file = work.join("f");
    let engine = engine(temp.path());
    let report = run(
        &engine,
        &format!(
            "steps {{\n  run [\"sh\", \"-c\", \"sleep 1; echo A >> f\"] cwd: {dir}\n  write {file} \"B\\n\" mode: append\n}}",
            dir = quoted(&work),
            file = quoted(&file)
        ),
    );
    assert_eq!(report.status, ReportStatus::Ok, "{report:?}");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "A\nB\n");
}

#[test]
fn a_check_longer_than_the_wait_passes_when_the_program_exits_with_zero() {
    let temp = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let file = temp.path().join("f");
    let engine = engine(temp.path());
    let report = run(
        &engine,
        &format!(
            "write {file} \"B\\n\" |> verify (run [\"sh\", \"-c\", \"sleep 1; exit 0\"] cwd: {dir} |> assert exit_code: 0)",
            dir = quoted(temp.path()),
            file = quoted(&file)
        ),
    );
    assert_eq!(report.status, ReportStatus::Ok, "{report:?}");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "B\n");
}

#[test]
fn a_check_of_a_steps_block_longer_than_the_wait_decides_by_its_exit_code() {
    let temp = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let file = temp.path().join("f");
    let engine = engine(temp.path());
    let block = |code: u8| {
        format!(
            "steps {{\n  write {file} \"B\\n\"\n  verify (run [\"sh\", \"-c\", \"sleep 1; exit {code}\"] cwd: {dir} |> assert exit_code: 0)\n}}",
            dir = quoted(temp.path()),
            file = quoted(&file)
        )
    };
    let failed = run(&engine, &block(1));
    assert_eq!(failed.error.unwrap().code(), ErrorCode::RolledBack);
    assert!(!file.exists(), "the failed check left the file");
    let passed = run(&engine, &block(0));
    assert_eq!(passed.status, ReportStatus::Ok, "{passed:?}");
    assert!(file.exists());
}

#[test]
fn the_time_limit_stops_the_processes_of_the_run_before_the_rollback() {
    let temp = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let work = temp.path().join("work");
    std::fs::create_dir(&work).unwrap();
    let kept = work.join("f");
    let ticks = work.join("g");
    let engine = engine(temp.path());
    let report = run_within(
        &engine,
        &format!(
            "steps {{\n  write {kept} \"B\\n\"\n  run [\"sh\", \"-c\", \"(while :; do echo A >> g; sleep 0.1; done) & wait\"] cwd: {dir}\n}}",
            dir = quoted(&work),
            kept = quoted(&kept)
        ),
        "400ms",
    );
    let error = report.error.expect("the call ends with an error");
    assert_eq!(error.code(), ErrorCode::RolledBack, "{error:?}");
    assert_eq!(
        error.cause.as_ref().map(nurt_contracts::error::Error::code),
        Some(ErrorCode::Timeout),
        "{error:?}"
    );
    assert!(!kept.exists(), "the write was not rolled back");
    // The loop appends a line every 100 ms until it is stopped; a slow host
    // may stop it late, so only growth after the end of the call counts.
    let written = || std::fs::read(&ticks).map_or(0, |text| text.len());
    let at_end = written();
    std::thread::sleep(Duration::from_millis(1_000));
    assert_eq!(
        written(),
        at_end,
        "a process of the run outlived the rollback"
    );
}

/// A read of a running job inside a script, `steps` or `each` returns its
/// state at once: only the parameter `wait` makes `jobs` wait for the end of
/// the job.
#[test]
fn a_read_of_a_running_job_in_a_script_returns_at_once() {
    let start = "run [\"sh\", \"-c\", \"sleep 3\"] cwd: DIR background: true";
    let read = "jobs \"j1\" |> filter state == \"running\" |> assert count: 1";
    let programs = [
        format!("{start}\n{read}"),
        format!("steps {{\n  {start}\n  {read}\n}}"),
        format!("{start}\neach (list DIR) as entry {{\n  {read}\n}}"),
    ];
    for program in programs {
        let temp = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
        let work = temp.path().join("work");
        std::fs::create_dir(&work).unwrap();
        std::fs::write(work.join("f"), "x\n").unwrap();
        let engine = engine(temp.path());
        let began = std::time::Instant::now();
        let report = run(&engine, &program.replace("DIR", &quoted(&work)));
        assert_eq!(report.status, ReportStatus::Ok, "{program}: {report:?}");
        assert!(
            began.elapsed() < Duration::from_millis(2_500),
            "the read waited for the job: {program}: {:?}",
            began.elapsed()
        );
    }
}

/// A script of several pipelines whose last pipeline starts a program in the
/// background has the status `running` and names the job in its report.
#[test]
fn a_script_that_ends_in_a_background_run_reports_its_job() {
    let temp = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let work = temp.path().join("work");
    std::fs::create_dir(&work).unwrap();
    std::fs::write(work.join("f"), "x\n").unwrap();
    let engine = engine(temp.path());
    let mut request = Request::program(format!(
        "list {dir} |> assert count: 1\nrun [\"sh\", \"-c\", \"sleep 3\"] cwd: {dir} background: true",
        dir = quoted(&work)
    ));
    request.options.script = Some(true);
    let report = engine.run(&request).report;
    assert!(report.error.is_none(), "{report:?}");
    assert_eq!(report.status, ReportStatus::Running, "{report:?}");
    assert!(report.job.is_some(), "{report:?}");
}

#[test]
fn a_run_with_a_failed_assertion_in_steps_rolls_back_the_earlier_steps() {
    let temp = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let work = temp.path().join("work");
    std::fs::create_dir(&work).unwrap();
    let kept = work.join("f");
    let engine = engine(temp.path());
    let report = run(
        &engine,
        &format!(
            "steps {{\n  write {kept} \"B\\n\"\n  run [\"sh\", \"-c\", \"sleep 1; exit 3\"] cwd: {dir} |> assert exit_code: 0\n}}",
            dir = quoted(&work),
            kept = quoted(&kept)
        ),
    );
    assert_eq!(report.error.unwrap().code(), ErrorCode::RolledBack);
    assert!(!kept.exists(), "the write was not rolled back");
}

#[test]
fn the_changes_of_a_run_in_steps_are_undone_with_the_entry_of_steps() {
    let temp = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let work = temp.path().join("work");
    std::fs::create_dir(&work).unwrap();
    let first = work.join("f");
    let second = work.join("g");
    std::fs::write(&second, "old\n").unwrap();
    let engine = engine(temp.path());
    let report = run(
        &engine,
        &format!(
            "steps {{\n  write {first} \"B\\n\"\n  run [\"sh\", \"-c\", \"echo A > g\"] cwd: {dir}\n}}",
            dir = quoted(&work),
            first = quoted(&first)
        ),
    );
    assert_eq!(report.status, ReportStatus::Ok, "{report:?}");
    assert_eq!(std::fs::read_to_string(&second).unwrap(), "A\n");
    assert_eq!(report.changes.len(), 2, "{:?}", report.changes);
    let undone = run(&engine, "undo");
    assert_eq!(undone.status, ReportStatus::Ok, "{undone:?}");
    assert!(!first.exists(), "the write of the step was not undone");
    assert_eq!(
        std::fs::read_to_string(&second).unwrap(),
        "old\n",
        "the file of the run was not restored by the undo of steps"
    );
}

#[test]
fn a_rollback_of_steps_restores_the_files_a_run_changed() {
    let temp = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let work = temp.path().join("work");
    std::fs::create_dir(&work).unwrap();
    let changed = work.join("g");
    std::fs::write(&changed, "old\n").unwrap();
    let engine = engine(temp.path());
    let report = run(
        &engine,
        &format!(
            "steps {{\n  run [\"sh\", \"-c\", \"echo A > g\"] cwd: {dir}\n  run [\"sh\", \"-c\", \"exit 4\"] cwd: {dir} |> assert exit_code: 0\n}}",
            dir = quoted(&work)
        ),
    );
    assert_eq!(report.error.unwrap().code(), ErrorCode::RolledBack);
    assert_eq!(
        std::fs::read_to_string(&changed).unwrap(),
        "old\n",
        "the rollback of steps did not restore the file of the first run"
    );
}
