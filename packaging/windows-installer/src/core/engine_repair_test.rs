// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           packaging/windows-installer/src/core/engine_repair_test.rs
// Responsibility:   Tests of the engine on Windows: repair, a second installation over the first and damaged files.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;
use crate::paths;
use crate::setup_log::Record;

/// Checks that a repair keeps the entries of `PATH` and of the default profile, so that Undo still reverses them.
#[test]
fn repair_keeps_the_ownership_of_path_and_the_default_profile() {
    let _guard = serial();
    let fixture = Fixture::new();
    let settings = fixture.write_terminal_settings();
    let path_before = user_path();
    let options = fixture.full();
    success(install_plain(&options, &fixture.user));
    let first = setup_log::read(&fixture.root().join(setup_log::FILE_NAME)).unwrap();

    let recorded = recorded_options(&fixture.root()).unwrap();
    assert_eq!(recorded, options);
    let repaired = success(install_plain(&recorded, &fixture.user));
    assert!(!repaired.path_changed, "PATH already held the folder");
    let second = setup_log::read(&fixture.root().join(setup_log::FILE_NAME)).unwrap();
    for wanted in ["set_path", "terminal_default", "powershell_profile"] {
        let count = |records: &[Record]| {
            records
                .iter()
                .filter(|record| match &record.entry {
                    Entry::SetPath { .. } => wanted == "set_path",
                    Entry::TerminalDefault { .. } => wanted == "terminal_default",
                    Entry::PowershellProfile { .. } => wanted == "powershell_profile",
                    _ => false,
                })
                .count()
        };
        assert_eq!(count(&first), 1, "{wanted} in the first setup log");
        assert_eq!(count(&second), 1, "{wanted} in the repaired setup log");
    }
    assert!(damaged_files(&fixture.root()).is_empty());

    let undone = undo_run(&fixture.root(), &fixture.user, false).unwrap();
    assert!(undone.warnings.is_empty(), "{:?}", undone.warnings);
    assert_eq!(user_path(), path_before);
    assert_eq!(
        fs::read_to_string(fixture.terminal_settings()).unwrap(),
        settings
    );
    assert!(
        !fixture
            .user
            .documents
            .join("PowerShell\\profile.ps1")
            .exists()
    );
    assert!(
        !fixture.root().exists(),
        "left: {:?}",
        tree(&fixture.root())
    );
}

/// Checks that the damaged files are the changed and the missing ones.
#[test]
fn damaged_files_lists_changed_and_missing_files() {
    let _guard = serial();
    let fixture = Fixture::new();
    success(install_plain(&fixture.basic(), &fixture.user));
    assert!(damaged_files(&fixture.root()).is_empty());
    fs::write(fixture.bin().join("nurt.exe"), b"changed").unwrap();
    fs::remove_file(fixture.root().join("doc\\README.md")).unwrap();
    let damaged = damaged_files(&fixture.root());
    assert_eq!(damaged.len(), 2, "{damaged:?}");
    assert!(damaged.iter().any(|path| path.ends_with("nurt.exe")));
    assert!(damaged.iter().any(|path| path.ends_with("README.md")));

    success(install_plain(
        &recorded_options(&fixture.root()).unwrap(),
        &fixture.user,
    ));
    assert!(damaged_files(&fixture.root()).is_empty());
    assert!(fixture.root().join("doc\\README.md").is_file());
    undo_run(&fixture.root(), &fixture.user, false).unwrap();
}

/// Checks that Undo after a second installation removes the folders that the first created.
#[test]
fn undo_after_a_second_installation_removes_the_folders_of_the_first() {
    let _guard = serial();
    let fixture = Fixture::new();
    success(install_plain(&fixture.basic(), &fixture.user));
    success(install_plain(&fixture.basic(), &fixture.user));
    let undone = undo_run(&fixture.root(), &fixture.user, false).unwrap();
    assert!(undone.warnings.is_empty(), "{:?}", undone.warnings);
    assert!(
        !fixture.root().exists(),
        "left: {:?}",
        tree(&fixture.root())
    );
}

/// Checks that Undo after a repair removes the shortcut and fragment folders of the first run.
#[test]
fn undo_after_a_repair_removes_the_shortcut_and_fragment_folders_of_the_first_run() {
    let _guard = serial();
    let fixture = Fixture::new();
    fixture.write_terminal_settings();
    success(install_plain(&fixture.full(), &fixture.user));
    success(install_plain(&fixture.full(), &fixture.user));
    undo_run(&fixture.root(), &fixture.user, false).unwrap();
    let start_menu = paths::start_menu(Scope::User, &fixture.user).join("Danaco Nurt");
    let fragments = paths::terminal_fragments(Scope::User, &fixture.user);
    assert!(
        !start_menu.exists(),
        "left: {:?}",
        tree(start_menu.parent().unwrap())
    );
    assert!(
        !fragments.exists(),
        "left: {:?}",
        tree(&fixture.user.profile)
    );
}

/// Checks that a run writes its setup log beside the old one and replaces it only at the end.
#[test]
fn a_run_writes_the_new_setup_log_beside_the_old_one() {
    let _guard = serial();
    let fixture = Fixture::new();
    success(install_plain(&fixture.basic(), &fixture.user));
    let old = fs::read(fixture.root().join(setup_log::FILE_NAME)).unwrap();
    let seen = Cell::new(false);
    let root = fixture.root();
    let outcome = install_with(&fixture.basic(), &fixture.user, &|event| {
        if event.stage == "copy" && setup_log::writing_path(&root).is_file() {
            assert_eq!(
                fs::read(root.join(setup_log::FILE_NAME)).unwrap(),
                old,
                "the old setup log stays during the run"
            );
            seen.set(true);
        }
        false
    });
    success(outcome);
    assert!(seen.get());
    assert_ne!(
        fs::read(fixture.root().join(setup_log::FILE_NAME)).unwrap(),
        old
    );
    undo_run(&fixture.root(), &fixture.user, false).unwrap();
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
