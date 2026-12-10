// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cmd::builtins::locals
// Responsibility:   The setlocal and endlocal commands.
// Dependencies:     builtins, interp
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `setlocal` and `endlocal` commands.
//!
//! `setlocal` saves the environment, the current directory and the switches
//! of the interpreter and then applies its options: `EnableExtensions`,
//! `DisableExtensions`, `EnableDelayedExpansion` and
//! `DisableDelayedExpansion` (in any case, in any order). `endlocal`
//! restores the newest snapshot of the current frame and does nothing when
//! the frame has none. Both leave the ERRORLEVEL as it is. The stack of
//! snapshots is described in `interp::setlocal`.

use crate::builtins::Invocation;
use crate::interp::{Flow, Interpreter};

/// The `setlocal` command.
pub(crate) fn setlocal(interpreter: &mut Interpreter, invocation: &Invocation<'_>) -> Flow {
    let mut extensions = interpreter.extensions;
    let mut delayed = interpreter.delayed_expansion;
    let options = invocation
        .arguments
        .split([' ', '\t', ',', ';', '='])
        .filter(|option| !option.is_empty());
    for option in options {
        match option.to_ascii_lowercase().as_str() {
            "enableextensions" => extensions = true,
            "disableextensions" => extensions = false,
            "enabledelayedexpansion" => delayed = true,
            "disabledelayedexpansion" => delayed = false,
            _ => return interpreter.syntax_error(),
        }
    }
    if !interpreter.push_setlocal() {
        return interpreter.syntax_error();
    }
    interpreter.extensions = extensions;
    interpreter.delayed_expansion = delayed;
    interpreter.finish_keep()
}

/// The `endlocal` command.
pub(crate) fn endlocal(interpreter: &mut Interpreter, _invocation: &Invocation<'_>) -> Flow {
    interpreter.pop_setlocal();
    interpreter.finish_keep()
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
