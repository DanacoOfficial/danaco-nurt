// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cmd::builtins::echo
// Responsibility:   The echo command: text, echo on and off, and the state of echo.
// Dependencies:     builtins, interp
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `echo` command.
//!
//! | Form | Effect |
//! |---|---|
//! | `echo` | writes `ECHO is on.` or `ECHO is off.` |
//! | `echo on`, `echo off` | turns echo on or off |
//! | `echo text` | writes `text` and a line break |
//! | `echo.`, `echo:`, `echo(`, `echo/`, `echo\`, `echo+`, `echo[`, `echo]`, `echo,`, `echo;`, `echo=` | writes the text after the character, which may be empty, and a line break |
//!
//! Only the first blank after `echo` is dropped, so `echo   a` writes
//! `  a`. A line that holds only blanks after `echo` shows the state of echo.
//! `echo` leaves the ERRORLEVEL as it is.

use crate::builtins::Invocation;
use crate::builtins::core::trim_blanks;
use crate::interp::{Flow, Interpreter};

/// Characters directly after `echo` that start the text without being part
/// of it.
const TEXT_PREFIXES: [char; 11] = ['.', ':', '(', '/', '\\', '+', '[', ']', ',', ';', '='];

/// The `echo` command.
pub(crate) fn echo(interpreter: &mut Interpreter, invocation: &Invocation<'_>) -> Flow {
    let arguments = invocation.arguments;
    let text = match arguments.chars().next() {
        None => return show_state(interpreter, invocation),
        Some(' ' | '\t') => {
            let body = arguments.get(1..).unwrap_or("");
            let word = trim_blanks(body);
            if word.is_empty() {
                return show_state(interpreter, invocation);
            }
            if word.eq_ignore_ascii_case("on") {
                interpreter.echo = true;
                return interpreter.finish_keep();
            }
            if word.eq_ignore_ascii_case("off") {
                interpreter.echo = false;
                return interpreter.finish_keep();
            }
            body
        }
        Some(first) if TEXT_PREFIXES.contains(&first) => arguments.get(1..).unwrap_or(""),
        Some(_) => arguments,
    };
    invocation.io.write_line(1, text).ok();
    interpreter.finish_keep()
}

/// Writes `ECHO is on.` or `ECHO is off.`.
fn show_state(interpreter: &mut Interpreter, invocation: &Invocation<'_>) -> Flow {
    let state = if interpreter.echo { "on" } else { "off" };
    invocation
        .io
        .write_line(1, &format!("ECHO is {state}."))
        .ok();
    interpreter.finish_keep()
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
