// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-cli/tests/output_budget.rs
// Responsibility:   End-to-end tests of the budget of the text of a response.
// Dependencies:     tempfile
// Author:           Danaco Official
// Version:          0.1.12, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! End-to-end tests of the budget of the text of a response.
//!
//! The budget is `output.budget_chars`, 4000 characters by default: a `run` whose text fits
//! in the budget is shown whole, a longer one ends with `more: next`, `next`
//! gives the following budget of the same text without a gap or a repeat, and
//! `next all` gives the rest. Every call is a separate process; the calls of a
//! test share one state directory.

#![cfg(unix)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "assertions of a test file"
)]

use std::path::Path;
use std::process::{Command, Stdio};

const BIN: &str = env!("CARGO_BIN_EXE_nurt");

/// Prefix of a line of the output of the program that writes many lines.
const LINE: &str = "row";

/// Program that writes 1000 different lines (`row0-0123`, `row1-0123`, ...),
/// more than 10000 characters; the lines differ, so that `dedupe` keeps all.
const WRITES_10000_CHARS: &str =
    r#"run ["sh", "-c", "i=0; while [ $i -lt 1000 ]; do echo row$i-0123; i=$((i+1)); done"]"#;

/// Text of one call; `config` is the text of a configuration file or none.
fn call(home: &Path, config: Option<&str>, args: &[&str]) -> String {
    let mut command = Command::new(BIN);
    command
        .args(args)
        .env_clear()
        // The programs of these tests start `sh`, which `run.denied_shells`
        // denies by default.
        .env("NURT_RUN_DENIED_SHELLS", "")
        .env("HOME", home)
        .env("XDG_STATE_HOME", home.join("state"))
        .env("XDG_CONFIG_HOME", home.join("config"))
        .env("PATH", "/usr/bin:/bin")
        .stdin(Stdio::null());
    if let Some(config) = config {
        let file = home.join("budget.toml");
        std::fs::write(&file, config).unwrap();
        command.env("NURT_CONFIG", &file);
    }
    let output = command.output().unwrap();
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

/// Number of lines of the output that a text holds.
fn output_lines(text: &str) -> usize {
    text.lines()
        .filter(|line| line.trim().starts_with(LINE))
        .count()
}

#[test]
fn a_run_of_nine_lines_is_shown_whole() {
    let home = tempfile::tempdir().unwrap();
    let text = call(home.path(), None, &[r#"run ["seq", "1", "9"]"#]);
    for number in 1..=9 {
        assert!(
            text.lines().any(|line| line.trim() == number.to_string()),
            "line {number} is missing: {text}"
        );
    }
    assert!(!text.contains("more: next"), "{text}");
    assert!(!text.contains("last 5 of"), "{text}");
}

#[test]
fn a_text_longer_than_the_budget_is_cut_and_next_continues_it_without_a_gap() {
    let home = tempfile::tempdir().unwrap();
    let first = call(home.path(), None, &[WRITES_10000_CHARS]);
    assert!(first.contains("more: next"), "{first}");
    assert!(first.chars().count() < 4600, "{}", first.chars().count());
    let shown = output_lines(&first);
    assert!(shown > 100 && shown < 1000, "{shown} lines in {first}");

    let second = call(home.path(), None, &["next"]);
    assert!(second.contains("more: next"), "{second}");
    let next_shown = output_lines(&second);
    assert!(next_shown > 100 && next_shown < 1000, "{second}");

    let rest = call(home.path(), None, &["next all"]);
    assert!(!rest.contains("more: next"), "{rest}");
    assert_eq!(
        shown + next_shown + output_lines(&rest),
        1000,
        "the parts are not continuous"
    );
}

#[test]
fn next_after_the_end_of_the_text_says_that_nothing_is_left() {
    let home = tempfile::tempdir().unwrap();
    let _ = call(home.path(), None, &[WRITES_10000_CHARS]);
    let _ = call(home.path(), None, &["next all"]);
    let after = call(home.path(), None, &["next"]);
    assert!(
        after.contains("nothing") || after.contains("E_CONTINUATION"),
        "{after}"
    );
}

#[test]
fn the_budget_is_a_key_of_the_configuration() {
    let home = tempfile::tempdir().unwrap();
    let small = call(
        home.path(),
        Some("[output]\nbudget_chars = 1000\n"),
        &[WRITES_10000_CHARS],
    );
    assert!(small.contains("more: next"), "{small}");
    assert!(small.chars().count() < 1600, "{}", small.chars().count());
    let large = call(
        home.path(),
        Some("[output]\nbudget_chars = 20000\n"),
        &[WRITES_10000_CHARS],
    );
    assert!(!large.contains("more: next"), "{large}");
    assert_eq!(output_lines(&large), 1000);
}
