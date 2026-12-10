// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-correct::bash::brace
// Responsibility:   Brace expansion of the words of a command: `{a,b}`, `{1..10}`, `{1..10..2}` and `{a..e}`.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Brace expansion of the words of a command: `{a,b}`, `{1..10}`,
//! `{1..10..2}` and `{a..e}`.
//!
//! The shell expands braces before it runs the command, so the translation
//! expands them too and the program names every word. Only a group inside
//! one unquoted literal part of a word is expanded; groups are expanded from
//! the left, and the groups of the expanded words after them, so that
//! `a{1,2}b{3,4}` gives `a1b3 a1b4 a2b3 a2b4`, as in bash.

use super::lex::{Quoting, Word, WordPart};

/// Largest number of words that one word expands to.
pub(crate) const MAX_WORDS: usize = 1000;

/// A group of braces in a text: the offsets of its braces and the
/// alternatives it expands to.
struct Group {
    start: usize,
    end: usize,
    alternatives: Vec<String>,
}

/// The words that `word` expands to, in the order of the shell; `None` when
/// they are more than [`MAX_WORDS`].
pub(crate) fn expand(word: &Word) -> Option<Vec<Word>> {
    let mut expanded = Vec::new();
    expand_parts(&word.parts, &mut expanded)?;
    Some(
        expanded
            .into_iter()
            .map(|parts| {
                let mut rebuilt = Word {
                    raw: word.raw.clone(),
                    parts,
                };
                if let Some(text) = rebuilt.literal() {
                    rebuilt.raw = text;
                }
                rebuilt
            })
            .collect(),
    )
}

/// The inclusive bounds of a word that is one ascending sequence of
/// integers without a step and without zero padding, `{1..10}`.
pub(crate) fn integer_range(word: &Word) -> Option<(i64, i64)> {
    let [
        WordPart::Literal {
            text,
            quoting: Quoting::None,
        },
    ] = word.parts.as_slice()
    else {
        return None;
    };
    let inner = text.strip_prefix('{')?.strip_suffix('}')?;
    let (from, to) = inner.split_once("..")?;
    let plain = |digits: &str| {
        let unsigned = digits.strip_prefix('-').unwrap_or(digits);
        !unsigned.is_empty()
            && unsigned.bytes().all(|byte| byte.is_ascii_digit())
            && (unsigned == "0" || !unsigned.starts_with('0'))
    };
    if !plain(from) || !plain(to) {
        return None;
    }
    let (from, to) = (from.parse::<i64>().ok()?, to.parse::<i64>().ok()?);
    (from <= to).then_some((from, to))
}

/// Expands the braces of the parts of a word.
fn expand_parts(parts: &[WordPart], out: &mut Vec<Vec<WordPart>>) -> Option<()> {
    let Some((index, group)) = find_group(parts)? else {
        if out.len() >= MAX_WORDS {
            return None;
        }
        out.push(parts.to_vec());
        return Some(());
    };
    let Some(WordPart::Literal { text, .. }) = parts.get(index) else {
        return None;
    };
    let before = &text[..group.start];
    let after = &text[group.end + 1..];
    for alternative in &group.alternatives {
        let mut next = Vec::with_capacity(parts.len());
        next.extend_from_slice(parts.get(..index).unwrap_or_default());
        next.push(WordPart::Literal {
            text: format!("{before}{alternative}{after}"),
            quoting: Quoting::None,
        });
        next.extend_from_slice(parts.get(index + 1..).unwrap_or_default());
        expand_parts(&next, out)?;
    }
    Some(())
}

/// The first group of an unquoted literal part, with the index of the part;
/// `None` when a sequence gives more than [`MAX_WORDS`] words.
fn find_group(parts: &[WordPart]) -> Option<Option<(usize, Group)>> {
    for (index, part) in parts.iter().enumerate() {
        if let WordPart::Literal {
            text,
            quoting: Quoting::None,
        } = part
            && let Some(group) = group_in(text)?
        {
            return Some(Some((index, group)));
        }
    }
    Some(None)
}

/// The first group of a text; `None` when a sequence gives more than
/// [`MAX_WORDS`] words.
fn group_in(text: &str) -> Option<Option<Group>> {
    let mut from = 0;
    while let Some(offset) = text[from..].find('{') {
        let start = from + offset;
        if let Some(group) = group_at(text, start)? {
            return Some(Some(group));
        }
        from = start + 1;
    }
    Some(None)
}

/// The group that opens at `start`: its alternatives are the pieces between
/// the commas of the first level, or the items of a sequence; `None` when
/// the sequence gives more than [`MAX_WORDS`] words.
fn group_at(text: &str, start: usize) -> Option<Option<Group>> {
    let mut depth = 0_usize;
    let mut commas = Vec::new();
    for (offset, character) in text[start..].char_indices() {
        let at = start + offset;
        match character {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    let inner = &text[start + 1..at];
                    let alternatives = if commas.is_empty() {
                        match sequence(inner) {
                            Some(items) => items,
                            None if oversized(inner) => return None,
                            None => return Some(None),
                        }
                    } else {
                        split_at_commas(inner, start + 1, &commas)
                    };
                    return Some(Some(Group {
                        start,
                        end: at,
                        alternatives,
                    }));
                }
            }
            ',' if depth == 1 => commas.push(at),
            _ => {}
        }
    }
    Some(None)
}

/// Whether `x..y` or `x..y..step` is a sequence of integers with more than
/// [`MAX_WORDS`] items.
fn oversized(inner: &str) -> bool {
    let pieces: Vec<&str> = inner.split("..").collect();
    let (from, to, step) = match pieces.as_slice() {
        [from, to] => (*from, *to, "1"),
        [from, to, step] => (*from, *to, *step),
        _ => return false,
    };
    let (Ok(first), Ok(last), Ok(step)) =
        (from.parse::<i64>(), to.parse::<i64>(), step.parse::<i64>())
    else {
        return false;
    };
    let step = u128::from(step.unsigned_abs().max(1));
    (i128::from(first) - i128::from(last)).unsigned_abs() / step + 1
        > u128::try_from(MAX_WORDS).unwrap_or(u128::MAX)
}

/// Splits the inner text at the commas.
fn split_at_commas(inner: &str, base: usize, commas: &[usize]) -> Vec<String> {
    let mut pieces = Vec::with_capacity(commas.len() + 1);
    let mut from = 0;
    for comma in commas {
        let at = comma - base;
        pieces.push(inner[from..at].to_owned());
        from = at + 1;
    }
    pieces.push(inner[from..].to_owned());
    pieces
}

/// The items of `x..y` and `x..y..step`: integers, optionally padded with
/// zeros, or letters.
fn sequence(inner: &str) -> Option<Vec<String>> {
    let pieces: Vec<&str> = inner.split("..").collect();
    let (from, to, step) = match pieces.as_slice() {
        [from, to] => (*from, *to, None),
        [from, to, step] => (*from, *to, Some(*step)),
        _ => return None,
    };
    let step = match step {
        None => 1,
        Some(text) => text.parse::<i64>().ok()?.unsigned_abs().max(1),
    };
    if let (Ok(first), Ok(last)) = (from.parse::<i64>(), to.parse::<i64>()) {
        return integers(from, to, first, last, step);
    }
    let (first, last) = (single_letter(from)?, single_letter(to)?);
    letters(first, last, step)
}

/// Returns the integers of a sequence.
fn integers(from: &str, to: &str, first: i64, last: i64, step: u64) -> Option<Vec<String>> {
    let padded = |text: &str| {
        let digits = text.strip_prefix('-').unwrap_or(text);
        digits.len() > 1 && digits.starts_with('0')
    };
    let width = if padded(from) || padded(to) {
        from.len().max(to.len())
    } else {
        0
    };
    let count = (i128::from(first) - i128::from(last)).unsigned_abs() / u128::from(step) + 1;
    if usize::try_from(count)
        .ok()
        .is_none_or(|count| count > MAX_WORDS)
    {
        return None;
    }
    let step = i128::from(step);
    let direction = if last >= first { step } else { -step };
    let mut items = Vec::new();
    let mut value = i128::from(first);
    while (direction > 0 && value <= i128::from(last))
        || (direction < 0 && value >= i128::from(last))
    {
        items.push(format!("{value:0width$}"));
        value += direction;
    }
    Some(items)
}

/// Returns the letter of the text, if it is a single letter.
fn single_letter(text: &str) -> Option<u8> {
    match text.as_bytes() {
        [letter] if letter.is_ascii_alphabetic() => Some(*letter),
        _ => None,
    }
}

/// Returns the letters of a sequence.
fn letters(first: u8, last: u8, step: u64) -> Option<Vec<String>> {
    let step = usize::try_from(step).ok()?;
    let items: Vec<u8> = if first <= last {
        (first..=last).step_by(step).collect()
    } else {
        (last..=first).rev().step_by(step).collect()
    };
    Some(
        items
            .into_iter()
            .map(|letter| char::from(letter).to_string())
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::{expand, integer_range};
    use crate::bash::{PosixTokenKind, lex};

    /// Lexes the text as a word for the tests.
    fn word(text: &str) -> super::Word {
        match lex(text)
            .unwrap()
            .into_iter()
            .next()
            .map(|token| token.kind)
        {
            Some(PosixTokenKind::Word(word)) => word,
            other => panic!("not a word: {other:?}"),
        }
    }

    /// Returns the expansion of the text for the tests.
    fn expanded(text: &str) -> Vec<String> {
        expand(&word(text))
            .unwrap()
            .iter()
            .map(|word| word.raw.clone())
            .collect()
    }

    /// Covers the case: lists expand in the order of the shell.
    #[test]
    fn lists_expand_in_the_order_of_the_shell() {
        assert_eq!(expanded("a{b,c}d"), ["abd", "acd"]);
        assert_eq!(expanded("a{,.bak}"), ["a", "a.bak"]);
        assert_eq!(expanded("{a,b}{1,2}"), ["a1", "a2", "b1", "b2"]);
        assert_eq!(expanded("{a,{b,c}}"), ["a", "b", "c"]);
    }

    /// Covers the case: sequences count up and down.
    #[test]
    fn sequences_count_up_and_down() {
        assert_eq!(expanded("f{1..3}"), ["f1", "f2", "f3"]);
        assert_eq!(expanded("{3..1}"), ["3", "2", "1"]);
        assert_eq!(expanded("{1..10..4}"), ["1", "5", "9"]);
        assert_eq!(expanded("{a..c}"), ["a", "b", "c"]);
        assert_eq!(expanded("{c..a}"), ["c", "b", "a"]);
        assert_eq!(expanded("{08..10}"), ["08", "09", "10"]);
        assert_eq!(expanded("{-1..1}"), ["-1", "0", "1"]);
    }

    /// Covers the case: a group without a comma or a sequence is literal.
    #[test]
    fn a_group_without_a_comma_or_a_sequence_is_literal() {
        assert_eq!(expanded("{a}"), ["{a}"]);
        assert_eq!(expanded("{}"), ["{}"]);
        assert_eq!(expanded("{a..bb}"), ["{a..bb}"]);
    }

    /// Covers the case: a quoted group is literal.
    #[test]
    fn a_quoted_group_is_literal() {
        assert_eq!(expanded("'{a,b}'"), ["{a,b}"]);
    }

    /// Covers the case: too many words give none.
    #[test]
    fn too_many_words_give_none() {
        assert!(expand(&word("{1..2000}")).is_none());
        assert!(expand(&word("{1..40}{1..40}")).is_none());
    }

    /// Covers the case: only a plain ascending sequence is a range.
    #[test]
    fn only_a_plain_ascending_sequence_is_a_range() {
        assert_eq!(integer_range(&word("{1..10}")), Some((1, 10)));
        assert_eq!(integer_range(&word("{-2..2}")), Some((-2, 2)));
        assert_eq!(integer_range(&word("{3..1}")), None);
        assert_eq!(integer_range(&word("{01..10}")), None);
        assert_eq!(integer_range(&word("{1..10..2}")), None);
        assert_eq!(integer_range(&word("a{1..10}")), None);
        assert_eq!(integer_range(&word("{a,b}")), None);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
