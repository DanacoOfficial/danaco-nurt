// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-help::consistency::tests
// Responsibility:   Tests of the module consistency.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

/// Covers the case: stages are split at top level pipes only.
#[test]
fn stages_are_split_at_top_level_pipes_only() {
    let stages =
        split_stages(r#"find "/a|>b" glob: "*.go" |> verify (run ["x"] |> count) |> count"#);
    assert_eq!(stages.len(), 3);
    assert_eq!(stages[2], "count");
}

/// Covers the case: words keep strings lists and regular expressions whole.
#[test]
fn words_keep_strings_lists_and_regular_expressions_whole() {
    let words = split_words(r#"search /a b\/c/i "/x y" glob: ["a", "b"]"#);
    assert_eq!(
        words,
        [
            "search",
            r"/a b\/c/i",
            r#""/x y""#,
            "glob:",
            r#"["a", "b"]"#
        ]
    );
}

/// Covers the case: a raw text ending in a backslash closes at its quote.
#[test]
fn a_raw_text_ending_in_a_backslash_closes_at_its_quote() {
    let words = split_words(r#"remove r"C:\dir\" glob: "x y""#);
    assert_eq!(words, ["remove", r#"r"C:\dir\""#, "glob:", r#""x y""#]);
}

/// Covers the case: a hashed raw text keeps quotes and spaces.
#[test]
fn a_hashed_raw_text_keeps_quotes_and_spaces() {
    let words = split_words(r##"write r#"say "hi" \"# "/a b""##);
    assert_eq!(words, ["write", r##"r#"say "hi" \"#"##, r#""/a b""#]);
    let stages = split_stages(r##"read r#"a "|>" b"# |> count"##);
    assert_eq!(stages.len(), 2);
}

/// Covers the case: a letter r inside a word does not start a raw text.
#[test]
fn a_letter_r_inside_a_word_does_not_start_a_raw_text() {
    let words = split_words(r#"bar "x y""#);
    assert_eq!(words, ["bar", r#""x y""#]);
}

/// Covers the case: division is not a regular expression.
#[test]
fn division_is_not_a_regular_expression() {
    let words = split_words("filter size / 2 > 1");
    assert_eq!(words.len(), 6);
}

/// Covers the case: parameter names are lowercase identifiers.
#[test]
fn parameter_names_are_lowercase_identifiers() {
    assert!(is_parameter_name("exit_code"));
    assert!(!is_parameter_name("Exit"));
    assert!(!is_parameter_name("1x"));
    assert!(!is_parameter_name(""));
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
