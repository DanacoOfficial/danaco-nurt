// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cmd::launch::words
// Responsibility:   Words of a command line: the program name without quotes and the arguments split into a list.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Words of a command line.
//!
//! A program receives its arguments as one text on Windows, which the
//! interpreter passes as written. Other systems start a program with a list of
//! arguments, so the text is split by the quoting rule that Windows programs
//! apply to their command line: blanks separate arguments, double quotes group
//! text that holds blanks and are removed, and `""` is an empty argument. A
//! backslash is an ordinary character, as in paths.

/// The name of a program as `cmd.exe` takes it from the first word: the double
/// quotes are removed.
pub(crate) fn program_name(name: &str) -> String {
    name.chars().filter(|c| *c != '"').collect()
}

/// The arguments text without the blanks that follow the name.
pub(crate) fn trim_arguments(arguments: &str) -> &str {
    arguments.trim_start_matches([' ', '\t'])
}

/// Splits `text` into arguments by the rule of the module description.
#[cfg_attr(
    windows,
    allow(dead_code, reason = "Windows passes the arguments as written")
)]
/// Splits the text into words.
pub(crate) fn split_words(text: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut current = String::new();
    let mut started = false;
    let mut quoted = false;
    for character in text.chars() {
        match character {
            '"' => {
                quoted = !quoted;
                started = true;
            }
            ' ' | '\t' if !quoted => {
                if started {
                    words.push(std::mem::take(&mut current));
                    started = false;
                }
            }
            other => {
                current.push(other);
                started = true;
            }
        }
    }
    if started {
        words.push(current);
    }
    words
}

/// The first word of `text` as written, with its quotes, and the text after
/// it. The word ends at a blank outside double quotes.
pub(crate) fn first_word(text: &str) -> (&str, &str) {
    let text = text.trim_start_matches([' ', '\t']);
    let mut quoted = false;
    for (index, character) in text.char_indices() {
        match character {
            '"' => quoted = !quoted,
            ' ' | '\t' if !quoted => return text.split_at(index),
            _ => {}
        }
    }
    (text, "")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Covers the case: quotes are removed from the program name.
    #[test]
    fn quotes_are_removed_from_the_program_name() {
        assert_eq!(
            program_name("\"C:\\Program Files\\x.exe\""),
            "C:\\Program Files\\x.exe"
        );
        assert_eq!(program_name("plain"), "plain");
    }

    /// Covers the case: blanks separate words and quotes group them.
    #[test]
    fn blanks_separate_words_and_quotes_group_them() {
        assert_eq!(
            split_words("a  b\t\"c d\" e\"f g\"h"),
            vec!["a", "b", "c d", "ef gh"]
        );
    }

    /// Covers the case: an empty pair of quotes is an empty word.
    #[test]
    fn an_empty_pair_of_quotes_is_an_empty_word() {
        assert_eq!(split_words("a \"\" b"), vec!["a", "", "b"]);
    }

    /// Covers the case: backslashes are ordinary characters.
    #[test]
    fn backslashes_are_ordinary_characters() {
        assert_eq!(
            split_words("C:\\dir\\ \"D:\\x y\\\""),
            vec!["C:\\dir\\", "D:\\x y\\"]
        );
    }

    /// Covers the case: no text has no words.
    #[test]
    fn no_text_has_no_words() {
        assert!(split_words("").is_empty());
        assert!(split_words("  \t ").is_empty());
    }

    /// Covers the case: the first word keeps its quotes.
    #[test]
    fn the_first_word_keeps_its_quotes() {
        assert_eq!(first_word("  \"a b\" c d"), ("\"a b\"", " c d"));
        assert_eq!(first_word("single"), ("single", ""));
        assert_eq!(first_word(""), ("", ""));
    }

    /// Covers the case: leading blanks of the arguments are dropped.
    #[test]
    fn leading_blanks_of_the_arguments_are_dropped() {
        assert_eq!(trim_arguments(" \t-x y"), "-x y");
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
