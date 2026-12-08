// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-cmd/src/native/findstr_pattern_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (findstr_pattern_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

fn re(source: &str) -> Pattern {
    Pattern::regex(source, false)
}

#[test]
fn plain_text_matches_as_substring() {
    assert!(re("abc").is_match("xxabcxx"));
    assert!(!re("abc").is_match("ab c"));
}

#[test]
fn dot_matches_any_single_character() {
    assert!(re("a.c").is_match("abc"));
    assert!(re("a.c").is_match("a\u{105}c"));
    assert!(!re("a.c").is_match("ac"));
}

#[test]
fn star_repeats_the_previous_element() {
    assert!(re("ab*c").is_match("ac"));
    assert!(re("ab*c").is_match("abbbc"));
    assert!(!re("ab*c").is_match("adc"));
}

#[test]
fn dot_star_matches_any_run() {
    assert_eq!(re("a.*z").find("xxabcdzyy"), Some((2, 7)));
}

#[test]
fn star_backtracks() {
    assert!(re("a.*b.*c").is_match("a1b2c"));
    assert_eq!(re("x*xy").find("xxxy"), Some((0, 4)));
}

#[test]
fn leading_star_is_literal() {
    assert!(re("*a").is_match("x*a"));
    assert!(!re("*a").is_match("xa"));
}

#[test]
fn caret_anchors_to_line_start() {
    assert!(re("^ab").is_match("abc"));
    assert!(!re("^ab").is_match("cab"));
}

#[test]
fn dollar_anchors_to_line_end() {
    assert!(re("bc$").is_match("abc"));
    assert!(!re("bc$").is_match("bcd"));
}

#[test]
fn both_anchors_require_the_whole_line() {
    assert!(re("^abc$").is_match("abc"));
    assert!(!re("^abc$").is_match("abcd"));
    assert!(re("^$").is_match(""));
    assert!(!re("^$").is_match("x"));
}

#[test]
fn caret_and_dollar_inside_are_literal() {
    assert!(re("a^b").is_match("a^b"));
    assert!(re("a$b").is_match("a$b"));
}

#[test]
fn class_matches_listed_characters() {
    assert!(re("gr[ae]y").is_match("grey"));
    assert!(re("gr[ae]y").is_match("gray"));
    assert!(!re("gr[ae]y").is_match("griy"));
}

#[test]
fn negated_class_excludes_listed_characters() {
    assert!(re("a[^0-9]b").is_match("axb"));
    assert!(!re("a[^0-9]b").is_match("a5b"));
}

#[test]
fn range_matches_inclusive_bounds() {
    assert!(re("[a-c]").is_match("c"));
    assert!(!re("[a-c]").is_match("d"));
    assert!(re("[0-9]*x").is_match("x"));
}

#[test]
fn class_with_star_repeats() {
    assert_eq!(re("[0-9]*$").find("ab123"), Some((2, 5)));
}

#[test]
fn unclosed_class_is_a_literal_bracket() {
    assert!(re("a[b").is_match("a[b"));
    assert!(!re("a[b").is_match("ab"));
}

#[test]
fn word_start_and_end_find_whole_words() {
    assert!(re("\\<cat\\>").is_match("a cat sat"));
    assert!(!re("\\<cat\\>").is_match("concatenate"));
    assert!(re("\\<cat").is_match("cats"));
    assert!(!re("cat\\>").is_match("cats"));
}

#[test]
fn word_boundary_at_line_edges() {
    assert!(re("\\<a\\>").is_match("a"));
    assert!(re("\\<a\\>").is_match("x a"));
}

#[test]
fn escape_makes_special_characters_literal() {
    assert!(re("a\\.b").is_match("a.b"));
    assert!(!re("a\\.b").is_match("axb"));
    assert!(re("a\\*").is_match("a*"));
    assert!(re("\\[x\\]").is_match("[x]"));
}

#[test]
fn trailing_backslash_is_literal() {
    assert!(re("a\\").is_match("a\\"));
}

#[test]
fn ignore_case_folds_characters_and_classes() {
    let pattern = Pattern::regex("h[a-f]llo", true);
    assert!(pattern.is_match("HELLO"));
    assert!(pattern.is_match("hello"));
    assert!(!re("h[a-f]llo").is_match("HELLO"));
    assert!(Pattern::regex("[A-C]", true).is_match("b"));
}

#[test]
fn literal_pattern_has_no_special_characters() {
    let pattern = Pattern::literal("a.*b", false);
    assert!(pattern.is_match("xa.*by"));
    assert!(!pattern.is_match("axxb"));
    assert!(Pattern::literal("^x$", false).is_match("a^x$b"));
}

#[test]
fn literal_ignores_case_on_request() {
    assert!(Pattern::literal("Abc", true).is_match("xABCx"));
    assert!(!Pattern::literal("Abc", false).is_match("xABCx"));
}

#[test]
fn anchored_literal_requires_start_or_end() {
    let start = Pattern::literal("ab", false).anchored(true, false);
    assert!(start.is_match("abc"));
    assert!(!start.is_match("cab"));
    let end = Pattern::literal("ab", false).anchored(false, true);
    assert!(end.is_match("cab"));
    assert!(!end.is_match("abc"));
    let whole = Pattern::literal("ab", false).anchored(true, true);
    assert!(whole.is_match("ab"));
    assert!(!whole.is_match("abc"));
}

#[test]
fn find_returns_byte_offsets_of_multibyte_text() {
    assert_eq!(re("b").find("\u{105}\u{107}b"), Some((4, 5)));
}

#[test]
fn empty_pattern_matches_every_line() {
    assert_eq!(re("").find("abc"), Some((0, 0)));
    assert!(Pattern::literal("", false).is_match(""));
}

#[test]
fn find_returns_leftmost_match() {
    assert_eq!(re("ab").find("xabab"), Some((1, 3)));
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
