// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-cmd/src/native/sort_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (sort_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use crate::native::testing::{Config, Outcome, run, run_in};

fn sort(args: &[&str], stdin: &str) -> Outcome {
    run(super::run, args, stdin.as_bytes())
}

fn sort_in(dir: &std::path::Path, args: &[&str], stdin: &str) -> Outcome {
    run_in(super::run, args, stdin.as_bytes(), dir, &Config::default())
}

#[test]
fn sorts_standard_input() {
    let result = sort(&[], "pear\napple\nfig\n");
    assert_eq!(result.out(), "apple\r\nfig\r\npear\r\n");
    assert_eq!(result.code, 0);
}

#[test]
fn comparison_ignores_case_and_keeps_input_order_of_equals() {
    let result = sort(&[], "b\nB\nA\na\n");
    assert_eq!(result.out(), "A\r\na\r\nb\r\nB\r\n");
}

#[test]
fn reverse_switch_inverts_the_order() {
    let result = sort(&["/R"], "a\nc\nb\n");
    assert_eq!(result.out(), "c\r\nb\r\na\r\n");
    let long = sort(&["/reverse"], "a\nc\nb\n");
    assert_eq!(long.out(), "c\r\nb\r\na\r\n");
}

#[test]
fn column_switch_compares_from_the_given_character() {
    let result = sort(&["/+3"], "xxc\nyyb\nzza\n");
    assert_eq!(result.out(), "zza\r\nyyb\r\nxxc\r\n");
}

#[test]
fn short_lines_collate_before_others_with_column_switch() {
    let result = sort(&["/+3"], "aab\na\naaa\n");
    assert_eq!(result.out(), "a\r\naaa\r\naab\r\n");
}

#[test]
fn crlf_input_is_sorted_without_carriage_returns() {
    let result = sort(&[], "b\r\na\r\n");
    assert_eq!(result.out(), "a\r\nb\r\n");
}

#[test]
fn empty_input_produces_no_output() {
    let result = sort(&[], "");
    assert_eq!(result.out(), "");
    assert_eq!(result.code, 0);
}

#[test]
fn unterminated_last_line_is_sorted() {
    let result = sort(&[], "b\na");
    assert_eq!(result.out(), "a\r\nb\r\n");
}

#[test]
fn sorts_a_file_relative_to_the_current_directory() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("list.txt"), "3\n1\n2\n").unwrap();
    let result = sort_in(dir.path(), &["list.txt"], "");
    assert_eq!(result.out(), "1\r\n2\r\n3\r\n");
    assert_eq!(result.code, 0);
}

#[test]
fn missing_input_file_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    let result = sort_in(dir.path(), &["absent.txt"], "");
    assert_eq!(
        result.err(),
        "The system cannot find the file specified.\r\n"
    );
    assert_eq!(result.out(), "");
    assert_eq!(result.code, 1);
}

#[test]
fn output_switch_writes_the_result_to_a_file() {
    let dir = tempfile::tempdir().unwrap();
    let result = sort_in(dir.path(), &["/O", "out.txt"], "b\na\n");
    assert_eq!(result.out(), "");
    assert_eq!(result.code, 0);
    let written = std::fs::read(dir.path().join("out.txt")).unwrap();
    assert_eq!(written, b"a\r\nb\r\n");
}

#[test]
fn output_may_overwrite_the_input_file() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("same.txt"), "z\ny\n").unwrap();
    let result = sort_in(dir.path(), &["same.txt", "/O", "same.txt"], "");
    assert_eq!(result.code, 0);
    let written = std::fs::read(dir.path().join("same.txt")).unwrap();
    assert_eq!(written, b"y\r\nz\r\n");
}

#[test]
fn record_switch_truncates_long_lines() {
    let result = sort(&["/REC", "3"], "abcdef\nabcxyz\n");
    assert_eq!(result.out(), "abc\r\nabc\r\n");
}

#[test]
fn memory_and_temporary_switches_are_accepted() {
    let dir = tempfile::tempdir().unwrap();
    let result = sort_in(dir.path(), &["/M", "512", "/T", "."], "b\na\n");
    assert_eq!(result.out(), "a\r\nb\r\n");
    assert_eq!(result.code, 0);
}

#[test]
fn missing_temporary_directory_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    let result = sort_in(dir.path(), &["/T", "nowhere"], "a\n");
    assert_eq!(
        result.err(),
        "The system cannot find the path specified.\r\n"
    );
    assert_eq!(result.code, 1);
}

#[test]
fn locale_c_is_accepted_and_others_are_rejected() {
    assert_eq!(sort(&["/L", "C"], "b\na\n").out(), "a\r\nb\r\n");
    let result = sort(&["/L", "pl-PL"], "a\n");
    assert_eq!(result.err(), "SORT: Invalid locale - pl-PL\r\n");
    assert_eq!(result.code, 1);
}

#[test]
fn invalid_switch_and_invalid_number_return_one() {
    let invalid = sort(&["/Z"], "a\n");
    assert_eq!(invalid.err(), "Invalid switch - /Z\r\n");
    assert_eq!(invalid.code, 1);
    let number = sort(&["/M", "many"], "a\n");
    assert_eq!(number.err(), "The syntax of the command is incorrect.\r\n");
    assert_eq!(number.code, 1);
    let zero = sort(&["/+0"], "a\n");
    assert_eq!(zero.code, 1);
}

#[test]
fn missing_switch_value_and_extra_file_return_one() {
    let missing = sort(&["/O"], "a\n");
    assert_eq!(missing.err(), "The syntax of the command is incorrect.\r\n");
    let extra = sort(&["a.txt", "b.txt"], "");
    assert_eq!(extra.err(), "Too many parameters - a.txt b.txt\r\n");
    assert_eq!(extra.code, 1);
}

#[test]
fn help_is_printed_for_question_mark() {
    let result = sort(&["/?"], "");
    assert!(result.out().starts_with(
        "Sorts input and writes results to the screen, a file, or another device.\r\n"
    ));
    assert_eq!(result.code, 0);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
