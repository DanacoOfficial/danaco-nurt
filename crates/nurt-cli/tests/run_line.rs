// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-cli/tests/run_line.rs
// Responsibility:   End-to-end tests of programs, pipes and redirections written as one text.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! End-to-end tests of `run line: "…"`: the text is read by Nurt, no shell
//! runs it, and nothing in it is expanded. Every call is a separate process.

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
fn a_pipe_of_programs_runs_from_one_text() {
    let home = tempfile::tempdir().unwrap();
    let shown = text(
        home.path(),
        &[r#"run line: "printf 'b\na\nc\n' | sort | head -n 2""#],
    );
    assert!(shown.starts_with("OK run \u{b7} exit_code 0"), "{shown}");
    assert!(shown.contains("  a\n  b"), "{shown}");
    assert!(!shown.contains("  c"), "{shown}");
}

#[test]
fn a_redirection_of_the_line_writes_the_file() {
    let home = tempfile::tempdir().unwrap();
    let dir = home.path().join("proj");
    std::fs::create_dir_all(&dir).unwrap();
    let program = format!(
        r#"run line: "printf 'x\ny\n' | sort -r > out.txt" cwd: "{}""#,
        dir.display()
    );
    text(home.path(), &[&program]);
    assert_eq!(
        std::fs::read_to_string(dir.join("out.txt")).unwrap(),
        "y\nx\n"
    );
}

#[test]
fn nothing_in_the_line_is_expanded() {
    let home = tempfile::tempdir().unwrap();
    let shown = text(home.path(), &[r#"run line: "echo '$HOME' '*.rs'""#]);
    assert!(shown.contains("$HOME *.rs"), "{shown}");
}

#[test]
fn a_character_that_a_shell_would_expand_is_an_error() {
    let home = tempfile::tempdir().unwrap();
    let shown = text(home.path(), &[r#"run line: "echo $HOME""#]);
    assert!(shown.contains("does not expand `$`"), "{shown}");
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
