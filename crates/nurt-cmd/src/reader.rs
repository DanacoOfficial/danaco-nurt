// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cmd::reader
// Responsibility:   Phase 0 of cmd.exe: logical lines of a batch file and the index of its labels.
// Dependencies:     encoding
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Phase 0 of `cmd.exe`: logical lines of a batch file and the index of its
//! labels.
//!
//! The reader decodes the bytes of a batch file in the code page of the
//! console, splits them into physical lines (LF, with a CR before it
//! removed; the text after the first Ctrl+Z is ignored) and joins physical
//! lines into logical lines:
//!
//! * A physical line that ends with an unescaped `^` outside double quotes
//!   continues on the next line. The caret stays in the logical line and
//!   escapes the first character of the next line, which is the behaviour
//!   of `cmd.exe`: `echo a^` followed by `&echo b` prints `a&echo b`. A
//!   blank line after a continuation caret ends the logical line.
//! * A line that opens a block with `(` at the position of a command
//!   continues until the matching `)`. Physical lines of a block are
//!   separated by `\n` in the logical line. Parentheses count by the rules
//!   of `cmd.exe`: `(` opens a block only where a command may start, `)`
//!   closes the innermost open block wherever it is not quoted or escaped,
//!   the set of a `for` command and the condition of an `if` command do not
//!   count, and the text after `rem` and the lines that start with `:` are
//!   ignored.
//!
//! A logical line that starts with `:` followed by a name is a label; lines
//! that start with `::` are comments and are not indexed.

use crate::encoding;

/// Characters that end the name of a command.
const WORD_DELIMITERS: &[char] = &[
    ' ', '\t', ',', ';', '=', '(', ')', '&', '|', '<', '>', '^', '"',
];

/// One logical line of a batch file: a command line, or a block of lines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogicalLine {
    /// Number of the first physical line, counted from 1.
    pub first_line: usize,
    /// Number of the last physical line, counted from 1.
    pub last_line: usize,
    /// Text of the line. Physical lines of a block are separated by `\n`;
    /// the text never ends with a line terminator.
    pub text: String,
}

/// A label of a batch file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Label {
    /// Name of the label as written, without the colon.
    pub name: String,
    /// Index of the logical line that holds the label.
    pub line: usize,
}

/// Index of the labels of a batch file. The first definition of a name
/// wins, and names are compared without regard to case.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LabelIndex {
    labels: Vec<Label>,
}

impl LabelIndex {
    /// Index of the logical line of the label `name` (without the colon).
    ///
    /// # Examples
    ///
    /// ```
    /// let script = nurt_cmd::reader::read_text("echo a\n:Done\necho b\n");
    /// assert_eq!(script.labels().find("done"), Some(1));
    /// assert_eq!(script.labels().find("missing"), None);
    /// ```
    /// The example shows the use of `find`.
    #[must_use]
    pub fn find(&self, name: &str) -> Option<usize> {
        let wanted = name.to_uppercase();
        self.labels
            .iter()
            .find(|label| label.name.to_uppercase() == wanted)
            .map(|label| label.line)
    }

    /// All labels in the order of the file.
    pub fn iter(&self) -> impl Iterator<Item = &Label> {
        self.labels.iter()
    }

    /// Number of labels.
    #[must_use]
    pub fn len(&self) -> usize {
        self.labels.len()
    }

    /// Whether the file has no label.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.labels.is_empty()
    }
}

/// A batch file read by phase 0: its logical lines and its labels.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Script {
    lines: Vec<LogicalLine>,
    labels: LabelIndex,
}

impl Script {
    /// Logical lines in the order of the file.
    #[must_use]
    pub fn lines(&self) -> &[LogicalLine] {
        &self.lines
    }

    /// Logical line number `index`, counted from 0.
    #[must_use]
    pub fn line(&self, index: usize) -> Option<&LogicalLine> {
        self.lines.get(index)
    }

    /// Number of logical lines.
    #[must_use]
    pub fn len(&self) -> usize {
        self.lines.len()
    }

    /// Whether the file has no line.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    /// Index of the labels.
    #[must_use]
    pub fn labels(&self) -> &LabelIndex {
        &self.labels
    }
}

/// Reads a batch file from `bytes`, decoded in `code_page`.
///
/// # Examples
///
/// ```
/// let script = nurt_cmd::reader::read_bytes(b"@echo off\r\necho hi\r\n", 437);
/// assert_eq!(script.len(), 2);
/// assert_eq!(script.lines()[1].text, "echo hi");
/// ```
/// The example shows the use of `read_bytes`.
#[must_use]
pub fn read_bytes(bytes: &[u8], code_page: u16) -> Script {
    read_text(&encoding::decode(bytes, code_page))
}

/// Reads a batch file from decoded text.
///
/// # Examples
///
/// ```
/// let script = nurt_cmd::reader::read_text("if 1==1 (\n  echo a\n)\necho b");
/// assert_eq!(script.len(), 2);
/// assert_eq!(script.lines()[0].text, "if 1==1 (\n  echo a\n)");
/// ```
/// The example shows the use of `read_text`.
#[must_use]
pub fn read_text(text: &str) -> Script {
    let physical = physical_lines(text);
    let mut lines = Vec::new();
    let mut index = 0;
    while index < physical.len() {
        let first_line = index + 1;
        let (joined, next) = join_logical_line(&physical, index);
        lines.push(LogicalLine {
            first_line,
            last_line: next,
            text: joined,
        });
        index = next;
    }
    let labels = index_labels(&lines);
    Script { lines, labels }
}

/// Physical lines of `text`: split at LF, CR before LF removed, the text
/// after Ctrl+Z dropped, and no empty last line for a final terminator.
fn physical_lines(text: &str) -> Vec<&str> {
    let text = text.split('\u{1a}').next().unwrap_or_default();
    let mut lines: Vec<&str> = text.split('\n').collect();
    if lines.last() == Some(&"") {
        lines.pop();
    }
    lines
        .into_iter()
        .map(|line| line.strip_suffix('\r').unwrap_or(line))
        .collect()
}

/// Joins the physical lines from `start` into one logical line. Returns the
/// text and the index of the first physical line after it.
fn join_logical_line(physical: &[&str], start: usize) -> (String, usize) {
    let mut scanner = BlockScanner::default();
    let mut joined = String::new();
    let mut index = start;
    let mut continued = false;
    while let Some(&line) = physical.get(index) {
        index += 1;
        if continued && line.is_empty() {
            joined.pop();
            continued = false;
        } else {
            joined.push_str(line);
            continued = scanner.scan_line(line, continued);
            if continued && index >= physical.len() {
                joined.pop();
                continued = false;
            }
        }
        if continued {
            continue;
        }
        if scanner.depth > 0 && index < physical.len() {
            joined.push('\n');
            continue;
        }
        break;
    }
    (joined, index)
}

/// Builds the index of the labels of `lines`.
fn index_labels(lines: &[LogicalLine]) -> LabelIndex {
    let mut index = LabelIndex::default();
    for (position, line) in lines.iter().enumerate() {
        let Some(name) = label_name(&line.text) else {
            continue;
        };
        if index.find(name).is_none() {
            index.labels.push(Label {
                name: name.to_owned(),
                line: position,
            });
        }
    }
    index
}

/// Name of the label that `text` defines, if it defines one.
fn label_name(text: &str) -> Option<&str> {
    let rest = text.trim_start_matches([' ', '\t']).strip_prefix(':')?;
    if rest.starts_with(':') {
        return None;
    }
    let end = rest
        .find(|c: char| c.is_whitespace() || matches!(c, ',' | ';' | '='))
        .unwrap_or(rest.len());
    let name = &rest[..end];
    if name.is_empty() { None } else { Some(name) }
}

/// Position in one physical line while the nesting of blocks is counted.
struct Cursor {
    chars: Vec<char>,
    pos: usize,
    in_quote: bool,
    at_start: bool,
    after_close: bool,
    ended_with_caret: bool,
}

impl Cursor {
    /// Returns the current character without consuming it.
    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    /// Skips the spaces and tabs.
    fn skip_blanks(&mut self) {
        while matches!(self.peek(), Some(' ' | '\t')) {
            self.pos += 1;
        }
    }

    /// The word at the cursor in lower case, without moving the cursor.
    fn peek_word_lower(&self) -> String {
        self.chars
            .get(self.pos..)
            .unwrap_or_default()
            .iter()
            .take_while(|c| !WORD_DELIMITERS.contains(c))
            .collect::<String>()
            .to_ascii_lowercase()
    }

    /// Consumes the word at the cursor (at least one character).
    fn read_word(&mut self) -> String {
        let word = self.peek_word_lower();
        self.pos += word.chars().count().max(1);
        word
    }

    /// Reports whether the text at the cursor starts with an equals sign.
    fn starts_with_equals(&self) -> bool {
        self.peek() == Some('=') && self.chars.get(self.pos + 1) == Some(&'=')
    }

    /// Skips the character after a caret; a caret at the end of the line
    /// continues the logical line.
    fn skip_escaped(&mut self) {
        if self.pos >= self.chars.len() {
            self.ended_with_caret = true;
        } else {
            self.pos += 1;
        }
    }

    /// Consumes text up to and including the next unquoted, unescaped
    /// `target`. Returns whether `target` was found.
    fn skip_until(&mut self, target: char) -> bool {
        let mut quoted = false;
        while let Some(c) = self.peek() {
            self.pos += 1;
            if quoted {
                quoted = c != '"';
            } else if c == '"' {
                quoted = true;
            } else if c == '^' {
                self.skip_escaped();
            } else if c == target {
                return true;
            }
        }
        false
    }

    /// Consumes one operand of a condition: text up to a blank or an
    /// operator character outside quotes, and up to `==` when
    /// `stop_at_equals` is set.
    fn skip_operand(&mut self, stop_at_equals: bool) {
        let mut quoted = false;
        while let Some(c) = self.peek() {
            if quoted {
                quoted = c != '"';
                self.pos += 1;
            } else if c == '"' {
                quoted = true;
                self.pos += 1;
            } else if c == '^' {
                self.pos += 1;
                self.skip_escaped();
            } else if matches!(c, ' ' | '\t' | '&' | '|' | '<' | '>' | ')')
                || (stop_at_equals && self.starts_with_equals())
            {
                break;
            } else {
                self.pos += 1;
            }
        }
    }
}

/// Counts the nesting of blocks over the physical lines of a logical line.
#[derive(Debug, Default)]
struct BlockScanner {
    depth: usize,
}

impl BlockScanner {
    /// Scans one physical line. `continued` tells that the line continues a
    /// line that ended with a caret, so that its first character is escaped.
    /// Returns whether the line ends with a continuation caret.
    fn scan_line(&mut self, line: &str, continued: bool) -> bool {
        let mut cursor = Cursor {
            chars: line.chars().collect(),
            pos: 0,
            in_quote: false,
            at_start: !continued,
            after_close: false,
            ended_with_caret: false,
        };
        if continued {
            cursor.pos = cursor.chars.len().min(1);
        } else {
            cursor.skip_blanks();
            if cursor.peek() == Some(':') {
                return false;
            }
        }
        while cursor.pos < cursor.chars.len() {
            self.step(&mut cursor);
        }
        cursor.ended_with_caret
    }

    /// Moves the scanner one step forward.
    fn step(&mut self, cursor: &mut Cursor) {
        let Some(c) = cursor.peek() else {
            return;
        };
        if cursor.in_quote {
            cursor.in_quote = c != '"';
            cursor.pos += 1;
            return;
        }
        match c {
            '"' => {
                cursor.in_quote = true;
                cursor.at_start = false;
                cursor.pos += 1;
            }
            '^' => {
                cursor.at_start = false;
                cursor.pos += 1;
                cursor.skip_escaped();
            }
            ' ' | '\t' | ',' | ';' | '=' => cursor.pos += 1,
            '@' if cursor.at_start => cursor.pos += 1,
            '(' => self.open(cursor),
            ')' => self.close(cursor),
            '&' | '|' => {
                cursor.at_start = true;
                cursor.after_close = false;
                cursor.pos += 1;
            }
            '<' | '>' => {
                cursor.pos += 1;
                if cursor.peek() == Some('&') {
                    cursor.pos += 1;
                }
            }
            _ => self.word(cursor),
        }
    }

    /// Opens a nesting level when the cursor is at the start.
    fn open(&mut self, cursor: &mut Cursor) {
        if cursor.at_start {
            self.depth += 1;
        }
        cursor.after_close = false;
        cursor.pos += 1;
    }

    /// Closes a nesting level.
    fn close(&mut self, cursor: &mut Cursor) {
        if self.depth > 0 {
            self.depth -= 1;
            cursor.at_start = false;
            cursor.after_close = true;
        }
        cursor.pos += 1;
    }

    /// Handles a word: the keywords `rem`, `if`, `for` and `else` at the
    /// position of a command, and `else` after a closing parenthesis.
    fn word(&mut self, cursor: &mut Cursor) {
        if !cursor.at_start && !cursor.after_close {
            cursor.pos += 1;
            return;
        }
        let was_start = cursor.at_start;
        let word = cursor.read_word();
        cursor.at_start = false;
        cursor.after_close = false;
        match word.as_str() {
            "rem" if was_start => cursor.pos = cursor.chars.len(),
            "if" if was_start => {
                skip_condition(cursor);
                cursor.at_start = true;
            }
            "for" if was_start => {
                skip_for_header(cursor);
                cursor.at_start = true;
            }
            "else" => cursor.at_start = true,
            _ => {}
        }
    }
}

/// Skips the condition of an `if` command, leaving the cursor at the start
/// of the command that it guards.
fn skip_condition(cursor: &mut Cursor) {
    cursor.skip_blanks();
    while cursor.peek() == Some('/') {
        cursor.skip_operand(false);
        cursor.skip_blanks();
    }
    if cursor.peek_word_lower() == "not" {
        cursor.pos += 3;
        cursor.skip_blanks();
    }
    let word = cursor.peek_word_lower();
    if matches!(
        word.as_str(),
        "exist" | "defined" | "errorlevel" | "cmdextversion"
    ) {
        cursor.pos += word.chars().count();
        cursor.skip_blanks();
        cursor.skip_operand(false);
        return;
    }
    cursor.skip_operand(true);
    cursor.skip_blanks();
    if cursor.starts_with_equals() {
        cursor.pos += 2;
    } else {
        cursor.skip_operand(false);
    }
    cursor.skip_blanks();
    cursor.skip_operand(false);
}

/// Skips the header of a `for` command up to and including `do`.
fn skip_for_header(cursor: &mut Cursor) {
    if cursor.skip_until('(') {
        cursor.skip_until(')');
    }
    cursor.skip_blanks();
    if cursor.peek_word_lower() == "do" {
        cursor.pos += 2;
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
