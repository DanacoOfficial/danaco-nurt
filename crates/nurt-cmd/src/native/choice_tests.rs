// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-cmd/src/native/choice_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (choice_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use std::path::Path;
use std::time::Duration;

use super::{Parsed, parse, prompt_text, run_with, select};
use crate::native::{NativeContext, NativeIo};

fn args(list: &[&str]) -> Vec<String> {
    list.iter().map(|item| (*item).to_owned()).collect()
}

fn options(list: &[&str]) -> super::Options {
    match parse(&args(list)) {
        Ok(Parsed::Prompt(options)) => options,
        other => panic!("unexpected parse result: {other:?}"),
    }
}

/// Runs `choice`; returns code, stdout, stderr and the recorded sleeps.
fn choice(list: &[&str], stdin: &[u8]) -> (i32, String, String, Vec<Duration>) {
    let env = |_: &str| None;
    let context = NativeContext {
        cwd: Path::new("."),
        env: &env,
        codepage: 65001,
        stdin_is_console: true,
        stdout_is_console: true,
    };
    let mut input: &[u8] = stdin;
    let mut out: Vec<u8> = Vec::new();
    let mut err: Vec<u8> = Vec::new();
    let mut sleeps: Vec<Duration> = Vec::new();
    let code = {
        let mut io = NativeIo {
            stdin: &mut input,
            stdout: &mut out,
            stderr: &mut err,
        };
        run_with(&args(list), &context, &mut io, &mut |pause| {
            sleeps.push(pause);
        })
    };
    (
        code,
        String::from_utf8_lossy(&out).into_owned(),
        String::from_utf8_lossy(&err).into_owned(),
        sleeps,
    )
}

#[test]
fn default_choices_are_yes_and_no() {
    let defaults = options(&[]);
    assert_eq!(defaults.choices, b"YN");
    assert_eq!(prompt_text(&defaults), "[Y,N]?");
}

#[test]
fn prompt_has_message_then_list() {
    let shown = options(&["/C", "abc", "/M", "Pick"]);
    assert_eq!(prompt_text(&shown), "Pick [a,b,c]?");
}

#[test]
fn hidden_list_leaves_only_the_message() {
    assert_eq!(prompt_text(&options(&["/N", "/M", "Pick"])), "Pick");
    assert_eq!(prompt_text(&options(&["/N"])), "");
}

#[test]
fn accepts_the_colon_form_of_the_switches() {
    let shown = options(&["/C:xy", "/M:Go", "/T:5", "/D:x"]);
    assert_eq!(shown.choices, b"xy");
    assert_eq!(shown.message, "Go");
    assert_eq!(shown.timeout, Some((5, b'x')));
}

#[test]
fn selection_ignores_case_unless_case_sensitive() {
    let folded = options(&["/C", "YN"]);
    assert_eq!(select(&folded, b'n'), Some(2));
    assert_eq!(select(&folded, b'x'), None);
    let exact = options(&["/C", "aA", "/CS"]);
    assert_eq!(select(&exact, b'a'), Some(1));
    assert_eq!(select(&exact, b'A'), Some(2));
    let single = options(&["/C", "Y", "/CS"]);
    assert_eq!(select(&single, b'y'), None);
}

#[test]
fn key_selects_choice_and_echoes_it() {
    let (code, out, err, _) = choice(&[], b"n");
    assert_eq!(code, 2);
    assert_eq!(out, "[Y,N]?N\r\n");
    assert!(err.is_empty());
}

#[test]
fn exit_code_is_the_position_in_the_list() {
    let (code, out, _, _) = choice(&["/C", "abc", "/M", "Go"], b"c");
    assert_eq!(code, 3);
    assert_eq!(out, "Go [a,b,c]?c\r\n");
}

#[test]
fn keys_outside_the_list_ring_the_bell() {
    let (code, out, _, _) = choice(&[], b"xzy");
    assert_eq!(code, 1);
    assert_eq!(out, "[Y,N]?\u{7}\u{7}Y\r\n");
}

#[test]
fn case_sensitive_choice_rejects_the_other_case() {
    let (code, out, _, _) = choice(&["/CS", "/C", "yn"], b"YN\0y");
    assert_eq!(code, 1);
    assert_eq!(out, "[y,n]?\u{7}\u{7}\u{7}y\r\n");
}

#[test]
fn end_of_input_selects_the_default_after_the_timeout() {
    let (code, out, _, sleeps) = choice(&["/T", "3", "/D", "N"], b"");
    assert_eq!(code, 2);
    assert_eq!(out, "[Y,N]?N\r\n");
    assert_eq!(sleeps, vec![Duration::from_secs(3)]);
}

#[test]
fn zero_timeout_selects_the_default_at_once() {
    let (code, out, _, sleeps) = choice(&["/T", "0", "/D", "Y"], b"n");
    assert_eq!(code, 1);
    assert_eq!(out, "[Y,N]?Y\r\n");
    assert!(sleeps.is_empty());
}

#[test]
fn end_of_input_without_default_fails() {
    let (code, out, _, _) = choice(&[], b"");
    assert_eq!(code, 255);
    assert_eq!(out, "[Y,N]?");
}

#[test]
fn syntax_errors_return_255_with_a_message() {
    for list in [
        &["/X"][..],
        &["/C"],
        &["/C", "YY"],
        &["/T", "5"],
        &["/D", "Y"],
        &["/T", "5", "/D", "Z"],
        &["/T", "10000", "/D", "Y"],
        &["/T", "x", "/D", "Y"],
    ] {
        let (code, out, err, _) = choice(list, b"y");
        assert_eq!(code, 255, "{list:?}");
        assert!(out.is_empty(), "{list:?}");
        assert!(err.starts_with("ERROR: Invalid syntax."), "{list:?}");
        assert!(err.ends_with("\r\n"), "{list:?}");
    }
}

#[test]
fn help_returns_zero() {
    let (code, out, _, _) = choice(&["/?"], b"");
    assert_eq!(code, 0);
    assert!(out.contains("CHOICE [/C choices] [/N] [/CS]"));
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
