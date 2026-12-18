// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           packaging/windows-installer/src/core/engine_rollback_test.rs
// Responsibility:   Tests of the engine on Windows: the rollback of failed and cancelled runs with injected faults.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-18
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;
use crate::sys;

/// Checks that a payload with a wrong digest stops the run before any change.
#[test]
fn corrupt_payload_stops_before_any_change() {
    let _guard = serial();
    let fixture = Fixture::new();
    let (registry_before, path_before) = (registry_state(), user_path());
    *payload::TEST_SUM.lock().unwrap() = Some("0".repeat(64));
    let outcome = install_plain(&fixture.full(), &fixture.user);
    *payload::TEST_SUM.lock().unwrap() = None;
    let failure = failure(outcome);
    assert_eq!(failure.error.code, "payload-corrupt");
    assert_eq!(failure.stage, "verify");
    assert!(failure.rolled_back && !failure.cancelled);
    assert!(!fixture.root().exists());
    assert_eq!(registry_state(), registry_before);
    assert_eq!(user_path(), path_before);
}

/// Checks that a cancel after the registry stage restores the registry and `PATH`.
#[test]
fn cancel_after_the_registry_restores_registry_and_path() {
    let _guard = serial();
    let fixture = Fixture::new();
    let (registry_before, apps_before, path_before) =
        (registry_state(), app_paths_state(), user_path());
    let outcome = install_with(&fixture.full(), &fixture.user, &|event| {
        event.stage == "shortcuts" && event.state == StageState::Running
    });
    assert!(
        outcome
            .events
            .iter()
            .any(|event| event.state == StageState::Rollback)
    );
    let failure = failure(outcome);
    assert!(failure.cancelled && failure.rolled_back, "{failure:?}");
    assert_eq!(failure.error.code, "cancelled");
    assert!(failure.undone >= 3);
    assert!(
        !fixture.root().exists(),
        "left: {:?}",
        tree(&fixture.root())
    );
    assert_eq!(registry_state(), registry_before);
    assert_eq!(app_paths_state(), apps_before);
    assert_eq!(user_path(), path_before);
    assert!(!fixture.user.desktop.join("Danaco Nurt.lnk").exists());
}

/// Checks that a locked destination file rolls back a fresh installation completely.
#[test]
fn a_locked_file_rolls_back_a_fresh_installation() {
    let _guard = serial();
    let fixture = Fixture::new();
    fs::create_dir_all(fixture.bin()).unwrap();
    fs::write(fixture.bin().join("nurt.exe"), b"in use").unwrap();
    let held = lock(&fixture.bin().join("nurt.exe"));
    let (registry_before, path_before) = (registry_state(), user_path());

    let failure = failure(install_plain(&fixture.basic(), &fixture.user));
    assert_eq!(failure.error.code, "in-use", "{:?}", failure.error);
    // The program without a setup log counts as an earlier installation of an unknown version:
    // the stage `extract` moves it to the folder of the previous version, and the lock stops it.
    assert_eq!(failure.stage, "extract");
    assert!(failure.rolled_back);
    drop(held);
    assert_eq!(
        tree(&fixture.root()),
        vec!["bin\\".to_string(), "bin\\nurt.exe".to_string()]
    );
    assert_eq!(fs::read(fixture.bin().join("nurt.exe")).unwrap(), b"in use");
    assert_eq!(registry_state(), registry_before);
    assert_eq!(user_path(), path_before);
}

/// Checks that a locked file leaves the earlier installation and its setup log intact.
#[test]
fn a_locked_file_leaves_the_earlier_installation_intact() {
    let _guard = serial();
    let fixture = Fixture::new();
    success(install_plain(&fixture.full(), &fixture.user));
    let setup_log_before = fs::read(fixture.root().join(setup_log::FILE_NAME)).unwrap();
    let tree_before = tree(&fixture.root());
    let (registry_before, path_before) = (registry_state(), user_path());
    let exe_sum = payload::sha256_of_file(&fixture.bin().join("nurt.exe")).unwrap();

    let held = lock(&fixture.bin().join("nurt.exe"));
    let outcome = install_plain(&fixture.full(), &fixture.user);
    drop(held);
    let shown: Vec<String> = outcome
        .events
        .iter()
        .flat_map(|event| event.log.iter())
        .filter_map(|line| match line {
            LogLine::Answer { text, .. } => Some(text.clone()),
            LogLine::Command { .. } => None,
        })
        .collect();
    assert!(
        !shown.iter().any(|text| text.contains("create folder")),
        "the folders of the earlier installation are not undone: {shown:?}"
    );
    let failure = failure(outcome);
    assert_eq!(failure.error.code, "in-use");
    assert!(failure.rolled_back);
    assert_eq!(
        fs::read(fixture.root().join(setup_log::FILE_NAME)).unwrap(),
        setup_log_before
    );
    assert_eq!(
        tree(&fixture.root()),
        tree_before,
        "no backup, staging or new setup log is left"
    );
    assert_eq!(
        payload::sha256_of_file(&fixture.bin().join("nurt.exe")).unwrap(),
        exe_sum
    );
    assert_eq!(registry_state(), registry_before);
    assert_eq!(user_path(), path_before);
    assert!(damaged_files(&fixture.root()).is_empty());

    undo_run(&fixture.root(), &fixture.user, false).unwrap();
    assert!(!fixture.root().exists());
}

/// Checks that a failure in the middle of the copy removes the files placed before it.
#[test]
fn a_failure_in_the_middle_of_the_copy_removes_the_files_placed_before() {
    let _guard = serial();
    let fixture = Fixture::new();
    fs::create_dir_all(fixture.root()).unwrap();
    fs::write(fixture.root().join("README.md"), b"mine").unwrap();
    let held = lock(&fixture.root().join("README.md"));
    let (registry_before, path_before) = (registry_state(), user_path());

    let failure = failure(install_plain(&fixture.basic(), &fixture.user));
    drop(held);
    assert_eq!(failure.error.code, "in-use", "{:?}", failure.error);
    assert_eq!(failure.stage, "copy");
    assert!(failure.rolled_back);
    assert_eq!(
        tree(&fixture.root()),
        vec!["README.md".to_string()],
        "only what was there before"
    );
    assert_eq!(fs::read(fixture.root().join("README.md")).unwrap(), b"mine");
    assert_eq!(registry_state(), registry_before);
    assert_eq!(user_path(), path_before);
}

/// Checks that a root without write access fails before anything is written.
#[test]
fn a_denied_root_fails_before_anything_is_written() {
    let _guard = serial();
    let fixture = Fixture::new();
    fs::create_dir_all(fixture.root()).unwrap();
    fixture.deny_writes(&fixture.root());
    let failure = failure(install_plain(&fixture.basic(), &fixture.user));
    fixture.allow_writes();
    assert_eq!(failure.error.code, "access-denied", "{:?}", failure.error);
    assert!(failure.rolled_back);
    assert!(tree(&fixture.root()).is_empty());
}

/// Checks that a volume without free space rolls the run back.
#[test]
fn a_full_volume_rolls_back() {
    let Some(volume) = std::env::var_os("NURT_TEST_SMALL_VOLUME").map(PathBuf::from) else {
        return;
    };
    let _guard = serial();
    let fixture = Fixture::new();
    let filler = volume.join("filler.bin");
    let free = sys::free_space(&volume).unwrap();
    fs::write(
        &filler,
        vec![7u8; usize::try_from(free.saturating_sub(120_000)).unwrap()],
    )
    .unwrap();
    let options = Options {
        dir: volume.join("Nurt\\bin").display().to_string(),
        ..fixture.basic()
    };
    let (registry_before, path_before) = (registry_state(), user_path());

    let failure = failure(install_plain(&options, &fixture.user));
    assert_eq!(failure.error.code, "no-space", "{:?}", failure.error);
    assert!(failure.rolled_back);
    assert!(!volume.join("Nurt").exists(), "left: {:?}", tree(&volume));
    assert_eq!(registry_state(), registry_before);
    assert_eq!(user_path(), path_before);
    let _ = fs::remove_file(&filler);
}

/// Checks that Undo goes on past a locked file and reports it as a warning.
#[test]
fn undo_goes_on_when_one_file_is_locked() {
    let _guard = serial();
    let fixture = Fixture::new();
    let (registry_before, path_before) = (registry_state(), user_path());
    success(install_plain(&fixture.basic(), &fixture.user));
    let held = lock(&fixture.bin().join("nurt.exe"));
    let summary = undo_run(&fixture.root(), &fixture.user, false).unwrap();
    drop(held);
    assert_eq!(summary.warnings.len(), 1, "{:?}", summary.warnings);
    assert!(summary.warnings[0].contains("nurt.exe"));
    assert_eq!(
        registry_state(),
        registry_before,
        "the other entries are undone"
    );
    assert_eq!(user_path(), path_before);
    assert!(!fixture.root().join("doc").exists());
}

/// Checks that Undo of an unreadable setup log reports the cause.
#[test]
fn undo_of_an_unreadable_setup_log_reports_the_cause() {
    let _guard = serial();
    let fixture = Fixture::new();
    fs::create_dir_all(fixture.root()).unwrap();
    fs::write(
        fixture.root().join(setup_log::FILE_NAME),
        "{\"n\":0,\"t\":\"x\",\"op\":\"end\",\"entries\":0,\"result\":\"complete\"}\n",
    )
    .unwrap();
    let error = undo_run(&fixture.root(), &fixture.user, false).unwrap_err();
    assert_eq!(error.code, "setup-log-unreadable");
    assert_eq!(inspect(&fixture.root()), (0, false));
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
