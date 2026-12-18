// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           packaging/windows-installer/src/core/engine_plan_test.rs
// Responsibility:   Tests of the engine on Windows: the plan, the texts of the entries and the installation for all users.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-18
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;
use crate::setup_log::FileRecord;
use crate::sys;

/// Checks that the plan lists the entries of the chosen options and only those.
#[test]
fn the_plan_lists_the_entries_of_the_options() {
    let _guard = serial();
    let fixture = Fixture::new();
    fixture.write_terminal_settings();
    let full = plan(&fixture.full(), &fixture.user);
    assert!(full.first().unwrap().starts_with("create folder "));
    assert!(
        full.iter()
            .any(|item| item.starts_with("copy the documentation to "))
    );
    assert!(full.iter().any(|item| item.contains("PATH")));
    assert!(full.iter().any(|item| item.contains("Quick Launch")));
    assert!(full.iter().any(|item| item.contains("default profile")));
    assert!(
        full.iter()
            .any(|item| item.starts_with("write the first configuration"))
    );
    assert_eq!(full.last().map(String::as_str), Some("close the setup log"));

    let bare = plan(
        &Options {
            path: false,
            docs: false,
            start_menu: false,
            terminal_profile: false,
            desktop: false,
            quick_launch: false,
            completions: false,
            write_config: false,
            ..fixture.full()
        },
        &fixture.user,
    );
    assert_eq!(bare.len(), 6, "{bare:?}");
    assert!(bare.iter().any(|item| {
        item.starts_with("copy README.md, CHANGELOG.md, SECURITY.md and the license texts")
    }));
    assert!(
        !bare
            .iter()
            .any(|item| item.starts_with("copy the documentation"))
    );
    assert!(!bare.iter().any(|item| item.contains("PATH")));
}

/// Checks the text of every kind of entry of the setup log.
#[test]
fn describe_names_every_kind_of_entry() {
    let begin = Entry::Begin {
        format: setup_log::FORMAT.into(),
        version: VERSION.into(),
        target: "t".into(),
        bin: "C:\\N\\bin".into(),
        root: "C:\\N".into(),
        options: Options::default(),
    };
    assert_eq!(describe(&begin), "open the setup log");
    assert_eq!(
        describe(&Entry::CreateDirs {
            paths: vec!["C:\\N".into(), "C:\\N\\bin".into()]
        }),
        "create folder C:\\N\\bin"
    );
    let file = |path: &str| FileRecord {
        path: path.into(),
        sha256: String::new(),
        size: 0,
        replaced: false,
    };
    assert_eq!(
        describe(&Entry::WriteFiles {
            dir: "C:\\N\\bin".into(),
            files: vec![file("nurt.exe")]
        }),
        "copy nurt.exe to C:\\N\\bin"
    );
    assert_eq!(
        describe(&Entry::WriteFiles {
            dir: "C:\\N".into(),
            files: vec![file("uninstall.exe")]
        }),
        "copy the uninstaller and the icon to C:\\N"
    );
    assert_eq!(
        describe(&Entry::WriteFiles {
            dir: "C:\\N\\doc".into(),
            files: vec![file("README.md")]
        }),
        "copy the documentation to C:\\N\\doc"
    );
    assert_eq!(
        describe(&Entry::WriteFiles {
            dir: "C:\\N".into(),
            files: vec![file("CHANGELOG.md"), file("LICENSE"), file("README.md")]
        }),
        "copy README.md, CHANGELOG.md, SECURITY.md and the license texts to C:\\N"
    );
    assert_eq!(
        describe(&Entry::WriteFiles {
            dir: "D:\\Tools".into(),
            files: vec![file("LICENSE"), file("NOTICE"), file("THIRD-PARTY-NOTICES")]
        }),
        "copy LICENSE, NOTICE and THIRD-PARTY-NOTICES to D:\\Tools"
    );
    assert_eq!(
        describe(&Entry::SetPath {
            scope: Scope::Machine,
            entry: "C:\\N\\bin".into(),
            previous: None
        }),
        "add C:\\N\\bin to the machine PATH"
    );
    assert_eq!(
        describe(&Entry::End {
            entries: 3,
            result: "complete".into()
        }),
        "close the setup log"
    );
}

/// Checks an installation for all users and its undo when the test runs elevated.
#[test]
fn machine_scope_installs_and_undoes_when_elevated() {
    if !sys::is_elevated() {
        return;
    }
    let _guard = serial();
    let fixture = Fixture::new();
    let program_files =
        std::env::var("ProgramW6432").unwrap_or_else(|_| "C:\\Program Files".into());
    let root = PathBuf::from(&program_files).join(format!("Nurt-test-{}", std::process::id()));
    let options = Options {
        scope: Scope::Machine,
        dir: root.join("bin").display().to_string(),
        desktop: false,
        quick_launch: false,
        terminal_default: false,
        ..fixture.full()
    };
    let before = (
        registry::capture(Scope::Machine, UNINSTALL_KEY).unwrap(),
        path_variable::read_path(Scope::Machine).unwrap(),
    );
    let report = location::check(&options, &fixture.user, true, 1000);
    assert_eq!(report.issue, None, "{report:?}");

    let summary = success(install_plain(&options, &fixture.user));
    assert_eq!(summary.scope, "machine");
    assert!(root.join("bin\\nurt.exe").is_file());
    assert!(
        registry::capture(Scope::Machine, UNINSTALL_KEY)
            .unwrap()
            .existed
    );
    assert!(
        path_variable::read_path(Scope::Machine)
            .unwrap()
            .unwrap_or_default()
            .contains(&root.join("bin").display().to_string())
    );

    let undone = undo_run(&root, &fixture.user, false).unwrap();
    assert!(undone.warnings.is_empty(), "{:?}", undone.warnings);
    assert!(!root.exists());
    let after = (
        registry::capture(Scope::Machine, UNINSTALL_KEY).unwrap(),
        path_variable::read_path(Scope::Machine).unwrap(),
    );
    assert_eq!(after, before);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
