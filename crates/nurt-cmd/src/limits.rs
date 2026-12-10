// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cmd::limits
// Responsibility:   Numeric limits and fixed messages of the cmd interpreter.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Numeric limits and fixed messages of the cmd interpreter.
//!
//! The values are those of `cmd.exe` on Windows 11. Lengths are counted in
//! UTF-16 code units, the unit of the Windows API, and not in bytes or
//! scalar values.

/// Longest command line, in UTF-16 code units, after percent expansion.
pub const MAX_LINE_LENGTH: usize = 8191;

/// Longest value of an environment variable, in UTF-16 code units.
pub const MAX_VARIABLE_LENGTH: usize = 32767;

/// Deepest nesting of `call` frames before the interpreter reports
/// [`OUT_OF_MEMORY`].
pub const MAX_CALL_DEPTH: usize = 10_000;

/// Deepest nesting of `setlocal` frames of one batch file.
pub const MAX_SETLOCAL_DEPTH: usize = 32;

/// Message written when a line is longer than [`MAX_LINE_LENGTH`] after
/// expansion.
pub const LINE_TOO_LONG: &str = "The input line is too long.";

/// Message written when the nesting of `call` exceeds [`MAX_CALL_DEPTH`].
pub const OUT_OF_MEMORY: &str = "Out of memory";

/// Number of UTF-16 code units of `text`, the length that `cmd.exe` compares
/// with [`MAX_LINE_LENGTH`] and [`MAX_VARIABLE_LENGTH`].
///
/// # Examples
///
/// ```
/// assert_eq!(nurt_cmd::limits::utf16_length("abc"), 3);
/// assert_eq!(nurt_cmd::limits::utf16_length("\u{1F600}"), 2);
/// ```
/// The example shows the use of `utf16_length`.
#[must_use]
pub fn utf16_length(text: &str) -> usize {
    text.encode_utf16().count()
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
