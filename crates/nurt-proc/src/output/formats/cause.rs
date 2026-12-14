// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-proc::output::formats::cause
// Responsibility:   Key of the cause of an error: its message without the parts that differ between places.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.11, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Key of the cause of an error.
//!
//! The same problem is reported at many places with a message that differs in
//! numbers, paths and addresses only. [`cause_key`] writes the message with
//! each run of ASCII digits as `N`, each path as `<path>` and each hexadecimal
//! address as `<addr>`, so that the messages of one problem have one key.
//! Text between backticks is an identifier; two identifiers are two causes,
//! because they usually need two fixes, so it stays as it is.

/// Replacement of a run of digits.
const NUMBER: &str = "N";

/// Replacement of a path.
const PATH: &str = "<path>";

/// Replacement of a hexadecimal address.
const ADDRESS: &str = "<addr>";

/// Separator of the code and the message in a key; it occurs in no message.
const KEY_SEPARATOR: char = '\u{1f}';

/// Delimiter of an identifier in a message.
const IDENTIFIER_QUOTE: char = '`';

/// Characters that open a word without being part of it.
const LEADING_PUNCTUATION: &[char] = &['\'', '"', '(', '[', '{', '<'];

/// Characters that close a word without being part of it.
const TRAILING_PUNCTUATION: &[char] =
    &['\'', '"', ')', ']', '}', '>', ',', ';', ':', '.', '!', '?'];

/// Key of the cause of an error with the given `code` and `message`.
///
/// Two errors have the same key when their codes are equal and their messages
/// are equal after the digits, the paths and the hexadecimal addresses outside
/// backticks are replaced.
///
/// # Examples
///
/// ```
/// use nurt_proc::cause_key;
///
/// assert_eq!(
///     cause_key(Some("E0599"), "no method `go` in src/a.rs:12:5"),
///     cause_key(Some("E0599"), "no method `go` in src/b.rs:7:1"),
/// );
/// ```
///
/// The key is for comparison only and is not shown to the user.
#[must_use]
pub fn cause_key(code: Option<&str>, message: &str) -> String {
    let mut key = String::with_capacity(message.len() + 8);
    key.push_str(code.unwrap_or_default());
    key.push(KEY_SEPARATOR);
    for (index, segment) in message.split(IDENTIFIER_QUOTE).enumerate() {
        if index > 0 {
            key.push(IDENTIFIER_QUOTE);
        }
        if index % 2 == 1 {
            key.push_str(segment);
        } else {
            push_normalised(&mut key, segment);
        }
    }
    key
}

/// Appends the text with every word normalised and the white space kept.
fn push_normalised(out: &mut String, text: &str) {
    let mut word = String::new();
    for character in text.chars() {
        if character.is_whitespace() {
            push_word(out, &word);
            word.clear();
            out.push(character);
        } else {
            word.push(character);
        }
    }
    push_word(out, &word);
}

/// Appends one word with its address, path or digits replaced.
fn push_word(out: &mut String, word: &str) {
    let core = word.trim_start_matches(LEADING_PUNCTUATION);
    let lead = &word[..word.len() - core.len()];
    let core = core.trim_end_matches(TRAILING_PUNCTUATION);
    let trail = &word[lead.len() + core.len()..];
    out.push_str(lead);
    if is_address(core) {
        out.push_str(ADDRESS);
    } else if is_path(core) {
        out.push_str(PATH);
    } else {
        push_digits_replaced(out, core);
    }
    out.push_str(trail);
}

/// Whether the word is `0x` followed by hexadecimal digits.
fn is_address(word: &str) -> bool {
    let digits = word
        .strip_prefix("0x")
        .or_else(|| word.strip_prefix("0X"))
        .unwrap_or_default();
    !digits.is_empty() && digits.chars().all(|digit| digit.is_ascii_hexdigit())
}

/// Whether the word has a path separator and ends in a name with an
/// extension that has a letter, optionally followed by `:line:column`.
fn is_path(word: &str) -> bool {
    if !word.contains(['/', '\\']) {
        return false;
    }
    let name = word.rsplit(['/', '\\']).next().unwrap_or_default();
    let name = name.split(':').next().unwrap_or_default();
    name.rsplit_once('.').is_some_and(|(stem, extension)| {
        !stem.is_empty()
            && !extension.is_empty()
            && extension.chars().all(|c| c.is_ascii_alphanumeric())
            && extension.chars().any(|c| c.is_ascii_alphabetic())
    })
}

/// Appends the text with each run of ASCII digits replaced by [`NUMBER`].
fn push_digits_replaced(out: &mut String, text: &str) {
    let mut in_number = false;
    for character in text.chars() {
        if character.is_ascii_digit() {
            if !in_number {
                out.push_str(NUMBER);
            }
            in_number = true;
        } else {
            in_number = false;
            out.push(character);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Normalised message of the key of an error without a code.
    fn text(message: &str) -> String {
        cause_key(None, message)
            .split(KEY_SEPARATOR)
            .nth(1)
            .unwrap_or_default()
            .to_owned()
    }

    /// Each run of digits becomes one marker.
    #[test]
    fn numbers_become_one_marker_each() {
        assert_eq!(
            text("expected 12 items, found 7"),
            "expected N items, found N"
        );
        assert_eq!(text("line 4096"), "line N");
    }

    /// A path, with or without a place, becomes a marker; fractions stay numbers.
    #[test]
    fn paths_with_a_place_become_a_marker() {
        assert_eq!(text("cannot find src/a.rs:12:5."), "cannot find <path>.");
        assert_eq!(text("in C:\\proj\\b.cpp (x)"), "in <path> (x)");
        assert_eq!(text("1/2 done, 1.5/2.5"), "N/N done, N.N/N.N");
    }

    /// A hexadecimal address becomes a marker.
    #[test]
    fn addresses_become_a_marker() {
        assert_eq!(text("fault at 0x7ffd1c: bad"), "fault at <addr>: bad");
    }

    /// Text between backticks is kept, so two identifiers are two causes.
    #[test]
    fn identifiers_between_backticks_stay() {
        assert_eq!(
            text("no method `go2` for `Vec<u8>` at 3"),
            "no method `go2` for `Vec<u8>` at N"
        );
        assert_ne!(text("no method `a1`"), text("no method `a2`"));
    }

    /// Errors with different codes have different keys.
    #[test]
    fn the_code_is_part_of_the_key() {
        assert_ne!(cause_key(Some("E1"), "x 1"), cause_key(Some("E2"), "x 1"));
        assert_eq!(cause_key(Some("E1"), "x 1"), cause_key(Some("E1"), "x 22"));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
