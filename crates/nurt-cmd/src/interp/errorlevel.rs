// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cmd::interp::errorlevel
// Responsibility:   ERRORLEVEL and the status of the last command, with the fixed codes and messages.
// Dependencies:     env, interp
// Author:           Danaco Official
// Version:          0.1.6, 2026-12-03
// License:          see the LICENSE file or https://www.danaco-group.pl

//! ERRORLEVEL and the status of the last command.
//!
//! The interpreter keeps two values. The ERRORLEVEL is what `%ERRORLEVEL%`
//! and `if errorlevel` read; the status is the result of the last command
//! that `&&` and `||` test. They differ for the commands that leave the
//! ERRORLEVEL unchanged on success (`echo`, `set x=v`, `rem`, `if`, `goto`,
//! `shift`, `setlocal`, `endlocal`, see section 6.3 of `spec/cmd.md`): those
//! commands succeed, so the status is 0, and the ERRORLEVEL keeps its value.
//!
//! # Codes
//!
//! | Situation | ERRORLEVEL |
//! |---|---|
//! | a command that is not found | 9009 |
//! | a line that cannot be parsed | 255 |
//! | a failed command | 1 |

use crate::interp::{Flow, Interpreter};

/// ERRORLEVEL after a command that failed without a code of its own.
pub(crate) const LEVEL_FAILURE: i32 = 1;

/// ERRORLEVEL after a line that cannot be parsed.
pub(crate) const LEVEL_SYNTAX: i32 = 255;

/// ERRORLEVEL after a command that is not found.
pub(crate) const LEVEL_NOT_RECOGNIZED: i32 = 9009;

/// Message of a command that is malformed.
pub(crate) const SYNTAX_ERROR: &str = "The syntax of the command is incorrect.";

/// Message of a command that is not found, as `cmd.exe` writes it (without
/// the final line terminator).
pub(crate) fn not_recognized(name: &str) -> String {
    format!(
        "'{name}' is not recognized as an internal or external command,\r\noperable program or batch file."
    )
}

impl Interpreter {
    /// The ERRORLEVEL: the value of `%ERRORLEVEL%`.
    #[must_use]
    pub fn error_level(&self) -> i32 {
        self.error_level
    }

    /// Sets the ERRORLEVEL, which `%ERRORLEVEL%` reads from now on. The
    /// status of the last command is not changed.
    pub fn set_error_level(&mut self, level: i32) {
        self.error_level = level;
        self.dynamic.set_error_level(level);
    }

    /// Ends a command that failed or succeeded with `code`: the ERRORLEVEL
    /// and the status become `code`.
    pub(crate) fn finish(&mut self, code: i32) -> Flow {
        self.set_error_level(code);
        self.status = code;
        Flow::Next
    }

    /// Ends a command that succeeded and leaves the ERRORLEVEL as it is.
    pub(crate) fn finish_keep(&mut self) -> Flow {
        self.status = 0;
        Flow::Next
    }

    /// Writes `text` and a line terminator to the standard error handle.
    pub(crate) fn write_error(&self, text: &str) {
        let _ = self.io.write_line(2, text);
    }

    /// Reports a malformed command and sets the ERRORLEVEL to 1.
    pub(crate) fn syntax_error(&mut self) -> Flow {
        self.write_error(SYNTAX_ERROR);
        self.finish(LEVEL_FAILURE)
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
