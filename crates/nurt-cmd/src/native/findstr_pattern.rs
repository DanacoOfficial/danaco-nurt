// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cmd::native::findstr_pattern
// Responsibility:   Pattern matching engine of the findstr program without a regular expression crate.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Pattern matching engine of `findstr`.
//!
//! The engine implements the small expression language of `findstr /R`:
//!
//! | Element | Meaning |
//! |---|---|
//! | `.` | any character |
//! | `*` | zero or more repetitions of the preceding element |
//! | `^` | beginning of the line (first character of the expression) |
//! | `$` | end of the line (last character of the expression) |
//! | `[abc]`, `[^abc]`, `[a-z]` | character class, negated class, range |
//! | `\<`, `\>` | beginning and end of a word |
//! | `\x` | the character `x` taken literally |
//!
//! A `*` that has no preceding element, a `^` that is not first, a `$` that is
//! not last and a `[` without a closing `]` stand for themselves. A literal
//! pattern ([`Pattern::literal`]) matches its text as it is. Both kinds can
//! ignore the case of characters and can be anchored to the line start or end.

/// Test applied to one position of a line.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Atom {
    /// Any single character.
    Any,
    /// One given character.
    Char(char),
    /// A class of characters made of ranges, possibly negated.
    Class {
        /// Whether the class matches the characters outside the ranges.
        negated: bool,
        /// Inclusive character ranges of the class.
        ranges: Vec<(char, char)>,
    },
    /// Beginning of a word: a word character preceded by a non-word character.
    WordStart,
    /// End of a word: a non-word character preceded by a word character.
    WordEnd,
}

/// Element of a compiled pattern.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Node {
    /// Test applied by the element.
    atom: Atom,
    /// Whether the element repeats zero or more times.
    star: bool,
}

/// A compiled `findstr` pattern.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Pattern {
    /// Elements in order of appearance.
    nodes: Vec<Node>,
    /// The match must start at the beginning of the line.
    anchor_start: bool,
    /// The match must end at the end of the line.
    anchor_end: bool,
    /// Characters are compared without regard to case.
    ignore_case: bool,
}

/// Lower case form of `character` used for case-insensitive comparison.
fn fold(character: char) -> char {
    character.to_lowercase().next().unwrap_or(character)
}

/// Whether `character` belongs to a word.
fn is_word(character: char) -> bool {
    character.is_alphanumeric() || character == '_'
}

/// Parses the class that starts after the `[` at `chars[open]`; returns the
/// atom and the index after the closing `]`, or `None` when the class is empty
/// or not closed.
fn parse_class(chars: &[char], open: usize) -> Option<(Atom, usize)> {
    let mut index = open + 1;
    let negated = chars.get(index) == Some(&'^');
    if negated {
        index += 1;
    }
    let mut members: Vec<char> = Vec::new();
    let mut ranges: Vec<(char, char)> = Vec::new();
    loop {
        let current = *chars.get(index)?;
        if current == ']' {
            index += 1;
            break;
        }
        let mut first = current;
        index += 1;
        if first == '\\' {
            first = *chars.get(index)?;
            index += 1;
        }
        let is_range =
            chars.get(index) == Some(&'-') && chars.get(index + 1).is_some_and(|next| *next != ']');
        if is_range {
            let mut last = *chars.get(index + 1)?;
            index += 2;
            if last == '\\' {
                last = *chars.get(index)?;
                index += 1;
            }
            ranges.push((first.min(last), first.max(last)));
        } else {
            members.push(first);
        }
    }
    ranges.extend(members.into_iter().map(|member| (member, member)));
    if ranges.is_empty() {
        return None;
    }
    Some((Atom::Class { negated, ranges }, index))
}

impl Pattern {
    /// Compiles the `findstr /R` expression `source`.
    pub(crate) fn regex(source: &str, ignore_case: bool) -> Self {
        let chars: Vec<char> = source.chars().collect();
        let mut nodes: Vec<Node> = Vec::new();
        let mut anchor_start = false;
        let mut anchor_end = false;
        let mut index = 0;
        while let Some(&character) = chars.get(index) {
            let atom = match character {
                '^' if index == 0 => {
                    anchor_start = true;
                    index += 1;
                    continue;
                }
                '$' if index + 1 == chars.len() => {
                    anchor_end = true;
                    index += 1;
                    continue;
                }
                '*' => {
                    let repeatable = nodes.last().is_some_and(|node| {
                        !node.star && !matches!(node.atom, Atom::WordStart | Atom::WordEnd)
                    });
                    if repeatable {
                        if let Some(last) = nodes.last_mut() {
                            last.star = true;
                        }
                        index += 1;
                        continue;
                    }
                    index += 1;
                    Atom::Char('*')
                }
                '.' => {
                    index += 1;
                    Atom::Any
                }
                '[' => match parse_class(&chars, index) {
                    Some((atom, next)) => {
                        index = next;
                        atom
                    }
                    None => {
                        index += 1;
                        Atom::Char('[')
                    }
                },
                '\\' => match chars.get(index + 1) {
                    Some('<') => {
                        index += 2;
                        Atom::WordStart
                    }
                    Some('>') => {
                        index += 2;
                        Atom::WordEnd
                    }
                    Some(escaped) => {
                        index += 2;
                        Atom::Char(*escaped)
                    }
                    None => {
                        index += 1;
                        Atom::Char('\\')
                    }
                },
                other => {
                    index += 1;
                    Atom::Char(other)
                }
            };
            nodes.push(Node { atom, star: false });
        }
        Self {
            nodes,
            anchor_start,
            anchor_end,
            ignore_case,
        }
    }

    /// Compiles `text` as a literal string: no character is special.
    pub(crate) fn literal(text: &str, ignore_case: bool) -> Self {
        Self {
            nodes: text
                .chars()
                .map(|character| Node {
                    atom: Atom::Char(character),
                    star: false,
                })
                .collect(),
            anchor_start: false,
            anchor_end: false,
            ignore_case,
        }
    }

    /// Requires the match to start at the beginning of the line (`start`) and
    /// to end at the end of the line (`end`), in addition to the anchors that
    /// the pattern already has.
    pub(crate) fn anchored(mut self, start: bool, end: bool) -> Self {
        self.anchor_start |= start;
        self.anchor_end |= end;
        self
    }

    /// Whether the single character `character` satisfies `atom`.
    fn accepts(&self, atom: &Atom, character: char) -> bool {
        match atom {
            Atom::Any => true,
            Atom::Char(expected) => {
                *expected == character || (self.ignore_case && fold(*expected) == fold(character))
            }
            Atom::Class { negated, ranges } => {
                let inside = |candidate: char| {
                    ranges
                        .iter()
                        .any(|(low, high)| *low <= candidate && candidate <= *high)
                };
                let found = inside(character)
                    || (self.ignore_case
                        && (inside(fold(character))
                            || character.to_uppercase().next().is_some_and(inside)));
                found != *negated
            }
            Atom::WordStart | Atom::WordEnd => false,
        }
    }

    /// Matches `nodes` against `chars` from `position`; returns the end
    /// position of the match.
    fn step(&self, nodes: &[Node], chars: &[char], position: usize) -> Option<usize> {
        let Some((node, rest)) = nodes.split_first() else {
            return (!self.anchor_end || position == chars.len()).then_some(position);
        };
        match node.atom {
            Atom::WordStart | Atom::WordEnd => {
                let before = position
                    .checked_sub(1)
                    .and_then(|at| chars.get(at))
                    .is_some_and(|c| is_word(*c));
                let after = chars.get(position).is_some_and(|c| is_word(*c));
                let holds = if node.atom == Atom::WordStart {
                    !before && after
                } else {
                    before && !after
                };
                if holds {
                    self.step(rest, chars, position)
                } else {
                    None
                }
            }
            _ if node.star => {
                let mut run = 0;
                while chars
                    .get(position + run)
                    .is_some_and(|c| self.accepts(&node.atom, *c))
                {
                    run += 1;
                }
                (0..=run)
                    .rev()
                    .find_map(|count| self.step(rest, chars, position + count))
            }
            _ => {
                if chars
                    .get(position)
                    .is_some_and(|c| self.accepts(&node.atom, *c))
                {
                    self.step(rest, chars, position + 1)
                } else {
                    None
                }
            }
        }
    }

    /// Finds the first match in `line`; returns the byte range of the match.
    pub(crate) fn find(&self, line: &str) -> Option<(usize, usize)> {
        let chars: Vec<char> = line.chars().collect();
        let mut offsets: Vec<usize> = line.char_indices().map(|(offset, _)| offset).collect();
        offsets.push(line.len());
        let last_start = if self.anchor_start { 0 } else { chars.len() };
        (0..=last_start).find_map(|start| {
            self.step(&self.nodes, &chars, start)
                .and_then(|end| Some((*offsets.get(start)?, *offsets.get(end)?)))
        })
    }

    /// Whether `line` contains a match.
    pub(crate) fn is_match(&self, line: &str) -> bool {
        self.find(line).is_some()
    }
}

#[cfg(test)]
mod tests {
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
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
