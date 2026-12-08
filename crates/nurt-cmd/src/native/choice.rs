// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cmd::native::choice
// Responsibility:   Native replacement of the Windows program choice.exe.
// Dependencies:     text
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Native replacement of the Windows program `choice.exe`.
//!
//! `choice [/C choices] [/N] [/CS] [/T timeout /D choice] [/M text]` shows a
//! prompt and waits for one of the characters of the choice list. The list is
//! `YN` by default and holds ASCII characters only. The prompt is the text
//! of `/M`, a space and the list in the form `[Y,N]?`; `/N` hides the list.
//! The chosen character is echoed followed by a carriage return and a line
//! feed, and the exit code is its position in the list counted from 1. Keys
//! that are not in the list are ignored and answered with the bell character.
//! Without `/CS` the case of the key is ignored. A syntax error returns 255.
//! The keyboard is read byte by byte from standard input; the end of the
//! input after `/T` seconds selects the default of `/D`, and the end of the
//! input without a default returns 255.

use std::time::Duration;

use super::{NativeContext, NativeIo};

const HELP: &str = "
CHOICE [/C choices] [/N] [/CS] [/T timeout /D choice] [/M text]

Description:
    This tool allows users to select one item from a list
    of choices and returns the index of the selected choice.

Parameter List:
   /C    choices       Specifies the list of choices to be created.
                       Default list is \"YN\".

   /N                  Hides the list of choices in the prompt.
                       The message before the prompt is displayed
                       and the choices are still enabled.

   /CS                 Allows case-sensitive choices to be selected.
                       By default, the utility is case-insensitive.

   /T    timeout       The number of seconds to pause before a default
                       choice is made. Acceptable values are from 0 to
                       9999. If 0 is specified, there will be no pause
                       and the default choice is selected.

   /D    choice        Specifies the default choice after nnnn seconds.
                       Character must be in the set of choices specified
                       by /C option and must also specify nnnn with /T.

   /M    text          Specifies the message to be displayed before
                       the prompt. If not specified, the utility
                       displays only a prompt.

   /?                  Displays this help message.

NOTE:
   The ERRORLEVEL environment variable is set to the index of the
   key that was selected from the set of choices. The first choice
   listed returns a value of 1, the second a value of 2, and so on.
   If the user presses a key that is not a valid choice, the tool
   sounds a warning beep. If tool detects an error condition,
   it returns an ERRORLEVEL value of 255. If the user presses
   CTRL+BREAK or CTRL+C, the tool returns an ERRORLEVEL value
   of 0. When you use ERRORLEVEL parameters in a batch program, list
   them in decreasing order.

Examples:
   CHOICE /?
   CHOICE /C YNC /M \"Press Y for Yes, N for No or C for Cancel.\"
   CHOICE /T 10 /D Y /C YNC /M \"Press Y for Yes, N for No or C for Cancel.\"
   CHOICE /C ab /M \"Select a for option 1 and b for option 2.\"
   CHOICE /C ab /N /M \"Select a for option 1 and b for option 2.\"
";

const BELL: &str = "\u{7}";
const FAILURE: i32 = 255;
const MAXIMUM_TIMEOUT: u32 = 9999;

const SYNTAX_USAGE: &str = "ERROR: Invalid syntax. Type \"CHOICE /?\" for usage.\r\n";
const SYNTAX_TIMEOUT: &str =
    "ERROR: Invalid syntax. Timeout value is invalid. Valid range is 0 - 9999.\r\n";
const SYNTAX_DEFAULT_MISSING: &str =
    "ERROR: Invalid syntax. /T and /D options must be specified together.\r\n";
const SYNTAX_DEFAULT_UNKNOWN: &str =
    "ERROR: Invalid syntax. Default choice is not in the list of choices.\r\n";
const SYNTAX_CHOICES: &str =
    "ERROR: Invalid syntax. The list of choices is empty or contains duplicates.\r\n";

/// Parsed command line of `choice`.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Options {
    /// Characters of the choice list in their original case.
    pub(crate) choices: Vec<u8>,
    /// Whether `/N` hides the list in the prompt.
    pub(crate) hide_list: bool,
    /// Whether `/CS` makes the choices case sensitive.
    pub(crate) case_sensitive: bool,
    /// Timeout in seconds of `/T` with the default choice of `/D`.
    pub(crate) timeout: Option<(u32, u8)>,
    /// Message of `/M`.
    pub(crate) message: String,
}

/// Result of parsing: the help request or the options.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Parsed {
    /// The help request `/?`.
    Help,
    /// A prompt with the given options.
    Prompt(Options),
}

/// Splits `/X value` and `/X:value` into the value; consumes the next
/// argument for the first form.
fn switch_value<'a>(
    args: &'a [String],
    index: &mut usize,
    inline: Option<&'a str>,
) -> Result<&'a str, &'static str> {
    if let Some(value) = inline {
        return Ok(value);
    }
    *index += 1;
    args.get(*index).map(String::as_str).ok_or(SYNTAX_USAGE)
}

/// Parses the arguments of `choice`; the error is the message to print.
pub(crate) fn parse(args: &[String]) -> Result<Parsed, &'static str> {
    let mut choices: Vec<u8> = b"YN".to_vec();
    let mut hide_list = false;
    let mut case_sensitive = false;
    let mut timeout: Option<u32> = None;
    let mut default: Option<String> = None;
    let mut message = String::new();
    let mut index = 0;
    while let Some(argument) = args.get(index).map(String::as_str) {
        let (name, inline) = match argument.split_once(':') {
            Some((name, value)) if argument.starts_with('/') => (name, Some(value)),
            _ => (argument, None),
        };
        match name.to_ascii_uppercase().as_str() {
            "/?" => return Ok(Parsed::Help),
            "/N" if inline.is_none() => hide_list = true,
            "/CS" if inline.is_none() => case_sensitive = true,
            "/C" => {
                let value = switch_value(args, &mut index, inline)?;
                if value.is_empty() || !value.is_ascii() {
                    return Err(SYNTAX_CHOICES);
                }
                choices = value.bytes().collect();
            }
            "/T" => {
                let value = switch_value(args, &mut index, inline)?;
                match value.parse::<u32>() {
                    Ok(seconds) if seconds <= MAXIMUM_TIMEOUT => timeout = Some(seconds),
                    _ => return Err(SYNTAX_TIMEOUT),
                }
            }
            "/D" => default = Some(switch_value(args, &mut index, inline)?.to_owned()),
            "/M" => message = switch_value(args, &mut index, inline)?.to_owned(),
            _ => return Err(SYNTAX_USAGE),
        }
        index += 1;
    }
    finish_parse(
        choices,
        hide_list,
        case_sensitive,
        timeout,
        default,
        message,
    )
}

/// Validates the parsed values and builds [`Options`].
fn finish_parse(
    choices: Vec<u8>,
    hide_list: bool,
    case_sensitive: bool,
    timeout: Option<u32>,
    default: Option<String>,
    message: String,
) -> Result<Parsed, &'static str> {
    let folded = |byte: u8| {
        if case_sensitive {
            byte
        } else {
            byte.to_ascii_uppercase()
        }
    };
    for (position, byte) in choices.iter().enumerate() {
        let duplicate = choices
            .get(..position)
            .unwrap_or_default()
            .iter()
            .any(|earlier| folded(*earlier) == folded(*byte));
        if duplicate || matches!(*byte, b' ' | b'\t' | b'/' | b'"') {
            return Err(SYNTAX_CHOICES);
        }
    }
    let timeout = match (timeout, default) {
        (None, None) => None,
        (Some(seconds), Some(default)) => {
            let bytes = default.as_bytes();
            let [byte] = bytes else {
                return Err(SYNTAX_DEFAULT_UNKNOWN);
            };
            if !choices
                .iter()
                .any(|choice| folded(*choice) == folded(*byte))
            {
                return Err(SYNTAX_DEFAULT_UNKNOWN);
            }
            Some((seconds, *byte))
        }
        _ => return Err(SYNTAX_DEFAULT_MISSING),
    };
    Ok(Parsed::Prompt(Options {
        choices,
        hide_list,
        case_sensitive,
        timeout,
        message,
    }))
}

/// Prompt of `choice`: the message, then the list `[Y,N]?` unless hidden.
pub(crate) fn prompt_text(options: &Options) -> String {
    let list: Vec<String> = options
        .choices
        .iter()
        .map(|byte| char::from(*byte).to_string())
        .collect();
    let list = format!("[{}]?", list.join(","));
    match (options.message.is_empty(), options.hide_list) {
        (true, true) => String::new(),
        (true, false) => list,
        (false, true) => options.message.clone(),
        (false, false) => format!("{} {list}", options.message),
    }
}

/// Position, counted from 1, of the choice that `key` selects.
pub(crate) fn select(options: &Options, key: u8) -> Option<usize> {
    options
        .choices
        .iter()
        .position(|choice| {
            if options.case_sensitive {
                *choice == key
            } else {
                choice.eq_ignore_ascii_case(&key)
            }
        })
        .map(|position| position + 1)
}

/// Reads one byte from standard input; `None` at the end of input.
fn read_key(io: &mut NativeIo<'_>) -> Option<u8> {
    let mut byte = [0u8; 1];
    match io.stdin.read(&mut byte) {
        Ok(1) => Some(byte[0]),
        _ => None,
    }
}

/// Reports the selected position: echo of the character and a line break.
fn report(options: &Options, position: usize, io: &mut NativeIo<'_>, codepage: u32) -> i32 {
    let Some(&choice) = position
        .checked_sub(1)
        .and_then(|at| options.choices.get(at))
    else {
        return FAILURE;
    };
    let echo = format!("{}\r\n", char::from(choice));
    io.write_text(&echo, codepage);
    i32::try_from(position).unwrap_or(FAILURE)
}

/// Runs `choice` with `args`, sleeping with `sleep`.
fn run_with(
    args: &[String],
    ctx: &NativeContext<'_>,
    io: &mut NativeIo<'_>,
    sleep: &mut dyn FnMut(Duration),
) -> i32 {
    let codepage = ctx.codepage;
    let options = match parse(args) {
        Ok(Parsed::Help) => {
            io.write_text(&super::text::crlf(HELP), codepage);
            return 0;
        }
        Ok(Parsed::Prompt(options)) => options,
        Err(message) => {
            io.write_error(message, codepage);
            return FAILURE;
        }
    };
    if let Some((0, default)) = options.timeout {
        io.write_text(&prompt_text(&options), codepage);
        return select(&options, default)
            .map_or(FAILURE, |position| report(&options, position, io, codepage));
    }
    io.write_text(&prompt_text(&options), codepage);
    loop {
        match read_key(io) {
            Some(key) => match select(&options, key) {
                Some(position) => return report(&options, position, io, codepage),
                None => {
                    io.write_text(BELL, codepage);
                }
            },
            None => {
                return match options.timeout {
                    Some((seconds, default)) => {
                        sleep(Duration::from_secs(u64::from(seconds)));
                        select(&options, default)
                            .map_or(FAILURE, |position| report(&options, position, io, codepage))
                    }
                    None => FAILURE,
                };
            }
        }
    }
}

/// Runs `choice` with `args`.
pub(crate) fn run(args: &[String], ctx: &NativeContext<'_>, io: &mut NativeIo<'_>) -> i32 {
    run_with(args, ctx, io, &mut std::thread::sleep)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "tests assert on known inputs")]
mod tests {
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
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
