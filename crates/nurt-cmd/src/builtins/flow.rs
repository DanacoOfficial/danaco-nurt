// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cmd::builtins::flow
// Responsibility:   Control flow commands: if, goto, call, exit and shift.
// Dependencies:     builtins, interp, parse
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Control flow: `if`, `goto`, `call`, `exit` and `shift`.
//!
//! `rem` is part of the syntax tree and needs no command. `if` is a node of
//! the tree and is run by [`run_if`]; the others are internal commands of
//! the table of the module `builtins`.

use std::cmp::Ordering;
use std::sync::Arc;

use crate::builtins::Invocation;
use crate::builtins::core::{
    first_token, native_path, parse_number, trim_blanks, trim_start_blanks, unquote, wildcard_match,
};
use crate::interp::{Flow, Frame, Interpreter, LEVEL_FAILURE, LEVEL_SYNTAX, split_arguments};
use crate::limits::{MAX_CALL_DEPTH, OUT_OF_MEMORY};
use crate::parse::ast::{CompareOperator, Condition, IfCommand};
use crate::parse::{Line, ParseOptions, parse_line};

/// Runs an `if` command: evaluates the condition, then the branch it selects.
/// An `if` whose branch does not run leaves the ERRORLEVEL as it is.
pub(crate) fn run_if(interpreter: &mut Interpreter, statement: &IfCommand) -> Flow {
    let Some(holds) = evaluate(interpreter, statement) else {
        return Flow::Next;
    };
    let selected = if holds != statement.negated {
        Some(&statement.then_branch)
    } else {
        statement.else_branch.as_ref()
    };
    match selected {
        Some(branch) => interpreter.execute(branch),
        None => interpreter.finish_keep(),
    }
}

/// Whether the condition of `statement` holds, before `not`. Returns `None`
/// after a message when an operand cannot be expanded.
fn evaluate(interpreter: &mut Interpreter, statement: &IfCommand) -> Option<bool> {
    match &statement.condition {
        Condition::Compare {
            left,
            operator,
            right,
        } => {
            let left = interpreter.delayed(left)?;
            let right = interpreter.delayed(right)?;
            Some(compare(
                &left,
                *operator,
                &right,
                statement.case_insensitive,
            ))
        }
        Condition::Exist(path) => {
            let path = interpreter.delayed(path)?;
            Some(path_exists(&unquote(&path)))
        }
        Condition::Defined(name) => {
            let name = interpreter.delayed(name)?;
            let name = unquote(&name);
            Some(
                interpreter
                    .env
                    .lookup(&name, &interpreter.dynamic)
                    .is_some(),
            )
        }
        Condition::ErrorLevel(text) => {
            let text = interpreter.delayed(text)?;
            let level = i64::from(interpreter.error_level);
            Some(parse_number(&text).is_some_and(|wanted| level >= wanted))
        }
        Condition::CmdExtVersion(text) => {
            let text = interpreter.delayed(text)?;
            Some(parse_number(&text).is_some_and(|wanted| 2 >= wanted))
        }
    }
}

/// Compares two operands of `if`. `==` compares text. The other operators
/// compare numbers when both operands are numbers and text otherwise.
fn compare(left: &str, operator: CompareOperator, right: &str, ignore_case: bool) -> bool {
    let numeric = if operator == CompareOperator::StringEqual {
        None
    } else {
        match (parse_number(left), parse_number(right)) {
            (Some(a), Some(b)) => Some(a.cmp(&b)),
            _ => None,
        }
    };
    let ordering = numeric.unwrap_or_else(|| {
        if ignore_case {
            left.to_uppercase().cmp(&right.to_uppercase())
        } else {
            left.cmp(right)
        }
    });
    match operator {
        CompareOperator::StringEqual | CompareOperator::Equal => ordering == Ordering::Equal,
        CompareOperator::NotEqual => ordering != Ordering::Equal,
        CompareOperator::Less => ordering == Ordering::Less,
        CompareOperator::LessOrEqual => ordering != Ordering::Greater,
        CompareOperator::Greater => ordering == Ordering::Greater,
        CompareOperator::GreaterOrEqual => ordering != Ordering::Less,
    }
}

/// Whether a file or directory matches `path`, which may hold wildcards in
/// its last part.
fn path_exists(path: &str) -> bool {
    if !path.contains(['*', '?']) {
        return native_path(path).exists();
    }
    let split = path.rfind(['\\', '/']).map_or(0, |index| index + 1);
    let (directory, pattern) = path.split_at(split);
    let directory = if directory.is_empty() { "." } else { directory };
    let Ok(entries) = std::fs::read_dir(native_path(directory)) else {
        return false;
    };
    entries
        .flatten()
        .any(|entry| wildcard_match(pattern, &entry.file_name().to_string_lossy()))
}

/// `goto label`, `goto :label` and `goto :eof`.
pub(crate) fn goto(interpreter: &mut Interpreter, invocation: &Invocation<'_>) -> Flow {
    let text = invocation
        .arguments
        .trim_start_matches([' ', '\t', ',', ';', '=']);
    let text = text.strip_prefix(':').unwrap_or(text);
    let (label, _) = first_token(text);
    if label.is_empty() {
        return interpreter.syntax_error();
    }
    if interpreter.extensions && label.eq_ignore_ascii_case("eof") {
        return Flow::EndFrame;
    }
    let target = interpreter
        .frames
        .last()
        .and_then(|frame| frame.script.labels().find(label));
    match target {
        Some(line) => Flow::Jump(line + 1),
        None => {
            interpreter.write_error(&format!(
                "The system cannot find the batch label specified - {label}"
            ));
            interpreter.finish(LEVEL_FAILURE);
            Flow::EndFrame
        }
    }
}

/// `call :label arguments` and `call command`. The text after `call` goes
/// through percent expansion a second time.
pub(crate) fn call(interpreter: &mut Interpreter, invocation: &Invocation<'_>) -> Flow {
    let text = invocation
        .arguments
        .trim_start_matches([' ', '\t', ',', ';', '=']);
    if text.is_empty() {
        return interpreter.finish_keep();
    }
    let expanded = match interpreter.percent_expand(text) {
        Ok(expanded) => expanded,
        Err(error) => {
            interpreter.write_error(&error.to_string());
            return interpreter.finish(LEVEL_FAILURE);
        }
    };
    let target = trim_start_blanks(&expanded);
    match target.strip_prefix(':') {
        Some(rest) => call_label(interpreter, rest),
        None => call_command(interpreter, target),
    }
}

/// Runs the label `text` (the label and the arguments, without the colon) in
/// a new frame.
fn call_label(interpreter: &mut Interpreter, text: &str) -> Flow {
    let (label, arguments) = first_token(text);
    if label.is_empty() {
        return interpreter.syntax_error();
    }
    if interpreter.frames.len() >= MAX_CALL_DEPTH {
        interpreter.write_error(OUT_OF_MEMORY);
        interpreter.finish(LEVEL_FAILURE);
        return Flow::Abort;
    }
    let target = interpreter.frames.last().and_then(|frame| {
        frame.script.labels().find(label).map(|line| {
            let name = frame.arguments.first().cloned().unwrap_or_default();
            (Arc::clone(&frame.script), line, name)
        })
    });
    let Some((script, line, name)) = target else {
        interpreter.write_error(&format!(
            "The system cannot find the batch label specified - {label}"
        ));
        return interpreter.finish(LEVEL_FAILURE);
    };
    let mut list = vec![name];
    list.extend(split_arguments(arguments));
    let all = trim_start_blanks(arguments);
    let base = interpreter.setlocals.len();
    interpreter
        .frames
        .push(Frame::subroutine(script, line + 1, list, all, base));
    let flow = interpreter.run_frame();
    interpreter.status = interpreter.error_level;
    match flow {
        Flow::Exit(_) | Flow::Abort => flow,
        _ => Flow::Next,
    }
}

/// Runs the command `text` of `call`: an internal command, or a program or
/// batch file that the launcher runs as the target of `call`.
fn call_command(interpreter: &mut Interpreter, text: &str) -> Flow {
    let options = ParseOptions {
        extensions: interpreter.extensions,
    };
    match parse_line(text, &options) {
        Ok(Line::Command(command)) => {
            let previous = std::mem::replace(&mut interpreter.calling, true);
            let flow = interpreter.execute(&command);
            interpreter.calling = previous;
            flow
        }
        Ok(_) => interpreter.finish_keep(),
        Err(error) => {
            interpreter.write_error(&error.to_string());
            interpreter.finish(LEVEL_SYNTAX)
        }
    }
}

/// `exit [/b] [code]`. With `/b` in a batch file the frame ends; otherwise
/// the interpreter ends. Without a code the ERRORLEVEL is the code.
pub(crate) fn exit(interpreter: &mut Interpreter, invocation: &Invocation<'_>) -> Flow {
    let mut text = trim_blanks(invocation.arguments.trim_start_matches([',', ';', '=']));
    let batch = text
        .get(..2)
        .is_some_and(|switch| switch.eq_ignore_ascii_case("/b"));
    if batch {
        text = text.get(2..).unwrap_or("");
    }
    let (word, _) = first_token(text);
    let code = if word.is_empty() {
        interpreter.error_level
    } else {
        word.parse::<i32>().unwrap_or(0)
    };
    let in_file = interpreter
        .frames
        .last()
        .is_some_and(|frame| !frame.is_line());
    if batch && in_file {
        interpreter.finish(code);
        return Flow::EndFrame;
    }
    interpreter.env.set_exit_code(code);
    interpreter.finish(code);
    Flow::Exit(code)
}

/// `shift [/n]`: moves the arguments from `%n` (default 1) one place to the
/// left.
pub(crate) fn shift(interpreter: &mut Interpreter, invocation: &Invocation<'_>) -> Flow {
    let text = trim_blanks(invocation.arguments.trim_start_matches([',', ';', '=']));
    let from = if text.is_empty() {
        1
    } else {
        let digit = text
            .strip_prefix('/')
            .filter(|digits| digits.len() == 1)
            .and_then(|digits| digits.parse::<usize>().ok());
        match digit {
            Some(number) if interpreter.extensions => number,
            _ => return interpreter.syntax_error(),
        }
    };
    if let Some(frame) = interpreter.frames.last_mut() {
        frame.shift(from);
    }
    interpreter.finish_keep()
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
