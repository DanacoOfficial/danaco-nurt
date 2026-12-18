// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           packaging/windows-installer/src/core/engine_install_test.rs
// Responsibility:   Tests of the engine on Windows: a full installation, its undo and the optional parts.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-18
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;
use crate::setup_log::Record;

/// Checks that a full installation writes every part and that Undo puts everything back.
#[test]
fn install_writes_every_part_and_undo_removes_it() {
    let _guard = serial();
    let fixture = Fixture::new();
    let settings = fixture.write_terminal_settings();
    let before = (registry_state(), app_paths_state(), user_path());
    let options = fixture.full();

    let summary = success(install_plain(&options, &fixture.user));
    assert_installed(&fixture, &summary);
    assert_integrated(&fixture);
    let root = fixture.root();
    let records = setup_log::read(&root.join(setup_log::FILE_NAME)).unwrap();
    let kinds = entry_kinds(&records);
    assert_eq!(kinds.first(), Some(&"begin"));
    assert_eq!(kinds.last(), Some(&"end"));
    for wanted in [
        "create_dirs",
        "write_files",
        "registry",
        "set_path",
        "shortcuts",
        "terminal_fragment",
        "terminal_default",
        "powershell_profile",
        "config_file",
    ] {
        assert!(kinds.contains(&wanted), "no {wanted} entry in {kinds:?}");
    }
    assert!(setup_log::is_complete(&records));
    assert_eq!(inspect(&root), (records.len() - 1, true));

    let undone = undo_run(&root, &fixture.user, false).unwrap();
    assert!(undone.warnings.is_empty(), "{:?}", undone.warnings);
    assert_undone(&fixture, &settings, before);
}

/// State of the registry and of `PATH` that an undo has to restore.
type MachineState = (Snapshot, Snapshot, Option<String>);

/// Checks the files, the registry and `PATH` of a full installation.
fn assert_installed(fixture: &Fixture, summary: &Summary) {
    let root = fixture.root();
    for file in [
        "bin\\nurt.exe",
        "README.md",
        "CHANGELOG.md",
        "SECURITY.md",
        "LICENSE",
        "NOTICE",
        "THIRD-PARTY-NOTICES",
        "doc\\index.html",
        "doc\\spec\\catalog.html",
        "doc\\completions\\_nurt.ps1",
        "uninstall.exe",
        "nurt.ico",
        "setup-log.jsonl",
    ] {
        assert!(root.join(file).is_file(), "missing {file}");
    }
    assert!(!setup_log::writing_path(&root).exists());
    assert!(registry_state().existed && app_paths_state().existed);
    assert!(
        user_path()
            .unwrap_or_default()
            .contains(&fixture.bin().display().to_string())
    );
    assert!(summary.path_changed);
}

/// Checks the shortcuts, the Windows Terminal profile, the completion and the configuration of a
/// full installation.
fn assert_integrated(fixture: &Fixture) {
    assert!(fixture.user.desktop.join("Danaco Nurt.lnk").is_file());
    assert!(
        fixture
            .user
            .appdata
            .join(
                "Microsoft\\Windows\\Start Menu\\Programs\\Danaco Nurt\\Uninstall Danaco Nurt.lnk"
            )
            .is_file()
    );
    assert!(
        fixture
            .user
            .appdata
            .join("Microsoft\\Internet Explorer\\Quick Launch\\Danaco Nurt.lnk")
            .is_file()
    );
    assert!(
        fixture
            .user
            .local_appdata
            .join("Microsoft\\Windows Terminal\\Fragments\\Danaco Nurt\\nurt.json")
            .is_file()
    );
    assert!(
        fs::read_to_string(fixture.terminal_settings())
            .unwrap()
            .contains("b7e0c4a2-5d1f-4c6e-9a38-2f6d0a71c5e4")
    );
    assert!(
        fs::read_to_string(fixture.user.documents.join("PowerShell\\profile.ps1"))
            .unwrap()
            .contains("_nurt.ps1")
    );
    assert!(fixture.user.appdata.join("Nurt\\nurt.toml").is_file());
}

/// Kinds of the entries of a setup log, in their order.
fn entry_kinds(records: &[Record]) -> Vec<&'static str> {
    records
        .iter()
        .map(|record| match record.entry {
            Entry::Begin { .. } => "begin",
            Entry::CreateDirs { .. } => "create_dirs",
            Entry::WriteFiles { .. } => "write_files",
            Entry::InterpreterNames { .. } => "interpreter_names",
            Entry::RegistryValues { .. } => "registry_values",
            Entry::Registry { .. } => "registry",
            Entry::SetPath { .. } => "set_path",
            Entry::Shortcuts { .. } => "shortcuts",
            Entry::TerminalFragment { .. } => "terminal_fragment",
            Entry::TerminalDefault { .. } => "terminal_default",
            Entry::PowershellProfile { .. } => "powershell_profile",
            Entry::ConfigFile { .. } => "config_file",
            Entry::KeepPrevious { .. } => "keep_previous",
            Entry::End { .. } => "end",
        })
        .collect()
}

/// Checks that Undo removed every part and restored the registry, `PATH` and the settings.
fn assert_undone(fixture: &Fixture, settings: &str, before: MachineState) {
    let root = fixture.root();
    let (registry_before, apps_before, path_before) = before;
    assert!(!root.exists(), "left: {:?}", tree(&root));
    assert_eq!(registry_state(), registry_before);
    assert_eq!(app_paths_state(), apps_before);
    assert_eq!(user_path(), path_before);
    assert!(!fixture.user.desktop.join("Danaco Nurt.lnk").exists());
    assert!(
        !fixture
            .user
            .appdata
            .join("Microsoft\\Windows\\Start Menu\\Programs\\Danaco Nurt")
            .exists()
    );
    assert!(
        !fixture
            .user
            .local_appdata
            .join("Microsoft\\Windows Terminal\\Fragments\\Danaco Nurt")
            .exists()
    );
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
        fixture.user.appdata.join("Nurt\\nurt.toml").is_file(),
        "the configuration stays unless asked"
    );
}

/// Checks that Undo removes the configuration of the user only on request.
#[test]
fn undo_removes_the_configuration_on_request() {
    let _guard = serial();
    let fixture = Fixture::new();
    let options = Options {
        write_config: true,
        ..fixture.basic()
    };
    success(install_plain(&options, &fixture.user));
    assert!(fixture.user.appdata.join("Nurt\\nurt.toml").is_file());
    undo_run(&fixture.root(), &fixture.user, true).unwrap();
    assert!(!fixture.user.appdata.join("Nurt").exists());
    assert!(!fixture.root().exists());
}

/// Checks that a PowerShell profile that the execution policy blocks gets no completion and a warning.
#[test]
fn a_profile_that_powershell_does_not_run_gets_no_completion() {
    let _guard = serial();
    let fixture = Fixture::new();
    let options = Options {
        completions: true,
        ..fixture.basic()
    };
    let runs = |profile: &Path| !profile.to_string_lossy().contains("WindowsPowerShell");
    let summary = success(install_with_policy(
        &options,
        &fixture.user,
        &|_| false,
        &runs,
    ));
    assert!(
        fixture
            .user
            .documents
            .join("PowerShell\\profile.ps1")
            .is_file()
    );
    assert!(
        !fixture
            .user
            .documents
            .join("WindowsPowerShell\\profile.ps1")
            .exists()
    );
    assert!(
        summary
            .warnings
            .iter()
            .any(|warning| warning.contains("execution policy"))
    );
    undo_run(&fixture.root(), &fixture.user, false).unwrap();
    assert!(
        !fixture
            .user
            .documents
            .join("PowerShell\\profile.ps1")
            .exists()
    );
}

/// Checks that Undo undoes the entries in the reverse order of the setup log.
#[test]
fn undo_runs_in_the_reverse_order_of_the_setup_log() {
    let _guard = serial();
    let fixture = Fixture::new();
    success(install_plain(&fixture.basic(), &fixture.user));
    let summary = undo_run(&fixture.root(), &fixture.user, false).unwrap();
    let order: Vec<u64> = summary.undone.iter().map(|item| item.n).collect();
    let mut sorted = order.clone();
    sorted.sort_unstable_by(|left, right| right.cmp(left));
    assert_eq!(
        order, sorted,
        "the entries are undone from the last to the first"
    );
    assert!(order.len() >= 4);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
