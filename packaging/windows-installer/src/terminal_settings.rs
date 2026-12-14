// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           packaging/windows-installer/src/terminal_settings.rs
// Responsibility:   Edits the defaultProfile key in the text of settings.json of Windows Terminal, a JSON text with comments.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Edits of the settings of Windows Terminal.
//!
//! The functions take the text of `settings.json` and return the new text, so that they are
//! tested without Windows.

use crate::textedit::line_ending;

/// Key of the default profile in the top-level object of the settings.
const DEFAULT_KEY: &str = "defaultProfile";

/// Indentation of the line that is inserted with the key.
const INDENT: &str = "    ";

/// A member of the top-level object of a JSON text with comments.
struct Member {
    /// Offset of the opening quote of the key.
    key_start: usize,
    /// Text of the key between its quotes.
    key: String,
    /// Offset of the first byte of the value.
    value_start: usize,
    /// Offset after the last byte of the value.
    value_end: usize,
    /// Offset after the comma that follows the value, or `value_end` when there is none.
    after: usize,
}

/// The top-level object of a JSON text with comments.
struct TopObject {
    /// Offset of the opening brace.
    open: usize,
    /// The members in the order of the text.
    members: Vec<Member>,
}

/// Offset after the whitespace and the comments that start at `from`.
fn skip_trivia(bytes: &[u8], from: usize) -> usize {
    let mut at = from;
    loop {
        match bytes.get(at) {
            Some(b' ' | b'\t' | b'\r' | b'\n') => at += 1,
            Some(b'/') if bytes.get(at + 1) == Some(&b'/') => {
                while bytes.get(at).is_some_and(|byte| *byte != b'\n') {
                    at += 1;
                }
            }
            Some(b'/') if bytes.get(at + 1) == Some(&b'*') => {
                at += 2;
                while at < bytes.len() && !(bytes[at] == b'*' && bytes.get(at + 1) == Some(&b'/')) {
                    at += 1;
                }
                at = (at + 2).min(bytes.len());
            }
            _ => return at,
        }
    }
}

/// Offset after the string literal whose opening quote is at `open`.
fn string_end(bytes: &[u8], open: usize) -> Option<usize> {
    let mut at = open + 1;
    while let Some(byte) = bytes.get(at) {
        match byte {
            b'\\' => at += 2,
            b'"' => return Some(at + 1),
            _ => at += 1,
        }
    }
    None
}

/// Offset after the value that starts at `start`.
fn value_end(bytes: &[u8], start: usize) -> Option<usize> {
    match bytes.get(start)? {
        b'"' => string_end(bytes, start),
        b'{' | b'[' => {
            let mut depth = 0_usize;
            let mut at = start;
            while at < bytes.len() {
                match bytes[at] {
                    b'"' => at = string_end(bytes, at)?,
                    b'/' if matches!(bytes.get(at + 1), Some(b'/' | b'*')) => {
                        at = skip_trivia(bytes, at)
                    }
                    b'{' | b'[' => {
                        depth += 1;
                        at += 1;
                    }
                    b'}' | b']' => {
                        depth = depth.checked_sub(1)?;
                        at += 1;
                        if depth == 0 {
                            return Some(at);
                        }
                    }
                    _ => at += 1,
                }
            }
            None
        }
        _ => {
            let mut at = start;
            while bytes.get(at).is_some_and(|byte| {
                !matches!(
                    byte,
                    b',' | b'}' | b']' | b' ' | b'\t' | b'\r' | b'\n' | b'/'
                )
            }) {
                at += 1;
            }
            Some(at)
        }
    }
}

/// Reads the members of the top-level object; `None` when the text is not such an object.
fn top_object(text: &str) -> Option<TopObject> {
    let bytes = text.as_bytes();
    let open = skip_trivia(
        bytes,
        if text.starts_with('\u{feff}') {
            '\u{feff}'.len_utf8()
        } else {
            0
        },
    );
    if bytes.get(open) != Some(&b'{') {
        return None;
    }
    let mut members = Vec::new();
    let mut at = skip_trivia(bytes, open + 1);
    loop {
        match bytes.get(at)? {
            b'}' => return Some(TopObject { open, members }),
            b'"' => {}
            _ => return None,
        }
        let key_end = string_end(bytes, at)?;
        let key = text.get(at + 1..key_end - 1)?.to_string();
        let colon = skip_trivia(bytes, key_end);
        if bytes.get(colon) != Some(&b':') {
            return None;
        }
        let value_start = skip_trivia(bytes, colon + 1);
        let end = value_end(bytes, value_start)?;
        let next = skip_trivia(bytes, end);
        let after = if bytes.get(next) == Some(&b',') {
            next + 1
        } else {
            end
        };
        members.push(Member {
            key_start: at,
            key,
            value_start,
            value_end: end,
            after,
        });
        match bytes.get(next)? {
            b',' => at = skip_trivia(bytes, next + 1),
            b'}' => return Some(TopObject { open, members }),
            _ => return None,
        }
    }
}

/// Sets `defaultProfile` in the text of `settings.json` of Windows Terminal.
///
/// The file is JSON with comments, so the text is edited and not parsed: the value of the
/// key of the top-level object is replaced, or, when the key is absent, a line with the key
/// is inserted after the opening brace. Comments, trailing commas, line endings and the byte
/// order mark stay as they are. Returns `None` when the text is not an object.
pub(crate) fn set_default_profile(settings: &str, guid: &str) -> Option<String> {
    let object = top_object(settings)?;
    if let Some(member) = object
        .members
        .iter()
        .find(|member| member.key == DEFAULT_KEY)
    {
        return Some(format!(
            "{}\"{guid}\"{}",
            &settings[..member.value_start],
            &settings[member.value_end..]
        ));
    }
    let eol = line_ending(settings);
    let line = if object.members.is_empty() {
        format!("{eol}{INDENT}\"{DEFAULT_KEY}\": \"{guid}\"{eol}")
    } else {
        format!("{eol}{INDENT}\"{DEFAULT_KEY}\": \"{guid}\",")
    };
    Some(format!(
        "{}{line}{}",
        &settings[..=object.open],
        &settings[object.open + 1..]
    ))
}

/// Removes the line that `set_default_profile` inserted for `guid`; `None` when there is no such line.
pub(crate) fn remove_default_profile(settings: &str, guid: &str) -> Option<String> {
    let object = top_object(settings)?;
    let member = object
        .members
        .iter()
        .find(|member| member.key == DEFAULT_KEY)?;
    if !matches!(
        &settings[object.open + 1..member.key_start],
        "\n    " | "\r\n    "
    ) {
        return None;
    }
    if settings.get(member.value_start..member.value_end)? != format!("\"{guid}\"") {
        return None;
    }
    Some(format!(
        "{}{}",
        &settings[..=object.open],
        &settings[member.after..]
    ))
}

/// Returns the value of `defaultProfile` in the text of `settings.json`.
pub(crate) fn default_profile(settings: &str) -> Option<String> {
    let object = top_object(settings)?;
    let member = object
        .members
        .iter()
        .find(|member| member.key == DEFAULT_KEY)?;
    let value = settings.get(member.value_start..member.value_end)?;
    value
        .strip_prefix('"')?
        .strip_suffix('"')
        .map(str::to_string)
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
