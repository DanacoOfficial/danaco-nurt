// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps::command
// Responsibility:   The script text that runs for -File, -Command and -EncodedCommand.
// Dependencies:     base64
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The script text that runs for `-File` and `-EncodedCommand`.
//!
//! `pwsh -File script.ps1 -Name x y` binds the arguments to the parameters
//! of the script. The facade builds the call `& 'script.ps1' -Name 'x' 'y'`
//! and runs it, so that the binder of the interpreter does the binding with
//! the rules of a call from the command line.

use std::path::{Path, PathBuf};

use base64::Engine as _;

/// The text as a PowerShell single-quoted string: every quote character
/// (the apostrophe and the typographic single quotes, which PowerShell
/// treats alike) is doubled.
pub(crate) fn quote_literal(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('\'');
    for character in text.chars() {
        out.push(character);
        if matches!(
            character,
            '\'' | '\u{2018}' | '\u{2019}' | '\u{201a}' | '\u{201b}'
        ) {
            out.push(character);
        }
    }
    out.push('\'');
    out
}

/// Whether `name` can be written as a parameter name without quotes.
fn is_parameter_name(name: &str) -> bool {
    let mut characters = name.chars();
    match characters.next() {
        Some(first) if first.is_alphabetic() || first == '?' => {}
        _ => return false,
    }
    characters.all(|character| character.is_alphanumeric() || character == '_')
}

/// One argument of the script as it is written in the call: a parameter
/// (`-Name` or `-Name:value`) stays a parameter, everything else becomes a
/// quoted string.
fn argument_text(argument: &str) -> String {
    if let Some(rest) = argument.strip_prefix('-') {
        match rest.split_once(':') {
            Some((name, value)) if is_parameter_name(name) => {
                if value.is_empty() {
                    return format!("-{name}:");
                }
                return format!("-{name}:{}", quote_literal(value));
            }
            None if is_parameter_name(rest) => return argument.to_owned(),
            _ => {}
        }
    }
    quote_literal(argument)
}

/// The call of the script at `path` with `args`.
pub(crate) fn file_command(path: &Path, args: &[String]) -> String {
    let mut text = format!("& {}", quote_literal(&path.to_string_lossy()));
    for argument in args {
        text.push(' ');
        text.push_str(&argument_text(argument));
    }
    text
}

/// The absolute path of the script that `-File` names, or the message for
/// the standard error when the file does not exist.
pub(crate) fn script_path(path: &str) -> Result<PathBuf, String> {
    let given = Path::new(path);
    if !given.is_file() {
        return Err(format!(
            "The argument '{path}' is not recognized as the name of a script file. Check the spelling of the name, or if a path was included, verify that the path is correct and try again."
        ));
    }
    Ok(std::path::absolute(given).unwrap_or_else(|_| given.to_path_buf()))
}

/// The script of `-EncodedCommand`: Base64 text of UTF-16LE characters.
///
/// # Errors
///
/// The message for the standard error.
pub(crate) fn decode_encoded(text: &str) -> Result<String, String> {
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(text.trim())
        .map_err(|error| {
            format!("The argument of -EncodedCommand is not valid Base64 text: {error}")
        })?;
    if bytes.len() % 2 != 0 {
        return Err(
            "The argument of -EncodedCommand is not a text of UTF-16LE characters.".to_owned(),
        );
    }
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .collect();
    String::from_utf16(&units).map_err(|error| {
        format!("The argument of -EncodedCommand is not a text of UTF-16LE characters: {error}")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Encodes the text as UTF-16 little endian bytes in base64.
    fn encode(text: &str) -> String {
        let mut bytes = Vec::new();
        for unit in text.encode_utf16() {
            bytes.extend_from_slice(&unit.to_le_bytes());
        }
        base64::engine::general_purpose::STANDARD.encode(bytes)
    }

    /// Covers the case: quote literal doubles apostrophes and typographic quotes.
    #[test]
    fn quote_literal_doubles_apostrophes_and_typographic_quotes() {
        assert_eq!(quote_literal("it's"), "'it''s'");
        assert_eq!(quote_literal("a\u{2019}b"), "'a\u{2019}\u{2019}b'");
        assert_eq!(quote_literal(""), "''");
    }

    /// Covers the case: parameters stay parameters and values are quoted.
    #[test]
    fn parameters_stay_parameters_and_values_are_quoted() {
        let text = file_command(
            Path::new("/work/run.ps1"),
            &[
                "-Name".to_owned(),
                "a b".to_owned(),
                "-Switch".to_owned(),
                "-Level:3".to_owned(),
                "-5".to_owned(),
                "-x y".to_owned(),
            ],
        );
        assert_eq!(
            text,
            "& '/work/run.ps1' -Name 'a b' -Switch -Level:'3' '-5' '-x y'"
        );
    }

    /// Covers the case: a path with an apostrophe is quoted.
    #[test]
    fn a_path_with_an_apostrophe_is_quoted() {
        let text = file_command(Path::new("/it's/run.ps1"), &[]);
        assert_eq!(text, "& '/it''s/run.ps1'");
    }

    /// Covers the case: a missing script is reported.
    #[test]
    fn a_missing_script_is_reported() {
        let error = script_path("/definitely/not/here.ps1").unwrap_err();
        assert!(error.contains("is not recognized as the name of a script file"));
    }

    /// Covers the case: encoded command round trips.
    #[test]
    fn encoded_command_round_trips() {
        let text = "Write-Output 'za\u{17c}\u{f3}\u{142}\u{107}'";
        assert_eq!(decode_encoded(&encode(text)).unwrap(), text);
    }

    /// Covers the case: invalid base64 and odd lengths are errors.
    #[test]
    fn invalid_base64_and_odd_lengths_are_errors() {
        assert!(decode_encoded("***").is_err());
        let odd = base64::engine::general_purpose::STANDARD.encode([1u8, 2, 3]);
        assert!(decode_encoded(&odd).is_err());
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
