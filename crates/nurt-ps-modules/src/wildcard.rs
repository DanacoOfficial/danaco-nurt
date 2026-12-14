// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps-modules::wildcard
// Responsibility:   PowerShell wildcard matching for module and command names.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! PowerShell wildcard matching for module and command names.
//!
//! The pattern language is that of `-like`: `*` matches any run of
//! characters, `?` one character, `[a-z]` and `[abc]` one character of a set.
//! Names are compared without regard to case.

/// Whether `pattern` contains a wildcard character.
#[must_use]
pub fn has_wildcards(pattern: &str) -> bool {
    pattern.contains(['*', '?', '['])
}

/// Whether `text` matches `pattern`, without regard to case.
#[must_use]
pub fn wildcard_match(pattern: &str, text: &str) -> bool {
    let pattern: Vec<char> = pattern.chars().map(fold).collect();
    let text: Vec<char> = text.chars().map(fold).collect();
    match_chars(&pattern, &text)
}

/// Folds the character to lower case for the comparison.
fn fold(character: char) -> char {
    let mut lower = character.to_lowercase();
    match (lower.next(), lower.next()) {
        (Some(single), None) => single,
        _ => character,
    }
}

/// What the pattern does with the next character of the text.
enum Step {
    /// The pattern has `*` at this position.
    Star,
    /// The character matched; the pattern continues at the given position.
    Advance(usize),
    /// The character does not match.
    Fail,
}

/// Matches one character of the text against the pattern at the position and returns the next step.
fn step(pattern: &[char], position: usize, character: char) -> Step {
    let Some(&current) = pattern.get(position) else {
        return Step::Fail;
    };
    match current {
        '*' => Step::Star,
        '?' => Step::Advance(position + 1),
        '[' => match bracket(pattern, position, character) {
            Some((true, next)) => Step::Advance(next),
            Some((false, _)) => Step::Fail,
            None if character == '[' => Step::Advance(position + 1),
            None => Step::Fail,
        },
        literal if literal == character => Step::Advance(position + 1),
        _ => Step::Fail,
    }
}

/// Matches the text against the wildcard pattern.
fn match_chars(pattern: &[char], text: &[char]) -> bool {
    let mut pattern_at = 0usize;
    let mut text_at = 0usize;
    let mut star: Option<(usize, usize)> = None;
    while let Some(&current) = text.get(text_at) {
        match step(pattern, pattern_at, current) {
            Step::Star => {
                star = Some((pattern_at, text_at));
                pattern_at += 1;
            }
            Step::Advance(next) => {
                pattern_at = next;
                text_at += 1;
            }
            Step::Fail => match star {
                Some((star_pattern, star_text)) => {
                    pattern_at = star_pattern + 1;
                    text_at = star_text + 1;
                    star = Some((star_pattern, star_text + 1));
                }
                None => return false,
            },
        }
    }
    while pattern.get(pattern_at) == Some(&'*') {
        pattern_at += 1;
    }
    pattern_at == pattern.len()
}

/// Evaluates the set that starts at `start` (`[`) against `character`.
/// Returns whether the character is in the set and the position after the
/// closing bracket; `None` when the set is not closed.
fn bracket(pattern: &[char], start: usize, character: char) -> Option<(bool, usize)> {
    let close = (start + 2..pattern.len()).find(|index| pattern.get(*index) == Some(&']'))?;
    let mut index = start + 1;
    let mut matched = false;
    while index < close {
        let low = pattern.get(index).copied().unwrap_or_default();
        if index + 2 < close && pattern.get(index + 1) == Some(&'-') {
            let high = pattern.get(index + 2).copied().unwrap_or_default();
            if low <= character && character <= high {
                matched = true;
            }
            index += 3;
        } else {
            if low == character {
                matched = true;
            }
            index += 1;
        }
    }
    Some((matched, close + 1))
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
