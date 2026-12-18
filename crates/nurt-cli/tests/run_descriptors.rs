// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-cli/tests/run_descriptors.rs
// Responsibility:   End-to-end tests of the files given to a program as descriptors above 2.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! End-to-end tests of `fds`: `3>file`, `3>>file`, `3<file` and `3<>file` of a
//! shell, for a program that is run without one. Every call is a separate
//! process.

#![cfg(unix)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "assertions of a test file"
)]

use std::path::Path;
use std::process::{Command, Stdio};

/// Path of the binary under test. A nextest archive runs outside the build
/// directory, so the path nextest sets at run time takes precedence over the
/// compile-time path, which exists only in the build directory.
fn bin() -> &'static str {
    static PATH: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    PATH.get_or_init(|| {
        std::env::var("NEXTEST_BIN_EXE_nurt")
            .unwrap_or_else(|_| env!("CARGO_BIN_EXE_nurt").to_owned())
    })
}

/// Text of the result of a call of the program `nurt` with its own state
/// directory, with the standard error. The reserve of 1 MiB keeps the log
/// active whatever the free space of the volume.
fn text(home: &Path, args: &[&str]) -> String {
    let output = Command::new(bin())
        .args(args)
        .env_clear()
        // The programs of these tests start `sh`, which `run.denied_shells`
        // denies by default.
        .env("NURT_RUN_DENIED_SHELLS", "")
        .env("HOME", home)
        .env("XDG_STATE_HOME", home.join("state"))
        .env("XDG_CONFIG_HOME", home.join("config"))
        .env("PATH", "/usr/bin:/bin")
        .env("NURT_SPACE_RESERVE", "1mib")
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let mut shown = String::from_utf8_lossy(&output.stdout).into_owned();
    shown.push_str(&String::from_utf8_lossy(&output.stderr));
    shown.trim_end_matches('\n').to_owned()
}

/// A state directory with the project in it, in the build directory: the log
/// is not kept on a memory-backed volume, which the directory of temporary
/// files of a host may be, and `undo` then has nothing to restore.
fn home() -> tempfile::TempDir {
    tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap()
}
#[test]
fn a_program_writes_to_a_file_through_descriptor_three() {
    let home = home();
    let dir = home.path().join("proj");
    std::fs::create_dir_all(&dir).unwrap();
    let program = format!(
        r#"run ["sh", "-c", "echo to-log >&3; echo to-screen"] cwd: "{}" fds: {{"3": ">log.txt"}}"#,
        dir.display()
    );
    let shown = text(home.path(), &[&program]);
    assert!(shown.contains("to-screen"), "{shown}");
    assert!(!shown.contains("to-log"), "{shown}");
    assert_eq!(
        std::fs::read_to_string(dir.join("log.txt")).unwrap(),
        "to-log\n"
    );
}

#[test]
fn a_program_reads_a_file_through_descriptor_four() {
    let home = home();
    let dir = home.path().join("proj");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("in.txt"), "from-file\n").unwrap();
    let program = format!(
        r#"run ["sh", "-c", "cat <&4"] cwd: "{}" fds: {{"4": "<in.txt"}}"#,
        dir.display()
    );
    let shown = text(home.path(), &[&program]);
    assert!(shown.contains("from-file"), "{shown}");
}

#[test]
fn an_appended_file_keeps_its_earlier_lines() {
    let home = home();
    let dir = home.path().join("proj");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("log.txt"), "first\n").unwrap();
    let program = format!(
        r#"run ["sh", "-c", "echo second >&3"] cwd: "{}" fds: {{"3": ">>log.txt"}}"#,
        dir.display()
    );
    text(home.path(), &[&program]);
    assert_eq!(
        std::fs::read_to_string(dir.join("log.txt")).unwrap(),
        "first\nsecond\n"
    );
}

#[test]
fn a_file_written_through_a_descriptor_is_restored_by_undo() {
    let home = home();
    let dir = home.path().join("proj");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("log.txt"), "before\n").unwrap();
    let program = format!(
        r#"run ["sh", "-c", "echo after >&3"] cwd: "{}" fds: {{"3": ">log.txt"}}"#,
        dir.display()
    );
    text(home.path(), &[&program]);
    assert_eq!(
        std::fs::read_to_string(dir.join("log.txt")).unwrap(),
        "after\n"
    );
    text(home.path(), &["undo"]);
    assert_eq!(
        std::fs::read_to_string(dir.join("log.txt")).unwrap(),
        "before\n"
    );
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
