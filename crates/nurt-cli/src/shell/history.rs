// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cli::shell::history
// Responsibility:   History of the lines of a session and the expansion of history references.
// Dependencies:     scan
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! History of the lines of a session and the expansion of history references.
//!
//! A line may refer to an earlier one: `!!` is the last line, `!$` its last
//! word, `!^` its first argument, `!*` its arguments, `!n` the line number `n`,
//! `!-n` the `n`th line back, `!prefix` the last line that starts with
//! `prefix`, `!?text?` the last line that contains `text`. A word designator
//! after a colon (`!-2:1`, `!!:2-3`, `!!:$`) selects words of the event. At
//! the start of a line `^old^new` repeats the last line with the first `old`
//! replaced by `new`. References are read only outside text and comments; a
//! backslash before `!` keeps it as it is.

use super::scan::{CodeChars, raw_words};

/// Lines that the session remembers.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct History {
    entries: Vec<String>,
}

/// Which words of an event a reference selects.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Words {
    All,
    Range(usize, Option<usize>),
    Last,
    Args,
}

/// Replaces the escapes of the history file of the line editor: a line break
/// inside an entry is stored as `<\n>`.
const FILE_NEWLINE: &str = "<\\n>";

impl History {
    /// Creates an empty history.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Reads the text of a history file of the line editor, one entry per
    /// line. Entries that start with `!` or `^` are left out, so that an
    /// earlier session cannot make `!!` refer to itself.
    #[must_use]
    pub fn from_file_text(text: &str) -> Self {
        let entries = text
            .lines()
            .map(|line| line.replace(FILE_NEWLINE, "\n"))
            .filter(|line| !line.trim().is_empty() && !line.starts_with(['!', '^']))
            .collect();
        Self { entries }
    }

    /// Remembers `line`; an empty line and a repetition of the last line are
    /// not remembered.
    pub fn push(&mut self, line: &str) {
        let line = line.trim();
        if line.is_empty() || self.entries.last().is_some_and(|last| last == line) {
            return;
        }
        self.entries.push(line.to_owned());
    }

    /// Number of remembered lines.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether no line is remembered.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The remembered lines, oldest first.
    #[must_use]
    pub fn entries(&self) -> &[String] {
        &self.entries
    }

    /// The line with the 1-based number `number`.
    #[must_use]
    pub fn get(&self, number: usize) -> Option<&str> {
        number
            .checked_sub(1)
            .and_then(|index| self.entries.get(index))
            .map(String::as_str)
    }

    /// The last line.
    #[must_use]
    pub fn last(&self) -> Option<&str> {
        self.entries.last().map(String::as_str)
    }

    /// The last `count` lines (all of them for `None`), each with its number.
    #[must_use]
    pub fn listing(&self, count: Option<usize>) -> String {
        let skip = count.map_or(0, |count| self.entries.len().saturating_sub(count));
        self.entries
            .iter()
            .enumerate()
            .skip(skip)
            .map(|(index, entry)| format!("{:>5}  {entry}", index + 1))
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Expands the history references of `line`.
    ///
    /// Returns `Ok(None)` when the line has no reference, and the expanded
    /// line otherwise.
    ///
    /// # Errors
    ///
    /// Returns the reason when a reference names an event that does not exist
    /// or a word that the event does not have.
    pub fn expand(&self, line: &str) -> Result<Option<String>, String> {
        if let Some(rest) = line.strip_prefix('^') {
            return self.quick_substitution(rest).map(Some);
        }
        let marks: Vec<(usize, char, bool)> = CodeChars::new(line).collect();
        let mut result = String::with_capacity(line.len());
        let mut changed = false;
        let mut at = 0;
        while let Some(&(offset, ch, code)) = marks.get(at) {
            let escaped = at
                .checked_sub(1)
                .and_then(|previous| marks.get(previous))
                .is_some_and(|mark| mark.1 == '\\');
            if ch == '!'
                && code
                && !escaped
                && let Some((text, used)) = self.reference(&line[offset + 1..])?
            {
                result.push_str(&text);
                changed = true;
                let resume = offset + 1 + used;
                while marks.get(at).is_some_and(|mark| mark.0 < resume) {
                    at += 1;
                }
                continue;
            }
            result.push(ch);
            at += 1;
        }
        Ok(changed.then_some(result))
    }

    fn quick_substitution(&self, rest: &str) -> Result<String, String> {
        let last = self
            .last()
            .ok_or_else(|| "^: there is no earlier line".to_owned())?;
        let (old, after) = rest
            .split_once('^')
            .ok_or_else(|| "^old^new needs the second `^`".to_owned())?;
        let (new, tail) = after.split_once('^').unwrap_or((after, ""));
        if old.is_empty() || !last.contains(old) {
            return Err(format!("^{old}^{new}: substitution failed"));
        }
        Ok(format!("{}{tail}", last.replacen(old, new, 1)))
    }

    /// Reads the reference that starts right after a `!`. Returns the text it
    /// stands for and the number of bytes it takes, or `None` when the `!` is
    /// not the start of a reference.
    fn reference(&self, rest: &str) -> Result<Option<(String, usize)>, String> {
        let Some(event) = self.event(rest)? else {
            return Ok(None);
        };
        let (designated, taken) = word_designator(&rest[event.used..]);
        let used = event.used + taken;
        let words = designated.or(event.words).unwrap_or(Words::All);
        select(&event.text, words)
            .map(|text| Some((text, used)))
            .ok_or_else(|| format!("!{}: the event has no such word", &rest[..used]))
    }

    /// Reads the event designator at the start of `rest`. The designators
    /// `$`, `^` and `*` stand for words of the last line.
    fn event(&self, rest: &str) -> Result<Option<Event>, String> {
        let Some(first) = rest.chars().next() else {
            return Ok(None);
        };
        let (found, used, words) = match first {
            '!' => (self.last(), 1, None),
            '$' => (self.last(), 1, Some(Words::Last)),
            '^' => (self.last(), 1, Some(Words::Range(1, Some(1)))),
            '*' => (self.last(), 1, Some(Words::Args)),
            '?' => {
                let body = &rest[1..];
                let end = body.find(['?', ' ', '\t']).unwrap_or(body.len());
                let used = 1 + end + usize::from(body[end..].starts_with('?'));
                (self.find_containing(&body[..end]), used, None)
            }
            '-' | '0'..='9' => match self.numbered(rest) {
                Some((found, used)) => (found, used, None),
                None => return Ok(None),
            },
            ch if is_prefix_char(ch) => {
                let end = rest
                    .find(|c: char| !is_prefix_char(c))
                    .unwrap_or(rest.len());
                (self.find_prefix(&rest[..end]), end, None)
            }
            _ => return Ok(None),
        };
        match found {
            Some(text) => Ok(Some(Event {
                text: text.to_owned(),
                used,
                words,
            })),
            None => Err(format!("!{}: event not found", &rest[..used])),
        }
    }

    /// Reads `n` or `-n` at the start of `rest`: the line and the bytes read.
    /// `None` when no number follows.
    fn numbered(&self, rest: &str) -> Option<(Option<&str>, usize)> {
        let (negative, digits) = match rest.strip_prefix('-') {
            Some(digits) => (true, digits),
            None => (false, rest),
        };
        let length = digits
            .find(|ch: char| !ch.is_ascii_digit())
            .unwrap_or(digits.len());
        let number: usize = digits[..length].parse().ok()?;
        let used = length + usize::from(negative);
        let found = if negative {
            self.len().checked_sub(number).and_then(|n| self.get(n + 1))
        } else {
            self.get(number)
        };
        Some((found, used))
    }

    fn find_prefix(&self, prefix: &str) -> Option<&str> {
        self.entries
            .iter()
            .rev()
            .find(|entry| entry.starts_with(prefix))
            .map(String::as_str)
    }

    fn find_containing(&self, text: &str) -> Option<&str> {
        self.entries
            .iter()
            .rev()
            .find(|entry| entry.contains(text))
            .map(String::as_str)
    }
}

/// An event that a reference names and the words it selects by itself.
struct Event {
    text: String,
    used: usize,
    words: Option<Words>,
}

/// Whether `ch` can be part of the prefix of `!prefix`.
fn is_prefix_char(ch: char) -> bool {
    ch.is_alphanumeric() || matches!(ch, '_' | '.' | '/' | '-')
}

/// Reads a word designator after an event: `:n`, `:^`, `:$`, `:*`, `:n-m` and
/// `:n-`. Returns the selection and the bytes it takes.
fn word_designator(rest: &str) -> (Option<Words>, usize) {
    let Some(spec) = rest.strip_prefix(':') else {
        return (None, 0);
    };
    let end = spec
        .find(|ch: char| !(ch.is_ascii_digit() || matches!(ch, '^' | '$' | '*' | '-')))
        .unwrap_or(spec.len());
    let spec = &spec[..end];
    let words = match spec {
        "" => return (None, 0),
        "^" => Some(Words::Range(1, Some(1))),
        "$" => Some(Words::Last),
        "*" => Some(Words::Args),
        other => parse_range(other),
    };
    match words {
        Some(words) => (Some(words), end + 1),
        None => (None, 0),
    }
}

fn parse_range(spec: &str) -> Option<Words> {
    match spec.split_once('-') {
        None => spec.parse().ok().map(|n| Words::Range(n, Some(n))),
        Some((from, "")) => from.parse().ok().map(|n| Words::Range(n, None)),
        Some((from, to)) => Some(Words::Range(from.parse().ok()?, Some(to.parse().ok()?))),
    }
}

/// The words of `event` that `words` selects, joined by single spaces.
fn select(event: &str, words: Words) -> Option<String> {
    let parts = raw_words(event);
    match words {
        Words::All => Some(event.to_owned()),
        Words::Last => parts.last().map(|word| (*word).to_owned()),
        Words::Args => Some(parts.get(1..).unwrap_or_default().join(" ")),
        Words::Range(from, to) => {
            let to = to.unwrap_or_else(|| parts.len().saturating_sub(1));
            if from > to {
                return None;
            }
            Some(parts.get(from..=to)?.join(" "))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn history() -> History {
        let mut history = History::new();
        history.push("list \"/srv\" glob: \"*.log\"");
        history.push("git.status");
        history.push("remove \"/tmp/a b\"");
        history
    }

    fn expanded(history: &History, line: &str) -> String {
        history.expand(line).unwrap().unwrap()
    }

    #[test]
    fn bang_bang_repeats_the_last_line() {
        assert_eq!(expanded(&history(), "!!"), "remove \"/tmp/a b\"");
        assert_eq!(
            expanded(&history(), "preview !!"),
            "preview remove \"/tmp/a b\""
        );
    }

    #[test]
    fn word_designators_select_words_of_the_event() {
        let history = history();
        assert_eq!(expanded(&history, "read !$"), "read \"/tmp/a b\"");
        assert_eq!(expanded(&history, "read !^"), "read \"/tmp/a b\"");
        assert_eq!(expanded(&history, "x !-3:*"), "x \"/srv\" glob: \"*.log\"");
        assert_eq!(expanded(&history, "x !!:0"), "x remove");
        assert_eq!(expanded(&history, "x !-3:1-2"), "x \"/srv\" glob:");
        assert_eq!(expanded(&history, "x !-3:2-"), "x glob: \"*.log\"");
    }

    #[test]
    fn events_are_found_by_number_offset_prefix_and_text() {
        let history = history();
        assert_eq!(expanded(&history, "!2"), "git.status");
        assert_eq!(expanded(&history, "!-3"), "list \"/srv\" glob: \"*.log\"");
        assert_eq!(expanded(&history, "!git"), "git.status");
        assert_eq!(
            expanded(&history, "!?glob?"),
            "list \"/srv\" glob: \"*.log\""
        );
    }

    #[test]
    fn missing_events_and_words_are_errors() {
        let history = history();
        assert!(
            history
                .expand("!9")
                .unwrap_err()
                .contains("event not found")
        );
        assert!(history.expand("!zzz").is_err());
        assert!(history.expand("!!:9").unwrap_err().contains("no such word"));
        assert!(History::new().expand("!!").is_err());
    }

    #[test]
    fn quick_substitution_replaces_the_first_match() {
        let history = history();
        assert_eq!(expanded(&history, "^a b^c d^"), "remove \"/tmp/c d\"");
        assert_eq!(expanded(&history, "^tmp^var"), "remove \"/var/a b\"");
        assert!(history.expand("^zzz^y").unwrap_err().contains("failed"));
        assert!(history.expand("^zzz").is_err());
    }

    #[test]
    fn text_comments_operators_and_escapes_are_left_alone() {
        let history = history();
        assert_eq!(history.expand("write \"/a\" text: \"hi!\"").unwrap(), None);
        assert_eq!(history.expand("filter x != 1").unwrap(), None);
        assert_eq!(history.expand("filter x !~ \"a\"").unwrap(), None);
        assert_eq!(history.expand("a # !!").unwrap(), None);
        assert_eq!(history.expand("a \\!!").unwrap(), None);
        assert_eq!(history.expand("a ! b").unwrap(), None);
        assert_eq!(history.expand("a !").unwrap(), None);
    }

    #[test]
    fn push_skips_empty_lines_and_repetitions() {
        let mut history = History::new();
        history.push("  ");
        history.push("a");
        history.push("a");
        history.push("b");
        assert_eq!(history.len(), 2);
        assert_eq!(history.listing(Some(1)), "    2  b");
        assert_eq!(history.get(1), Some("a"));
        assert_eq!(history.get(0), None);
    }

    #[test]
    fn file_text_is_read_without_self_references() {
        let history = History::from_file_text("a\n!!\n\n^x^y\nb<\\n>c\n");
        assert_eq!(history.entries(), ["a", "b\nc"]);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
