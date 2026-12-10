// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cmd::for_loop::options
// Responsibility:   Options of the cmd.exe command for /f and the split of its lines into tokens.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Options of the cmd.exe command `for /f` and the split of its lines into tokens.
//!
//! The option string of `for /f` (the text between the quotation marks, for
//! example `eol=; skip=2 delims=,; tokens=1,3-5* usebackq`) holds the
//! keywords below, in any order, separated by spaces. Keywords are written in
//! any case; a keyword that is repeated replaces the earlier one.
//!
//! | Keyword | Value | Default |
//! |---|---|---|
//! | `eol=c` | the one character `c`, which marks a line as a comment when it is the first character of the first token; no character after `=` switches the mark off | `;` |
//! | `skip=n` | decimal number of lines to skip at the start of the input; the number is carried in [`ForFOptions::skip`] and applied by the caller | 0 |
//! | `delims=xxx` | the delimiter characters; the value ends at the first space that is followed by another keyword or by the end of the string, so a value with a space in it must be the last option; an empty value means no delimiters | space and tab |
//! | `tokens=x,y,m-n,*` | the numbers of the tokens that go to the loop variables; a number is 1 to 31, a range `m-n` has `m` not greater than `n`, and `*` stands last, alone or directly after an item | `1` |
//! | `usebackq` | flag | off |
//!
//! Tokens are separated by runs of delimiters; leading delimiters of a line
//! are ignored. The loop variables take the selected tokens in ascending
//! order of their numbers, whatever the order in the option string; a number
//! given twice counts once. The last variable, when `*` is given, takes the
//! rest of the line from the first token after the highest selected number
//! (the text is kept as it is, with its inner and trailing delimiters).
//!
//! A line is skipped when it is empty, holds only delimiters, starts (after
//! its leading delimiters) with the `eol` character, or has none of the
//! selected tokens, in particular when the token of the first variable is
//! missing. When only some of the selected tokens exist, the variables of the
//! missing ones get the empty text, as `cmd.exe` gives them.
//!
//! The error text for a bad option string is the string in quotation marks
//! followed by `was unexpected at this time.`. That the text names the whole
//! string, the rule for the end of `delims=`, the effect of `eol=` with no
//! character and the order of the `eol` check and of the skip of the leading
//! delimiters are provisional until the recording of the reference
//! interpreter (oracle) confirms them.

use std::collections::BTreeSet;

/// Highest number of a token in the option `tokens=`.
pub(crate) const MAX_TOKEN: u8 = 31;

/// Keywords of the option string.
const KEYWORDS: [&str; 5] = ["eol=", "skip=", "delims=", "tokens=", "usebackq"];

/// Error of an option string that cmd.exe rejects.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ForFError {
    /// The option string, without quotation marks.
    options: String,
}

impl ForFError {
    /// Returns the message that cmd.exe prints, without a line terminator:
    /// the option string in quotation marks and `was unexpected at this time.`
    /// The example shows the use of `message`.
    pub(crate) fn message(&self) -> String {
        format!("\"{}\" was unexpected at this time.", self.options)
    }
}

impl std::fmt::Display for ForFError {
    /// Writes the description of the error.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message())
    }
}

impl std::error::Error for ForFError {}

/// Options of `for /f`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ForFOptions {
    /// Comment character of the first token, or `None` when the mark is off.
    pub(crate) eol: Option<char>,
    /// Number of lines to skip at the start of the input.
    pub(crate) skip: u32,
    /// Delimiter characters.
    pub(crate) delims: Vec<char>,
    /// Numbers of the selected tokens, ascending and without repetition.
    pub(crate) tokens: Vec<u8>,
    /// Whether the last variable takes the rest of the line (`*`).
    pub(crate) rest: bool,
    /// Whether the option `usebackq` is given.
    pub(crate) usebackq: bool,
}

impl Default for ForFOptions {
    /// Creates the default options of a for loop.
    fn default() -> Self {
        Self {
            eol: Some(';'),
            skip: 0,
            delims: vec![' ', '\t'],
            tokens: vec![1],
            rest: false,
            usebackq: false,
        }
    }
}

impl ForFOptions {
    /// Parses the option string `options`, which is the text between the
    /// quotation marks of `for /f "options"`.
    ///
    /// Returns the error `"options" was unexpected at this time.` for a word
    /// that is no keyword, a value that is not valid, or text after `usebackq`
    /// and the other keywords that is not separated by a space.
    pub(crate) fn parse(options: &str) -> Result<Self, ForFError> {
        let chars: Vec<char> = options.chars().collect();
        let mut result = Self::default();
        let mut at = 0;
        loop {
            while chars.get(at) == Some(&' ') {
                at += 1;
            }
            if at >= chars.len() {
                return Ok(result);
            }
            at = result.read_keyword(&chars, at).ok_or_else(|| ForFError {
                options: options.to_string(),
            })?;
        }
    }

    /// Reads the keyword and its value that start at `at` and returns the
    /// position after them, or `None` when the text is not a valid keyword.
    fn read_keyword(&mut self, chars: &[char], at: usize) -> Option<usize> {
        let rest = chars.get(at..).unwrap_or(&[]);
        if has_prefix(rest, "eol=") {
            Some(self.read_eol(chars, at + 4))
        } else if has_prefix(rest, "skip=") {
            self.read_skip(chars, at + 5)
        } else if has_prefix(rest, "delims=") {
            Some(self.read_delims(chars, at + 7))
        } else if has_prefix(rest, "tokens=") {
            self.read_tokens(chars, at + 7)
        } else if has_prefix(rest, "usebackq") {
            self.read_usebackq(chars, at + 8)
        } else {
            None
        }
    }

    /// Returns the number of the loop variables that the options define.
    pub(crate) fn variable_count(&self) -> usize {
        self.tokens.len() + usize::from(self.rest)
    }

    /// Returns the names of the loop variables when the first one is `first`:
    /// the characters that follow `first` one by one. Returns `None` when a
    /// name would be outside the range of a 16-bit character.
    pub(crate) fn variable_names(&self, first: char) -> Option<Vec<char>> {
        let base = u32::from(first);
        (0..self.variable_count())
            .map(|offset| {
                let code = base.checked_add(u32::try_from(offset).ok()?)?;
                char::from_u32(code).filter(|c| u32::from(*c) <= 0xFFFF)
            })
            .collect()
    }

    /// Reads the value of `eol=` that starts at `at` and returns the position after it.
    fn read_eol(&mut self, chars: &[char], at: usize) -> usize {
        match chars.get(at) {
            Some(&c) => {
                self.eol = Some(c);
                at + 1
            }
            None => {
                self.eol = None;
                at
            }
        }
    }

    /// Reads the value of `skip=` that starts at `at`.
    fn read_skip(&mut self, chars: &[char], at: usize) -> Option<usize> {
        let end = word_end(chars, at);
        let digits: String = chars.get(at..end)?.iter().collect();
        if digits.is_empty() || !digits.chars().all(|c| c.is_ascii_digit()) {
            return None;
        }
        self.skip = digits.parse().ok()?;
        Some(end)
    }

    /// Reads the value of `delims=` that starts at `at`.
    fn read_delims(&mut self, chars: &[char], at: usize) -> usize {
        let end = delims_end(chars, at);
        self.delims = chars.get(at..end).unwrap_or(&[]).to_vec();
        end
    }

    /// Reads the value of `tokens=` that starts at `at`.
    fn read_tokens(&mut self, chars: &[char], at: usize) -> Option<usize> {
        let end = word_end(chars, at);
        let (numbers, rest) = parse_token_list(chars.get(at..end)?)?;
        self.tokens = numbers;
        self.rest = rest;
        Some(end)
    }

    /// Reads the end of the flag `usebackq` that ends at `at`.
    fn read_usebackq(&mut self, chars: &[char], at: usize) -> Option<usize> {
        if chars.get(at).is_some_and(|c| *c != ' ') {
            return None;
        }
        self.usebackq = true;
        Some(at)
    }
}

/// Reports whether `chars` start with `keyword`, ignoring ASCII case.
fn has_prefix(chars: &[char], keyword: &str) -> bool {
    let mut it = chars.iter();
    keyword
        .chars()
        .all(|k| it.next().is_some_and(|c| c.to_ascii_lowercase() == k))
}

/// Returns the position of the first space at or after `at`, or the length.
fn word_end(chars: &[char], at: usize) -> usize {
    chars
        .iter()
        .skip(at)
        .position(|c| *c == ' ')
        .map_or(chars.len(), |offset| at + offset)
}

/// Returns the end of the value of `delims=` that starts at `at`: the first
/// space that is followed, after any further spaces, by a keyword; when no
/// keyword follows, the end of the string.
fn delims_end(chars: &[char], at: usize) -> usize {
    let mut from = at;
    loop {
        let space = word_end(chars, from);
        let mut next = space;
        while chars.get(next) == Some(&' ') {
            next += 1;
        }
        if next >= chars.len() {
            return chars.len();
        }
        let after = chars.get(next..).unwrap_or(&[]);
        if KEYWORDS.iter().any(|keyword| has_prefix(after, keyword)) {
            return space;
        }
        from = next;
    }
}

/// Reads a token number that starts at `at` and returns it with the position after it.
fn read_number(spec: &[char], at: usize) -> Option<(u8, usize)> {
    let digits: String = spec
        .iter()
        .skip(at)
        .take_while(|c| c.is_ascii_digit())
        .collect();
    let value: u32 = digits.parse().ok()?;
    let number = u8::try_from(value)
        .ok()
        .filter(|n| (1..=MAX_TOKEN).contains(n))?;
    Some((number, at + digits.len()))
}

/// Reads the number or the range `m-n` that starts at `at` and returns its
/// first and last number with the position after it.
fn read_item(spec: &[char], at: usize) -> Option<(u8, u8, usize)> {
    let (first, next) = read_number(spec, at)?;
    if spec.get(next) != Some(&'-') {
        return Some((first, first, next));
    }
    let (last, end) = read_number(spec, next + 1)?;
    (first <= last).then_some((first, last, end))
}

/// Parses the value of `tokens=` and returns the ascending token numbers and
/// whether `*` is given.
fn parse_token_list(spec: &[char]) -> Option<(Vec<u8>, bool)> {
    let mut numbers = BTreeSet::new();
    let mut at = 0;
    loop {
        if spec.get(at) == Some(&'*') {
            return (at + 1 == spec.len()).then(|| (numbers.into_iter().collect(), true));
        }
        let (first, last, next) = read_item(spec, at)?;
        at = next;
        numbers.extend(first..=last);
        match spec.get(at) {
            None => return Some((numbers.into_iter().collect(), false)),
            Some(',') => {
                at += 1;
                if at == spec.len() {
                    return None;
                }
            }
            Some('*') => {}
            Some(_) => return None,
        }
    }
}

/// Returns the start and end positions of the tokens of `chars`: the runs of
/// characters that are not in `delims`.
fn token_spans(chars: &[char], delims: &[char]) -> Vec<(usize, usize)> {
    let mut spans = Vec::new();
    let mut at = 0;
    while let Some(current) = chars.get(at) {
        if delims.contains(current) {
            at += 1;
            continue;
        }
        let start = at;
        while chars.get(at).is_some_and(|c| !delims.contains(c)) {
            at += 1;
        }
        spans.push((start, at));
    }
    spans
}

/// Splits `line` into the values of the loop variables according to `opts`.
///
/// Returns the values in the order of the variables, or `None` when the line
/// is skipped (see the module description). The result is shorter than the
/// number of the variables when the line has too few tokens.
pub(crate) fn tokenize_line(line: &str, opts: &ForFOptions) -> Option<Vec<String>> {
    let chars: Vec<char> = line.chars().collect();
    let spans = token_spans(&chars, &opts.delims);
    let &(first_start, _) = spans.first()?;
    if opts.eol.is_some() && opts.eol == chars.get(first_start).copied() {
        return None;
    }
    let mut values: Vec<String> = opts
        .tokens
        .iter()
        .filter_map(|&n| usize::from(n).checked_sub(1).and_then(|i| spans.get(i)))
        .map(|&(start, end)| chars.get(start..end).unwrap_or_default().iter().collect())
        .collect();
    if opts.rest {
        let highest = opts.tokens.last().map_or(0, |&n| usize::from(n));
        if let Some(&(start, _)) = spans.get(highest) {
            values.push(chars.get(start..).unwrap_or_default().iter().collect());
        }
    }
    (!values.is_empty()).then_some(values)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "tests assert by unwrapping")]
mod tests {
    use super::*;
    use serde::Deserialize;
    use std::collections::BTreeSet;

    /// Row of the case table.
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Case {
        /// Identifier of the case.
        id: String,
        /// Option string.
        options: String,
        /// Input line.
        #[serde(default)]
        line: String,
        /// Expected values of the variables.
        expected: Option<Vec<String>>,
        /// Whether the line is expected to be skipped.
        #[serde(default)]
        skipped: bool,
        /// Expected message of the error of the option string.
        error: Option<String>,
    }

    /// Case table.
    #[derive(Deserialize)]
    struct Table {
        /// Rows.
        case: Vec<Case>,
    }

    /// Covers the case: table cases match.
    #[test]
    fn table_cases_match() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tests/cmd/units/for-f.toml"
        );
        let text = std::fs::read_to_string(path).unwrap();
        let table: Table = toml::from_str(&text).unwrap();
        assert!(
            table.case.len() >= 100,
            "the table has {} cases",
            table.case.len()
        );
        let mut ids = BTreeSet::new();
        for case in &table.case {
            assert!(ids.insert(case.id.clone()), "duplicate id {}", case.id);
            let kinds = [case.expected.is_some(), case.skipped, case.error.is_some()];
            assert_eq!(kinds.iter().filter(|k| **k).count(), 1, "case {}", case.id);
            let parsed = ForFOptions::parse(&case.options);
            if let Some(message) = &case.error {
                let got = parsed.map_err(|e| e.message());
                assert_eq!(
                    got.err().as_deref(),
                    Some(message.as_str()),
                    "case {}",
                    case.id
                );
                continue;
            }
            let opts = parsed.unwrap_or_else(|e| panic!("case {}: {e}", case.id));
            let got = tokenize_line(&case.line, &opts);
            assert_eq!(got, case.expected, "case {}", case.id);
        }
    }

    /// Covers the case: default options are those of cmd.
    #[test]
    fn default_options_are_those_of_cmd() {
        let opts = ForFOptions::parse("").unwrap();
        assert_eq!(opts, ForFOptions::default());
        assert_eq!(opts.eol, Some(';'));
        assert_eq!(opts.skip, 0);
        assert_eq!(opts.delims, vec![' ', '\t']);
        assert_eq!(opts.tokens, vec![1]);
        assert!(!opts.rest);
        assert!(!opts.usebackq);
        assert_eq!(opts.variable_count(), 1);
    }

    /// Covers the case: full option string is parsed.
    #[test]
    fn full_option_string_is_parsed() {
        let opts = ForFOptions::parse("eol=; skip=2 delims=,; tokens=1,3-5* usebackq").unwrap();
        assert_eq!(opts.eol, Some(';'));
        assert_eq!(opts.skip, 2);
        assert_eq!(opts.delims, vec![',', ';']);
        assert_eq!(opts.tokens, vec![1, 3, 4, 5]);
        assert!(opts.rest);
        assert!(opts.usebackq);
        assert_eq!(opts.variable_count(), 5);
    }

    /// Covers the case: keywords may be repeated and the last one wins.
    #[test]
    fn keywords_may_be_repeated_and_the_last_one_wins() {
        let opts = ForFOptions::parse("skip=1 skip=3 tokens=1 tokens=2,4").unwrap();
        assert_eq!(opts.skip, 3);
        assert_eq!(opts.tokens, vec![2, 4]);
    }

    /// Covers the case: delims with spaces run to the end.
    #[test]
    fn delims_with_spaces_run_to_the_end() {
        let opts = ForFOptions::parse("tokens=1 delims=, ").unwrap();
        assert_eq!(opts.delims, vec![',', ' ']);
        let opts = ForFOptions::parse("delims= ").unwrap();
        assert_eq!(opts.delims, vec![' ']);
        let opts = ForFOptions::parse("delims=,;  tokens=2").unwrap();
        assert_eq!(opts.delims, vec![',', ';']);
        let opts = ForFOptions::parse("delims=").unwrap();
        assert!(opts.delims.is_empty());
    }

    /// Covers the case: highest token and variable limits.
    #[test]
    fn highest_token_and_variable_limits() {
        let opts = ForFOptions::parse("tokens=1-31*").unwrap();
        assert_eq!(opts.tokens.len(), 31);
        assert_eq!(opts.variable_count(), 32);
        assert!(ForFOptions::parse("tokens=1-32").is_err());
    }

    /// Covers the case: variable names follow the first character.
    #[test]
    fn variable_names_follow_the_first_character() {
        let opts = ForFOptions::parse("tokens=1,2,3").unwrap();
        assert_eq!(opts.variable_names('a'), Some(vec!['a', 'b', 'c']));
        assert_eq!(opts.variable_names('x'), Some(vec!['x', 'y', 'z']));
        assert_eq!(opts.variable_names('y'), Some(vec!['y', 'z', '{']));
        assert_eq!(opts.variable_names('\u{fffe}'), None);
        assert_eq!(opts.variable_names('\u{d7ff}'), None);
        assert_eq!(
            ForFOptions::default().variable_names('\u{ffff}'),
            Some(vec!['\u{ffff}'])
        );
    }

    /// Covers the case: error message names the whole option string.
    #[test]
    fn error_message_names_the_whole_option_string() {
        let err = ForFOptions::parse("tokens=1 bogus").unwrap_err();
        assert_eq!(
            err.message(),
            "\"tokens=1 bogus\" was unexpected at this time."
        );
        assert_eq!(err.to_string(), err.message());
    }

    /// Covers the case: crlf is not removed by the tokenizer.
    #[test]
    fn crlf_is_not_removed_by_the_tokenizer() {
        let opts = ForFOptions::parse("delims=,").unwrap();
        assert_eq!(tokenize_line("a,b\r", &opts), Some(vec!["a".to_string()]));
        let opts = ForFOptions::parse("tokens=2 delims=,").unwrap();
        assert_eq!(tokenize_line("a,b\r", &opts), Some(vec!["b\r".to_string()]));
    }

    /// Covers the case: eol off keeps comment lines.
    #[test]
    fn eol_off_keeps_comment_lines() {
        let opts = ForFOptions::parse("eol=").unwrap();
        assert_eq!(opts.eol, None);
        assert_eq!(tokenize_line(";x y", &opts), Some(vec![";x".to_string()]));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
