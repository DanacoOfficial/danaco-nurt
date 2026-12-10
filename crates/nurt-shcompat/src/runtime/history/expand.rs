// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-shcompat::runtime::history::expand
// Responsibility:   History expansion: events, word designators and modifiers.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! History expansion as the history library of bash does it: the events `!!`,
//! `!n`, `!-n`, `!string`, `!?string?` and `!#`, the quick substitution
//! `^old^new^`, the word designators and the modifiers.

/// The characters that start the references: the expansion character, the
/// character of the quick substitution and the character of comments; they are
/// the three characters of `histchars`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Characters {
    /// The character that starts an event, `!` by default.
    pub(crate) event: char,
    /// The character of the quick substitution, `^` by default.
    pub(crate) substitution: char,
    /// The character that starts a comment, `#` by default; `None` when
    /// `histchars` has only two characters.
    pub(crate) comment: Option<char>,
}

impl Default for Characters {
    /// Returns the default characters of the history expansion.
    fn default() -> Self {
        Self {
            event: '!',
            substitution: '^',
            comment: Some('#'),
        }
    }
}

/// The result of the expansion of a line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Outcome {
    /// The line has no reference.
    Unchanged,
    /// The line changed; it runs after it is shown.
    Changed(String),
    /// The line changed and ends with `:p`: it is shown, kept in the history
    /// and not run.
    Print(String),
    /// A reference found nothing; the message is `text: reason`.
    Error(String),
}

/// What the parser of a reference found.
struct Reference {
    /// The text that replaces the reference.
    text: String,
    /// The number of characters that the reference took.
    used: usize,
    /// Set by the modifier `p`.
    print: bool,
}

/// State kept between the references of one line.
#[derive(Default)]
struct Memory {
    /// The text of the last `!?string?` search.
    search: String,
    /// The last `old` and `new` of `:s`.
    substitution: Option<(String, String)>,
}

/// Splits a line into the words that the word designators count, as the history
/// library does: at blanks, with the operators `;`, `&`, `|`, `<`, `>`, `(`
/// and `)` as words of their own and quotes and substitutions kept whole.
pub(crate) fn tokenize(line: &str) -> Vec<String> {
    let chars: Vec<char> = line.chars().collect();
    let mut words = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        while matches!(chars.get(i), Some(' ' | '\t' | '\n')) {
            i += 1;
        }
        if i >= chars.len() {
            break;
        }
        let start = i;
        i = word_end(&chars, i);
        words.push(
            chars
                .get(start..i.min(chars.len()))
                .unwrap_or_default()
                .iter()
                .collect(),
        );
    }
    words
}

/// Returns the character at `index`, or NUL when the index is out of range.
fn char_at(chars: &[char], index: usize) -> char {
    chars.get(index).copied().unwrap_or_default()
}

/// Returns the characters from `from` up to `to` as text, or an empty text when the range is invalid.
fn slice_text(chars: &[char], from: usize, to: usize) -> String {
    chars.get(from..to).unwrap_or_default().iter().collect()
}

/// Returns the index after the word or the operator that starts at `from`.
fn word_end(chars: &[char], from: usize) -> usize {
    let c = char_at(chars, from);
    if matches!(c, '(' | ')') {
        return from + 1;
    }
    if !matches!(c, '<' | '>' | ';' | '&' | '|' | '$') {
        return scan_word(chars, from);
    }
    let next = chars.get(from + 1).copied();
    let doubled = (next == Some(c) && c != '$')
        || (next == Some('&') && matches!(c, '<' | '>'))
        || (next == Some('>') && c == '&')
        || (next == Some('|') && c == '>');
    if doubled {
        from + 2
    } else if next == Some('(') && matches!(c, '$' | '<' | '>') {
        skip_group(chars, from + 2)
    } else if c == '$' {
        scan_word(chars, from)
    } else {
        from + 1
    }
}

/// Skips to the character after the `)` that closes a group opened before
/// `from`.
fn skip_group(chars: &[char], from: usize) -> usize {
    let mut depth = 1;
    let mut i = from;
    while i < chars.len() && depth > 0 {
        match char_at(chars, i) {
            '(' => depth += 1,
            ')' => depth -= 1,
            '\\' => i += 1,
            _ => {}
        }
        i += 1;
    }
    i.min(chars.len())
}

/// Scans an ordinary word that starts at `from`; returns the index after it.
fn scan_word(chars: &[char], from: usize) -> usize {
    let mut i = from;
    while i < chars.len() {
        match char_at(chars, i) {
            ' ' | '\t' | '\n' | ';' | '&' | '|' | '<' | '>' | '(' | ')' => break,
            '\\' => i += 2,
            '\'' | '"' | '`' => {
                let quote = char_at(chars, i);
                i += 1;
                while i < chars.len() && char_at(chars, i) != quote {
                    if char_at(chars, i) == '\\' && quote != '\'' {
                        i += 1;
                    }
                    i += 1;
                }
                i += 1;
            }
            '$' if chars.get(i + 1) == Some(&'(') => {
                i = skip_group(chars, i + 2);
            }
            _ => i += 1,
        }
    }
    i.min(chars.len())
}

/// Quotes text in single quotes.
fn single_quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', "'\\''"))
}

/// Expands the references of `line` against `history`, the texts of the
/// entries from the oldest to the newest.
pub(crate) fn expand(line: &str, history: &[String], base: usize, chars: Characters) -> Outcome {
    let line: String = match line.chars().next() {
        Some(first) if first == chars.substitution => {
            format!("{}{}:s{}", chars.event, chars.event, line)
        }
        _ => line.to_owned(),
    };
    let input: Vec<char> = line.chars().collect();
    let mut out = String::new();
    let mut memory = Memory::default();
    let mut changed = false;
    let mut print = false;
    let mut quote: Option<char> = None;
    let mut i = 0;
    while let Some(&c) = input.get(i) {
        if c == '\\' && i + 1 < input.len() {
            out.push(c);
            out.push(char_at(&input, i + 1));
            i += 2;
            continue;
        }
        if let Some(comment) = chars.comment
            && c == comment
            && quote.is_none()
            && (i == 0 || char_at(&input, i - 1).is_whitespace())
        {
            out.extend(input.get(i..).unwrap_or_default());
            break;
        }
        match (c, quote) {
            ('\'', None) => {
                quote = Some('\'');
                out.push(c);
                i += 1;
                continue;
            }
            ('\'', Some('\'')) => {
                quote = None;
                out.push(c);
                i += 1;
                continue;
            }
            ('"', None) => {
                quote = Some('"');
                out.push(c);
                i += 1;
                continue;
            }
            ('"', Some('"')) => {
                quote = None;
                out.push(c);
                i += 1;
                continue;
            }
            (_, Some('\'')) => {
                out.push(c);
                i += 1;
                continue;
            }
            _ => {}
        }
        if c != chars.event || inhibited(&input, i) {
            out.push(c);
            i += 1;
            continue;
        }
        match reference(&input, i, history, base, &out, &mut memory, chars) {
            Ok(Some(found)) => {
                out.push_str(&found.text);
                print |= found.print;
                changed = true;
                i += found.used;
            }
            Ok(None) => {
                out.push(c);
                i += 1;
            }
            Err(message) => return Outcome::Error(message),
        }
    }
    if !changed {
        Outcome::Unchanged
    } else if print {
        Outcome::Print(out)
    } else {
        Outcome::Changed(out)
    }
}

/// Returns whether the event character at `index` must stay as it is: before a
/// blank, `=` or `(`, at the end, after `$` or `${`, or as the first character
/// of a bracket expression.
fn inhibited(input: &[char], index: usize) -> bool {
    match input.get(index + 1) {
        None | Some(' ' | '\t' | '\n' | '=' | '(') => return true,
        _ => {}
    }
    if index > 0 && char_at(input, index - 1) == '$' {
        return true;
    }
    if index > 1 && char_at(input, index - 1) == '{' && char_at(input, index - 2) == '$' {
        return true;
    }
    if index > 0
        && char_at(input, index - 1) == '['
        && input.get(index + 1..).unwrap_or_default().contains(&']')
    {
        return true;
    }
    false
}

/// Parses the reference that starts at `start` (the event character).
fn reference(
    input: &[char],
    start: usize,
    history: &[String],
    base: usize,
    output: &str,
    memory: &mut Memory,
    chars: Characters,
) -> Result<Option<Reference>, String> {
    let mut i = start + 1;
    let event_text: String;
    let delimiter = |c: char| {
        matches!(
            c,
            ' ' | '\t' | '\n' | ';' | '&' | '(' | ')' | '|' | '<' | '>'
        )
    };
    match char_at(input, i) {
        c if c == chars.event => {
            let Some(last) = history.last() else {
                return Err(format!("{}{}: event not found", chars.event, chars.event));
            };
            event_text = last.clone();
            i += 1;
        }
        '#' => {
            event_text = output.to_owned();
            i += 1;
        }
        '-' | '0'..='9' => {
            let negative = char_at(input, i) == '-';
            let mut j = i + usize::from(negative);
            let digits_start = j;
            while char_at(input, j).is_ascii_digit() {
                j += 1;
            }
            if j == digits_start {
                // `!-` followed by no digits is a designator, not an event.
                return designator_only(input, start, history, memory, chars);
            }
            let digits = slice_text(input, digits_start, j);
            let number: usize = digits.parse().unwrap_or(usize::MAX);
            let index = if negative {
                history.len().checked_sub(number)
            } else {
                number.checked_sub(base)
            };
            let text = slice_text(input, start + 1, j);
            match index.and_then(|index| history.get(index)) {
                Some(line) => event_text = line.clone(),
                None => return Err(format!("{}{text}: event not found", chars.event)),
            }
            i = j;
        }
        '?' => {
            let mut j = i + 1;
            while j < input.len() && !matches!(char_at(input, j), '?' | '\n') {
                j += 1;
            }
            let needle = slice_text(input, i + 1, j);
            let closed = input.get(j) == Some(&'?');
            let needle = if needle.is_empty() {
                memory.search.clone()
            } else {
                needle
            };
            let found = history.iter().rev().find(|line| line.contains(&needle));
            let shown = slice_text(input, start + 1, if closed { j + 1 } else { j });
            match found {
                Some(line) => {
                    memory.search = needle;
                    event_text = line.clone();
                }
                None => return Err(format!("{}{shown}: event not found", chars.event)),
            }
            i = if closed { j + 1 } else { j };
        }
        '^' | '$' | '*' | '%' | ':' => {
            return designator_only(input, start, history, memory, chars);
        }
        _ => {
            let mut j = i;
            while let Some(&c) = input.get(j)
                && !delimiter(c)
                && c != ':'
            {
                j += 1;
            }
            let prefix = slice_text(input, i, j);
            match history.iter().rev().find(|line| line.starts_with(&prefix)) {
                Some(line) => event_text = line.clone(),
                None => return Err(format!("{}{prefix}: event not found", chars.event)),
            }
            i = j;
        }
    }
    finish(input, start, i, &event_text, memory)
}

/// Handles a designator that follows the event character directly, which
/// refers to the previous line: `!$`, `!^`, `!*`, `!%`, `!:n`.
fn designator_only(
    input: &[char],
    start: usize,
    history: &[String],
    memory: &mut Memory,
    chars: Characters,
) -> Result<Option<Reference>, String> {
    let Some(last) = history.last() else {
        let text = slice_text(input, start + 1, input.len().min(start + 2));
        return Err(format!("{}{text}: event not found", chars.event));
    };
    finish(input, start, start + 1, &last.clone(), memory)
}

/// Reads the word designator and the modifiers that follow an event and builds
/// the replacement.
fn finish(
    input: &[char],
    start: usize,
    event_end: usize,
    event_text: &str,
    memory: &mut Memory,
) -> Result<Option<Reference>, String> {
    let words = tokenize(event_text);
    let mut i = event_end;
    let mut selected = event_text.to_owned();
    let spec_start = i;
    let has_colon = input.get(i) == Some(&':');
    let direct = matches!(input.get(i), Some('^' | '$' | '*' | '%'))
        || (input.get(i) == Some(&'-') && input.get(i + 1).is_some_and(char::is_ascii_digit));
    if has_colon || direct {
        let mut j = i + usize::from(has_colon);
        let designator_start = j;
        let parsed = parse_designator(input, &mut j, words.len(), &memory.search, &words);
        match parsed {
            Designator::Words(first, last) => {
                if first > last || last >= words.len().max(1) && !words.is_empty() {
                    let spec = slice_text(input, spec_start, j);
                    return Err(format!("{spec}: bad word specifier"));
                }
                selected = words
                    .get(first..=last)
                    .map(|s| s.join(" "))
                    .unwrap_or_default();
                i = j;
            }
            Designator::Empty => {
                selected = String::new();
                i = j;
            }
            Designator::None => {
                // A colon that is not followed by a designator starts the
                // modifiers; nothing is selected.
                if !has_colon
                    || !matches!(input.get(designator_start), Some(c) if "htreqxsgG&pau".contains(*c))
                {
                    let spec = slice_text(input, spec_start, j.max(spec_start + 1));
                    return Err(format!("{spec}: bad word specifier"));
                }
                i = designator_start - 1;
            }
            Designator::Bad => {
                let spec = slice_text(input, spec_start, j.min(input.len()));
                return Err(format!("{spec}: bad word specifier"));
            }
        }
    }
    let mut print = false;
    while input.get(i) == Some(&':') {
        let mut j = i + 1;
        let mut global = false;
        if matches!(input.get(j), Some('g' | 'a')) {
            global = true;
            j += 1;
        }
        let Some(&modifier) = input.get(j) else {
            break;
        };
        let spec_text = |end: usize| -> String { slice_text(input, i, end.min(input.len())) };
        match modifier {
            'p' => {
                print = true;
                j += 1;
            }
            'h' => {
                selected = apply_words(&selected, global, |word| match word.rfind('/') {
                    Some(slash) => word[..slash].to_owned(),
                    None => word.to_owned(),
                });
                j += 1;
            }
            't' => {
                selected = apply_words(&selected, global, |word| match word.rfind('/') {
                    Some(slash) => word[slash + 1..].to_owned(),
                    None => word.to_owned(),
                });
                j += 1;
            }
            'r' => {
                selected = apply_words(&selected, global, |word| {
                    match (word.rfind('.'), word.rfind('/')) {
                        (Some(dot), Some(slash)) if dot < slash => word.to_owned(),
                        (Some(dot), _) => word[..dot].to_owned(),
                        _ => word.to_owned(),
                    }
                });
                j += 1;
            }
            'e' => {
                selected = apply_words(&selected, global, |word| {
                    match (word.rfind('.'), word.rfind('/')) {
                        (Some(dot), Some(slash)) if dot < slash => word.to_owned(),
                        (Some(dot), _) => word[dot..].to_owned(),
                        _ => String::new(),
                    }
                });
                j += 1;
            }
            'q' => {
                selected = single_quote(&selected);
                j += 1;
            }
            'x' => {
                selected = tokenize_blanks(&selected)
                    .iter()
                    .map(|word| single_quote(word))
                    .collect::<Vec<_>>()
                    .join(" ");
                j += 1;
            }
            's' | '&' | 'G' => {
                let global = global || modifier == 'G';
                let mut k = j;
                let (old, new) =
                    if modifier == 's' || (modifier == 'G' && input.get(j + 1) == Some(&'s')) {
                        if modifier == 'G' {
                            k += 1;
                        }
                        let Some(&delimiter) = input.get(k + 1) else {
                            return Err(format!("{}: substitution failed", spec_text(k + 1)));
                        };
                        let (old, after_old) = read_until(input, k + 2, delimiter);
                        let (new, after_new) = read_until(input, after_old, delimiter);
                        k = after_new;
                        let old = if old.is_empty() {
                            memory
                                .substitution
                                .as_ref()
                                .map(|(old, _)| old.clone())
                                .unwrap_or_else(|| memory.search.clone())
                        } else {
                            old
                        };
                        let new = expand_ampersand(&new, &old);
                        memory.substitution = Some((old.clone(), new.clone()));
                        (old, new)
                    } else {
                        k = j + 1;
                        match memory.substitution.clone() {
                            Some(pair) => pair,
                            None => return Err(format!("{}: substitution failed", spec_text(k))),
                        }
                    };
                if old.is_empty() || !selected.contains(&old) {
                    return Err(format!("{}: substitution failed", spec_text(k)));
                }
                selected = if global {
                    selected.replace(&old, &new)
                } else {
                    selected.replacen(&old, &new, 1)
                };
                j = k;
            }
            _ => break,
        }
        i = j;
    }
    Ok(Some(Reference {
        text: selected,
        used: i - start,
        print,
    }))
}

/// Applies `change` to the whole text, or to each word of it when `global`.
fn apply_words(text: &str, global: bool, change: impl Fn(&str) -> String) -> String {
    if global {
        text.split(' ').map(&change).collect::<Vec<_>>().join(" ")
    } else {
        change(text)
    }
}

/// Splits at blanks only.
fn tokenize_blanks(text: &str) -> Vec<String> {
    text.split_whitespace().map(str::to_owned).collect()
}

/// Reads from `from` to the next unescaped `delimiter`; returns the text and
/// the index after the delimiter (or the end of input).
fn read_until(input: &[char], from: usize, delimiter: char) -> (String, usize) {
    let mut text = String::new();
    let mut i = from;
    while let Some(&c) = input.get(i)
        && c != delimiter
    {
        if c == '\\' && input.get(i + 1) == Some(&delimiter) {
            i += 1;
        }
        text.push(char_at(input, i));
        i += 1;
    }
    (text, (i + 1).min(input.len().max(i)))
}

/// Replaces `&` in the new text by the old text; `\&` stays an ampersand.
fn expand_ampersand(new: &str, old: &str) -> String {
    let mut out = String::new();
    let mut chars = new.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => match chars.next() {
                Some('&') => out.push('&'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            },
            '&' => out.push_str(old),
            other => out.push(other),
        }
    }
    out
}

/// A parsed word designator.
enum Designator {
    /// The words from the first to the last index, inclusive.
    Words(usize, usize),
    /// A designator that selects no word: `*` on a line of one word.
    Empty,
    /// No designator at this place.
    None,
    /// A designator that names words that do not exist.
    Bad,
}

/// Reads a word designator at `*at` and moves `*at` after it.
fn parse_designator(
    input: &[char],
    at: &mut usize,
    count: usize,
    search: &str,
    words: &[String],
) -> Designator {
    let last = count.saturating_sub(1);
    let Some(&c) = input.get(*at) else {
        return Designator::None;
    };
    match c {
        '^' => {
            *at += 1;
            if count > 1 {
                Designator::Words(1, 1)
            } else {
                Designator::Bad
            }
        }
        '$' => {
            *at += 1;
            Designator::Words(last, last)
        }
        '*' => {
            *at += 1;
            if count > 1 {
                Designator::Words(1, last)
            } else {
                Designator::Empty
            }
        }
        '%' => {
            *at += 1;
            match words
                .iter()
                .position(|word| !search.is_empty() && word.contains(search))
            {
                Some(index) => Designator::Words(index, index),
                None => Designator::Bad,
            }
        }
        '0'..='9' | '-' => {
            let mut j = *at;
            let first = if c == '-' {
                0
            } else {
                let mut value = 0usize;
                while let Some(&digit) = input.get(j)
                    && digit.is_ascii_digit()
                {
                    value = value
                        .saturating_mul(10)
                        .saturating_add(digit as usize - '0' as usize);
                    j += 1;
                }
                value
            };
            let mut end = first;
            if input.get(j) == Some(&'-') {
                j += 1;
                if input.get(j) == Some(&'$') {
                    j += 1;
                    end = last;
                } else if input.get(j).is_some_and(char::is_ascii_digit) {
                    let mut value = 0usize;
                    while let Some(&digit) = input.get(j)
                        && digit.is_ascii_digit()
                    {
                        value = value
                            .saturating_mul(10)
                            .saturating_add(digit as usize - '0' as usize);
                        j += 1;
                    }
                    end = value;
                } else {
                    // `x-` means every word from x up to the one before the last.
                    *at = j;
                    if first > last {
                        return Designator::Bad;
                    }
                    return if last == 0 || first > last - 1 {
                        Designator::Empty
                    } else {
                        Designator::Words(first, last - 1)
                    };
                }
            } else if input.get(j) == Some(&'*') {
                j += 1;
                end = last;
            }
            *at = j;
            if first > last || end > last {
                Designator::Bad
            } else {
                Designator::Words(first, end)
            }
        }
        _ => Designator::None,
    }
}

#[cfg(test)]
mod tests {
    use super::{Characters, Outcome, expand, tokenize};

    /// Converts the lines to the past history for the tests.
    fn past(lines: &[&str]) -> Vec<String> {
        lines.iter().map(|line| (*line).to_owned()).collect()
    }

    /// Expands the line against the past lines for the tests.
    fn run(line: &str, lines: &[&str]) -> Outcome {
        expand(line, &past(lines), 1, Characters::default())
    }

    /// Covers the case: tokenizes like the history library.
    #[test]
    fn tokenizes_like_the_history_library() {
        assert_eq!(tokenize("a b;c"), ["a", "b", ";", "c"]);
        assert_eq!(tokenize("echo 'a b' \"c d\""), ["echo", "'a b'", "\"c d\""]);
        assert_eq!(tokenize("x >> y && z"), ["x", ">>", "y", "&&", "z"]);
    }

    /// Covers the case: expands events.
    #[test]
    fn expands_events() {
        let lines = ["ls -l /tmp", "echo one two", "make all"];
        assert_eq!(run("!!", &lines), Outcome::Changed("make all".to_owned()));
        assert_eq!(
            run("sudo !!", &lines),
            Outcome::Changed("sudo make all".to_owned())
        );
        assert_eq!(
            run("echo !$", &lines),
            Outcome::Changed("echo all".to_owned())
        );
        assert_eq!(
            run("!2", &lines),
            Outcome::Changed("echo one two".to_owned())
        );
        assert_eq!(
            run("!-3", &lines),
            Outcome::Changed("ls -l /tmp".to_owned())
        );
        assert_eq!(
            run("!ec", &lines),
            Outcome::Changed("echo one two".to_owned())
        );
        assert_eq!(
            run("!?one?", &lines),
            Outcome::Changed("echo one two".to_owned())
        );
        assert_eq!(
            run("^all^clean", &lines),
            Outcome::Changed("make clean".to_owned())
        );
        assert_eq!(
            run("echo !*", &lines),
            Outcome::Changed("echo all".to_owned())
        );
    }

    /// Covers the case: applies modifiers.
    #[test]
    fn applies_modifiers() {
        let lines = ["echo a/b.txt"];
        assert_eq!(
            run("echo !$:h", &lines),
            Outcome::Changed("echo a".to_owned())
        );
        assert_eq!(
            run("echo !$:t", &lines),
            Outcome::Changed("echo b.txt".to_owned())
        );
        assert_eq!(
            run("echo !$:r", &lines),
            Outcome::Changed("echo a/b".to_owned())
        );
        assert_eq!(
            run("echo !$:e", &lines),
            Outcome::Changed("echo .txt".to_owned())
        );
        assert_eq!(
            run("!!:p", &lines),
            Outcome::Print("echo a/b.txt".to_owned())
        );
    }

    /// Covers the case: leaves quoted and plain marks.
    #[test]
    fn leaves_quoted_and_plain_marks() {
        let lines = ["ls"];
        assert_eq!(run("echo 'a!!'", &lines), Outcome::Unchanged);
        assert_eq!(run("echo a! b", &lines), Outcome::Unchanged);
        assert_eq!(run("echo \\!!", &lines), Outcome::Unchanged);
        assert!(matches!(run("!zzz", &lines), Outcome::Error(_)));
        assert!(matches!(run("!!", &[]), Outcome::Error(_)));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
