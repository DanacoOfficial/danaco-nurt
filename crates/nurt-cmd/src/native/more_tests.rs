// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-cmd/src/native/more_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (more_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use crate::native::testing::{Config, Outcome, run, run_in};

const ERASE: &str = "\r          \r";

fn more(args: &[&str], stdin: &str) -> Outcome {
    run(super::run, args, stdin.as_bytes())
}

fn console(lines: &str) -> Config {
    let env = if lines.is_empty() {
        Vec::new()
    } else {
        vec![("LINES".to_owned(), lines.to_owned())]
    };
    Config {
        env,
        stdout_console: true,
        ..Config::default()
    }
}

fn paged(args: &[&str], stdin: &str, lines: &str) -> Outcome {
    run_in(
        super::run,
        args,
        stdin.as_bytes(),
        std::path::Path::new("."),
        &console(lines),
    )
}

#[test]
fn copies_standard_input_without_paging_when_not_a_console() {
    let numbers: String = (1..=60).map(|number| format!("{number}\n")).collect();
    let result = more(&[], &numbers);
    assert_eq!(result.out(), numbers.replace('\n', "\r\n"));
    assert_eq!(result.code, 0);
}

#[test]
fn plus_n_skips_the_first_lines() {
    let result = more(&["+2"], "a\nb\nc\nd\n");
    assert_eq!(result.out(), "c\r\nd\r\n");
}

#[test]
fn squeeze_merges_consecutive_blank_lines() {
    let result = more(&["/S"], "a\n\n\n\nb\n\nc\n");
    assert_eq!(result.out(), "a\r\n\r\nb\r\n\r\nc\r\n");
}

#[test]
fn squeeze_treats_whitespace_only_lines_as_blank() {
    let result = more(&["/s"], "a\n  \n\t\nb\n");
    assert_eq!(result.out(), "a\r\n  \r\nb\r\n");
}

#[test]
fn blank_lines_stay_without_squeeze() {
    let result = more(&[], "a\n\n\nb\n");
    assert_eq!(result.out(), "a\r\n\r\n\r\nb\r\n");
}

#[test]
fn tabs_expand_to_eight_spaces_by_default() {
    let result = more(&["/T"], "a\tb\n");
    assert_eq!(result.out(), "a        b\r\n");
}

#[test]
fn tabs_expand_to_the_given_width() {
    let result = more(&["/T4"], "a\tb\t\n");
    assert_eq!(result.out(), "a    b    \r\n");
}

#[test]
fn tabs_stay_without_the_switch() {
    let result = more(&[], "a\tb\n");
    assert_eq!(result.out(), "a\tb\r\n");
}

#[test]
fn switches_combine_with_extended_flag() {
    let result = more(&["/E", "/S", "/T2", "+1"], "x\n\n\ny\tz\n");
    assert_eq!(result.out(), "\r\ny  z\r\n");
}

#[test]
fn files_are_shown_in_order() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.txt"), "one\ntwo\n").unwrap();
    std::fs::write(dir.path().join("b.txt"), "three\n").unwrap();
    let result = run_in(
        super::run,
        &["a.txt", "b.txt"],
        b"",
        dir.path(),
        &Config::default(),
    );
    assert_eq!(result.out(), "one\r\ntwo\r\nthree\r\n");
    assert_eq!(result.code, 0);
}

#[test]
fn missing_file_is_reported_with_exit_code_one() {
    let dir = tempfile::tempdir().unwrap();
    let result = run_in(
        super::run,
        &["absent.txt"],
        b"",
        dir.path(),
        &Config::default(),
    );
    assert_eq!(result.err(), "Cannot access file absent.txt\r\n");
    assert_eq!(result.code, 1);
}

#[test]
fn invalid_switch_is_rejected() {
    let result = more(&["/Q"], "a\n");
    assert_eq!(result.err(), "Invalid switch - /Q\r\n");
    assert_eq!(result.out(), "");
    assert_eq!(result.code, 1);
    assert_eq!(more(&["/Tx"], "a\n").code, 1);
    assert_eq!(more(&["+x"], "a\n").code, 1);
}

#[test]
fn help_is_printed_for_question_mark() {
    let result = more(&["/?"], "");
    assert!(
        result
            .out()
            .starts_with("Displays output one screen at a time.\r\n")
    );
    assert_eq!(result.code, 0);
}

#[test]
fn console_output_is_paged_by_the_lines_variable() {
    let result = paged(&[], "1\n2\n3\n4\n5\n", "4");
    assert_eq!(
        result.out(),
        format!("1\r\n2\r\n3\r\n-- More --{ERASE}4\r\n5\r\n")
    );
    assert_eq!(result.code, 0);
}

#[test]
fn default_page_has_twenty_four_lines_and_a_prompt() {
    let numbers: String = (1..=30).map(|number| format!("{number}\n")).collect();
    let result = paged(&[], &numbers, "");
    let out = result.out();
    assert!(out.contains(&format!("\r\n24\r\n-- More --{ERASE}25\r\n")));
    assert!(out.ends_with("30\r\n"));
}

#[test]
fn no_prompt_when_the_text_fits_on_one_page() {
    let result = paged(&[], "1\n2\n3\n", "4");
    assert_eq!(result.out(), "1\r\n2\r\n3\r\n");
}

#[test]
fn key_q_ends_the_output() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("n.txt"), "1\n2\n3\n4\n5\n").unwrap();
    let result = run_in(super::run, &["n.txt"], b"q\n", dir.path(), &console("4"));
    assert_eq!(result.out(), format!("1\r\n2\r\n3\r\n-- More --{ERASE}"));
    assert_eq!(result.code, 0);
}

#[test]
fn enter_shows_one_more_line() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("n.txt"), "1\n2\n3\n4\n5\n6\n7\n8\n").unwrap();
    let result = run_in(super::run, &["n.txt"], b"\nq\n", dir.path(), &console("4"));
    assert_eq!(
        result.out(),
        format!("1\r\n2\r\n3\r\n-- More --{ERASE}4\r\n-- More --{ERASE}")
    );
}

#[test]
fn clear_switch_clears_the_screen_before_the_first_page() {
    let result = paged(&["/C"], "1\n2\n", "4");
    assert_eq!(result.out(), "\u{1b}[2J\u{1b}[H1\r\n2\r\n");
}

#[test]
fn form_feed_ends_the_page_with_the_p_switch() {
    let result = paged(&["/P"], "a\u{c}b\nc\n", "10");
    assert_eq!(result.out(), format!("ab\r\n-- More --{ERASE}c\r\n"));
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
