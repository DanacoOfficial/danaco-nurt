// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-shcompat::runtime::history
// Responsibility:   The history list of the shell: entries, the history file and the rules that decide what is kept.
// Dependencies:     expand
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The history list of the shell: the entries, the history file and the rules
//! of `HISTCONTROL`, `HISTIGNORE`, `HISTSIZE` and `HISTFILESIZE` that decide
//! what is kept.

pub(crate) mod expand;

use std::fs::OpenOptions;
use std::io::Write;

use crate::pattern::Pattern;
use crate::runtime::shell::Shell;

/// One entry of the history list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Entry {
    /// The text of the command.
    pub(crate) text: String,
    /// The time of the command in seconds since the epoch, when it was kept.
    pub(crate) time: Option<i64>,
}

/// The history list.
#[derive(Debug, Clone)]
pub(crate) struct History {
    /// The entries, oldest first.
    pub(crate) entries: Vec<Entry>,
    /// The number of the oldest entry.
    pub(crate) base: usize,
    /// The number of entries added in this session since the last write of the
    /// history file: `history -a` appends that many of the newest entries.
    pub(crate) session: usize,
    /// The number of lines of the history file that were read, for `history -n`.
    pub(crate) file_lines: usize,
}

impl Default for History {
    /// Returns the empty history.
    fn default() -> Self {
        Self {
            entries: Vec::new(),
            base: 1,
            session: 0,
            file_lines: 0,
        }
    }
}

impl History {
    /// Returns the number that the next entry gets.
    pub(crate) fn next_number(&self) -> usize {
        self.base + self.entries.len()
    }

    /// Returns the texts of the entries.
    pub(crate) fn texts(&self) -> Vec<String> {
        self.entries
            .iter()
            .map(|entry| entry.text.clone())
            .collect()
    }

    /// Adds an entry and keeps at most `limit` entries.
    pub(crate) fn push(&mut self, text: String, time: Option<i64>, limit: Option<usize>) {
        self.entries.push(Entry { text, time });
        self.session += 1;
        self.limit(limit);
    }

    /// Shrinks the list to `limit` entries when `HISTSIZE` got smaller, as the
    /// history library does: the oldest entries go, and the numbering restarts
    /// at the number of entries that went.
    pub(crate) fn stifle(&mut self, limit: Option<usize>) {
        if let Some(limit) = limit
            && self.entries.len() > limit
        {
            let removed = self.entries.len() - limit;
            self.entries.drain(..removed);
            self.base = removed;
            self.session = self.session.min(self.entries.len());
        }
    }

    /// Removes the oldest entries beyond `limit`.
    pub(crate) fn limit(&mut self, limit: Option<usize>) {
        if let Some(limit) = limit {
            while self.entries.len() > limit {
                self.entries.remove(0);
                self.base += 1;
                self.session = self.session.min(self.entries.len());
            }
        }
    }

    /// Removes all entries.
    pub(crate) fn clear(&mut self) {
        self.entries.clear();
        self.session = 0;
        self.file_lines = 0;
    }

    /// Removes the entry at `index`.
    pub(crate) fn remove(&mut self, index: usize) {
        if index < self.entries.len() {
            if index + self.session >= self.entries.len() {
                self.session = self.session.saturating_sub(1);
            }
            self.entries.remove(index);
        }
    }

    /// Reads the lines of a history file. With `only_new` the lines that an
    /// earlier read already took are skipped. Returns the number of entries
    /// added, or the error of the read.
    pub(crate) fn read_file(
        &mut self,
        path: &str,
        only_new: bool,
        limit: Option<usize>,
    ) -> std::io::Result<usize> {
        let bytes = std::fs::read(path)?;
        let text = String::from_utf8_lossy(&bytes);
        let lines: Vec<&str> = text.lines().collect();
        let skip = if only_new {
            self.file_lines.min(lines.len())
        } else {
            0
        };
        let mut added = 0;
        let mut time: Option<i64> = None;
        for line in lines.get(skip..).unwrap_or_default() {
            if let Some(stamp) = line.strip_prefix('#')
                && !stamp.is_empty()
                && stamp.bytes().all(|b| b.is_ascii_digit())
            {
                time = stamp.parse().ok();
                continue;
            }
            self.entries.push(Entry {
                text: (*line).to_owned(),
                time: time.take(),
            });
            added += 1;
        }
        self.file_lines = lines.len();
        self.limit(limit);
        Ok(added)
    }

    /// Returns the lines that go to the history file for the entries from
    /// `from`: a timestamp line before each entry that has a time, when
    /// `stamps` is set.
    fn file_text(&self, from: usize, stamps: bool) -> String {
        let mut text = String::new();
        for entry in self
            .entries
            .get(from.min(self.entries.len())..)
            .unwrap_or_default()
        {
            if stamps && let Some(time) = entry.time {
                text.push_str(&format!("#{time}\n"));
            }
            text.push_str(&entry.text);
            text.push('\n');
        }
        text
    }

    /// Writes all entries to a history file, replacing it.
    pub(crate) fn write_file(&mut self, path: &str, stamps: bool) -> std::io::Result<()> {
        std::fs::write(path, self.file_text(0, stamps))?;
        self.session = 0;
        self.file_lines = self
            .entries
            .iter()
            .map(|entry| 1 + usize::from(stamps && entry.time.is_some()))
            .sum();
        Ok(())
    }

    /// Appends the entries that are not in the history file yet.
    pub(crate) fn append_file(&mut self, path: &str, stamps: bool) -> std::io::Result<()> {
        let from = self.entries.len().saturating_sub(self.session);
        let text = self.file_text(from, stamps);
        let added = text.lines().count();
        let mut file = OpenOptions::new().append(true).create(true).open(path)?;
        file.write_all(text.as_bytes())?;
        self.session = 0;
        self.file_lines += added;
        Ok(())
    }
}

/// Keeps the last `limit` entries of a history file; a file with fewer lines
/// stays as it is.
pub(crate) fn truncate_file(path: &str, limit: usize) {
    let Ok(bytes) = std::fs::read(path) else {
        return;
    };
    let text = String::from_utf8_lossy(&bytes);
    let lines: Vec<&str> = text.lines().collect();
    // A timestamp line belongs to the entry that follows it.
    let mut entry_starts = Vec::new();
    for (index, line) in lines.iter().enumerate() {
        let stamp = line
            .strip_prefix('#')
            .is_some_and(|rest| !rest.is_empty() && rest.bytes().all(|byte| byte.is_ascii_digit()));
        if !stamp {
            let follows_stamp = index
                .checked_sub(1)
                .and_then(|previous| lines.get(previous))
                .is_some_and(|previous| is_stamp(previous));
            entry_starts.push(if follows_stamp { index - 1 } else { index });
        }
    }
    if entry_starts.len() <= limit {
        return;
    }
    let Some(&first) = entry_starts.get(entry_starts.len() - limit) else {
        return;
    };
    let mut kept = lines.get(first..).unwrap_or_default().join("\n");
    kept.push('\n');
    std::fs::write(path, kept).ok();
}

/// Returns whether a line of a history file is a timestamp.
fn is_stamp(line: &str) -> bool {
    line.strip_prefix('#')
        .is_some_and(|rest| !rest.is_empty() && rest.bytes().all(|byte| byte.is_ascii_digit()))
}

/// Returns the number of entries that `HISTSIZE` allows; `None` for no limit.
pub(crate) fn size_limit(shell: &Shell) -> Option<usize> {
    let text = shell.state.vars.get_scalar("HISTSIZE")?;
    match text.trim().parse::<i64>() {
        Ok(number) if number >= 0 => usize::try_from(number).ok(),
        _ => None,
    }
}

/// Returns the number of lines that `HISTFILESIZE` allows in the history file;
/// `None` for no limit. Without `HISTFILESIZE` the limit is `HISTSIZE`.
pub(crate) fn file_limit(shell: &Shell) -> Option<usize> {
    match shell.state.vars.get_scalar("HISTFILESIZE") {
        Some(text) => match text.trim().parse::<i64>() {
            Ok(number) if number >= 0 => usize::try_from(number).ok(),
            _ => None,
        },
        None => size_limit(shell),
    }
}

/// Returns the history file, when `HISTFILE` names one.
pub(crate) fn file_path(shell: &Shell) -> Option<String> {
    shell
        .state
        .vars
        .get_scalar("HISTFILE")
        .filter(|path| !path.is_empty())
}

/// Returns whether the history file gets a timestamp line before each entry,
/// which is so when `HISTTIMEFORMAT` is set.
pub(crate) fn stamps_enabled(shell: &Shell) -> bool {
    shell.state.vars.is_set("HISTTIMEFORMAT")
}

/// Reads the history file at the start of an interactive shell.
pub(crate) fn load(shell: &mut Shell) {
    let Some(path) = file_path(shell) else {
        return;
    };
    let limit = size_limit(shell);
    let mut history = std::mem::take(&mut shell.history);
    history.read_file(&path, false, limit).ok();
    history.session = 0;
    shell.history = history;
}

/// Writes the history file at the end of an interactive shell: it appends the
/// new entries with `histappend`, and replaces the file otherwise; then it
/// keeps at most `HISTFILESIZE` lines.
pub(crate) fn save(shell: &mut Shell) {
    let Some(path) = file_path(shell) else {
        return;
    };
    let stamps = stamps_enabled(shell);
    let append = shell.state.options.shopt("histappend");
    let mut history = std::mem::take(&mut shell.history);
    let written = if append {
        history.append_file(&path, stamps)
    } else {
        history.write_file(&path, stamps)
    };
    shell.history = history;
    if written.is_ok()
        && let Some(limit) = file_limit(shell)
    {
        truncate_file(&path, limit);
    }
}

/// Keeps a line in the history list when the rules of `HISTCONTROL` and
/// `HISTIGNORE` allow it. With `continuation` the line is the next line of a
/// command that began on the previous entry.
pub(crate) fn remember(shell: &mut Shell, line: &str, continuation: bool) {
    let limit = size_limit(shell);
    shell.history.stifle(limit);
    if continuation && !shell.history.entries.is_empty() {
        let joined = if shell.state.options.shopt("lithist") {
            None
        } else {
            let last = shell.history.entries.last().map(|entry| entry.text.clone());
            last.map(|last| join_lines(&last, line))
        };
        if let Some(last) = shell.history.entries.last_mut() {
            last.text = joined.unwrap_or_else(|| format!("{}\n{line}", last.text));
        }
        return;
    }
    let control = parse_control(
        &shell
            .state
            .vars
            .get_scalar("HISTCONTROL")
            .unwrap_or_default(),
    );
    if control.ignore_space && line.starts_with(' ') {
        return;
    }
    let previous = shell.history.entries.last().map(|entry| entry.text.clone());
    if control.ignore_dups && previous.as_deref() == Some(line) {
        return;
    }
    let patterns = shell
        .state
        .vars
        .get_scalar("HISTIGNORE")
        .unwrap_or_default();
    if ignored_by_pattern(&patterns, line, previous.as_deref()) {
        return;
    }
    if control.erase_dups {
        let mut index = 0;
        while let Some(entry) = shell.history.entries.get(index) {
            if entry.text == line {
                shell.history.remove(index);
            } else {
                index += 1;
            }
        }
    }
    shell
        .history
        .push(line.to_owned(), Some(crate::prompt::now_seconds()), limit);
}

/// The settings of `HISTCONTROL` that decide whether a line is kept.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Control {
    /// Lines that start with a blank are not kept.
    pub(crate) ignore_space: bool,
    /// A line equal to the previous one is not kept.
    pub(crate) ignore_dups: bool,
    /// Earlier entries equal to the new line are removed.
    pub(crate) erase_dups: bool,
}

/// Reads the value of `HISTCONTROL`.
pub(crate) fn parse_control(value: &str) -> Control {
    let mut control = Control::default();
    for item in value.split(':') {
        match item {
            "ignorespace" => control.ignore_space = true,
            "ignoredups" => control.ignore_dups = true,
            "ignoreboth" => {
                control.ignore_space = true;
                control.ignore_dups = true;
            }
            "erasedups" => control.erase_dups = true,
            _ => {}
        }
    }
    control
}

/// Returns whether `HISTIGNORE` says that `line` is not kept; `&` in a pattern
/// stands for the previous line.
pub(crate) fn ignored_by_pattern(patterns: &str, line: &str, previous: Option<&str>) -> bool {
    if patterns.is_empty() {
        return false;
    }
    patterns.split(':').any(|pattern| {
        let pattern = match previous {
            Some(last) => replace_ampersand(pattern, last),
            None => pattern.to_owned(),
        };
        Pattern::parse(&pattern, true, false).matches(line)
    })
}

/// Replaces each `&` of a pattern by the previous line; `\&` stays an ampersand.
fn replace_ampersand(pattern: &str, previous: &str) -> String {
    let mut out = String::new();
    let mut chars = pattern.chars();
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
            '&' => out.push_str(previous),
            other => out.push(other),
        }
    }
    out
}

/// Joins the lines of a command that was typed on several lines into one entry:
/// with `;` between lines, unless the earlier line ends a list or opens a
/// compound command.
pub(crate) fn join_lines(previous: &str, next: &str) -> String {
    let trimmed = previous.trim_end();
    if let Some(stripped) = previous.strip_suffix('\\') {
        return format!("{stripped}{next}");
    }
    let open_words = [
        "then", "do", "else", "elif", "if", "while", "until", "{", "(", "in",
    ];
    let last_word = trimmed.rsplit(char::is_whitespace).next().unwrap_or("");
    let no_separator = trimmed.ends_with(';')
        || trimmed.ends_with('&')
        || trimmed.ends_with('|')
        || trimmed.ends_with("&&")
        || trimmed.ends_with("||")
        || open_words.contains(&last_word);
    if no_separator {
        format!("{previous} {next}")
    } else {
        format!("{previous}; {next}")
    }
}

#[cfg(test)]
mod tests {
    use super::{History, join_lines, parse_control, truncate_file};

    /// Covers the case: keeps at most the limit.
    #[test]
    fn keeps_at_most_the_limit() {
        let mut history = History::default();
        for text in ["a", "b", "c", "d"] {
            history.push(text.to_owned(), None, Some(3));
        }
        assert_eq!(history.texts(), ["b", "c", "d"]);
        assert_eq!(history.base, 2);
        assert_eq!(history.next_number(), 5);
    }

    /// Covers the case: reads hist control items.
    #[test]
    fn reads_hist_control_items() {
        let control = parse_control("ignoreboth:erasedups");
        assert!(control.ignore_space && control.ignore_dups && control.erase_dups);
    }

    /// Covers the case: joins multi line commands.
    #[test]
    fn joins_multi_line_commands() {
        assert_eq!(
            join_lines("for i in 1; do", "echo $i"),
            "for i in 1; do echo $i"
        );
        assert_eq!(join_lines("echo $i", "done"), "echo $i; done");
        assert_eq!(join_lines("echo a \\", "b"), "echo a b");
    }

    /// Covers the case: truncates a history file by entries.
    #[test]
    fn truncates_a_history_file_by_entries() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("history");
        std::fs::write(&path, "#1\na\n#2\nb\n#3\nc\n").unwrap();
        truncate_file(path.to_str().unwrap(), 2);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "#2\nb\n#3\nc\n");
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
