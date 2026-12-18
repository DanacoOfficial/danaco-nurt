// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           packaging/windows-installer/src/core/engine_previous_version_test.rs
// Responsibility:   Tests of the engine on Windows: an update keeps the previous version in backup, Restore swaps the versions, a rollback and Undo leave nothing of it.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-18
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

/// Version of the earlier installation in the tests of an update.
const EARLIER: &str = "0.1.1";

/// Runs an installation of `version` without cancel.
fn install_version(options: &Options, user: &UserPaths, version: &str) -> Outcome {
    let emit = |_: ProgressEvent| {};
    let env = Env {
        options,
        user,
        version,
        emit: &emit,
        cancel: &|| false,
        pace: false,
        profile_runs: &|_| true,
    };
    Outcome {
        result: install(&env),
        events: Vec::new(),
    }
}

/// Puts the previous version of the installation in `root` back.
fn restore_run(root: &Path) -> SetupResult<Summary> {
    let emit = |_: ProgressEvent| {};
    restore_previous(&RestoreEnv {
        root,
        scope: Scope::User,
        emit: &emit,
    })
}

/// The version that the setup log in `dir` names; empty without a readable setup log.
fn version_in(dir: &Path) -> String {
    match setup_log::read(&dir.join(setup_log::FILE_NAME)) {
        Ok(records) => match &records[0].entry {
            Entry::Begin { version, .. } => version.clone(),
            _ => String::new(),
        },
        Err(_) => String::new(),
    }
}

/// The names in `root` that a run left as work folders.
fn work_folders(root: &Path) -> Vec<String> {
    fs::read_dir(root)
        .unwrap()
        .filter_map(Result::ok)
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| name.starts_with(".setup-"))
        .collect()
}

/// Checks that an update moves the earlier installation to backup, so that a stale file of the
/// earlier version does not stay in the root, and that the setup log records the move.
#[test]
fn an_update_keeps_the_earlier_version_in_backup() {
    let _guard = serial();
    let fixture = Fixture::new();
    let root = fixture.root();
    success(install_version(&fixture.basic(), &fixture.user, EARLIER));
    fs::write(root.join("doc\\stale.html"), b"<p>stale</p>").unwrap();
    let earlier = tree(&root);

    success(install_plain(&fixture.basic(), &fixture.user));
    let backup = root.join(PREVIOUS_DIR);
    assert!(!root.join("doc\\stale.html").exists(), "{:?}", tree(&root));
    assert!(backup.join("doc\\stale.html").is_file());
    assert_eq!(tree(&backup), earlier);
    assert_eq!(version_in(&root), VERSION);
    assert_eq!(previous_version(&root).as_deref(), Some(EARLIER));
    let records = setup_log::read(&root.join(setup_log::FILE_NAME)).unwrap();
    assert!(records.iter().any(|record| matches!(
        &record.entry,
        Entry::KeepPrevious { version, .. } if version == EARLIER
    )));
    assert!(work_folders(&root).is_empty(), "{:?}", work_folders(&root));
    undo_run(&root, &fixture.user, false).unwrap();
}

/// Checks that Restore puts the previous version back, keeps the newer one in backup, writes the
/// version in "Installed apps", and that a second Restore returns to the newer version.
#[test]
fn restore_swaps_the_two_versions() {
    let _guard = serial();
    let fixture = Fixture::new();
    let root = fixture.root();
    success(install_version(&fixture.basic(), &fixture.user, EARLIER));
    let earlier = tree(&root);
    success(install_plain(&fixture.basic(), &fixture.user));
    let newer: Vec<String> = tree(&root)
        .into_iter()
        .filter(|path| !path.starts_with("backup\\"))
        .collect();

    let restored = restore_run(&root).unwrap();
    assert_eq!(restored.version, EARLIER);
    assert!(restored.warnings.is_empty(), "{:?}", restored.warnings);
    assert_eq!(version_in(&root), EARLIER);
    assert_eq!(previous_version(&root).as_deref(), Some(VERSION));
    assert_eq!(tree(&root.join(PREVIOUS_DIR)), newer);
    let (_, _, shown) = registry::find_installation().unwrap();
    assert_eq!(shown, EARLIER);

    let again = restore_run(&root).unwrap();
    assert_eq!(again.version, VERSION);
    assert_eq!(version_in(&root), VERSION);
    assert_eq!(tree(&root.join(PREVIOUS_DIR)), earlier);
    let (_, _, shown) = registry::find_installation().unwrap();
    assert_eq!(shown, VERSION);
    assert!(work_folders(&root).is_empty(), "{:?}", work_folders(&root));
    undo_run(&root, &fixture.user, false).unwrap();
}

/// Checks that a third version keeps only the version before it, with no folder of the older one
/// left behind.
#[test]
fn a_third_version_keeps_only_the_version_before_it() {
    let _guard = serial();
    let fixture = Fixture::new();
    let root = fixture.root();
    success(install_version(&fixture.basic(), &fixture.user, "0.1.0"));
    success(install_version(&fixture.basic(), &fixture.user, EARLIER));
    success(install_plain(&fixture.basic(), &fixture.user));
    assert_eq!(previous_version(&root).as_deref(), Some(EARLIER));
    assert!(!root.join(PREVIOUS_DIR).join(PREVIOUS_DIR).exists());
    assert!(work_folders(&root).is_empty(), "{:?}", work_folders(&root));
    undo_run(&root, &fixture.user, false).unwrap();
}

/// Checks that a cancelled update puts the earlier installation and its backup back as they were.
#[test]
fn a_cancelled_update_puts_the_earlier_version_back() {
    let _guard = serial();
    let fixture = Fixture::new();
    let root = fixture.root();
    success(install_version(&fixture.basic(), &fixture.user, "0.1.0"));
    success(install_version(&fixture.basic(), &fixture.user, EARLIER));
    let before = tree(&root);

    let outcome = install_with(&fixture.basic(), &fixture.user, &|event| {
        event.stage == "copy"
    });
    let failed = failure(outcome);
    assert!(failed.cancelled);
    assert!(failed.rolled_back, "{}", failed.error);
    assert_eq!(tree(&root), before);
    assert_eq!(version_in(&root), EARLIER);
    assert_eq!(previous_version(&root).as_deref(), Some("0.1.0"));
    undo_run(&root, &fixture.user, false).unwrap();
}

/// Checks that Undo removes the previous version with the installation.
#[test]
fn undo_removes_the_previous_version() {
    let _guard = serial();
    let fixture = Fixture::new();
    let root = fixture.root();
    success(install_version(&fixture.basic(), &fixture.user, EARLIER));
    success(install_plain(&fixture.basic(), &fixture.user));
    let undone = undo_run(&root, &fixture.user, false).unwrap();
    assert!(undone.warnings.is_empty(), "{:?}", undone.warnings);
    assert!(!root.exists(), "left: {:?}", tree(&root));
}

/// Checks that a root that holds a file of another program keeps no backup and that the file
/// stays where it is.
#[test]
fn a_shared_root_keeps_no_backup() {
    let _guard = serial();
    let fixture = Fixture::new();
    let root = fixture.root();
    success(install_version(&fixture.basic(), &fixture.user, EARLIER));
    fs::write(root.join("other-program.txt"), b"other").unwrap();
    success(install_plain(&fixture.basic(), &fixture.user));
    assert!(!root.join(PREVIOUS_DIR).exists());
    assert!(root.join("other-program.txt").is_file());
    assert_eq!(version_in(&root), VERSION);
    undo_run(&root, &fixture.user, false).unwrap();
    assert!(root.join("other-program.txt").is_file());
}

/// Checks that a repair of the same version makes no backup and keeps the one that an update made.
#[test]
fn a_repair_keeps_the_backup_of_the_update() {
    let _guard = serial();
    let fixture = Fixture::new();
    let root = fixture.root();
    success(install_plain(&fixture.basic(), &fixture.user));
    success(install_plain(&fixture.basic(), &fixture.user));
    assert!(!root.join(PREVIOUS_DIR).exists());
    undo_run(&root, &fixture.user, false).unwrap();

    success(install_version(&fixture.basic(), &fixture.user, EARLIER));
    success(install_plain(&fixture.basic(), &fixture.user));
    success(install_plain(&fixture.basic(), &fixture.user));
    assert_eq!(previous_version(&root).as_deref(), Some(EARLIER));
    undo_run(&root, &fixture.user, false).unwrap();
    assert!(!root.exists(), "left: {:?}", tree(&root));
}

/// Checks that Restore without a previous version fails and changes nothing.
#[test]
fn restore_without_a_previous_version_changes_nothing() {
    let _guard = serial();
    let fixture = Fixture::new();
    let root = fixture.root();
    success(install_plain(&fixture.basic(), &fixture.user));
    let before = tree(&root);
    let error = restore_run(&root).unwrap_err();
    assert_eq!(error.code, "no-previous-version");
    assert_eq!(tree(&root), before);
    undo_run(&root, &fixture.user, false).unwrap();
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
