// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cmd::tests::for_loop
// Responsibility:   Tests of the forms of the cmd.exe command for.
// Dependencies:     tempfile
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Tests of the command `for`: items, wildcards, `/d`, `/r`, `/l`, `/f` with
//! files, texts and commands, modifiers of the loop variable, nested loops
//! and `goto` out of a loop.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "tests report a failure by unwrapping"
)]

use std::sync::Mutex;

use nurt_cmd::env::Environment;
use nurt_cmd::interp::{Interpreter, Io};

/// The tests that change the current directory of the process run one at a
/// time.
static DIRECTORY: Mutex<()> = Mutex::new(());

fn run(lines: &[&str]) -> (String, String) {
    let mut text = lines.join("\r\n");
    text.push_str("\r\n");
    let captured = Io::captured("");
    let mut interpreter = Interpreter::new(Environment::new(), captured.io);
    let _ = interpreter.run_text(&text, "demo.cmd", "");
    (captured.stdout.text(), captured.stderr.text())
}

fn run_in(directory: &std::path::Path, lines: &[&str]) -> (String, String) {
    let _guard = DIRECTORY
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let previous = std::env::current_dir().unwrap();
    std::env::set_current_dir(directory).unwrap();
    let outcome = run(lines);
    std::env::set_current_dir(previous).unwrap();
    outcome
}

fn output_lines(text: &str) -> Vec<String> {
    text.lines().map(str::to_owned).collect()
}

#[test]
fn items_of_a_set_are_separated_by_blanks_commas_and_semicolons() {
    let (out, _) = run(&["@echo off", "for %%i in (a,b;c d) do echo [%%i]"]);
    assert_eq!(output_lines(&out), vec!["[a]", "[b]", "[c]", "[d]"]);
}

#[test]
fn numeric_loop_counts_up_and_down() {
    let (out, _) = run(&[
        "@echo off",
        "for /l %%n in (1,2,7) do echo %%n",
        "for /l %%n in (3,-1,1) do echo %%n",
    ]);
    assert_eq!(output_lines(&out), vec!["1", "3", "5", "7", "3", "2", "1"]);
}

#[test]
fn numeric_loop_with_the_end_before_the_start_runs_no_iteration() {
    let (out, _) = run(&[
        "@echo off",
        "for /l %%n in (5,1,1) do echo %%n",
        "echo done",
    ]);
    assert_eq!(output_lines(&out), vec!["done"]);
}

#[test]
fn for_f_splits_a_text_into_tokens() {
    let (out, _) = run(&[
        "@echo off",
        "for /f \"tokens=1,3 delims=,\" %%a in (\"x,y,z\") do echo %%a-%%b",
    ]);
    assert_eq!(output_lines(&out), vec!["x-z"]);
}

#[test]
fn for_f_with_star_takes_the_rest_of_the_line() {
    let (out, _) = run(&[
        "@echo off",
        "for /f \"tokens=1*\" %%a in (\"one two three\") do echo [%%b]",
    ]);
    assert_eq!(output_lines(&out), vec!["[two three]"]);
}

#[test]
fn for_f_gives_a_missing_token_the_empty_text() {
    let (out, _) = run(&[
        "@echo off",
        "for /f \"tokens=1,2\" %%a in (\"only\") do echo [%%a] [%%b]",
        "for /f \"tokens=1,2 delims==\" %%1 in (\"-no_logo\") do echo [%%1] [%%2]",
    ]);
    assert_eq!(output_lines(&out), vec!["[only] []", "[-no_logo] []"]);
}

#[test]
fn for_f_with_tokens_1_and_star_walks_a_list_to_its_end() {
    let (out, _) = run(&[
        "@echo off",
        "set \"list=-arch=x64 -no_logo\"",
        ":loop",
        "for /f \"tokens=1,* delims= \" %%a in (\"%list%\") do (",
        "    for /f \"tokens=1,2 delims==\" %%1 in (\"%%a\") do echo {%%1} {%%2}",
        "    set \"list=%%b\"",
        "    goto :loop",
        ")",
        "echo done",
    ]);
    assert_eq!(
        output_lines(&out),
        vec!["{-arch} {x64}", "{-no_logo} {}", "done"]
    );
}

#[test]
fn for_f_reads_the_output_of_a_command() {
    let (out, _) = run(&[
        "@echo off",
        "for /f %%l in ('echo first^& echo second') do echo got %%l",
    ]);
    assert_eq!(output_lines(&out), vec!["got first", "got second"]);
}

#[test]
fn for_f_reads_files_and_skips_lines() {
    let directory = tempfile::tempdir().unwrap();
    std::fs::write(
        directory.path().join("data.txt"),
        "header\r\n; comment\r\na 1\r\nb 2\r\n",
    )
    .unwrap();
    let (out, _) = run_in(
        directory.path(),
        &[
            "@echo off",
            "for /f \"skip=1 tokens=2\" %%v in (data.txt) do echo %%v",
        ],
    );
    assert_eq!(output_lines(&out), vec!["1", "2"]);
}

#[test]
fn for_f_reports_a_missing_file() {
    let directory = tempfile::tempdir().unwrap();
    let (out, err) = run_in(
        directory.path(),
        &[
            "@echo off",
            "for /f %%v in (missing.txt) do echo %%v",
            "echo after",
        ],
    );
    assert_eq!(err.trim(), "The system cannot find the file missing.txt.");
    assert_eq!(output_lines(&out), vec!["after"]);
}

#[test]
fn wildcard_items_stand_for_the_matching_files() {
    let directory = tempfile::tempdir().unwrap();
    for name in ["b.txt", "a.txt", "c.log"] {
        std::fs::write(directory.path().join(name), "").unwrap();
    }
    std::fs::create_dir(directory.path().join("d.txt")).unwrap();
    let (out, _) = run_in(
        directory.path(),
        &["@echo off", "for %%f in (*.txt) do echo %%f"],
    );
    assert_eq!(output_lines(&out), vec!["a.txt", "b.txt"]);
}

#[test]
fn for_d_matches_directories() {
    let directory = tempfile::tempdir().unwrap();
    std::fs::create_dir(directory.path().join("src")).unwrap();
    std::fs::create_dir(directory.path().join("docs")).unwrap();
    std::fs::write(directory.path().join("file"), "").unwrap();
    let (out, _) = run_in(
        directory.path(),
        &["@echo off", "for /d %%d in (*) do echo %%d"],
    );
    assert_eq!(output_lines(&out), vec!["docs", "src"]);
}

#[test]
fn for_r_visits_the_root_and_the_directories_below() {
    let directory = tempfile::tempdir().unwrap();
    std::fs::create_dir(directory.path().join("sub")).unwrap();
    std::fs::write(directory.path().join("top.txt"), "").unwrap();
    std::fs::write(directory.path().join("sub").join("low.txt"), "").unwrap();
    let (out, _) = run_in(
        directory.path(),
        &["@echo off", "for /r %%f in (*.txt) do echo %%~nxf"],
    );
    assert_eq!(output_lines(&out), vec!["top.txt", "low.txt"]);
}

#[test]
fn modifiers_apply_to_the_loop_variable() {
    let (out, _) = run(&[
        "@echo off",
        "for %%f in (\"quoted name.txt\") do echo %%~f^|%%~xf",
    ]);
    assert_eq!(output_lines(&out), vec!["quoted name.txt|.txt"]);
}

#[test]
fn nested_loops_see_both_variables() {
    let (out, _) = run(&[
        "@echo off",
        "for %%a in (1 2) do for %%b in (x y) do echo %%a%%b",
    ]);
    assert_eq!(output_lines(&out), vec!["1x", "1y", "2x", "2y"]);
}

#[test]
fn goto_ends_the_loop() {
    let (out, _) = run(&[
        "@echo off",
        "for %%i in (1 2 3) do (",
        "  echo %%i",
        "  if %%i==2 goto done",
        ")",
        ":done",
        "echo end",
    ]);
    assert_eq!(output_lines(&out), vec!["1", "2", "end"]);
}

#[test]
fn the_body_is_displayed_with_echo_on() {
    let (out, _) = run(&["for %%i in (a) do echo %%i"]);
    let lines = output_lines(&out);
    assert!(
        lines.iter().any(|line| line.ends_with("echo a")),
        "{lines:?}"
    );
    assert!(lines.contains(&"a".to_owned()), "{lines:?}");
}

#[test]
fn a_bad_option_string_of_for_f_is_a_syntax_error() {
    let (out, err) = run(&[
        "@echo off",
        "for /f \"tokens=0\" %%a in (\"x\") do echo %%a",
        "echo after",
    ]);
    assert!(err.contains("was unexpected at this time."), "{err}");
    assert!(!out.contains("after"), "{out}");
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
