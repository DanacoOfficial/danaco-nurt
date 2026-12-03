// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cmd::native::timeout
// Responsibility:   Native replacement of the Windows program timeout.exe.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.6, 2026-12-03
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Native replacement of the Windows program `timeout.exe`.
//!
//! `timeout [/T] n [/NOBREAK]` waits `n` seconds, from -1 to 99999. The value
//! `-1` waits for a key press without a time limit. The number may be the
//! first argument without `/T`. Without `/NOBREAK` the wait ends when a key is
//! pressed; the finite wait is counted by one-second sleeps and the countdown
//! message is rewritten every second on the same line. The program refuses to
//! run when standard input is not the console and then returns 1. Invalid
//! arguments print a message and return 1; a completed wait returns 0.

use std::io::Read;
use std::time::Duration;

use super::{NativeContext, NativeIo};

const HELP: &str = "
TIMEOUT [/T] timeout [/NOBREAK]

Description:
    This utility accepts a timeout parameter to wait for the specified
    time period (in seconds) or until any key is pressed. It also
    accepts a parameter to ignore the key press.

Parameter List:
    /T        timeout       Specifies the number of seconds to wait.
                            Valid range is -1 to 99999 seconds.

    /NOBREAK                Ignore key presses and wait specified time.

    /?                      Displays this help message.

NOTE: A timeout value of -1 means to wait indefinitely for a key press.

Examples:
    TIMEOUT /?
    TIMEOUT /T 10
    TIMEOUT /T 300 /NOBREAK
    TIMEOUT -1
";

const SYNTAX_ERROR: &str = "ERROR: Invalid syntax.\r\nType \"TIMEOUT /?\" for usage.\r\n";
const RANGE_ERROR: &str =
    "ERROR: Invalid value for timeout specified. Valid range is -1 to 99999.\r\n";
const REDIRECT_ERROR: &str =
    "ERROR: Input redirection is not supported, exiting the process immediately.\r\n";

const MINIMUM_SECONDS: i32 = -1;
const MAXIMUM_SECONDS: i32 = 99_999;

/// Result of parsing the command line.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Parsed {
    /// The help request `/?`.
    Help,
    /// A wait of `seconds` seconds; `nobreak` ignores key presses.
    Wait {
        /// Number of seconds, from -1 to 99999.
        seconds: i32,
        /// Whether `/NOBREAK` was given.
        nobreak: bool,
    },
}

/// Reason why the command line was rejected.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum ParseError {
    /// Unknown, repeated or missing argument.
    Syntax,
    /// The timeout value is not a number from -1 to 99999.
    Range,
}

impl ParseError {
    /// Message that `timeout.exe` prints for this error, ending with CRLF.
    pub(crate) fn message(&self) -> &'static str {
        match self {
            Self::Syntax => SYNTAX_ERROR,
            Self::Range => RANGE_ERROR,
        }
    }
}

/// Parses the timeout value.
fn parse_seconds(value: &str) -> Result<i32, ParseError> {
    match value.trim().parse::<i32>() {
        Ok(seconds) if (MINIMUM_SECONDS..=MAXIMUM_SECONDS).contains(&seconds) => Ok(seconds),
        _ => Err(ParseError::Range),
    }
}

/// Parses the arguments of `timeout`.
pub(crate) fn parse(args: &[String]) -> Result<Parsed, ParseError> {
    let mut seconds: Option<i32> = None;
    let mut nobreak = false;
    let mut index = 0;
    while index < args.len() {
        let argument = &args[index];
        let upper = argument.to_ascii_uppercase();
        match upper.as_str() {
            "/?" => return Ok(Parsed::Help),
            "/T" => {
                let value = args.get(index + 1).ok_or(ParseError::Syntax)?;
                if seconds.is_some() {
                    return Err(ParseError::Syntax);
                }
                seconds = Some(parse_seconds(value)?);
                index += 1;
            }
            "/NOBREAK" => {
                if nobreak {
                    return Err(ParseError::Syntax);
                }
                nobreak = true;
            }
            _ if index == 0 && !argument.starts_with('/') => {
                seconds = Some(parse_seconds(argument)?);
            }
            _ => return Err(ParseError::Syntax),
        }
        index += 1;
    }
    match seconds {
        Some(seconds) => Ok(Parsed::Wait { seconds, nobreak }),
        None => Err(ParseError::Syntax),
    }
}

/// Countdown message for `remaining` seconds. A negative `remaining` is the
/// indefinite wait.
pub(crate) fn countdown_message(remaining: i32, nobreak: bool) -> String {
    match (remaining < 0, nobreak) {
        (true, false) => "Press any key to continue ...".to_owned(),
        (true, true) => "Waiting indefinitely, press CTRL+C to quit ...".to_owned(),
        (false, false) => format!("Waiting for {remaining} seconds, press a key to continue ..."),
        (false, true) => format!("Waiting for {remaining} seconds, press CTRL+C to quit ..."),
    }
}

/// Text written to the screen for one countdown step: a carriage return that
/// returns to the start of the line, the message and padding that erases the
/// remains of a longer previous message.
pub(crate) fn countdown_line(remaining: i32, nobreak: bool, previous_width: usize) -> String {
    let message = countdown_message(remaining, nobreak);
    let padding = previous_width.saturating_sub(message.chars().count());
    format!("\r{message}{}", " ".repeat(padding))
}

/// Waits for one key: a byte ends the wait, as does the end of input. With
/// `ignore` the bytes are discarded until the end of input.
fn wait_for_key(io: &mut NativeIo<'_>, ignore: bool) {
    let mut byte = [0u8; 1];
    loop {
        match io.stdin.read(&mut byte) {
            Ok(1) if ignore => {}
            _ => return,
        }
    }
}

/// Performs the wait; `sleep` pauses for one second and is replaced in tests.
fn wait(
    seconds: i32,
    nobreak: bool,
    ctx: &NativeContext<'_>,
    io: &mut NativeIo<'_>,
    sleep: &mut dyn FnMut(Duration),
) -> i32 {
    let codepage = ctx.codepage;
    if !io.write_text("\r\n", codepage) {
        return 1;
    }
    if seconds < 0 {
        if !io.write_text(&countdown_line(-1, nobreak, 0), codepage) {
            return 1;
        }
        wait_for_key(io, nobreak);
        return finish(io, codepage);
    }
    let mut width = 0;
    for remaining in (0..=seconds).rev() {
        let line = countdown_line(remaining, nobreak, width);
        width = countdown_message(remaining, nobreak).chars().count();
        if !io.write_text(&line, codepage) {
            return 1;
        }
        if remaining > 0 {
            sleep(Duration::from_secs(1));
        }
    }
    finish(io, codepage)
}

/// Ends the countdown line.
fn finish(io: &mut NativeIo<'_>, codepage: u32) -> i32 {
    if io.write_text("\r\n", codepage) {
        0
    } else {
        1
    }
}

/// Runs `timeout` with `args`, sleeping with `sleep`.
fn run_with(
    args: &[String],
    ctx: &NativeContext<'_>,
    io: &mut NativeIo<'_>,
    sleep: &mut dyn FnMut(Duration),
) -> i32 {
    let codepage = ctx.codepage;
    match parse(args) {
        Ok(Parsed::Help) => {
            io.write_text(&super::text::crlf(HELP), codepage);
            0
        }
        Err(error) => {
            io.write_error(error.message(), codepage);
            1
        }
        Ok(Parsed::Wait { seconds, nobreak }) => {
            if !ctx.stdin_is_console {
                io.write_error(REDIRECT_ERROR, codepage);
                return 1;
            }
            wait(seconds, nobreak, ctx, io, sleep)
        }
    }
}

/// Runs `timeout` with `args`.
pub(crate) fn run(args: &[String], ctx: &NativeContext<'_>, io: &mut NativeIo<'_>) -> i32 {
    run_with(args, ctx, io, &mut std::thread::sleep)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "tests assert on known inputs")]
mod tests {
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
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
