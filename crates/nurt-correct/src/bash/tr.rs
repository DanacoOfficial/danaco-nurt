// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-correct::bash::tr
// Responsibility:   Interpreter of `tr` as a stage over lines: deleting, squeezing and replacing single characters.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.6, 2026-12-03
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Interpreter of `tr` as a stage over lines.
//!
//! `tr -d SET` is `replace /[SET]/ ""`, `tr -s C` for one character is
//! `replace /C+/ "C"`, and `tr A B` for single characters, or for two lists of
//! the same length that share no character, is one `replace` per pair.
//! Ranges such as `a-z` in the first list are character classes of the
//! pattern, and a range in the second list (`tr a-z A-Z`) has no translation,
//! because the language has no function that changes the case of a replacement.
//! A newline is not a character of a line record, so a set that holds one has
//! no translation either.

use nurt_contracts::ast::{Expr, Stage};
use nurt_contracts::error::{Error, ErrorCode};
use nurt_contracts::report::CorrectionClass;

use super::engine;
use super::lex::Word;
use super::session::{Piece, Session, Variants, piece_text, positional};
use super::syntax::{Located, Simple};
use super::table::CommandEntry;

/// Largest set of characters that is translated.
const MAX_SET: usize = 256;

/// One item of a set: a single character or a class written as a regular
/// expression fragment.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Item {
    Char(char),
    Range(char, char),
    Class(&'static str),
}

pub(crate) fn translate(
    session: &Session<'_>,
    entry: &CommandEntry,
    simple: &Simple,
    words: &[Located<Word>],
    input: Option<&str>,
) -> Result<Variants, Error> {
    let no_translation = || {
        session.error(
            ErrorCode::Uncorrectable,
            "no_translation",
            simple.span,
            &[("command", "tr")],
        )
    };
    if input != Some("line") {
        return Err(session.error(
            ErrorCode::Uncorrectable,
            "standard_input",
            simple.span,
            &[("command", "tr")],
        ));
    }
    let parsed = engine::parse_options(session, entry, words)?;
    let delete = parsed.has(entry, "d");
    let squeeze = parsed.has(entry, "s");
    if parsed.has(entry, "c") || (delete && squeeze) {
        return Err(no_translation());
    }
    let sets: Option<Vec<String>> = parsed
        .operands
        .iter()
        .map(|word| word.value.literal())
        .collect();
    let Some(sets) = sets else {
        return Err(no_translation());
    };
    let stages = match (delete, squeeze, sets.as_slice()) {
        (true, false, [set]) => {
            let items = parse_set(set).ok_or_else(no_translation)?;
            vec![replace(&class(&items), "")]
        }
        (false, true, [set]) => {
            let items = parse_set(set).ok_or_else(no_translation)?;
            let [Item::Char(only)] = items.as_slice() else {
                return Err(no_translation());
            };
            vec![replace(&format!("{}+", literal(*only)), &only.to_string())]
        }
        (false, false, [from, to]) => pairs(from, to).ok_or_else(no_translation)?,
        _ => return Err(no_translation()),
    };
    let piece = Piece {
        stages,
        kind: "line".to_owned(),
        why: None,
    };
    session.record(
        &entry.rule,
        CorrectionClass::Certain,
        simple.span,
        piece_text(&piece),
        "habit",
    );
    Ok(Variants(vec![piece]))
}

/// The stages that map every character of `from` to the character of `to` at
/// the same place; `None` when a list has a range or a class, when the lists
/// differ in length, or when a replaced character is also a source (the
/// replacements would be applied one after the other).
fn pairs(from: &str, to: &str) -> Option<Vec<Stage>> {
    let from = parse_set(from)?;
    let to = parse_set(to)?;
    if from.len() != to.len() {
        return None;
    }
    let mut mapping = Vec::new();
    for (source, target) in from.iter().zip(&to) {
        match (source, target) {
            (Item::Char(source), Item::Char(target)) => mapping.push((*source, *target)),
            _ => return None,
        }
    }
    let sources: Vec<char> = mapping.iter().map(|(source, _)| *source).collect();
    let mut unique = sources.clone();
    unique.sort_unstable();
    unique.dedup();
    if unique.len() != sources.len()
        || mapping
            .iter()
            .any(|(source, target)| source != target && sources.contains(target))
    {
        return None;
    }
    let stages: Vec<Stage> = mapping
        .iter()
        .filter(|(source, target)| source != target)
        .map(|(source, target)| replace(&literal(*source), &target.to_string()))
        .collect();
    (!stages.is_empty()).then_some(stages)
}

/// A stage `replace /PATTERN/ "TEXT"` over the lines.
fn replace(pattern: &str, with: &str) -> Stage {
    let template = with.replace('$', "$$");
    Stage {
        name: "replace".to_owned(),
        args: vec![
            positional(Expr::Regex {
                v: pattern.to_owned(),
                flags: String::new(),
                span: None,
            }),
            positional(Expr::Text {
                v: template,
                span: None,
            }),
        ],
        span: None,
    }
}

/// The character class of a set: `[a-z0-9_]`.
fn class(items: &[Item]) -> String {
    let mut text = String::from("[");
    for item in items {
        match item {
            Item::Char(c) => push_escaped(&mut text, *c),
            Item::Range(from, to) => {
                push_escaped(&mut text, *from);
                text.push('-');
                push_escaped(&mut text, *to);
            }
            Item::Class(fragment) => text.push_str(fragment),
        }
    }
    text.push(']');
    text
}

fn push_escaped(text: &mut String, c: char) {
    match c {
        '\t' => text.push_str("\\t"),
        '\r' => text.push_str("\\r"),
        '\\' | ']' | '[' | '^' | '-' | '&' | '~' => {
            text.push('\\');
            text.push(c);
        }
        other => text.push(other),
    }
}

/// A single character as a regular expression.
fn literal(c: char) -> String {
    match c {
        '\t' => "\\t".to_owned(),
        '\r' => "\\r".to_owned(),
        other => regex::escape(&other.to_string()),
    }
}

/// The items of a `tr` set; `None` for a newline, a class that is not known,
/// an empty set, a set that is too large or a malformed range.
fn parse_set(text: &str) -> Option<Vec<Item>> {
    let chars: Vec<char> = text.chars().collect();
    let mut items = Vec::new();
    let mut index = 0;
    while let Some(&c) = chars.get(index) {
        if c == '[' && chars.get(index + 1) == Some(&':') {
            let end = text_find(&chars, index + 2, &[':', ']'])?;
            let name: String = chars[index + 2..end].iter().collect();
            items.push(Item::Class(match name.as_str() {
                "digit" => "0-9",
                "space" => "\\s",
                "alpha" => "A-Za-z",
                "alnum" => "A-Za-z0-9",
                "upper" => "A-Z",
                "lower" => "a-z",
                _ => return None,
            }));
            index = end + 2;
            continue;
        }
        let (first, next) = unescape(&chars, index)?;
        index = next;
        if chars.get(index) == Some(&'-') && index + 1 < chars.len() {
            let (last, after) = unescape(&chars, index + 1)?;
            if last < first {
                return None;
            }
            items.push(Item::Range(first, last));
            index = after;
        } else {
            items.push(Item::Char(first));
        }
    }
    let empty = items.is_empty();
    (!empty && items.len() <= MAX_SET).then_some(items)
}

/// The position of `pattern` in `chars` from `from`.
fn text_find(chars: &[char], from: usize, pattern: &[char]) -> Option<usize> {
    (from..chars.len().saturating_sub(pattern.len() - 1))
        .find(|&at| chars[at..].starts_with(pattern))
}

/// One character with its escape `\t`, `\\` or an octal `\NNN` resolved;
/// `None` for a newline, which a line record does not hold.
fn unescape(chars: &[char], at: usize) -> Option<(char, usize)> {
    let c = *chars.get(at)?;
    let (value, next) = if c == '\\' {
        match *chars.get(at + 1)? {
            't' => ('\t', at + 2),
            '\\' => ('\\', at + 2),
            'r' => ('\r', at + 2),
            _ => return None,
        }
    } else {
        (c, at + 1)
    };
    (value != '\n').then_some((value, next))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sets_are_characters_ranges_and_classes() {
        assert_eq!(
            parse_set("a-c_"),
            Some(vec![Item::Range('a', 'c'), Item::Char('_')])
        );
        assert_eq!(parse_set("[:digit:]"), Some(vec![Item::Class("0-9")]));
        assert_eq!(parse_set("\\t"), Some(vec![Item::Char('\t')]));
    }

    #[test]
    fn unknown_empty_and_newline_sets_have_no_translation() {
        for set in ["", "[:foo:]", "\\n", "c-a", "\\q"] {
            assert_eq!(parse_set(set), None, "{set:?}");
        }
    }

    #[test]
    fn a_class_is_a_character_class_of_the_pattern() {
        let items = parse_set("a-c_").unwrap_or_default();
        assert_eq!(class(&items), "[a-c_]");
        let escaped = parse_set("]^").unwrap_or_default();
        assert_eq!(class(&escaped), "[\\]\\^]");
    }

    #[test]
    fn pairs_map_one_character_to_another() {
        let stages = pairs("ab", "xy").unwrap_or_default();
        assert_eq!(stages.len(), 2);
        assert!(pairs("a-z", "A-Z").is_none());
        assert!(pairs("ab", "ba").is_none());
        assert!(pairs("ab", "x").is_none());
        assert!(pairs("aa", "xy").is_none());
        assert!(pairs("a", "a").is_none());
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
