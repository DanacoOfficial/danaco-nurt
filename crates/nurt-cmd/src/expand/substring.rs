// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cmd::expand::substring
// Responsibility:   Substrings and substitutions of variable values: %x:~n,m% and %x:a=b%.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Substrings and substitutions of variable values: `%x:~n,m%`, `%x:a=b%`
//! and `%x:*a=b%`.
//!
//! Positions and lengths count characters (Unicode scalar values).

/// Substring of `value` for the text after `:~` in `%x:~n,m%`.
///
/// `spec` is `n` or `n,m`, each a decimal number with an optional sign.
/// A negative `n` counts from the end of the value; a start beyond the end
/// gives an empty text. A negative `m` is the number of characters left off
/// the end. Returns `None` when `spec` is not of this form.
///
/// # Examples
///
/// ```
/// use nurt_cmd::expand::substring;
///
/// assert_eq!(substring("abcdef", "2,3").as_deref(), Some("cde"));
/// assert_eq!(substring("abcdef", "-2").as_deref(), Some("ef"));
/// assert_eq!(substring("abcdef", "1,-1").as_deref(), Some("bcde"));
/// assert_eq!(substring("abcdef", "x"), None);
/// ```
/// The example shows the use of `substring`.
#[must_use]
pub fn substring(value: &str, spec: &str) -> Option<String> {
    let (start_text, length_text) = match spec.split_once(',') {
        Some((start, length)) => (start, Some(length)),
        None => (spec, None),
    };
    let start = parse_number(start_text)?;
    let length = match length_text {
        Some(text) => Some(parse_number(text)?),
        None => None,
    };
    let characters: Vec<char> = value.chars().collect();
    let count = i64::try_from(characters.len()).ok()?;
    let from = clamp_start(start, count);
    let to = match length {
        None => count,
        Some(length) if length >= 0 => from.saturating_add(length).min(count),
        Some(length) => count.saturating_add(length).max(from),
    };
    let range = usize::try_from(from).ok()?..usize::try_from(to).ok()?;
    Some(characters.get(range)?.iter().collect())
}

/// Start of a substring: a negative `start` counts from the end and is
/// limited to the beginning; a start past the end is limited to the end.
fn clamp_start(start: i64, count: i64) -> i64 {
    if start < 0 {
        count.saturating_add(start).max(0)
    } else {
        start.min(count)
    }
}

/// Decimal number with an optional sign and no other characters.
fn parse_number(text: &str) -> Option<i64> {
    let digits = text.strip_prefix(['+', '-']).unwrap_or(text);
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

/// Result of the substitution `%x:a=b%` or `%x:*a=b%` on `value`.
///
/// `spec` is the text after the colon: a search text, `=` and a replacement.
/// The search is made without regard to case. Without a leading `*` every
/// occurrence of the search text is replaced. With a leading `*` the text
/// from the beginning of the value to the first occurrence of the search
/// text is replaced; a value without the search text stays unchanged. An
/// empty search text leaves the value unchanged. Returns `None` when `spec`
/// has no `=`.
///
/// # Examples
///
/// ```
/// use nurt_cmd::expand::substitute;
///
/// assert_eq!(substitute("a-b-c", "-=+").as_deref(), Some("a+b+c"));
/// assert_eq!(substitute("a-b-c", "*-=").as_deref(), Some("b-c"));
/// assert_eq!(substitute("ABC", "b=x").as_deref(), Some("AxC"));
/// assert_eq!(substitute("abc", "b"), None);
/// ```
/// The example shows the use of `substitute`.
#[must_use]
pub fn substitute(value: &str, spec: &str) -> Option<String> {
    let (search, replacement) = spec.split_once('=')?;
    let (wildcard, search) = match search.strip_prefix('*') {
        Some(rest) => (true, rest),
        None => (false, search),
    };
    if search.is_empty() {
        return Some(value.to_owned());
    }
    let characters: Vec<char> = value.chars().collect();
    let needle: Vec<char> = search.chars().collect();
    if wildcard {
        return Some(replace_through_first(&characters, &needle, replacement));
    }
    Some(replace_all(&characters, &needle, replacement))
}

/// Upper-case form of `c` used to compare characters without regard to case.
fn fold(c: char) -> char {
    let mut upper = c.to_uppercase();
    match (upper.next(), upper.next()) {
        (Some(first), None) => first,
        _ => c,
    }
}

/// Whether `needle` occurs in `haystack` at `at`, without regard to case.
fn matches_at(haystack: &[char], needle: &[char], at: usize) -> bool {
    haystack.get(at..at + needle.len()).is_some_and(|window| {
        window
            .iter()
            .zip(needle)
            .all(|(left, right)| fold(*left) == fold(*right))
    })
}

/// `haystack` with every occurrence of `needle` replaced by `replacement`.
fn replace_all(haystack: &[char], needle: &[char], replacement: &str) -> String {
    let mut result = String::with_capacity(haystack.len());
    let mut at = 0;
    while let Some(&current) = haystack.get(at) {
        if matches_at(haystack, needle, at) {
            result.push_str(replacement);
            at += needle.len();
        } else {
            result.push(current);
            at += 1;
        }
    }
    result
}

/// `haystack` with the text up to and including the first occurrence of
/// `needle` replaced by `replacement`; unchanged without an occurrence.
fn replace_through_first(haystack: &[char], needle: &[char], replacement: &str) -> String {
    match (0..haystack.len()).find(|at| matches_at(haystack, needle, *at)) {
        Some(at) => {
            let mut result = String::from(replacement);
            result.extend(haystack.get(at + needle.len()..).unwrap_or_default());
            result
        }
        None => haystack.iter().collect(),
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
