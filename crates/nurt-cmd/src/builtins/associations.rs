// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cmd::builtins::associations
// Responsibility:   The commands assoc and ftype in their read-only form.
// Dependencies:     interp, os
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The commands `assoc` and `ftype`, which read the file associations of the
//! registry key `HKEY_CLASSES_ROOT`.
//!
//! | Form | Effect |
//! |---|---|
//! | `assoc` | writes `.ext=Type` for every extension that has a type |
//! | `assoc .ext` | writes `.ext=Type` for one extension |
//! | `ftype` | writes `Type=command` for every type that has an open command |
//! | `ftype Type` | writes `Type=command` for one type |
//!
//! The forms that assign a value (`assoc .ext=Type`, `ftype Type=command`)
//! change the registry of the machine, which the interpreter does not do: they
//! write `Access is denied.` and end with ERRORLEVEL 1. A system without a
//! registry has no associations, so a name is reported as not found.

use crate::builtins::Invocation;
use crate::builtins::core::trim_blanks;
use crate::interp::{Flow, Interpreter, LEVEL_FAILURE};
use crate::os;

/// The answer to a form that assigns a value.
const ACCESS_DENIED: &str = "Access is denied.";

/// What a command answers: the lines for the output, or the message for the
/// error output with ERRORLEVEL 1.
#[derive(Debug, PartialEq, Eq)]
enum Answer {
    /// The lines for the standard output.
    Lines(Vec<String>),
    /// The message for the standard error output.
    Failure(String),
}

/// The answer of `assoc` for `operand`. `classes` are the key names of the
/// registry and `value_of` reads the default value of a key.
fn assoc_answer(
    operand: &str,
    classes: &[String],
    value_of: &dyn Fn(&str) -> Option<String>,
) -> Answer {
    if operand.contains('=') {
        return Answer::Failure(ACCESS_DENIED.to_owned());
    }
    if operand.is_empty() {
        let lines = classes
            .iter()
            .filter(|name| name.starts_with('.'))
            .filter_map(|name| {
                value_of(name)
                    .filter(|value| !value.is_empty())
                    .map(|value| format!("{name}={value}"))
            })
            .collect();
        return Answer::Lines(lines);
    }
    match value_of(operand).filter(|value| !value.is_empty()) {
        Some(value) => Answer::Lines(vec![format!("{operand}={value}")]),
        None => Answer::Failure(format!(
            "File association not found for extension {operand}"
        )),
    }
}

/// The key that holds the open command of the type `name`.
fn open_command_key(name: &str) -> String {
    format!("{name}\\shell\\open\\command")
}

/// The answer of `ftype` for `operand`, with `classes` and `value_of` as for
/// [`assoc_answer`].
fn ftype_answer(
    operand: &str,
    classes: &[String],
    value_of: &dyn Fn(&str) -> Option<String>,
) -> Answer {
    if operand.contains('=') {
        return Answer::Failure(ACCESS_DENIED.to_owned());
    }
    if operand.is_empty() {
        let lines = classes
            .iter()
            .filter(|name| !name.starts_with('.'))
            .filter_map(|name| {
                value_of(&open_command_key(name))
                    .filter(|value| !value.is_empty())
                    .map(|value| format!("{name}={value}"))
            })
            .collect();
        return Answer::Lines(lines);
    }
    match value_of(&open_command_key(operand)).filter(|value| !value.is_empty()) {
        Some(value) => Answer::Lines(vec![format!("{operand}={value}")]),
        None => Answer::Failure(format!(
            "File type '{operand}' not found or no open command associated with it."
        )),
    }
}

/// Writes `answer` and ends the command.
fn conclude(interpreter: &mut Interpreter, invocation: &Invocation<'_>, answer: Answer) -> Flow {
    match answer {
        Answer::Lines(lines) => {
            for line in lines {
                invocation.io.write_line(1, &line).ok();
            }
            interpreter.finish(0)
        }
        Answer::Failure(message) => {
            interpreter.write_error(&message);
            interpreter.finish(LEVEL_FAILURE)
        }
    }
}

/// The `assoc` command.
pub(crate) fn assoc(interpreter: &mut Interpreter, invocation: &Invocation<'_>) -> Flow {
    let operand = trim_blanks(invocation.arguments);
    let classes = if operand.is_empty() {
        os::registry_class_names()
    } else {
        Vec::new()
    };
    let answer = assoc_answer(operand, &classes, &os::registry_default);
    conclude(interpreter, invocation, answer)
}

/// The `ftype` command.
pub(crate) fn ftype(interpreter: &mut Interpreter, invocation: &Invocation<'_>) -> Flow {
    let operand = trim_blanks(invocation.arguments);
    let classes = if operand.is_empty() {
        os::registry_class_names()
    } else {
        Vec::new()
    };
    let answer = ftype_answer(operand, &classes, &os::registry_default);
    conclude(interpreter, invocation, answer)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Returns the registry value of the key for the tests.
    fn registry(key: &str) -> Option<String> {
        match key {
            ".txt" => Some("txtfile".to_owned()),
            ".bat" => Some("batfile".to_owned()),
            ".none" => Some(String::new()),
            "txtfile\\shell\\open\\command" => Some("notepad.exe %1".to_owned()),
            "batfile\\shell\\open\\command" => Some("\"%1\" %*".to_owned()),
            _ => None,
        }
    }

    /// Returns the classes of the fake registry for the tests.
    fn classes() -> Vec<String> {
        [".bat", ".none", ".txt", "batfile", "txtfile", "nocommand"]
            .iter()
            .map(|name| (*name).to_owned())
            .collect()
    }

    /// Covers the case: one extension is written as name equals type.
    #[test]
    fn one_extension_is_written_as_name_equals_type() {
        assert_eq!(
            assoc_answer(".txt", &[], &registry),
            Answer::Lines(vec![".txt=txtfile".to_owned()])
        );
    }

    /// Covers the case: unknown extension is a failure with the message of cmd.
    #[test]
    fn unknown_extension_is_a_failure_with_the_message_of_cmd() {
        assert_eq!(
            assoc_answer(".zzz", &[], &registry),
            Answer::Failure("File association not found for extension .zzz".to_owned())
        );
    }

    /// Covers the case: listing has only extensions with a type.
    #[test]
    fn listing_has_only_extensions_with_a_type() {
        assert_eq!(
            assoc_answer("", &classes(), &registry),
            Answer::Lines(vec![".bat=batfile".to_owned(), ".txt=txtfile".to_owned()])
        );
    }

    /// Covers the case: assigning is denied.
    #[test]
    fn assigning_is_denied() {
        let denied = Answer::Failure(ACCESS_DENIED.to_owned());
        assert_eq!(assoc_answer(".x=y", &[], &registry), denied);
        assert_eq!(ftype_answer("t=c", &[], &registry), denied);
    }

    /// Covers the case: one type is written with its open command.
    #[test]
    fn one_type_is_written_with_its_open_command() {
        assert_eq!(
            ftype_answer("txtfile", &[], &registry),
            Answer::Lines(vec!["txtfile=notepad.exe %1".to_owned()])
        );
    }

    /// Covers the case: unknown type is a failure with the message of cmd.
    #[test]
    fn unknown_type_is_a_failure_with_the_message_of_cmd() {
        assert_eq!(
            ftype_answer("nocommand", &[], &registry),
            Answer::Failure(
                "File type 'nocommand' not found or no open command associated with it.".to_owned()
            )
        );
    }

    /// Covers the case: type listing skips extensions and types without a command.
    #[test]
    fn type_listing_skips_extensions_and_types_without_a_command() {
        assert_eq!(
            ftype_answer("", &classes(), &registry),
            Answer::Lines(vec![
                "batfile=\"%1\" %*".to_owned(),
                "txtfile=notepad.exe %1".to_owned()
            ])
        );
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
