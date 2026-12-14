// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-cli/tests/run_substitution.rs
// Responsibility:   End-to-end tests of the output of a program as the value of an argument: `$(…)` of a shell.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! End-to-end tests of a pipeline in parentheses as the value of an argument:
//! the output of the inner `run` without its last line break is a word of the
//! outer command, a failed inner program stops the outer one before it
//! starts, and a text built with `format` takes the output as one piece of
//! text. Every call is a separate process.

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
fn the_output_of_a_run_is_a_word_of_the_outer_command() {
    let home = tempfile::tempdir().unwrap();
    let shown = text(
        home.path(),
        &[r#"run ["echo", "got:", (run ["printf", "one\n\n"])]"#],
    );
    let lines: Vec<&str> = shown.lines().collect();
    assert!(lines[0].starts_with("OK run \u{b7} exit_code 0"), "{shown}");
    assert_eq!(lines[1], "  got: one", "{shown}");
}

#[test]
fn an_output_with_spaces_stays_one_word() {
    let home = tempfile::tempdir().unwrap();
    let shown = text(
        home.path(),
        &[r#"run ["printf", "[%s]", (run ["printf", "a b  c"])]"#],
    );
    assert!(shown.contains("[a b  c]"), "{shown}");
}

#[test]
fn a_text_built_with_format_takes_the_output() {
    let home = tempfile::tempdir().unwrap();
    let shown = text(
        home.path(),
        &[r#"run ["echo", format("<{}>", (run ["printf", "x y"]))]"#],
    );
    assert!(shown.contains("<x y>"), "{shown}");
}

#[test]
fn a_failed_inner_program_stops_the_outer_one() {
    let home = tempfile::tempdir().unwrap();
    let marker = home.path().join("marker");
    let program = format!(
        r#"run ["touch", format("{}{{}}", (run ["false"]))]"#,
        marker.display()
    );
    let shown = text(home.path(), &[&program]);
    assert!(shown.contains("exited with 1"), "{shown}");
    assert!(!marker.exists(), "{shown}");
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
