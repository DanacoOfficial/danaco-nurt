// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cli::shell::scan
// Responsibility:   Lexical scan of a program line: code characters, balance, stages and words.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Lexical scan of a program line.
//!
//! The interactive shell has to look into a line before the engine parses it:
//! to find the stages that aliases apply to, to find the `!` that starts a
//! history reference and to decide whether a line is complete. The scan knows
//! only the parts of the notation that decide these questions: double-quoted
//! text with escapes, raw text `r"…"`, comments that start with `#` and the
//! brackets `()`, `[]` and `{}`.

use std::str::CharIndices;

/// Separator of the stages of a pipeline.
pub const PIPE: &str = "|>";

/// Iterator over the characters of a line that tells for each one whether it
/// is code: outside text and outside a comment.
///
/// The quote characters themselves are not code.
#[derive(Debug, Clone)]
pub struct CodeChars<'a> {
    chars: CharIndices<'a>,
    in_string: bool,
    escaped: bool,
    raw: bool,
    in_comment: bool,
    previous: char,
}

impl<'a> CodeChars<'a> {
    /// Starts a scan of `text`.
    #[must_use]
    pub fn new(text: &'a str) -> Self {
        Self {
            chars: text.char_indices(),
            in_string: false,
            escaped: false,
            raw: false,
            in_comment: false,
            previous: ' ',
        }
    }

    /// Whether the scan has stopped inside a text.
    #[must_use]
    pub fn in_string(&self) -> bool {
        self.in_string
    }

    /// Handles the character inside a string.
    fn inside_string(&mut self, ch: char) {
        if self.escaped {
            self.escaped = false;
        } else if ch == '\\' && !self.raw {
            self.escaped = true;
        } else if ch == '"' {
            self.in_string = false;
        }
    }

    /// Handles the character outside a string.
    fn outside_string(&mut self, ch: char) -> bool {
        match ch {
            '"' => {
                self.in_string = true;
                self.raw = self.previous == 'r';
                false
            }
            '#' if self.previous.is_whitespace() => {
                self.in_comment = true;
                false
            }
            _ => true,
        }
    }
}

impl Iterator for CodeChars<'_> {
    type Item = (usize, char, bool);

    /// Returns the next scanned character with its context.
    fn next(&mut self) -> Option<Self::Item> {
        let (index, ch) = self.chars.next()?;
        let code = if self.in_comment {
            if ch == '\n' {
                self.in_comment = false;
            }
            false
        } else if self.in_string {
            self.inside_string(ch);
            false
        } else {
            self.outside_string(ch)
        };
        self.previous = ch;
        Some((index, ch, code))
    }
}

/// The byte offset right after the opening quote of the text that `head`
/// ends in, or `None` when `head` does not end inside a text.
#[must_use]
pub fn open_text_start(head: &str) -> Option<usize> {
    let mut scan = CodeChars::new(head);
    let mut start = None;
    let mut was_inside = false;
    while let Some((index, ch, _)) = scan.next() {
        let inside = scan.in_string();
        if inside && !was_inside {
            start = Some(index + ch.len_utf8());
        }
        was_inside = inside;
    }
    if was_inside { start } else { None }
}

/// How balanced a piece of text is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Balance {
    /// Opened brackets minus closed brackets.
    pub depth: i32,
    /// The text ends inside a quoted text.
    pub in_string: bool,
    /// The text ends with `|>` or with a backslash, so the statement goes on.
    pub continues: bool,
}

impl Balance {
    /// Whether more input is needed to complete the statement.
    #[must_use]
    pub fn is_incomplete(self) -> bool {
        self.depth > 0 || self.in_string || self.continues
    }
}

/// Measures the balance of `text`.
#[must_use]
pub fn balance(text: &str) -> Balance {
    let mut scan = CodeChars::new(text);
    let mut depth = 0;
    for (_, ch, code) in scan.by_ref() {
        if !code {
            continue;
        }
        match ch {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            _ => {}
        }
    }
    let code_end = last_code_text(text);
    Balance {
        depth,
        in_string: scan.in_string(),
        continues: code_end.ends_with(PIPE) || code_end.ends_with('\\'),
    }
}

/// The text without trailing white space and without the comment of its last
/// line.
fn last_code_text(text: &str) -> &str {
    let mut end = 0;
    for (index, ch, code) in CodeChars::new(text) {
        if code && !ch.is_whitespace() {
            end = index + ch.len_utf8();
        }
    }
    &text[..end]
}

/// Byte offsets at which a stage of the pipeline starts: the start of the
/// line and the end of every `|>` outside text and brackets.
#[must_use]
pub fn stage_starts(line: &str) -> Vec<usize> {
    let mut starts = vec![0];
    let mut depth = 0;
    let mut chars = CodeChars::new(line).peekable();
    while let Some((index, ch, code)) = chars.next() {
        if !code {
            continue;
        }
        match ch {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            '|' if depth == 0 && matches!(chars.peek(), Some((_, '>', true))) => {
                chars.next();
                starts.push(index + PIPE.len());
            }
            _ => {}
        }
    }
    starts
}

/// Splits `line` into words at white space outside text and brackets. The
/// words keep their quotes.
#[must_use]
pub fn raw_words(line: &str) -> Vec<&str> {
    let mut words = Vec::new();
    let mut start: Option<usize> = None;
    let mut depth = 0;
    let mut end = 0;
    for (index, ch, code) in CodeChars::new(line) {
        if code && depth == 0 && ch.is_whitespace() {
            if let Some(from) = start.take() {
                words.push(&line[from..end]);
            }
            continue;
        }
        if code {
            match ch {
                '(' | '[' | '{' => depth += 1,
                ')' | ']' | '}' => depth -= 1,
                _ => {}
            }
        }
        start.get_or_insert(index);
        end = index + ch.len_utf8();
    }
    if let Some(from) = start {
        words.push(&line[from..end]);
    }
    words
}

/// Removes the quotes of a word written as double-quoted text and resolves
/// its escapes; any other word is returned as it is.
#[must_use]
pub fn unquote(word: &str) -> String {
    let Some(inner) = word
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
    else {
        return word.to_owned();
    };
    let mut text = String::with_capacity(inner.len());
    let mut chars = inner.chars();
    while let Some(ch) = chars.next() {
        if ch != '\\' {
            text.push(ch);
            continue;
        }
        match chars.next() {
            Some('n') => text.push('\n'),
            Some('t') => text.push('\t'),
            Some(other) => text.push(other),
            None => text.push('\\'),
        }
    }
    text
}

/// Writes `text` as double-quoted text with the escapes that [`unquote`]
/// reads.
#[must_use]
pub fn quote(text: &str) -> String {
    let mut quoted = String::with_capacity(text.len() + 2);
    quoted.push('"');
    for ch in text.chars() {
        match ch {
            '"' => quoted.push_str("\\\""),
            '\\' => quoted.push_str("\\\\"),
            '\n' => quoted.push_str("\\n"),
            '\t' => quoted.push_str("\\t"),
            other => quoted.push(other),
        }
    }
    quoted.push('"');
    quoted
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Covers the case: code chars skip text and comments.
    #[test]
    fn code_chars_skip_text_and_comments() {
        let code: String = CodeChars::new("a \"b|>\" c # d|>\ne")
            .filter(|(_, _, code)| *code)
            .map(|(_, ch, _)| ch)
            .collect();
        assert_eq!(code, "a  c e");
    }

    /// Covers the case: raw text ignores the backslash.
    #[test]
    fn raw_text_ignores_the_backslash() {
        let balance = balance("find r\"C:\\logs\\\" glob: \"*\"");
        assert!(!balance.is_incomplete());
    }

    /// Covers the case: the start of an open text is found.
    #[test]
    fn the_start_of_an_open_text_is_found() {
        assert_eq!(open_text_start("list \"/sr"), Some(6));
        assert_eq!(open_text_start("list \"/srv\" \"a"), Some(13));
        assert_eq!(open_text_start("list \"/srv\" "), None);
        assert_eq!(open_text_start("write \"a\\\"b"), Some(7));
        assert_eq!(open_text_start(""), None);
    }

    /// Covers the case: open bracket text and pipe are incomplete.
    #[test]
    fn open_bracket_text_and_pipe_are_incomplete() {
        assert!(balance("define f() {").is_incomplete());
        assert!(balance("write \"a").is_incomplete());
        assert!(balance("list \"/a\" |>").is_incomplete());
        assert!(balance("list \"/a\" \\").is_incomplete());
        assert!(!balance("list \"/a\" # |>").is_incomplete());
        assert!(!balance("when x { list \"/a\" }").is_incomplete());
    }

    /// Covers the case: stages start after every top level pipe.
    #[test]
    fn stages_start_after_every_top_level_pipe() {
        let line = "list \"/a|>b\" |> filter size > 1 |> count";
        let starts = stage_starts(line);
        assert_eq!(starts.len(), 3);
        assert_eq!(&line[starts[1]..starts[1] + 7], " filter");
        assert_eq!(stage_starts("each (a |> b) as x { c |> d }").len(), 1);
    }

    /// Covers the case: raw words keep quotes and brackets.
    #[test]
    fn raw_words_keep_quotes_and_brackets() {
        assert_eq!(
            raw_words("run [\"git\", \"log\"] cwd: \"/a b\"  x"),
            ["run", "[\"git\", \"log\"]", "cwd:", "\"/a b\"", "x"]
        );
        assert!(raw_words("   ").is_empty());
    }

    /// Covers the case: quote and unquote are inverse.
    #[test]
    fn quote_and_unquote_are_inverse() {
        let text = "a \"b\" \\ c\nd\te";
        assert_eq!(unquote(&quote(text)), text);
        assert_eq!(unquote("plain"), "plain");
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
