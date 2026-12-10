// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-shcompat::brace
// Responsibility:   Brace expansion of words.
// Dependencies:     ast
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Brace expansion of words.
//!
//! Only unquoted text takes part: a brace inside quotes, behind a backslash or
//! inside an expansion is an ordinary character. A group is expanded when it
//! has a comma at its top level or is a sequence `x..y` or `x..y..step`.

use crate::ast::{Word, WordPart};

/// Largest number of items of one sequence.
const MAX_SEQUENCE: i128 = 1_000_000;

#[derive(Debug, Clone)]
enum Token {
    Char(char),
    Part(WordPart),
}

/// Expands the braces of `word` into the words that bash generates, in order.
pub(crate) fn expand_braces(word: &Word) -> Vec<Word> {
    let has_brace = word
        .parts
        .iter()
        .any(|part| matches!(part, WordPart::Literal(text) if text.contains('{')));
    if !has_brace {
        return vec![word.clone()];
    }
    let mut tokens = Vec::new();
    for part in &word.parts {
        match part {
            WordPart::Literal(text) => tokens.extend(text.chars().map(Token::Char)),
            other => tokens.push(Token::Part(other.clone())),
        }
    }
    expand_tokens(&tokens).into_iter().map(into_word).collect()
}

/// Converts the tokens to the word.
fn into_word(tokens: Vec<Token>) -> Word {
    let mut parts = Vec::new();
    let mut literal = String::new();
    for token in tokens {
        match token {
            Token::Char(c) => literal.push(c),
            Token::Part(part) => {
                if !literal.is_empty() {
                    parts.push(WordPart::Literal(std::mem::take(&mut literal)));
                }
                parts.push(part);
            }
        }
    }
    if !literal.is_empty() {
        parts.push(WordPart::Literal(literal));
    }
    Word::new(parts)
}

enum Group {
    List(Vec<usize>),
    Sequence(Vec<String>),
}

/// Finds the first brace group in the tokens.
fn find_group(tokens: &[Token]) -> Option<(usize, usize, Group)> {
    for (open, opener) in tokens.iter().enumerate() {
        if !matches!(opener, Token::Char('{')) {
            continue;
        }
        let mut depth = 0_usize;
        let mut commas = Vec::new();
        let mut close = None;
        for (offset, token) in tokens.get(open..).unwrap_or_default().iter().enumerate() {
            match token {
                Token::Char('{') => depth += 1,
                Token::Char('}') => {
                    depth -= 1;
                    if depth == 0 {
                        close = Some(open + offset);
                        break;
                    }
                }
                Token::Char(',') if depth == 1 => commas.push(open + offset),
                _ => {}
            }
        }
        let Some(close) = close else {
            continue;
        };
        if !commas.is_empty() {
            return Some((open, close, Group::List(commas)));
        }
        let inner: Option<String> = tokens
            .get(open + 1..close)
            .unwrap_or_default()
            .iter()
            .map(|token| match token {
                Token::Char(c) => Some(*c),
                Token::Part(_) => None,
            })
            .collect();
        if let Some(items) = inner.and_then(|text| sequence(&text)) {
            return Some((open, close, Group::Sequence(items)));
        }
    }
    None
}

/// Expands the tokens into the alternatives of the brace group.
fn expand_tokens(tokens: &[Token]) -> Vec<Vec<Token>> {
    let Some((open, close, group)) = find_group(tokens) else {
        return vec![tokens.to_vec()];
    };
    let prefix = tokens.get(..open).unwrap_or_default();
    let suffixes = expand_tokens(tokens.get(close + 1..).unwrap_or_default());
    let alternatives: Vec<Vec<Token>> = match group {
        Group::List(commas) => {
            let mut bounds = vec![open];
            bounds.extend(commas);
            bounds.push(close);
            let mut result = Vec::new();
            for pair in bounds.windows(2) {
                let [from, to] = pair else {
                    continue;
                };
                result.extend(expand_tokens(tokens.get(from + 1..*to).unwrap_or_default()));
            }
            result
        }
        Group::Sequence(items) => items
            .into_iter()
            .map(|item| item.chars().map(Token::Char).collect())
            .collect(),
    };
    let mut results = Vec::with_capacity(alternatives.len() * suffixes.len());
    for alternative in &alternatives {
        for suffix in &suffixes {
            let mut joined = prefix.to_vec();
            joined.extend(alternative.iter().cloned());
            joined.extend(suffix.iter().cloned());
            results.push(joined);
        }
    }
    results
}

/// Returns whether the number has a leading zero.
fn has_leading_zero(text: &str) -> bool {
    let digits = text.strip_prefix('-').unwrap_or(text);
    digits.len() > 1 && digits.starts_with('0')
}

/// Builds the values of the numeric or character sequence.
fn sequence(text: &str) -> Option<Vec<String>> {
    let parts: Vec<&str> = text.split("..").collect();
    if !(2..=3).contains(&parts.len()) {
        return None;
    }
    let step: i128 = match parts.get(2) {
        Some(raw) => raw.parse::<i128>().ok()?,
        None => 1,
    };
    let step = if step == 0 { 1 } else { step.abs() };
    let (Some(&low_text), Some(&high_text)) = (parts.first(), parts.get(1)) else {
        return None;
    };
    if let (Ok(start), Ok(end)) = (low_text.parse::<i128>(), high_text.parse::<i128>()) {
        let width = if has_leading_zero(low_text) || has_leading_zero(high_text) {
            low_text
                .trim_start_matches('-')
                .len()
                .max(high_text.trim_start_matches('-').len())
        } else {
            0
        };
        if (end - start).abs() / step >= MAX_SEQUENCE {
            return None;
        }
        let mut items = Vec::new();
        let mut value = start;
        loop {
            items.push(format_number(value, width));
            if start <= end {
                value += step;
                if value > end {
                    break;
                }
            } else {
                value -= step;
                if value < end {
                    break;
                }
            }
        }
        return Some(items);
    }
    let mut first = low_text.chars();
    let mut second = high_text.chars();
    let (Some(a), None) = (first.next(), first.next()) else {
        return None;
    };
    let (Some(b), None) = (second.next(), second.next()) else {
        return None;
    };
    if !(a.is_ascii_alphabetic() && b.is_ascii_alphabetic()) {
        return None;
    }
    let (a, b) = (u32::from(a), u32::from(b));
    let step = u32::try_from(step).unwrap_or(1);
    let mut items = Vec::new();
    let mut value = a;
    loop {
        items.extend(char::from_u32(value).map(String::from));
        if a <= b {
            value += step;
            if value > b {
                break;
            }
        } else {
            if value < b + step {
                break;
            }
            value -= step;
        }
    }
    Some(items)
}

/// Formats the number with the zero padded width.
fn format_number(value: i128, width: usize) -> String {
    if width == 0 {
        return value.to_string();
    }
    if value < 0 {
        format!("-{:0>width$}", value.unsigned_abs(), width = width)
    } else {
        format!("{value:0>width$}")
    }
}

#[cfg(test)]
mod tests {
    use super::expand_braces;
    use crate::ast::{Command, Word};
    use crate::dialect::Dialect;
    use crate::parser::parse;

    /// Expands the braces of the text for the tests.
    fn expand(text: &str) -> Vec<String> {
        let program = parse(&format!("echo {text}"), Dialect::Bash).unwrap();
        let word: Word = match &program.items[0].and_or.first.commands[0] {
            Command::Simple(simple) => simple.words[1].clone(),
            other => panic!("unexpected {other:?}"),
        };
        expand_braces(&word)
            .iter()
            .map(|w| w.static_text().unwrap_or_else(|| "<expansion>".to_owned()))
            .collect()
    }

    /// Covers the case: expands lists with prefix suffix and nesting.
    #[test]
    fn expands_lists_with_prefix_suffix_and_nesting() {
        assert_eq!(expand("a{b,c}d"), ["abd", "acd"]);
        assert_eq!(expand("{a,b}{1,2}"), ["a1", "a2", "b1", "b2"]);
        assert_eq!(expand("{a,b{c,d}}"), ["a", "bc", "bd"]);
        assert_eq!(expand("x{,y}"), ["x", "xy"]);
    }

    /// Covers the case: expands sequences.
    #[test]
    fn expands_sequences() {
        assert_eq!(expand("{1..4}"), ["1", "2", "3", "4"]);
        assert_eq!(expand("{4..1}"), ["4", "3", "2", "1"]);
        assert_eq!(expand("{1..10..4}"), ["1", "5", "9"]);
        assert_eq!(expand("{a..e}"), ["a", "b", "c", "d", "e"]);
        assert_eq!(expand("{e..c}"), ["e", "d", "c"]);
        assert_eq!(expand("{01..03}"), ["01", "02", "03"]);
        assert_eq!(expand("{-2..1}"), ["-2", "-1", "0", "1"]);
    }

    /// Covers the case: leaves other braces alone.
    #[test]
    fn leaves_other_braces_alone() {
        assert_eq!(expand("{a}"), ["{a}"]);
        assert_eq!(expand("{}"), ["{}"]);
        assert_eq!(expand("{a..}"), ["{a..}"]);
        assert_eq!(expand("a{b"), ["a{b"]);
        assert_eq!(expand("{{a,b}}"), ["{a}", "{b}"]);
        assert_eq!(expand("\\{a,b}"), ["{a,b}"]);
        assert_eq!(expand("'{a,b}'"), ["{a,b}"]);
    }

    /// Covers the case: keeps expansions inside groups.
    #[test]
    fn keeps_expansions_inside_groups() {
        let words = expand("{$x,b}");
        assert_eq!(words, ["<expansion>", "b"]);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
