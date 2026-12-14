// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cmd::builtins::settings
// Responsibility:   The commands prompt and path, which set one variable of the environment.
// Dependencies:     interp, env
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The commands `prompt` and `path`.
//!
//! | Form | Effect |
//! |---|---|
//! | `prompt text` | sets `PROMPT` to `text` |
//! | `prompt` | removes `PROMPT`, so the prompt is `$P$G` again |
//! | `path dirs` or `path=dirs` | sets `PATH` to `dirs` |
//! | `path ;` | removes `PATH` |
//! | `path` | writes `PATH=dirs`, or `No Path set` when there is none |

use crate::builtins::Invocation;
use crate::builtins::core::trim_blanks;
use crate::interp::{Flow, Interpreter, LEVEL_FAILURE};

/// The line of `path` when the variable is not set.
const NO_PATH: &str = "No Path set";

/// The text of `prompt`: what follows the first blank after the name, as
/// written.
fn prompt_value(arguments: &str) -> &str {
    arguments.strip_prefix([' ', '\t']).unwrap_or(arguments)
}

/// The value that `path` sets, or `None` when the command only shows or
/// removes the variable. The operand may begin with `=`.
fn path_value(arguments: &str) -> Option<&str> {
    let operand = trim_blanks(arguments);
    let operand = operand.strip_prefix('=').map_or(operand, trim_blanks);
    if operand.is_empty() {
        None
    } else {
        Some(operand)
    }
}

/// Sets or removes `name`; returns the code of the command.
fn assign(interpreter: &mut Interpreter, name: &str, value: Option<&str>) -> i32 {
    match value {
        Some(text) => i32::from(interpreter.env.set(name, text).is_err()),
        None => {
            interpreter.env.remove(name);
            0
        }
    }
}

/// The `prompt` command.
pub(crate) fn prompt(interpreter: &mut Interpreter, invocation: &Invocation<'_>) -> Flow {
    let value = prompt_value(invocation.arguments);
    let code = assign(interpreter, "PROMPT", (!value.is_empty()).then_some(value));
    if code != 0 {
        interpreter.write_error("The input line is too long.");
        return interpreter.finish(LEVEL_FAILURE);
    }
    interpreter.finish_keep()
}

/// The `path` command.
pub(crate) fn path(interpreter: &mut Interpreter, invocation: &Invocation<'_>) -> Flow {
    let operand = trim_blanks(invocation.arguments);
    if operand.is_empty() {
        let line = interpreter
            .env
            .get("PATH")
            .map_or_else(|| NO_PATH.to_owned(), |value| format!("PATH={value}"));
        invocation.io.write_line(1, &line).ok();
        return interpreter.finish_keep();
    }
    let value = path_value(invocation.arguments).filter(|text| *text != ";");
    if assign(interpreter, "PATH", value) != 0 {
        interpreter.write_error("The input line is too long.");
        return interpreter.finish(LEVEL_FAILURE);
    }
    interpreter.finish_keep()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Covers the case: prompt keeps everything after the first blank.
    #[test]
    fn prompt_keeps_everything_after_the_first_blank() {
        assert_eq!(prompt_value(" $P$G "), "$P$G ");
        assert_eq!(prompt_value(""), "");
    }

    /// Covers the case: path accepts the equals form.
    #[test]
    fn path_accepts_the_equals_form() {
        assert_eq!(path_value("=C:\\bin"), Some("C:\\bin"));
        assert_eq!(path_value(" C:\\bin;D:\\tools"), Some("C:\\bin;D:\\tools"));
    }

    /// Covers the case: path without a value has none.
    #[test]
    fn path_without_a_value_has_none() {
        assert_eq!(path_value(""), None);
        assert_eq!(path_value(" ="), None);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
