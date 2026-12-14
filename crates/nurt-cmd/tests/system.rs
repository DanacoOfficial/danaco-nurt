// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-cmd/tests/system.rs
// Responsibility:   System commands and native programs through the public interface.
// Dependencies:     nurt_cmd, tempfile
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The system commands (`ver`, `vol`, `chcp`, `verify`, `title`, `color`,
//! `cls`, `pause`, `date`, `time`, `prompt`, `path`, `assoc`, `ftype`) and the
//! native programs (`find`, `findstr`, `sort`, `choice`, `clip`) through the
//! public interface. The tests run on every system: they check what does not
//! depend on the machine, such as the format of a line and the codes.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "tests report a failure by unwrapping"
)]

use std::path::Path;
use std::sync::Arc;

use nurt_cmd::env::Environment;
use nurt_cmd::interp::{Interpreter, Io};
use nurt_cmd::launch::ProcessLauncher;

/// What a run produced.
struct Outcome {
    out: String,
    err: String,
    level: i32,
    interpreter: Interpreter,
}

/// Runs the lines of a script with `input` on the standard input.
fn run_with_input(lines: &[&str], input: &str) -> Outcome {
    let captured = Io::captured(input);
    let mut environment = Environment::from_process();
    environment.set("PROMPT", "$G").unwrap();
    let mut interpreter = Interpreter::new(environment, captured.io);
    interpreter.set_launcher(Arc::new(ProcessLauncher::new()));
    let mut text = lines.join("\r\n");
    text.push_str("\r\n");
    let result = interpreter.run_text(&text, "system.cmd", "");
    Outcome {
        out: captured.stdout.text(),
        err: captured.stderr.text(),
        level: result.error_level,
        interpreter,
    }
}

/// Runs the lines of a script without input.
fn run(lines: &[&str]) -> Outcome {
    run_with_input(lines, "")
}

/// Writes `text` with CRLF line ends to `name` in `directory` and returns the
/// path as text.
fn write_file(directory: &Path, name: &str, text: &str) -> String {
    let path = directory.join(name);
    std::fs::write(&path, text).unwrap();
    path.to_string_lossy().into_owned()
}

// ---- ver, vol, chcp, verify, break ----

#[test]
fn ver_writes_an_empty_line_and_the_banner() {
    let outcome = run(&["@echo off", "ver"]);
    assert!(
        outcome
            .out
            .starts_with("\r\nMicrosoft Windows [Version 10.0.")
    );
    assert!(outcome.out.ends_with(".0]\r\n"));
}

#[test]
fn ver_with_an_argument_is_a_syntax_error() {
    let outcome = run(&["@echo off", "ver x"]);
    assert_eq!(outcome.out, "");
    assert_eq!(outcome.err, "The syntax of the command is incorrect.\r\n");
    assert_eq!(outcome.level, 1);
}

#[test]
fn vol_with_a_malformed_drive_is_a_syntax_error_of_the_volume() {
    let outcome = run(&["@echo off", "vol abc"]);
    assert_eq!(
        outcome.err,
        "The filename, directory name, or volume label syntax is incorrect.\r\n"
    );
    assert_eq!(outcome.level, 1);
}

#[test]
fn chcp_writes_the_active_code_page_and_accepts_a_supported_one() {
    let outcome = run(&["@echo off", "chcp 437", "chcp"]);
    assert_eq!(
        outcome.out,
        "Active code page: 437\r\nActive code page: 437\r\n"
    );
    assert_eq!(outcome.level, 0);
}

#[test]
fn chcp_rejects_text_that_is_not_a_number() {
    let outcome = run(&["@echo off", "chcp abc"]);
    assert_eq!(outcome.err, "Parameter format not correct - abc.\r\n");
    assert_eq!(outcome.level, 1);
}

#[test]
fn verify_shows_and_sets_the_flag() {
    let outcome = run(&[
        "@echo off",
        "verify",
        "verify on",
        "verify",
        "verify off",
        "verify",
    ]);
    assert_eq!(
        outcome.out,
        "VERIFY is off.\r\nVERIFY is on.\r\nVERIFY is off.\r\n"
    );
}

#[test]
fn verify_rejects_another_word() {
    let outcome = run(&["@echo off", "verify maybe"]);
    assert_eq!(outcome.err, "Must specify ON or OFF.\r\n");
    assert_eq!(outcome.level, 1);
}

#[test]
fn break_has_no_output_and_keeps_the_errorlevel() {
    let outcome = run(&["@echo off", "break on", "break", "echo %errorlevel%"]);
    assert_eq!(outcome.out, "0\r\n");
}

// ---- title, color, cls, pause ----

#[test]
fn title_writes_nothing_to_a_captured_output() {
    let outcome = run(&["@echo off", "title a window"]);
    assert_eq!(outcome.out, "");
    assert_eq!(outcome.level, 0);
}

#[test]
fn color_with_the_same_digit_twice_fails_with_errorlevel_1() {
    let outcome = run(&["@echo off", "color 11"]);
    assert_eq!(outcome.level, 1);
    assert_eq!(outcome.err, "");
}

#[test]
fn color_with_two_different_digits_succeeds() {
    let outcome = run(&["@echo off", "color 1f", "echo %errorlevel%"]);
    assert_eq!(outcome.out, "0\r\n");
}

#[test]
fn color_with_a_bad_digit_is_a_syntax_error() {
    let outcome = run(&["@echo off", "color zz"]);
    assert_eq!(outcome.err, "The syntax of the command is incorrect.\r\n");
    assert_eq!(outcome.level, 1);
}

#[test]
fn cls_to_a_captured_output_writes_a_form_feed() {
    let outcome = run(&["@echo off", "cls"]);
    assert_eq!(outcome.out, "\u{c}");
}

#[test]
fn pause_writes_the_prompt_and_consumes_a_key() {
    let outcome = run_with_input(&["@echo off", "pause"], "x");
    assert_eq!(outcome.out, "Press any key to continue . . . \r\n");
}

// ---- date, time ----

#[test]
fn date_t_has_the_weekday_and_the_us_order() {
    let outcome = run(&["@echo off", "date /t"]);
    let line = outcome.out.trim_end();
    let parts: Vec<&str> = line.split([' ', '/']).collect();
    assert_eq!(parts.len(), 4, "line was {line:?}");
    assert!(["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"].contains(&parts[0]));
    assert_eq!(parts[1].len(), 2);
    assert_eq!(parts[2].len(), 2);
    assert_eq!(parts[3].len(), 4);
}

#[test]
fn time_t_has_twelve_hour_form() {
    let outcome = run(&["@echo off", "time /t"]);
    let line = outcome.out.trim_end();
    assert_eq!(line.len(), 8, "line was {line:?}");
    assert!(line.ends_with("AM") || line.ends_with("PM"));
    assert_eq!(&line[2..3], ":");
}

#[test]
fn date_asks_for_a_new_date_and_an_empty_answer_keeps_the_clock() {
    let outcome = run_with_input(&["@echo off", "date"], "\r\n");
    assert!(outcome.out.starts_with("The current date is: "));
    assert!(outcome.out.contains("Enter the new date: (mm-dd-yy) "));
    assert_eq!(outcome.level, 0);
}

#[test]
fn time_with_a_new_value_is_refused_for_the_missing_privilege() {
    let outcome = run_with_input(&["@echo off", "time"], "10:00:00\r\n");
    assert!(outcome.out.contains("Enter the new time: "));
    assert_eq!(
        outcome.err,
        "A required privilege is not held by the client.\r\n"
    );
    assert_eq!(outcome.level, 1);
}

// ---- prompt, path ----

#[test]
fn prompt_sets_and_removes_the_variable() {
    let outcome = run(&[
        "@echo off",
        "prompt $P$G",
        "echo %prompt%",
        "prompt",
        "echo [%prompt%]",
    ]);
    // In a batch file a variable that is not defined expands to nothing.
    assert_eq!(outcome.out, "$P$G\r\n[]\r\n");
}

#[test]
fn prompt_keeps_the_text_as_written() {
    let outcome = run(&["@echo off", "prompt $A$C$F$G$L$Q$B$S$$$_x$Z"]);
    assert_eq!(
        outcome.interpreter.environment().get("PROMPT"),
        Some("$A$C$F$G$L$Q$B$S$$$_x$Z")
    );
}

#[test]
fn path_sets_shows_and_clears_the_variable() {
    let outcome = run(&[
        "@echo off",
        "path C:\\one;D:\\two",
        "path",
        "path=E:\\three",
        "path",
        "path ;",
        "path",
    ]);
    assert_eq!(
        outcome.out,
        "PATH=C:\\one;D:\\two\r\nPATH=E:\\three\r\nNo Path set\r\n"
    );
}

// ---- assoc, ftype ----

#[test]
fn assoc_of_an_unknown_extension_fails_with_the_message_of_cmd() {
    let outcome = run(&["@echo off", "assoc .nosuchext1"]);
    assert_eq!(
        outcome.err,
        "File association not found for extension .nosuchext1\r\n"
    );
    assert_eq!(outcome.level, 1);
}

#[test]
fn ftype_of_an_unknown_type_fails_with_the_message_of_cmd() {
    let outcome = run(&["@echo off", "ftype nosuchtype1"]);
    assert_eq!(
        outcome.err,
        "File type 'nosuchtype1' not found or no open command associated with it.\r\n"
    );
    assert_eq!(outcome.level, 1);
}

#[test]
fn assigning_an_association_is_denied() {
    let outcome = run(&["@echo off", "assoc .xyz=xyzfile"]);
    assert_eq!(outcome.err, "Access is denied.\r\n");
    assert_eq!(outcome.level, 1);
}

// ---- native programs ----

#[test]
fn find_filters_the_lines_of_a_redirected_input() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "in.txt", "alpha\r\nbeta\r\ngamma\r\n");
    let command = format!("find \"beta\" < \"{input}\"");
    let outcome = run(&["@echo off", &command, "echo %errorlevel%"]);
    assert_eq!(outcome.out, "beta\r\n0\r\n");
}

#[test]
fn find_without_a_match_returns_errorlevel_1() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "in.txt", "alpha\r\n");
    let command = format!("find \"zzz\" < \"{input}\"");
    let outcome = run(&["@echo off", &command]);
    assert_eq!(outcome.out, "");
    assert_eq!(outcome.level, 1);
}

#[test]
fn find_counts_with_the_c_switch() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "in.txt", "a1\r\nb\r\na2\r\n");
    let command = format!("find /c \"a\" < \"{input}\"");
    let outcome = run(&["@echo off", &command]);
    assert_eq!(outcome.out, "2\r\n");
}

#[test]
fn findstr_matches_a_literal_with_the_c_switch() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "in.txt", "one two\r\nthree\r\n");
    let command = format!("findstr /c:\"one two\" \"{input}\"");
    let outcome = run(&["@echo off", &command]);
    assert_eq!(outcome.out, "one two\r\n");
    assert_eq!(outcome.level, 0);
}

#[test]
fn sort_orders_the_lines_of_a_redirected_input() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "in.txt", "pear\r\napple\r\nfig\r\n");
    let command = format!("sort < \"{input}\"");
    let outcome = run(&["@echo off", &command]);
    assert_eq!(outcome.out, "apple\r\nfig\r\npear\r\n");
}

#[test]
fn a_native_program_is_found_by_its_exe_name_in_any_case() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(dir.path(), "in.txt", "b\r\na\r\n");
    let command = format!("SORT.EXE < \"{input}\"");
    let outcome = run(&["@echo off", &command]);
    assert_eq!(outcome.out, "a\r\nb\r\n");
}

#[test]
fn choice_returns_the_position_of_the_key() {
    let outcome = run_with_input(
        &["@echo off", "choice /c yn /n", "echo level=%errorlevel%"],
        "n",
    );
    assert!(
        outcome.out.ends_with("level=2\r\n"),
        "output was {:?}",
        outcome.out
    );
}

#[test]
fn clip_help_is_written_and_succeeds() {
    let outcome = run(&["@echo off", "clip /?"]);
    assert!(!outcome.out.is_empty());
    assert_eq!(outcome.level, 0);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
