// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cmd::builtins::console
// Responsibility:   The commands title, color, cls and pause.
// Dependencies:     interp, os
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The commands `title`, `color`, `cls` and `pause`.
//!
//! | Command | Effect |
//! |---|---|
//! | `title [text]` | sets the title of the console window |
//! | `color [bf]` | sets the background `b` and the foreground `f` (one hexadecimal digit each); without an argument restores the colours of the start; the same digit for both fails with ERRORLEVEL 1 |
//! | `cls` | clears the console; with the output redirected it writes a form feed |
//! | `pause` | writes `Press any key to continue . . . ` and waits for a key |

use crate::builtins::Invocation;
use crate::builtins::core::trim_blanks;
use crate::interp::{Flow, Interpreter, LEVEL_FAILURE};
use crate::os;

/// The prompt of `pause`.
const PAUSE_PROMPT: &str = "Press any key to continue . . . ";

/// The text of the `title` command: what follows the first blank after the
/// name, as written.
fn title_text(arguments: &str) -> &str {
    arguments.strip_prefix([' ', '\t']).unwrap_or(arguments)
}

/// The `title` command.
pub(crate) fn title(interpreter: &mut Interpreter, invocation: &Invocation<'_>) -> Flow {
    let _ = os::set_console_title(title_text(invocation.arguments));
    interpreter.finish_keep()
}

/// The attribute that the operand of `color` names: the background in the
/// high nibble and the foreground in the low one. `None` when the operand is
/// not one or two hexadecimal digits.
fn color_attribute(operand: &str) -> Option<u8> {
    let digits: Vec<u8> = operand
        .chars()
        .map(|c| c.to_digit(16).and_then(|d| u8::try_from(d).ok()))
        .collect::<Option<_>>()?;
    match digits.as_slice() {
        [foreground] => Some(*foreground),
        [background, foreground] => Some((background << 4) | foreground),
        _ => None,
    }
}

/// The `color` command.
pub(crate) fn color(interpreter: &mut Interpreter, invocation: &Invocation<'_>) -> Flow {
    let operand = trim_blanks(invocation.arguments);
    if operand.is_empty() {
        let _ = os::reset_console_colors();
        return interpreter.finish(0);
    }
    let Some(attribute) = color_attribute(operand) else {
        return interpreter.syntax_error();
    };
    if attribute >> 4 == attribute & 0x0F {
        return interpreter.finish(LEVEL_FAILURE);
    }
    let _ = os::set_console_colors(attribute);
    interpreter.finish(0)
}

/// The `cls` command.
pub(crate) fn cls(interpreter: &mut Interpreter, invocation: &Invocation<'_>) -> Flow {
    if !invocation.io.is_native(1) || !os::clear_console() {
        invocation.io.write_text(1, "\u{c}").ok();
    }
    interpreter.finish_keep()
}

/// The `pause` command.
pub(crate) fn pause(interpreter: &mut Interpreter, invocation: &Invocation<'_>) -> Flow {
    invocation.io.write_text(1, PAUSE_PROMPT).ok();
    let mut key = [0_u8; 1];
    invocation.io.read_some(0, &mut key).ok();
    invocation.io.write_text(1, "\r\n").ok();
    interpreter.finish_keep()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Covers the case: title drops only the first blank.
    #[test]
    fn title_drops_only_the_first_blank() {
        assert_eq!(title_text(" a  b"), "a  b");
        assert_eq!(title_text(""), "");
    }

    /// Covers the case: two digits are background then foreground.
    #[test]
    fn two_digits_are_background_then_foreground() {
        assert_eq!(color_attribute("1f"), Some(0x1F));
        assert_eq!(color_attribute("A0"), Some(0xA0));
    }

    /// Covers the case: one digit is the foreground on black.
    #[test]
    fn one_digit_is_the_foreground_on_black() {
        assert_eq!(color_attribute("2"), Some(0x02));
    }

    /// Covers the case: other operands are rejected.
    #[test]
    fn other_operands_are_rejected() {
        assert_eq!(color_attribute("123"), None);
        assert_eq!(color_attribute("g1"), None);
        assert_eq!(color_attribute(""), None);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
