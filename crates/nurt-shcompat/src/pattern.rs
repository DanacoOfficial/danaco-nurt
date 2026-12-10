// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-shcompat::pattern
// Responsibility:   Shell pattern matching with bracket expressions and extended groups.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Shell pattern matching with bracket expressions and extended groups.
//!
//! A pattern is a string in which `\` quotes the next character. The wildcards
//! are `*`, `?` and `[...]`; with extended matching also `?(a|b)`, `*(a|b)`,
//! `+(a|b)`, `@(a|b)` and `!(a|b)`.

/// A compiled pattern.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Pattern {
    items: Vec<Item>,
    nocase: bool,
}

#[derive(Debug, Clone, PartialEq)]
enum Item {
    Literal(char),
    Any,
    Star,
    Class(Class),
    Group(GroupKind, Vec<Vec<Item>>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GroupKind {
    ZeroOrOne,
    ZeroOrMore,
    OneOrMore,
    One,
    Not,
}

#[derive(Debug, Clone, PartialEq)]
struct Class {
    negate: bool,
    entries: Vec<ClassEntry>,
}

#[derive(Debug, Clone, PartialEq)]
enum ClassEntry {
    Char(char),
    Range(char, char),
    Named(String),
}

impl Pattern {
    /// Compiles `source`; `extglob` enables the extended groups.
    pub(crate) fn parse(source: &str, extglob: bool, nocase: bool) -> Self {
        let chars: Vec<char> = source.chars().collect();
        let mut pos = 0;
        let items = parse_sequence(&chars, &mut pos, extglob, false);
        Self { items, nocase }
    }

    /// Returns whether the whole of `text` matches.
    pub(crate) fn matches(&self, text: &str) -> bool {
        let chars: Vec<char> = text.chars().collect();
        match_here(&self.items, &chars, self.nocase)
    }

    /// Returns whether the pattern starts with a literal dot.
    pub(crate) fn starts_with_dot(&self) -> bool {
        matches!(self.items.first(), Some(Item::Literal('.')))
    }

    /// Returns the length in characters of the shortest or longest prefix of
    /// `text` that the pattern matches.
    pub(crate) fn prefix_length(&self, text: &[char], longest: bool) -> Option<usize> {
        if longest {
            (0..=text.len()).rev().find(|&len| {
                match_here(
                    &self.items,
                    text.get(..len).unwrap_or_default(),
                    self.nocase,
                )
            })
        } else {
            (0..=text.len()).find(|&len| {
                match_here(
                    &self.items,
                    text.get(..len).unwrap_or_default(),
                    self.nocase,
                )
            })
        }
    }

    /// Returns the start of the shortest or longest suffix of `text` that the
    /// pattern matches, in characters.
    pub(crate) fn suffix_start(&self, text: &[char], longest: bool) -> Option<usize> {
        if longest {
            (0..=text.len()).find(|&start| {
                match_here(
                    &self.items,
                    text.get(start..).unwrap_or_default(),
                    self.nocase,
                )
            })
        } else {
            (0..=text.len()).rev().find(|&start| {
                match_here(
                    &self.items,
                    text.get(start..).unwrap_or_default(),
                    self.nocase,
                )
            })
        }
    }

    /// Returns the range of the leftmost longest non-empty match at or after
    /// `from`.
    pub(crate) fn find(&self, text: &[char], from: usize) -> Option<(usize, usize)> {
        for start in from..=text.len() {
            for end in (start + 1..=text.len()).rev() {
                if match_here(
                    &self.items,
                    text.get(start..end).unwrap_or_default(),
                    self.nocase,
                ) {
                    return Some((start, end));
                }
            }
        }
        None
    }
}

/// Returns whether `source` contains an unquoted wildcard.
pub(crate) fn has_wildcard(source: &str, extglob: bool) -> bool {
    let chars: Vec<char> = source.chars().collect();
    let mut i = 0;
    while let Some(&current) = chars.get(i) {
        match current {
            '\\' => i += 1,
            '*' | '?' => return true,
            '[' => {
                if find_class_end(&chars, i + 1).is_some() {
                    return true;
                }
            }
            '+' | '@' | '!' if extglob && chars.get(i + 1) == Some(&'(') => return true,
            _ => {}
        }
        i += 1;
    }
    false
}

/// Removes the quoting backslashes of a pattern.
pub(crate) fn unquote(source: &str) -> String {
    let mut result = String::with_capacity(source.len());
    let mut chars = source.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            if let Some(next) = chars.next() {
                result.push(next);
            }
        } else {
            result.push(c);
        }
    }
    result
}

/// Quotes every wildcard character of `text` with a backslash.
pub(crate) fn escape(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    for c in text.chars() {
        if matches!(
            c,
            '\\' | '*' | '?' | '[' | ']' | '(' | ')' | '|' | '!' | '+' | '@'
        ) {
            result.push('\\');
        }
        result.push(c);
    }
    result
}

/// Returns the character at `index`, or NUL when the index is out of range.
fn char_at(chars: &[char], index: usize) -> char {
    chars.get(index).copied().unwrap_or_default()
}

/// Finds the end of the character class.
fn find_class_end(chars: &[char], start: usize) -> Option<usize> {
    let mut i = start;
    if matches!(chars.get(i), Some('!' | '^')) {
        i += 1;
    }
    if chars.get(i) == Some(&']') {
        i += 1;
    }
    while let Some(&c) = chars.get(i) {
        match c {
            ']' => return Some(i),
            '\\' => i += 1,
            '[' if matches!(chars.get(i + 1), Some(':' | '=' | '.')) => {
                let marker = char_at(chars, i + 1);
                let mut j = i + 2;
                while j + 1 < chars.len() {
                    if char_at(chars, j) == marker && char_at(chars, j + 1) == ']' {
                        break;
                    }
                    j += 1;
                }
                if j + 1 < chars.len() {
                    i = j + 1;
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

/// Parses the character class.
fn parse_class(chars: &[char], start: usize, end: usize) -> Class {
    let mut i = start;
    let mut negate = false;
    if matches!(chars.get(i), Some('!' | '^')) {
        negate = true;
        i += 1;
    }
    let mut entries = Vec::new();
    while i < end {
        let c = char_at(chars, i);
        if c == '[' && matches!(chars.get(i + 1), Some(':' | '=' | '.')) {
            let marker = char_at(chars, i + 1);
            let mut j = i + 2;
            while j + 1 < end + 1
                && !(char_at(chars, j) == marker && chars.get(j + 1) == Some(&']'))
            {
                j += 1;
            }
            if j < end + 1 && chars.get(j + 1) == Some(&']') {
                let name: String = chars.get(i + 2..j).unwrap_or_default().iter().collect();
                if marker == ':' {
                    entries.push(ClassEntry::Named(name));
                } else {
                    for member in name.chars() {
                        entries.push(ClassEntry::Char(member));
                    }
                }
                i = j + 2;
                continue;
            }
        }
        let low = if c == '\\' && i + 1 < end {
            i += 1;
            char_at(chars, i)
        } else {
            c
        };
        i += 1;
        if chars.get(i) == Some(&'-') && i + 1 < end {
            let mut high = char_at(chars, i + 1);
            let mut consumed = 2;
            if high == '\\' && i + 2 < end {
                high = char_at(chars, i + 2);
                consumed = 3;
            }
            entries.push(ClassEntry::Range(low, high));
            i += consumed;
        } else {
            entries.push(ClassEntry::Char(low));
        }
    }
    Class { negate, entries }
}

/// Parses the sequence of the pattern items.
fn parse_sequence(chars: &[char], pos: &mut usize, extglob: bool, in_group: bool) -> Vec<Item> {
    let mut items = Vec::new();
    while let Some(&c) = chars.get(*pos) {
        if in_group && (c == '|' || c == ')') {
            break;
        }
        match c {
            '\\' => {
                *pos += 1;
                if let Some(&next) = chars.get(*pos) {
                    items.push(Item::Literal(next));
                    *pos += 1;
                } else {
                    items.push(Item::Literal('\\'));
                }
            }
            '*' | '?' | '+' | '@' | '!' if extglob && chars.get(*pos + 1) == Some(&'(') => {
                let kind = match c {
                    '*' => GroupKind::ZeroOrMore,
                    '?' => GroupKind::ZeroOrOne,
                    '+' => GroupKind::OneOrMore,
                    '@' => GroupKind::One,
                    _ => GroupKind::Not,
                };
                *pos += 2;
                let mut alternatives = Vec::new();
                loop {
                    alternatives.push(parse_sequence(chars, pos, extglob, true));
                    match chars.get(*pos) {
                        Some('|') => *pos += 1,
                        Some(')') => {
                            *pos += 1;
                            break;
                        }
                        _ => break,
                    }
                }
                items.push(Item::Group(kind, alternatives));
            }
            '*' => {
                if items.last() != Some(&Item::Star) {
                    items.push(Item::Star);
                }
                *pos += 1;
            }
            '?' => {
                items.push(Item::Any);
                *pos += 1;
            }
            '[' => match find_class_end(chars, *pos + 1) {
                Some(end) => {
                    items.push(Item::Class(parse_class(chars, *pos + 1, end)));
                    *pos = end + 1;
                }
                None => {
                    items.push(Item::Literal('['));
                    *pos += 1;
                }
            },
            other => {
                items.push(Item::Literal(other));
                *pos += 1;
            }
        }
    }
    items
}

/// Compares two characters with the optional case folding.
fn chars_equal(a: char, b: char, nocase: bool) -> bool {
    a == b || (nocase && a.to_lowercase().eq(b.to_lowercase()))
}

/// Returns whether the class matches the character.
fn class_matches(class: &Class, c: char, nocase: bool) -> bool {
    let probe = |candidate: char| {
        class.entries.iter().any(|entry| match entry {
            ClassEntry::Char(member) => *member == candidate,
            ClassEntry::Range(low, high) => *low <= candidate && candidate <= *high,
            ClassEntry::Named(name) => named_class(name, candidate),
        })
    };
    let mut found = probe(c);
    if !found && nocase {
        found = c.to_lowercase().any(&probe) || c.to_uppercase().any(&probe);
    }
    found != class.negate
}

/// Returns whether the character belongs to the named class.
fn named_class(name: &str, c: char) -> bool {
    match name {
        "alpha" => c.is_alphabetic(),
        "digit" => c.is_ascii_digit(),
        "alnum" => c.is_alphanumeric(),
        "upper" => c.is_uppercase(),
        "lower" => c.is_lowercase(),
        "space" => c.is_whitespace(),
        "blank" => c == ' ' || c == '\t',
        "punct" => c.is_ascii_punctuation(),
        "print" => !c.is_control(),
        "graph" => !c.is_control() && !c.is_whitespace(),
        "cntrl" => c.is_control(),
        "xdigit" => c.is_ascii_hexdigit(),
        "word" => c.is_alphanumeric() || c == '_',
        "ascii" => c.is_ascii(),
        _ => false,
    }
}

/// Matches the pattern items against the text from its start.
fn match_here(items: &[Item], text: &[char], nocase: bool) -> bool {
    let Some((first, rest)) = items.split_first() else {
        return text.is_empty();
    };
    match first {
        Item::Literal(c) => text.split_first().is_some_and(|(t, remaining)| {
            chars_equal(*t, *c, nocase) && match_here(rest, remaining, nocase)
        }),
        Item::Any => text
            .split_first()
            .is_some_and(|(_, remaining)| match_here(rest, remaining, nocase)),
        Item::Class(class) => text.split_first().is_some_and(|(t, remaining)| {
            class_matches(class, *t, nocase) && match_here(rest, remaining, nocase)
        }),
        Item::Star => {
            if rest.is_empty() {
                return true;
            }
            let next_literal = match rest.first() {
                Some(Item::Literal(c)) => Some(*c),
                _ => None,
            };
            (0..=text.len()).any(|skip| {
                if let (Some(literal), Some(t)) = (next_literal, text.get(skip)) {
                    if !chars_equal(*t, literal, nocase) {
                        return false;
                    }
                } else if next_literal.is_some() {
                    return false;
                }
                match_here(rest, tail(text, skip), nocase)
            })
        }
        Item::Group(kind, alternatives) => match_group(*kind, alternatives, rest, text, nocase),
    }
}

/// Returns the first `count` characters of `text`, or nothing when it is shorter.
fn head(text: &[char], count: usize) -> &[char] {
    text.get(..count).unwrap_or_default()
}

/// Returns `text` without its first `count` characters, or nothing when it is shorter.
fn tail(text: &[char], count: usize) -> &[char] {
    text.get(count..).unwrap_or_default()
}

/// Returns whether any alternative matches the text.
fn any_alternative(alternatives: &[Vec<Item>], text: &[char], nocase: bool) -> bool {
    alternatives
        .iter()
        .any(|alternative| match_here(alternative, text, nocase))
}

/// Matches the extended glob group followed by the rest of the pattern.
fn match_group(
    kind: GroupKind,
    alternatives: &[Vec<Item>],
    rest: &[Item],
    text: &[char],
    nocase: bool,
) -> bool {
    match kind {
        GroupKind::One => (0..=text.len()).any(|k| {
            any_alternative(alternatives, head(text, k), nocase)
                && match_here(rest, tail(text, k), nocase)
        }),
        GroupKind::ZeroOrOne => {
            match_here(rest, text, nocase)
                || (1..=text.len()).any(|k| {
                    any_alternative(alternatives, head(text, k), nocase)
                        && match_here(rest, tail(text, k), nocase)
                })
        }
        GroupKind::ZeroOrMore => {
            match_here(rest, text, nocase)
                || (1..=text.len()).any(|k| {
                    any_alternative(alternatives, head(text, k), nocase)
                        && match_group(
                            GroupKind::ZeroOrMore,
                            alternatives,
                            rest,
                            tail(text, k),
                            nocase,
                        )
                })
        }
        GroupKind::OneOrMore => (1..=text.len()).any(|k| {
            any_alternative(alternatives, head(text, k), nocase)
                && (match_here(rest, tail(text, k), nocase)
                    || match_group(
                        GroupKind::ZeroOrMore,
                        alternatives,
                        rest,
                        tail(text, k),
                        nocase,
                    ))
        }),
        GroupKind::Not => (0..=text.len()).any(|k| {
            !any_alternative(alternatives, head(text, k), nocase)
                && match_here(rest, tail(text, k), nocase)
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::{Pattern, escape, has_wildcard, unquote};

    /// Returns whether the pattern matches the text for the tests.
    fn matches(pattern: &str, text: &str) -> bool {
        Pattern::parse(pattern, true, false).matches(text)
    }

    /// Covers the case: matches wildcards.
    #[test]
    fn matches_wildcards() {
        assert!(matches("*.txt", "a.txt"));
        assert!(!matches("*.txt", "a.txt.bak"));
        assert!(matches("a?c", "abc"));
        assert!(!matches("a?c", "ac"));
        assert!(matches("*", ""));
        assert!(matches("a*b*c", "aXXbYYc"));
        assert!(!matches("a*b*c", "aXXbYY"));
    }

    /// Covers the case: matches bracket expressions.
    #[test]
    fn matches_bracket_expressions() {
        assert!(matches("[abc]x", "bx"));
        assert!(matches("[a-c]x", "cx"));
        assert!(!matches("[!a-c]x", "bx"));
        assert!(matches("[^a-c]x", "dx"));
        assert!(matches("[[:digit:]][[:alpha:]]", "1a"));
        assert!(matches("[]]", "]"));
        assert!(matches("[a-]", "-"));
        assert!(matches("[", "["));
    }

    /// Covers the case: honours quoting.
    #[test]
    fn honours_quoting() {
        assert!(matches("a\\*b", "a*b"));
        assert!(!matches("a\\*b", "axb"));
        assert_eq!(unquote("a\\*b\\\\"), "a*b\\");
        assert_eq!(escape("a*b"), "a\\*b");
        assert!(matches(&escape("[x](y)"), "[x](y)"));
    }

    /// Covers the case: matches extended groups.
    #[test]
    fn matches_extended_groups() {
        assert!(matches("@(a|bc)d", "bcd"));
        assert!(matches("?(a)b", "b"));
        assert!(matches("*(ab)c", "ababc"));
        assert!(!matches("+(ab)c", "c"));
        assert!(matches("+(ab)c", "abc"));
        assert!(matches("!(a*)", "b"));
        assert!(!matches("!(a*)", "ab"));
        assert!(matches("x!(y)z", "xz"));
    }

    /// Covers the case: extended groups are literal without extglob.
    #[test]
    fn extended_groups_are_literal_without_extglob() {
        assert!(!Pattern::parse("@(a)", false, false).matches("a"));
        assert!(Pattern::parse("@(a)", false, false).matches("@(a)"));
    }

    /// Covers the case: finds prefixes suffixes and matches.
    #[test]
    fn finds_prefixes_suffixes_and_matches() {
        let pattern = Pattern::parse("a*", true, false);
        let text: Vec<char> = "abcabc".chars().collect();
        assert_eq!(pattern.prefix_length(&text, true), Some(6));
        assert_eq!(pattern.prefix_length(&text, false), Some(1));
        let suffix = Pattern::parse("*c", true, false);
        assert_eq!(suffix.suffix_start(&text, true), Some(0));
        assert_eq!(suffix.suffix_start(&text, false), Some(5));
        let inner = Pattern::parse("b?", true, false);
        assert_eq!(inner.find(&text, 0), Some((1, 3)));
        assert_eq!(inner.find(&text, 2), Some((4, 6)));
    }

    /// Covers the case: detects wildcards.
    #[test]
    fn detects_wildcards() {
        assert!(has_wildcard("a*", false));
        assert!(has_wildcard("a[bc]", false));
        assert!(!has_wildcard("a\\*", false));
        assert!(!has_wildcard("a[", false));
        assert!(has_wildcard("@(a|b)", true));
        assert!(!has_wildcard("@(a|b)", false));
    }

    /// Covers the case: ignores case when asked.
    #[test]
    fn ignores_case_when_asked() {
        assert!(Pattern::parse("A[b-d]*", false, true).matches("abX"));
        assert!(!Pattern::parse("A[b-d]*", false, false).matches("abX"));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
