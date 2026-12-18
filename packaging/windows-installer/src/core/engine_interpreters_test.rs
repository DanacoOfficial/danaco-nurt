// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           packaging/windows-installer/src/core/engine_interpreters_test.rs
// Responsibility:   Tests of the engine on Windows: the interpreter names, ComSpec, the file types and the replacement of cmd.exe.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;
use crate::engine::engine_plan::{COMSPEC_TEXT, FILE_TYPES_TEXT, IFEO_TEXT};
use crate::engine::engine_registry::{BAT_KEY, CMD_KEY, IFEO_KEY, IFEO_KEY_32, PS1_KEY};
use crate::model::INTERPRETER_NAMES;
use crate::setup_log::FileRecord;

/// The options of a run that registers the compatibility interpreters.
fn with_interpreters(fixture: &Fixture) -> Options {
    Options {
        interpreters: true,
        ..fixture.basic()
    }
}

/// The cmd.exe of Windows: the System32 folder of Windows PowerShell, which the setup resolves.
fn system_comspec() -> String {
    crate::shortcuts::powershell()
        .ancestors()
        .nth(3)
        .map(|system32| system32.join("cmd.exe").display().to_string())
        .unwrap_or_default()
}

/// Checks that the interpreter names and their registry values are installed, logged and undone.
#[test]
fn the_interpreter_names_and_values_are_installed_and_undone() {
    let _guard = serial();
    let fixture = Fixture::new();
    let environment_before =
        registry::capture(Scope::User, registry::environment_path(Scope::User)).unwrap();
    let path_before = user_path();
    let options = with_interpreters(&fixture);

    let summary = success(install_plain(&options, &fixture.user));
    assert_interpreters_registered(&fixture, &summary);
    assert_interpreter_entries(&fixture, &options);

    let undone = undo_run(&fixture.root(), &fixture.user, false).unwrap();
    assert!(undone.warnings.is_empty(), "{:?}", undone.warnings);
    assert!(
        !fixture.root().exists(),
        "left: {:?}",
        tree(&fixture.root())
    );
    let environment_after =
        registry::capture(Scope::User, registry::environment_path(Scope::User)).unwrap();
    assert_eq!(environment_after.values, environment_before.values);
    assert_eq!(user_path(), path_before);
    for key in [BAT_KEY, CMD_KEY, PS1_KEY] {
        assert!(
            !registry::capture(Scope::User, key).unwrap().existed,
            "{key}"
        );
    }
}

/// Checks the interpreter names next to `nurt.exe`, `PATH` and the registry values of a run with
/// the interpreter names.
fn assert_interpreters_registered(fixture: &Fixture, summary: &Summary) {
    let bin = fixture.bin();
    let exe = fs::read(bin.join("nurt.exe")).unwrap();
    for name in INTERPRETER_NAMES {
        assert_eq!(fs::read(bin.join(name)).unwrap(), exe, "{name}");
    }
    assert!(summary.path_changed);
    assert!(
        user_path()
            .unwrap_or_default()
            .starts_with(&bin.display().to_string()),
        "the folder is the first entry of PATH"
    );
    assert_eq!(
        registry::read_text(Scope::User, "Environment", "ComSpec"),
        Some(bin.join("cmd.exe").display().to_string())
    );
    let batch = registry::read_text(Scope::User, BAT_KEY, "").unwrap();
    assert!(batch.contains("nurt.exe\" cmd /S /C "), "{batch}");
    assert!(registry::read_text(Scope::User, CMD_KEY, "").is_some());
    let script = registry::read_text(Scope::User, PS1_KEY, "").unwrap();
    assert!(script.contains(" pwsh -File "), "{script}");
    assert_eq!(registry::read_text(Scope::User, IFEO_KEY, "Debugger"), None);
}

/// Checks that the setup log records the interpreter names and values with the texts of the plan.
fn assert_interpreter_entries(fixture: &Fixture, options: &Options) {
    let records = setup_log::read(&fixture.root().join(setup_log::FILE_NAME)).unwrap();
    assert!(
        records
            .iter()
            .any(|record| matches!(record.entry, Entry::InterpreterNames { .. }))
    );
    assert_eq!(
        records
            .iter()
            .filter(|record| matches!(record.entry, Entry::RegistryValues { .. }))
            .count(),
        2
    );
    let described: Vec<String> = records
        .iter()
        .map(|record| describe(&record.entry))
        .collect();
    let planned: Vec<String> = plan(options, &fixture.user)
        .into_iter()
        .filter(|item| {
            item.contains("interpreter") || item.contains("ComSpec") || item.contains(".bat")
        })
        .collect();
    assert_eq!(planned.len(), 3, "{planned:?}");
    for item in planned {
        assert!(described.contains(&item), "{item} is not in {described:?}");
    }
}

/// Checks that no interpreter names or values are written when the option is off.
#[test]
fn the_names_are_off_when_the_option_is_off() {
    let _guard = serial();
    let fixture = Fixture::new();
    let options = Options {
        interpreters: false,
        ..fixture.basic()
    };
    success(install_plain(&options, &fixture.user));
    for name in INTERPRETER_NAMES {
        assert!(!fixture.bin().join(name).exists(), "{name}");
    }
    assert_eq!(
        registry::read_text(Scope::User, "Environment", "ComSpec"),
        None
    );
    assert!(!registry::capture(Scope::User, BAT_KEY).unwrap().existed);
}

/// Checks that `cmd.exe` is replaced only for all users together with the interpreter names.
#[test]
fn replacing_cmd_needs_all_users_and_the_names() {
    let _guard = serial();
    let fixture = Fixture::new();
    let for_the_user = Options {
        replace_cmd: true,
        ..with_interpreters(&fixture)
    };
    let summary = success(install_plain(&for_the_user, &fixture.user));
    assert!(
        summary
            .warnings
            .iter()
            .any(|warning| warning.contains("cmd.exe is replaced only")),
        "{:?}",
        summary.warnings
    );
    assert_eq!(registry::read_text(Scope::User, IFEO_KEY, "Debugger"), None);
    undo_run(&fixture.root(), &fixture.user, false).unwrap();

    let for_everyone = Options {
        scope: Scope::Machine,
        replace_cmd: true,
        ..with_interpreters(&fixture)
    };
    assert!(
        plan(&for_everyone, &fixture.user)
            .iter()
            .any(|item| item.contains("Image File Execution Options"))
    );
    success(install_plain(&for_everyone, &fixture.user));
    let debugger = registry::read_text(Scope::Machine, IFEO_KEY, "Debugger").unwrap();
    assert!(debugger.ends_with("nurt.exe\" cmd-ifeo"), "{debugger}");
    assert_eq!(
        registry::read_text(Scope::Machine, IFEO_KEY_32, "Debugger"),
        Some(debugger)
    );
    undo_run(&fixture.root(), &fixture.user, false).unwrap();
    assert!(!registry::capture(Scope::Machine, IFEO_KEY).unwrap().existed);
    assert!(
        !registry::capture(Scope::Machine, IFEO_KEY_32)
            .unwrap()
            .existed
    );
}

/// Checks that a second run keeps the values from before the first run for the undo.
#[test]
fn a_second_run_keeps_what_the_first_run_replaced() {
    let _guard = serial();
    let fixture = Fixture::new();
    registry::write_text(
        Scope::User,
        "Environment",
        "ComSpec",
        &system_comspec(),
        true,
    )
    .unwrap();
    let options = with_interpreters(&fixture);
    success(install_plain(&options, &fixture.user));
    success(install_plain(&options, &fixture.user));
    assert_eq!(
        registry::read_text(Scope::User, "Environment", "ComSpec"),
        Some(fixture.bin().join("cmd.exe").display().to_string())
    );
    undo_run(&fixture.root(), &fixture.user, false).unwrap();
    assert_eq!(
        registry::read_text(Scope::User, "Environment", "ComSpec"),
        Some(system_comspec())
    );
}

/// Checks that a run without the names undoes the registration of the run before.
#[test]
fn a_run_without_the_names_undoes_the_registration_of_the_run_before() {
    let _guard = serial();
    let fixture = Fixture::new();
    registry::write_text(
        Scope::User,
        "Environment",
        "ComSpec",
        &system_comspec(),
        true,
    )
    .unwrap();
    success(install_plain(&with_interpreters(&fixture), &fixture.user));
    let without = Options {
        interpreters: false,
        ..fixture.basic()
    };
    success(install_plain(&without, &fixture.user));
    assert_eq!(
        registry::read_text(Scope::User, "Environment", "ComSpec"),
        Some(system_comspec()),
        "ComSpec must not point at a removed file"
    );
    assert!(!registry::capture(Scope::User, BAT_KEY).unwrap().existed);
    for name in INTERPRETER_NAMES {
        assert!(!fixture.bin().join(name).exists(), "{name}");
    }
    assert!(fixture.bin().join("nurt.exe").is_file());
}

/// Checks that Undo leaves a value that somebody changed after the setup.
#[test]
fn a_value_that_somebody_changed_stays_when_undoing() {
    let _guard = serial();
    let fixture = Fixture::new();
    success(install_plain(&with_interpreters(&fixture), &fixture.user));
    registry::write_text(
        Scope::User,
        "Environment",
        "ComSpec",
        &system_comspec(),
        true,
    )
    .unwrap();
    undo_run(&fixture.root(), &fixture.user, false).unwrap();
    assert_eq!(
        registry::read_text(Scope::User, "Environment", "ComSpec"),
        Some(system_comspec())
    );
}

/// Checks the texts of the entries of the interpreter names and values.
#[test]
fn describe_names_the_interpreter_entries() {
    let file = FileRecord {
        path: "cmd.exe".into(),
        sha256: String::new(),
        size: 0,
        replaced: false,
    };
    assert_eq!(
        describe(&Entry::InterpreterNames {
            dir: "N/bin".into(),
            files: vec![file]
        }),
        "create the interpreter names in N/bin"
    );
    let record = |key: &str, name: &str| registry::ValueRecord {
        key: key.into(),
        name: name.into(),
        written: String::new(),
        previous: None,
        created: None,
    };
    let values = |key: &str, name: &str| Entry::RegistryValues {
        scope: Scope::Machine,
        values: vec![record(key, name)],
    };
    assert_eq!(describe(&values("Environment", "ComSpec")), COMSPEC_TEXT);
    assert_eq!(describe(&values(BAT_KEY, "")), FILE_TYPES_TEXT);
    assert_eq!(describe(&values(IFEO_KEY, "Debugger")), IFEO_TEXT);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
