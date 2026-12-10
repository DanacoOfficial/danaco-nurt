// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-migrate::cmd::rules
// Responsibility:   Rules that turn the internal commands of cmd into programs.
// Dependencies:     nurt_cmd, nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Rules that turn the internal commands of `cmd` into programs.
//!
//! | Rule | Commands | Program |
//! |---|---|---|
//! | `C01` | `echo text` | `evaluate "text"` |
//! | `C02` | `echo off`, `echo on`, `setlocal`, `endlocal` | no program; the statement sets a state of the batch file that a program does not have |
//! | `C03` | `cls`, `title`, `color`, `prompt`, `chcp` | no program, with an assumption; the statement changes the console only |
//! | `C11` | `echo text > file`, `echo text >> file` | `write "file" "text\n" mode: overwrite` or `mode: append` |
//!
//! A redirection that only discards output (`>nul`, `2>nul`, `2>&1`) is left
//! out of every other command, with an assumption.
//!
//! The rules of the other commands are in [`directories`](super::directories),
//! [`files`](super::files) and [`location`](super::location).

use nurt_cmd::parse::ast::{Redirection, RedirectionKind, SimpleCommand};
use nurt_contracts::error::Error;

use super::words::{
    Arguments, arguments, no_rule, path, quote, redirection_word, reject_variables,
};
use super::{Output, directories, files, location};

/// Rule set of a group of commands: translates the command of the given name
/// or returns `None` when the set has no rule for it.
type RuleSet = fn(&str, &Arguments, &mut Output) -> Option<Result<(), Error>>;

/// Rule sets of the groups of commands, tried in order.
const RULE_SETS: &[RuleSet] = &[
    directories::translate,
    files::translate,
    location::translate,
];

/// Commands that set a state of the batch file and have no effect on a program.
const STATE_COMMANDS: &[&str] = &["setlocal", "endlocal"];

/// Commands that change the console only.
const CONSOLE_COMMANDS: &[&str] = &["cls", "title", "color", "prompt", "chcp"];

/// Commands of the batch language that have no translation rule, with the
/// reason that the report gives.
const NO_EQUIVALENT: &[(&str, &str)] = &[
    (
        "set",
        "the variables of a batch file have no translation rule",
    ),
    (
        "call",
        "the call of another batch file or label has no translation rule",
    ),
    (
        "start",
        "starting a program in another window has no translation rule",
    ),
    ("pause", "the command waits for a key of the user"),
    (
        "timeout",
        "the command waits for time or for a key of the user",
    ),
    ("choice", "the command waits for a choice of the user"),
];

/// Translates a simple command: an internal command, a batch file or a
/// program.
///
/// # Errors
///
/// Returns `E_UNCORRECTABLE` for a command without a rule, for a redirection
/// that the rule does not read and for text that holds a variable.
pub(super) fn simple(command: &SimpleCommand, output: &mut Output) -> Result<(), Error> {
    if let Some(text) = echo_text(command) {
        return echo(command, &text, output);
    }
    let (name, tail) = split_name(&command.name);
    if !discards_only(&command.redirections) {
        return Err(no_rule(
            "a redirection to a file has no translation rule for this command",
        ));
    }
    if !command.redirections.is_empty() {
        output.assume(format!(
            "the output of `{name}` is discarded; the program keeps the result of the statement"
        ));
    }
    if STATE_COMMANDS.contains(&name.as_str()) {
        output.rule("C02", &command.name, "");
        return Ok(());
    }
    if CONSOLE_COMMANDS.contains(&name.as_str()) {
        output.rule("C03", &command.name, "");
        output.assume(format!(
            "`{name}` changes the console only and is left out of the program"
        ));
        return Ok(());
    }
    let arguments = arguments(&format!("{tail}{}", command.arguments));
    for rule_set in RULE_SETS {
        if let Some(result) = rule_set(&name, &arguments, output) {
            return result;
        }
    }
    let reason = NO_EQUIVALENT
        .iter()
        .find(|(command, _)| *command == name)
        .map(|(_, reason)| format!("`{name}`: {reason}"));
    Err(no_rule(&reason.unwrap_or_else(|| {
        format!("`{name}` is not a command of the cmd habit table")
    })))
}

/// Splits the name of a command written together with its switches, such as
/// `rd/s/q`, into the name in lower case and the text from the first `/`.
fn split_name(name: &str) -> (String, &str) {
    match name.find('/') {
        Some(at) => (
            name.get(..at).unwrap_or_default().to_ascii_lowercase(),
            name.get(at..).unwrap_or_default(),
        ),
        None => (name.to_ascii_lowercase(), ""),
    }
}

/// The text that `echo` prints, or `None` when the command is not `echo`.
///
/// The character that ends the name `echo` is a separator and is not part of
/// the text; `echo.` and the like print the text that follows the dot.
fn echo_text(command: &SimpleCommand) -> Option<String> {
    let name = command.name.to_ascii_lowercase();
    let after = name.strip_prefix("echo")?;
    if after.is_empty() {
        return Some(command.arguments.chars().skip(1).collect());
    }
    after.starts_with('.').then(|| {
        let tail = command.name.get(5..).unwrap_or_default();
        format!("{tail}{}", command.arguments)
    })
}

/// Translates `echo`: the state commands `echo on` and `echo off` have no
/// program, any other text becomes an `evaluate` of the text.
fn echo(command: &SimpleCommand, text: &str, output: &mut Output) -> Result<(), Error> {
    let dotted = command.name.len() > 4;
    let state = text.trim().to_ascii_lowercase();
    if !dotted && (state == "on" || state == "off") {
        output.rule("C02", &command.name, "");
        return Ok(());
    }
    if !dotted && text.trim().is_empty() {
        return Err(no_rule("`echo` without text prints the state of echoing"));
    }
    reject_variables(text)?;
    match echo_sink(&command.redirections)? {
        None => {
            output.rule("C01", "echo", "evaluate");
            output.line(format!("evaluate {}", quote(text)));
        }
        Some(sink) => {
            let mode = if sink.append { "append" } else { "overwrite" };
            output.rule("C11", "echo", "write");
            output.assume(
                "cmd ends the line that `echo` writes with CR LF; the program writes LF".to_owned(),
            );
            output.line(format!(
                "write {} {} mode: {mode}",
                quote(&sink.path),
                quote(&format!("{text}\n"))
            ));
        }
    }
    Ok(())
}

/// File that `echo` writes to.
struct Sink {
    /// Path of the file in the form of the program text.
    path: String,
    /// Whether the text is appended to the file.
    append: bool,
}

/// Reads the redirections of `echo`: none, or one of the output handle to a
/// file.
///
/// # Errors
///
/// Returns `E_UNCORRECTABLE` for any other redirection and `E_PATH_RELATIVE`
/// for a file whose path depends on the current directory.
fn echo_sink(redirections: &[Redirection]) -> Result<Option<Sink>, Error> {
    let (file, append) = match redirections {
        [] => return Ok(None),
        [
            Redirection {
                handle: 1,
                kind: RedirectionKind::Write(file),
            },
        ] => (file, false),
        [
            Redirection {
                handle: 1,
                kind: RedirectionKind::Append(file),
            },
        ] => (file, true),
        _ => {
            return Err(no_rule(
                "this redirection of `echo` has no translation rule",
            ));
        }
    };
    let path = path(&redirection_word(file))?;
    Ok(Some(Sink { path, append }))
}

/// Whether every redirection only discards output: to `nul` or to another
/// output handle.
fn discards_only(redirections: &[Redirection]) -> bool {
    redirections
        .iter()
        .all(|redirection| match &redirection.kind {
            RedirectionKind::Write(file) | RedirectionKind::Append(file) => {
                file.trim().eq_ignore_ascii_case("nul")
            }
            RedirectionKind::DuplicateOutput(_) => true,
            _ => false,
        })
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
