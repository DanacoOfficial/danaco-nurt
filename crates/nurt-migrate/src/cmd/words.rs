// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-migrate::cmd::words
// Responsibility:   Words, switches and paths of the arguments of a batch command, and the quoting of program text.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Words, switches and paths of the arguments of a batch command, and the
//! quoting of program text.
//!
//! `cmd.exe` separates the words of the arguments of an internal command at a
//! blank, a tab, `,`, `;` and `=` outside double quotes; a word that starts
//! with `/` is a switch, and a switch can be written together with the next
//! one (`/s/q`). A path is written with `\`; the program text uses `/`.

use nurt_contracts::error::{Error, ErrorCode};

/// Characters that separate the words of the arguments of a command.
const SEPARATORS: &[char] = &[' ', '\t', ',', ';', '='];

/// A word of the arguments of a command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Word {
    /// Text of the word without its double quotes.
    pub(super) text: String,
    /// Whether the word contained a double-quoted part.
    pub(super) quoted: bool,
}

/// Switches and operands of the arguments of an internal command.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(super) struct Arguments {
    /// Switches in lower case without the leading `/`, in the order written.
    pub(super) switches: Vec<String>,
    /// Words that are not switches, in the order written.
    pub(super) operands: Vec<Word>,
}

impl Arguments {
    /// Whether the switch `name` (lower case, without `/`) was written.
    pub(super) fn has(&self, name: &str) -> bool {
        self.switches.iter().any(|switch| switch == name)
    }
}

/// Splits the text of the arguments of a command into words at the separators
/// outside double quotes; the quotes are removed from the words.
fn split_words(text: &str) -> Vec<Word> {
    let mut words = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    let mut in_quotes = false;
    let mut started = false;
    for character in text.chars() {
        if character == '"' {
            in_quotes = !in_quotes;
            quoted = true;
            started = true;
        } else if !in_quotes && SEPARATORS.contains(&character) {
            if started {
                words.push(Word {
                    text: std::mem::take(&mut current),
                    quoted,
                });
            }
            quoted = false;
            started = false;
        } else {
            current.push(character);
            started = true;
        }
    }
    if started {
        words.push(Word {
            text: current,
            quoted,
        });
    }
    words
}

/// The word of a file name of a redirection, as the parser keeps it: the
/// double quotes around the name are removed.
pub(super) fn redirection_word(text: &str) -> Word {
    let trimmed = text.trim();
    Word {
        text: trimmed.replace('"', ""),
        quoted: trimmed.contains('"'),
    }
}

/// Reads the arguments of an internal command: the words that start with `/`
/// and are not quoted are switches, every other word is an operand.
pub(super) fn arguments(text: &str) -> Arguments {
    let mut result = Arguments::default();
    for word in split_words(text) {
        match word.text.strip_prefix('/') {
            Some(rest) if !word.quoted && !rest.is_empty() => result.switches.extend(
                rest.split('/')
                    .filter(|piece| !piece.is_empty())
                    .map(str::to_ascii_lowercase),
            ),
            _ => result.operands.push(word),
        }
    }
    result
}

/// `E_UNCORRECTABLE` for a command without a rule, with the problem as a
/// sentence.
pub(super) fn no_rule(problem: &str) -> Error {
    Error::new(ErrorCode::Uncorrectable, "no translation rule").with_problem(problem.to_owned())
}

/// Checks that every switch of the command is one of `known`.
///
/// # Errors
///
/// Returns `E_UNCORRECTABLE` naming the first switch that has no rule.
pub(super) fn check_switches(
    name: &str,
    arguments: &Arguments,
    known: &[&str],
) -> Result<(), Error> {
    match arguments
        .switches
        .iter()
        .find(|switch| !known.contains(&switch.as_str()))
    {
        Some(switch) => Err(no_rule(&format!(
            "`{name}` with the switch `/{switch}` has no rule"
        ))),
        None => Ok(()),
    }
}

/// Converts every operand of the command to a quoted path of the program text
/// and joins them with blanks.
///
/// # Errors
///
/// Returns `E_UNCORRECTABLE` when the command has no operand or an operand
/// holds a variable, and `E_PATH_RELATIVE` for a path that depends on the
/// current directory.
pub(super) fn quoted_paths(name: &str, arguments: &Arguments) -> Result<String, Error> {
    if arguments.operands.is_empty() {
        return Err(no_rule(&format!("`{name}` has no path")));
    }
    let paths = arguments
        .operands
        .iter()
        .map(|word| path(word).map(|text| quote(&text)))
        .collect::<Result<Vec<_>, Error>>()?;
    Ok(paths.join(" "))
}

/// Converts an operand that names a file or a directory to a path of the
/// program text: `\` becomes `/`.
///
/// # Errors
///
/// Returns `E_UNCORRECTABLE` for a word with a variable (`%x%`, `!x!`) and
/// `E_PATH_RELATIVE` for a path that depends on the current directory.
pub(super) fn path(word: &Word) -> Result<String, Error> {
    reject_variables(&word.text)?;
    let text = word.text.replace('\\', "/");
    if is_absolute(&text) {
        Ok(text)
    } else {
        Err(Error::new(
            ErrorCode::PathRelative,
            "the path depends on the current directory",
        )
        .with_problem(format!(
            "`{}` is relative; give the invocation parameter base or an absolute path",
            word.text
        )))
    }
}

/// Rejects text that holds a variable or a parameter of the batch file.
///
/// # Errors
///
/// Returns `E_UNCORRECTABLE` when the text contains `%` or `!`.
pub(super) fn reject_variables(text: &str) -> Result<(), Error> {
    if text.contains(['%', '!']) {
        return Err(no_rule(
            "the text holds a variable or a parameter of the batch file, which a statement cannot read",
        ));
    }
    Ok(())
}

/// Whether the path in the form of the program text is absolute: it starts
/// with `/` or with a drive letter, a colon and `/`.
fn is_absolute(path: &str) -> bool {
    let bytes = path.as_bytes();
    path.starts_with('/')
        || matches!(bytes, [letter, b':', b'/', ..] if letter.is_ascii_alphabetic())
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
