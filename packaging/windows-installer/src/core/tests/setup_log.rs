// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           packaging/windows-installer/src/core/tests/setup_log.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (setup log).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.12, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

fn begin() -> Entry {
    Entry::Begin {
        format: FORMAT.to_string(),
        version: "0.1.2".into(),
        target: "x86_64-pc-windows-msvc".into(),
        bin: "C:\\N\\bin".into(),
        root: "C:\\N".into(),
        options: Options::default(),
    }
}

#[test]
fn records_round_trip_through_lines() {
    let mut setup_log = SetupLog::new();
    setup_log.push(begin());
    setup_log.push(Entry::CreateDirs {
        paths: vec!["C:\\N".into(), "C:\\N\\bin".into()],
    });
    setup_log.push(Entry::WriteFiles {
        dir: "C:\\N\\bin".into(),
        files: vec![FileRecord {
            path: "nurt.exe".into(),
            sha256: "ab".repeat(32),
            size: 7,
            replaced: false,
        }],
    });
    setup_log.push(Entry::End {
        entries: 3,
        result: "complete".into(),
    });
    let text: Vec<String> = setup_log
        .records()
        .iter()
        .filter_map(|record| serde_json::to_string(record).ok())
        .collect();
    assert!(text[1].contains("\"op\":\"create_dirs\""));
    let back: Vec<Record> = text
        .iter()
        .filter_map(|line| serde_json::from_str(line).ok())
        .collect();
    assert_eq!(back, setup_log.records());
    assert!(is_complete(&back));
}

#[test]
fn interpreter_entries_round_trip_through_lines() {
    let mut setup_log = SetupLog::new();
    setup_log.push(begin());
    setup_log.push(Entry::InterpreterNames {
        dir: "C:\\N\\bin".into(),
        files: vec![FileRecord {
            path: "cmd.exe".into(),
            sha256: "cd".repeat(32),
            size: 9,
            replaced: true,
        }],
    });
    setup_log.push(Entry::RegistryValues {
        scope: Scope::Machine,
        values: vec![ValueRecord {
            key: "SYSTEM\\Environment".into(),
            name: "ComSpec".into(),
            written: "C:\\N\\bin\\cmd.exe".into(),
            previous: None,
            created: Some("Software\\Classes\\x".into()),
        }],
    });
    let text: Vec<String> = setup_log
        .records()
        .iter()
        .filter_map(|record| serde_json::to_string(record).ok())
        .collect();
    assert!(text[1].contains("\"op\":\"interpreter_names\""));
    assert!(text[2].contains("\"op\":\"registry_values\""));
    let back: Vec<Record> = text
        .iter()
        .filter_map(|line| serde_json::from_str(line).ok())
        .collect();
    assert_eq!(back, setup_log.records());
}

#[test]
fn options_of_an_earlier_setup_log_get_the_defaults_of_the_new_choices() {
    let line = "{\"n\":0,\"t\":\"2026-11-30T00:00:00Z\",\"op\":\"begin\",\"format\":\"nurt-setup-log/1\",\"version\":\"0.1.5\",\"target\":\"x86_64-pc-windows-msvc\",\"bin\":\"C:\\\\N\\\\bin\",\"root\":\"C:\\\\N\",\"options\":{\"scope\":\"user\",\"path\":true}}";
    let options = match serde_json::from_str::<Record>(line)
        .ok()
        .map(|record| record.entry)
    {
        Some(Entry::Begin { options, .. }) => Some(options),
        _ => None,
    };
    assert!(
        options
            .as_ref()
            .is_some_and(|options| !options.interpreters && !options.replace_cmd)
    );
}

#[test]
fn numbers_start_at_zero() {
    let mut setup_log = SetupLog::new();
    assert_eq!(setup_log.push(begin()), 0);
    assert_eq!(setup_log.push(Entry::CreateDirs { paths: vec![] }), 1);
}

fn scratch(name: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!(
        "nurt-installer-setup-log-{}-{name}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&path);
    fs::create_dir_all(&path).unwrap_or_default();
    path
}

fn every_kind() -> Vec<Entry> {
    vec![
        begin(),
        Entry::CreateDirs {
            paths: vec!["C:\\N".into()],
        },
        Entry::WriteFiles {
            dir: "C:\\N".into(),
            files: vec![],
        },
        registry_entry(),
        Entry::SetPath {
            scope: Scope::User,
            entry: "C:\\N\\bin".into(),
            previous: None,
        },
        Entry::SetPath {
            scope: Scope::User,
            entry: "C:\\N\\bin".into(),
            previous: Some("C:\\Windows".into()),
        },
        Entry::Shortcuts {
            paths: vec!["C:\\a.lnk".into()],
            dir_created: Some("C:\\S".into()),
        },
        Entry::TerminalFragment {
            path: "C:\\f\\nurt.json".into(),
            dir_created: true,
        },
        Entry::TerminalDefault {
            files: vec![SettingsRecord {
                path: "C:\\s.json".into(),
                previous: None,
            }],
        },
        Entry::PowershellProfile {
            files: vec![ProfileRecord {
                path: "C:\\p.ps1".into(),
                existed: false,
            }],
        },
        Entry::ConfigFile {
            path: "C:\\n.toml".into(),
            dir_created: None,
        },
        Entry::End {
            entries: 11,
            result: "complete".into(),
        },
    ]
}

/// An entry of the registry for all users with one key that existed and had
/// one value.
fn registry_entry() -> Entry {
    Entry::Registry {
        scope: Scope::Machine,
        keys: vec![KeyRecord {
            key: "Software\\X".into(),
            previous: crate::registry::Snapshot {
                existed: true,
                values: vec![crate::registry::StoredValue {
                    name: "v".into(),
                    kind: 1,
                    data: "6100".into(),
                }],
            },
        }],
    }
}

#[test]
fn every_kind_has_its_name_and_survives_the_file() {
    let directory = scratch("kinds");
    let file = directory.join(FILE_NAME);
    let mut setup_log = SetupLog::new();
    assert!(setup_log.attach(&file).is_ok());
    for entry in every_kind() {
        setup_log.push(entry);
    }
    setup_log.detach();
    let text = fs::read_to_string(&file).unwrap_or_default();
    for name in [
        "begin",
        "create_dirs",
        "write_files",
        "registry",
        "set_path",
        "shortcuts",
        "terminal_fragment",
        "terminal_default",
        "powershell_profile",
        "config_file",
        "end",
    ] {
        assert!(text.contains(&format!("\"op\":\"{name}\"")), "{name}");
    }
    assert_eq!(text.lines().count(), every_kind().len());
    let back = read(&file).unwrap_or_default();
    assert_eq!(back, setup_log.records());
    assert!(
        back.iter()
            .enumerate()
            .all(|(index, record)| record.n == index as u64)
    );
    assert!(is_complete(&back));
    assert!(
        text.lines()
            .next()
            .is_some_and(|line| line.contains(FORMAT))
    );
    let _ = fs::remove_dir_all(&directory);
}

#[test]
fn entries_reach_the_file_as_they_are_pushed() {
    let directory = scratch("incremental");
    let file = writing_path(&directory);
    let mut setup_log = SetupLog::new();
    setup_log.push(begin());
    assert!(setup_log.attach(&file).is_ok());
    assert_eq!(
        fs::read_to_string(&file)
            .unwrap_or_default()
            .lines()
            .count(),
        1
    );
    setup_log.push(Entry::CreateDirs { paths: vec![] });
    assert_eq!(
        fs::read_to_string(&file)
            .unwrap_or_default()
            .lines()
            .count(),
        2
    );
    let records = read(&file).unwrap_or_default();
    assert_eq!(records.len(), 2);
    assert!(
        !is_complete(&records),
        "a run that did not end is not complete"
    );
    let _ = fs::remove_dir_all(&directory);
}

#[test]
fn a_finished_run_replaces_the_old_setup_log_and_a_failed_one_does_not() {
    let directory = scratch("commit");
    let old = directory.join(FILE_NAME);
    fs::write(&old, "old\n").unwrap_or_default();
    let mut setup_log = SetupLog::new();
    assert!(setup_log.attach(&writing_path(&directory)).is_ok());
    setup_log.push(begin());
    setup_log.detach();
    assert_eq!(fs::read_to_string(&old).unwrap_or_default(), "old\n");
    assert!(commit(&directory).is_ok());
    assert!(!writing_path(&directory).exists());
    assert!(read(&old).is_ok());
    assert!(commit(&directory).is_err(), "nothing is left to commit");
    let _ = fs::remove_dir_all(&directory);
}

#[test]
fn a_setup_log_that_cannot_be_read_is_refused() {
    let directory = scratch("refused");
    let file = directory.join(FILE_NAME);
    assert!(read(&file).is_err(), "missing");
    fs::write(&file, "").unwrap_or_default();
    assert!(read(&file).is_err(), "empty");
    fs::write(&file, "not json\n").unwrap_or_default();
    assert!(read(&file).is_err(), "garbage");
    let mut other = SetupLog::new();
    other.push(Entry::Begin {
        format: "other/1".into(),
        version: "0.1.2".into(),
        target: "t".into(),
        bin: "b".into(),
        root: "r".into(),
        options: Options::default(),
    });
    let line = serde_json::to_string(&other.records()[0]).unwrap_or_default();
    fs::write(&file, format!("{line}\n")).unwrap_or_default();
    assert!(read(&file).is_err(), "other format");
    let mut good = SetupLog::new();
    good.push(begin());
    good.push(Entry::CreateDirs { paths: vec![] });
    let lines: Vec<String> = good
        .records()
        .iter()
        .filter_map(|record| serde_json::to_string(record).ok())
        .collect();
    fs::write(&file, format!("{}\n\n{}\n", lines[0], lines[1])).unwrap_or_default();
    assert_eq!(
        read(&file).map(|records| records.len()),
        Ok(2),
        "blank lines are skipped"
    );
    let _ = fs::remove_dir_all(&directory);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
