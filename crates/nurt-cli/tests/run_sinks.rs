// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-cli/tests/run_sinks.rs
// Responsibility:   End-to-end tests of the programs that read a file the main program writes, `>(...)` of a shell.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! End-to-end tests of `as_sink`: the main program writes the file whose path
//! is `<name>`, and after it ended the program of the sink reads that file as
//! its standard input. Every call is a separate process.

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
/// directory, with the standard error.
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
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let mut shown = String::from_utf8_lossy(&output.stdout).into_owned();
    shown.push_str(&String::from_utf8_lossy(&output.stderr));
    shown.trim_end_matches('\n').to_owned()
}

#[test]
fn a_sink_reads_the_file_the_program_wrote() {
    let home = tempfile::tempdir().unwrap();
    let dir = home.path().join("proj");
    std::fs::create_dir_all(&dir).unwrap();
    let program = format!(
        r#"run ["sh", "-c", "echo hello > \"$0\"", "<out>"] cwd: "{}" as_sink: {{out: ["tee", "copy.txt"]}}"#,
        dir.display()
    );
    let shown = text(home.path(), &[&program]);
    assert!(shown.contains("exit_code 0"), "{shown}");
    assert_eq!(
        std::fs::read_to_string(dir.join("copy.txt")).unwrap(),
        "hello\n"
    );
}

#[test]
fn the_output_of_a_sink_goes_to_its_stdout_file() {
    let home = tempfile::tempdir().unwrap();
    let dir = home.path().join("proj");
    std::fs::create_dir_all(&dir).unwrap();
    let program = format!(
        r#"run ["sh", "-c", "printf 'b\na\n' > \"$0\"", "<out>"] cwd: "{}" as_sink: {{out: {{command: ["sort"], stdout: "sorted.txt"}}}}"#,
        dir.display()
    );
    text(home.path(), &[&program]);
    assert_eq!(
        std::fs::read_to_string(dir.join("sorted.txt")).unwrap(),
        "a\nb\n"
    );
}

#[test]
fn a_failed_sink_is_an_error() {
    let home = tempfile::tempdir().unwrap();
    let dir = home.path().join("proj");
    std::fs::create_dir_all(&dir).unwrap();
    let program = format!(
        r#"run ["sh", "-c", "echo x > \"$0\"", "<out>"] cwd: "{}" as_sink: {{out: ["false"]}}"#,
        dir.display()
    );
    let shown = text(home.path(), &[&program]);
    assert!(shown.contains("`as_sink` `out` ended with 1"), "{shown}");
}

#[test]
fn a_name_that_no_argument_uses_is_an_error() {
    let home = tempfile::tempdir().unwrap();
    let dir = home.path().join("proj");
    std::fs::create_dir_all(&dir).unwrap();
    let program = format!(
        r#"run ["true"] cwd: "{}" as_sink: {{out: ["cat"]}}"#,
        dir.display()
    );
    let shown = text(home.path(), &[&program]);
    assert!(shown.contains("<out>"), "{shown}");
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
