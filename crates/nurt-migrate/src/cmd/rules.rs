// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-migrate::cmd::rules
// Responsibility:   Rules that turn the internal commands of cmd into programs.
// Dependencies:     nurt_cmd, nurt_contracts
// Author:           Danaco Official
// Version:          0.1.9, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Rules that turn the internal commands of `cmd` into programs.
//!
//! | Rule | Commands | Program |
//! |---|---|---|
//! | `C01` | `echo text` | `evaluate "text"` |
//! | `C02` | `echo off`, `echo on`, `setlocal`, `endlocal` | no program; the statement sets a state of the batch file that a program does not have |
//! | `C03` | `cls`, `title`, `color`, `prompt`, `chcp` | no program, with an assumption; the statement changes the console only |

use nurt_cmd::parse::ast::SimpleCommand;
use nurt_contracts::error::{Error, ErrorCode};

use super::Output;
use super::words::reject_variables;

/// Commands that set a state of the batch file and have no effect on a program.
const STATE_COMMANDS: &[&str] = &["setlocal", "endlocal"];

/// Commands that change the console only.
const CONSOLE_COMMANDS: &[&str] = &["cls", "title", "color", "prompt", "chcp"];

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
    let name = command.name.to_ascii_lowercase();
    if !command.redirections.is_empty() {
        return Err(no_rule("a redirection has no translation rule here"));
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
    Err(no_rule(&format!(
        "`{name}` is not a command of the cmd habit table"
    )))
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
    if !command.redirections.is_empty() {
        return Err(no_rule("a redirection has no translation rule here"));
    }
    reject_variables(text)?;
    let program = format!("evaluate {}", super::words::quote(text));
    output.rule("C01", "echo", "evaluate");
    output.line(program);
    Ok(())
}

/// `E_UNCORRECTABLE` for a command without a rule, with the problem as a sentence.
fn no_rule(problem: &str) -> Error {
    Error::new(ErrorCode::Uncorrectable, "no translation rule").with_problem(problem.to_owned())
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
