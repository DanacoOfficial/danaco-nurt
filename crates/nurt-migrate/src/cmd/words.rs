// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-migrate::cmd::words
// Responsibility:   Words, switches and paths of the arguments of a batch command, and the quoting of program text.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.9, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Words, switches and paths of the arguments of a batch command, and the
//! quoting of program text.
//!
//! `cmd.exe` separates the words of the arguments of an internal command at a
//! blank, a tab, `,`, `;` and `=` outside double quotes; a word that starts
//! with `/` is a switch, and a switch can be written together with the next
//! one (`/s/q`). A path is written with `\`; the program text uses `/`.

use nurt_contracts::error::{Error, ErrorCode};

/// Rejects text that holds a variable or a parameter of the batch file.
///
/// # Errors
///
/// Returns `E_UNCORRECTABLE` when the text contains `%` or `!`.
pub(super) fn reject_variables(text: &str) -> Result<(), Error> {
    if text.contains(['%', '!']) {
        return Err(
            Error::new(ErrorCode::Uncorrectable, "no translation rule").with_problem(
                "the text holds a variable or a parameter of the batch file, which a statement cannot read",
            ),
        );
    }
    Ok(())
}

/// Quotes text as a text literal of a program, with the escapes of the
/// language for `\`, `"`, a line break and a tab.
pub(super) fn quote(text: &str) -> String {
    let mut quoted = String::with_capacity(text.len().saturating_add(2));
    quoted.push('"');
    for character in text.chars() {
        match character {
            '\\' => quoted.push_str("\\\\"),
            '"' => quoted.push_str("\\\""),
            '\n' => quoted.push_str("\\n"),
            '\t' => quoted.push_str("\\t"),
            other => quoted.push(other),
        }
    }
    quoted.push('"');
    quoted
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
