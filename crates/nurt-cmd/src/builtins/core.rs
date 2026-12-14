// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cmd::builtins::core
// Responsibility:   Helpers that the internal commands share: argument text, numbers, paths and wildcards.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Helpers that the internal commands share.

use std::path::PathBuf;

/// Removes spaces and tabs from both ends of `text`.
pub(crate) fn trim_blanks(text: &str) -> &str {
    text.trim_matches([' ', '\t'])
}

/// Removes spaces and tabs from the start of `text`.
pub(crate) fn trim_start_blanks(text: &str) -> &str {
    text.trim_start_matches([' ', '\t'])
}

/// Splits the first word of `text` from the rest. Leading blanks are
/// skipped, and the word ends at a blank, `,`, `;` or `=`.
pub(crate) fn first_token(text: &str) -> (&str, &str) {
    let text = trim_start_blanks(text);
    let end = text.find([' ', '\t', ',', ';', '=']).unwrap_or(text.len());
    text.split_at(end)
}

/// `text` without its double quotes.
pub(crate) fn unquote(text: &str) -> String {
    text.chars().filter(|c| *c != '"').collect()
}

/// Reads a number as `cmd.exe` does in `if`: decimal, octal (leading `0`) or
/// hexadecimal (`0x`), with an optional sign. Returns `None` for any other
/// text, including text in quotes.
pub(crate) fn parse_number(text: &str) -> Option<i64> {
    let (negative, digits) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text.strip_prefix('+').unwrap_or(text)),
    };
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_alphanumeric()) {
        return None;
    }
    let value = if let Some(hex) = digits
        .strip_prefix("0x")
        .or_else(|| digits.strip_prefix("0X"))
    {
        i64::from_str_radix(hex, 16).ok()?
    } else if digits.len() > 1 && digits.starts_with('0') {
        i64::from_str_radix(digits, 8).ok()?
    } else {
        digits.parse::<i64>().ok()?
    };
    Some(if negative { -value } else { value })
}

/// The path of the host system for a path written in the syntax of Windows:
/// on other systems `\` is a separator like `/`.
pub(crate) fn native_path(text: &str) -> PathBuf {
    if cfg!(windows) {
        PathBuf::from(text)
    } else {
        PathBuf::from(text.replace('\\', "/"))
    }
}

/// Whether `name` matches `pattern`, where `*` matches any run of characters
/// and `?` any one character, without regard to case.
pub(crate) fn wildcard_match(pattern: &str, name: &str) -> bool {
    let pattern: Vec<char> = pattern.to_lowercase().chars().collect();
    let name: Vec<char> = name.to_lowercase().chars().collect();
    let mut p = 0;
    let mut n = 0;
    let mut star: Option<(usize, usize)> = None;
    while n < name.len() {
        let wanted = pattern.get(p).copied();
        if wanted == Some('*') {
            star = Some((p, n));
            p += 1;
        } else if wanted == Some('?') || wanted == name.get(n).copied() {
            p += 1;
            n += 1;
        } else if let Some((star_p, star_n)) = star {
            p = star_p + 1;
            n = star_n + 1;
            star = Some((star_p, star_n + 1));
        } else {
            return false;
        }
    }
    while pattern.get(p).copied() == Some('*') {
        p += 1;
    }
    p == pattern.len()
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
