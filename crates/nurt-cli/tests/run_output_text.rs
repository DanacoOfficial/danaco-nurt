// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-cli/tests/run_output_text.rs
// Responsibility:   End-to-end tests of the output of a program in the text of its result.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.5, 2026-11-30
// License:          see the LICENSE file or https://www.danaco-group.pl

//! End-to-end tests of the text of the result of `run`: the output of the
//! program is written below the first line at the verbosity `normal`, the
//! place of the run and the sizes of the streams belong to `detailed`, and
//! the notes that the first line or the absence of changes make useless are
//! left out. Every call is a separate process.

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
/// directory.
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
    String::from_utf8_lossy(&output.stdout)
        .trim_end_matches('\n')
        .to_owned()
}

/// A project directory with a file of `lines` lines `item N`, and the program
/// that prints it.
fn project(home: &Path, lines: usize) -> (String, String) {
    let dir = home.join("proj");
    std::fs::create_dir_all(&dir).unwrap();
    let rows: String = (1..=lines)
        .map(|number| format!("item {number}\n"))
        .collect();
    std::fs::write(dir.join("nums.txt"), rows).unwrap();
    let program = format!(r#"run ["cat", "nums.txt"] cwd: "{}""#, dir.display());
    (dir.display().to_string(), program)
}

#[test]
fn the_output_of_a_run_is_written_below_the_first_line_at_normal() {
    let home = tempfile::tempdir().unwrap();
    let (dir, program) = project(home.path(), 3);
    let shown = text(home.path(), &[&program]);
    let lines: Vec<&str> = shown.lines().collect();
    assert!(lines[0].starts_with("OK run \u{b7} exit_code 0"), "{shown}");
    assert_eq!(lines[1..4], ["  item 1", "  item 2", "  item 3"], "{shown}");
    // Nothing is left out, so the text has no digest, no sizes, no place of
    // the run and no note about changes that were not observed.
    assert_eq!(lines.len(), 4, "{shown}");
    for left_out in [
        "digest",
        "cwd",
        "command",
        "decoded",
        "pid",
        "detection_scope",
    ] {
        assert!(!shown.contains(left_out), "{left_out}: {shown}");
    }
    assert!(!shown.contains(&dir), "{shown}");
}

#[test]
fn the_place_and_the_sizes_of_a_run_belong_to_the_detailed_text() {
    let home = tempfile::tempdir().unwrap();
    let (dir, program) = project(home.path(), 3);
    let shown = text(home.path(), &["--verbosity", "detailed", &program]);
    assert!(shown.contains("item 3"), "{shown}");
    assert!(shown.contains(&format!("cwd {dir}")), "{shown}");
    assert!(shown.contains("command [\"cat\",\"nums.txt\"]"), "{shown}");
    assert!(shown.contains("stdout 3 lines"), "{shown}");
}

#[test]
fn a_long_output_is_cut_to_its_last_lines_and_says_where_the_rest_is() {
    let home = tempfile::tempdir().unwrap();
    let (_, program) = project(home.path(), 40);
    let shown = text(home.path(), &[&program]);
    let lines: Vec<&str> = shown.lines().collect();
    assert!(lines[0].starts_with("OK run \u{b7} exit_code 0"), "{shown}");
    assert!(lines[0].ends_with("more: next"), "{shown}");
    assert!(
        lines[1].starts_with("  stdout last 5 of 40 lines ("),
        "{shown}"
    );
    assert!(lines[1].contains("(full: "), "{shown}");
    assert!(
        !shown.contains("next page"),
        "a finished run has no page after its end: {shown}"
    );
    assert_eq!(lines[2], "    item 36", "{shown}");
    assert_eq!(lines[6], "    item 40", "{shown}");
    assert!(shown.contains("digest exit 0 in "), "{shown}");
}
