// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-cmd/src/native/timeout_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (timeout_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use std::path::Path;
use std::time::Duration;

use super::{ParseError, Parsed, countdown_line, countdown_message, parse, run_with};
use crate::native::{NativeContext, NativeIo};

fn args(list: &[&str]) -> Vec<String> {
    list.iter().map(|item| (*item).to_owned()).collect()
}

fn wait(seconds: i32, nobreak: bool) -> Result<Parsed, ParseError> {
    let mut list = vec!["/T".to_owned(), seconds.to_string()];
    if nobreak {
        list.push("/NOBREAK".to_owned());
    }
    parse(&list)
}

/// Runs `timeout` with a recording sleeper; returns code, stdout, stderr
/// and the recorded sleeps.
fn run_recorded(
    list: &[&str],
    stdin: &[u8],
    console: bool,
) -> (i32, String, String, Vec<Duration>) {
    let env = |_: &str| None;
    let context = NativeContext {
        cwd: Path::new("."),
        env: &env,
        codepage: 65001,
        stdin_is_console: console,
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
fn parses_switch_with_value() {
    assert_eq!(
        parse(&args(&["/T", "10"])),
        Ok(Parsed::Wait {
            seconds: 10,
            nobreak: false
        })
    );
}

#[test]
fn parses_bare_number_as_first_argument() {
    assert_eq!(
        parse(&args(&["5", "/nobreak"])),
        Ok(Parsed::Wait {
            seconds: 5,
            nobreak: true
        })
    );
}

#[test]
fn switches_ignore_case_and_order() {
    assert_eq!(
        parse(&args(&["/NoBreak", "/t", "3"])),
        Ok(Parsed::Wait {
            seconds: 3,
            nobreak: true
        })
    );
}

#[test]
fn accepts_the_limits_of_the_range() {
    assert_eq!(
        wait(-1, false),
        Ok(Parsed::Wait {
            seconds: -1,
            nobreak: false
        })
    );
    assert_eq!(
        wait(99_999, true),
        Ok(Parsed::Wait {
            seconds: 99_999,
            nobreak: true
        })
    );
}

#[test]
fn rejects_values_outside_the_range() {
    assert_eq!(wait(-2, false), Err(ParseError::Range));
    assert_eq!(wait(100_000, false), Err(ParseError::Range));
    assert_eq!(parse(&args(&["abc"])), Err(ParseError::Range));
    assert_eq!(parse(&args(&["/T", "x"])), Err(ParseError::Range));
}

#[test]
fn rejects_bad_syntax() {
    assert_eq!(parse(&args(&[])), Err(ParseError::Syntax));
    assert_eq!(parse(&args(&["/T"])), Err(ParseError::Syntax));
    assert_eq!(parse(&args(&["/X"])), Err(ParseError::Syntax));
    assert_eq!(parse(&args(&["/NOBREAK"])), Err(ParseError::Syntax));
    assert_eq!(parse(&args(&["5", "6"])), Err(ParseError::Syntax));
    assert_eq!(parse(&args(&["5", "/T", "6"])), Err(ParseError::Syntax));
    assert_eq!(
        parse(&args(&["5", "/NOBREAK", "/NOBREAK"])),
        Err(ParseError::Syntax)
    );
}

#[test]
fn help_request_wins() {
    assert_eq!(parse(&args(&["/T", "5", "/?"])), Ok(Parsed::Help));
}

#[test]
fn builds_countdown_messages() {
    assert_eq!(
        countdown_message(5, false),
        "Waiting for 5 seconds, press a key to continue ..."
    );
    assert_eq!(
        countdown_message(5, true),
        "Waiting for 5 seconds, press CTRL+C to quit ..."
    );
    assert_eq!(
        countdown_message(-1, false),
        "Press any key to continue ..."
    );
}

#[test]
fn countdown_line_pads_over_a_longer_previous_message() {
    let wide = countdown_message(10, false).chars().count();
    assert_eq!(
        countdown_line(9, false, wide),
        format!("\r{} ", countdown_message(9, false))
    );
    assert_eq!(
        countdown_line(9, false, 0),
        format!("\r{}", countdown_message(9, false))
    );
}

#[test]
fn zero_seconds_prints_one_message_and_does_not_sleep() {
    let (code, out, err, sleeps) = run_recorded(&["/T", "0"], b"", true);
    assert_eq!(code, 0);
    assert_eq!(
        out,
        "\r\n\rWaiting for 0 seconds, press a key to continue ...\r\n"
    );
    assert!(err.is_empty());
    assert!(sleeps.is_empty());
}

#[test]
fn countdown_sleeps_once_per_second() {
    let (code, out, _, sleeps) = run_recorded(&["2", "/NOBREAK"], b"", true);
    assert_eq!(code, 0);
    assert_eq!(sleeps, vec![Duration::from_secs(1); 2]);
    assert_eq!(
        out,
        "\r\n\rWaiting for 2 seconds, press CTRL+C to quit ...\
             \rWaiting for 1 seconds, press CTRL+C to quit ...\
             \rWaiting for 0 seconds, press CTRL+C to quit ...\r\n"
    );
}

#[test]
fn indefinite_wait_ends_on_a_key() {
    let (code, out, _, sleeps) = run_recorded(&["-1"], b"x", true);
    assert_eq!(code, 0);
    assert_eq!(out, "\r\n\rPress any key to continue ...\r\n");
    assert!(sleeps.is_empty());
}

#[test]
fn redirected_input_is_refused() {
    let (code, out, err, sleeps) = run_recorded(&["/T", "5"], b"", false);
    assert_eq!(code, 1);
    assert!(out.is_empty());
    assert_eq!(
        err,
        "ERROR: Input redirection is not supported, exiting the process immediately.\r\n"
    );
    assert!(sleeps.is_empty());
}

#[test]
fn invalid_arguments_return_one_with_a_message() {
    let (code, out, err, _) = run_recorded(&["/T", "100000"], b"", true);
    assert_eq!(code, 1);
    assert!(out.is_empty());
    assert_eq!(
        err,
        "ERROR: Invalid value for timeout specified. Valid range is -1 to 99999.\r\n"
    );
    let (code, _, err, _) = run_recorded(&[], b"", true);
    assert_eq!(code, 1);
    assert_eq!(
        err,
        "ERROR: Invalid syntax.\r\nType \"TIMEOUT /?\" for usage.\r\n"
    );
}

#[test]
fn help_prints_usage_and_returns_zero() {
    let (code, out, err, _) = run_recorded(&["/?"], b"", false);
    assert_eq!(code, 0);
    assert!(out.contains("TIMEOUT [/T] timeout [/NOBREAK]"));
    assert!(out.contains("\r\n"));
    assert!(err.is_empty());
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
