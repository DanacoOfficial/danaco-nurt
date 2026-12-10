// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cmd::builtins::set
// Responsibility:   The set command: assignment, listing, set /a and set /p.
// Dependencies:     builtins, env, interp
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `set` command.
//!
//! | Form | Effect |
//! |---|---|
//! | `set` | lists the variables, sorted without regard to case |
//! | `set prefix` | lists the variables whose name begins with `prefix`; `Environment variable prefix not defined` and ERRORLEVEL 1 when there is none |
//! | `set name=value` | defines the variable; everything after the first `=` is the value, and blanks before the `=` belong to the name |
//! | `set name=` | removes the variable |
//! | `set "name=value"` | as above, and the text after the last `"` is ignored |
//! | `set /a expression` | evaluates the expression with the evaluator of `arith.rs`; the result is written at the prompt and after `/C`, and in a batch file only for an expression that has no assignment |
//! | `set /p name=prompt` | writes the prompt and reads one line from handle 0 |
//!
//! `set /p` on the end of the input, or on an empty line, leaves the variable
//! as it was and sets ERRORLEVEL 1.

use crate::builtins::Invocation;
use crate::builtins::arith::{self, ArithVariables};
use crate::builtins::core::{trim_blanks, trim_start_blanks};
use crate::env::{Environment, SystemDynamicVariables};
use crate::interp::{Flow, Frame, Interpreter, LEVEL_FAILURE};

/// The `set` command.
pub(crate) fn set(interpreter: &mut Interpreter, invocation: &Invocation<'_>) -> Flow {
    let text = trim_start_blanks(invocation.arguments);
    if let Some(switch) = text.get(..2) {
        if switch.eq_ignore_ascii_case("/a") {
            return arithmetic(interpreter, invocation, text.get(2..).unwrap_or(""));
        }
        if switch.eq_ignore_ascii_case("/p") {
            return prompt_input(interpreter, invocation, text.get(2..).unwrap_or(""));
        }
    }
    if text.is_empty() {
        let lines: Vec<String> = interpreter
            .env
            .visible()
            .map(|(name, value)| format!("{name}={value}"))
            .collect();
        write_lines(invocation, &lines);
        return interpreter.finish_keep();
    }
    let content = unquote_assignment(text);
    match content.split_once('=') {
        None => list_prefix(interpreter, invocation, content),
        Some(("", _)) => interpreter.syntax_error(),
        Some((name, value)) => match interpreter.env.set(name, value) {
            Ok(()) => interpreter.finish_keep(),
            Err(error) => {
                interpreter.write_error(&error.to_string());
                interpreter.finish(LEVEL_FAILURE)
            }
        },
    }
}

/// The text of an assignment: for `"name=value" rest` the text between the
/// first and the last quote, otherwise the text as it is.
fn unquote_assignment(text: &str) -> &str {
    match text.strip_prefix('"') {
        Some(quoted) => quoted.rfind('"').map_or(quoted, |end| &quoted[..end]),
        None => text,
    }
}

/// Writes `lines` to the standard output of the command.
fn write_lines(invocation: &Invocation<'_>, lines: &[String]) {
    for line in lines {
        invocation.io.write_line(1, line).ok();
    }
}

/// `set prefix`: lists the variables that begin with `prefix`.
fn list_prefix(interpreter: &mut Interpreter, invocation: &Invocation<'_>, prefix: &str) -> Flow {
    let lines: Vec<String> = interpreter
        .env
        .with_prefix(prefix)
        .iter()
        .map(|(name, value)| format!("{name}={value}"))
        .collect();
    if lines.is_empty() {
        interpreter.write_error(&format!("Environment variable {prefix} not defined"));
        return interpreter.finish(LEVEL_FAILURE);
    }
    write_lines(invocation, &lines);
    interpreter.finish_keep()
}

/// The variables of the interpreter as `set /a` sees them: stored variables
/// first, then the dynamic ones.
struct EnvironmentVariables<'a> {
    environment: &'a mut Environment,
    dynamic: &'a SystemDynamicVariables,
}

impl ArithVariables for EnvironmentVariables<'_> {
    /// Returns the value of the variable as text.
    fn get(&self, name: &str) -> Option<String> {
        self.environment.lookup(name, self.dynamic)
    }

    /// Sets the variable to the number.
    fn set(&mut self, name: &str, value: i32) {
        self.environment.set(name, &value.to_string()).ok();
    }
}

/// `set /a expression`.
fn arithmetic(interpreter: &mut Interpreter, invocation: &Invocation<'_>, rest: &str) -> Flow {
    let expression = trim_blanks(rest);
    if expression.is_empty() {
        return interpreter.syntax_error();
    }
    let result = {
        let mut variables = EnvironmentVariables {
            environment: &mut interpreter.env,
            dynamic: &interpreter.dynamic,
        };
        arith::evaluate(expression, &mut variables)
    };
    match result {
        Ok(value) => {
            let in_line = interpreter.frames.last().is_some_and(Frame::is_line);
            if in_line || !expression.contains('=') {
                invocation.io.write_line(1, &value.to_string()).ok();
            }
            interpreter.finish_keep()
        }
        Err(error) => {
            interpreter.write_error(error.message());
            interpreter.finish(error.errorlevel())
        }
    }
}

/// `set /p name=prompt`.
fn prompt_input(interpreter: &mut Interpreter, invocation: &Invocation<'_>, rest: &str) -> Flow {
    let content = unquote_assignment(trim_start_blanks(rest));
    let Some((name, prompt)) = content.split_once('=') else {
        return interpreter.syntax_error();
    };
    if name.is_empty() {
        return interpreter.syntax_error();
    }
    invocation.io.write_text(1, prompt).ok();
    match invocation.io.read_line(0) {
        Ok(Some(line)) if !line.is_empty() => match interpreter.env.set(name, &line) {
            Ok(()) => interpreter.finish_keep(),
            Err(error) => {
                interpreter.write_error(&error.to_string());
                interpreter.finish(LEVEL_FAILURE)
            }
        },
        _ => interpreter.finish(LEVEL_FAILURE),
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
