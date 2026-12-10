// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps::repl
// Responsibility:   The interactive loop of pwsh.
// Dependencies:     reedline, nurt_ps_runtime, nurt_ps_syntax
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The interactive loop.
//!
//! The loop reads a line with `reedline` (history, editing, Ctrl+R), adds
//! lines while the text is an incomplete statement (an open brace, an open
//! string), runs the statement through the session and stops at `exit` or at
//! the end of the input (Ctrl+D). Ctrl+C clears the line being edited.

use std::borrow::Cow;
use std::path::PathBuf;

use nurt_ps_runtime::Session;
use nurt_ps_syntax::ParsedScript;
use reedline::{
    FileBackedHistory, Prompt, PromptEditMode, PromptHistorySearch, PromptHistorySearchStatus,
    Reedline, Signal,
};

/// Lines of history kept.
const HISTORY_SIZE: usize = 1000;

/// The prompt: `PS <location>> `, and `>> ` while a statement continues.
struct PsPrompt {
    /// Text left of the cursor.
    left: String,
}

impl Prompt for PsPrompt {
    /// Returns the left part of the prompt.
    fn render_prompt_left(&self) -> Cow<'_, str> {
        Cow::Borrowed(&self.left)
    }

    /// Returns an empty right part of the prompt.
    fn render_prompt_right(&self) -> Cow<'_, str> {
        Cow::Borrowed("")
    }

    /// Returns the indicator `> ` when the prompt is not empty.
    fn render_prompt_indicator(&self, _edit_mode: PromptEditMode) -> Cow<'_, str> {
        Cow::Borrowed(if self.left.is_empty() { "" } else { "> " })
    }

    /// Returns the indicator of a continued line.
    fn render_prompt_multiline_indicator(&self) -> Cow<'_, str> {
        Cow::Borrowed(">> ")
    }

    /// Returns the indicator of the reverse search with its status and term.
    fn render_prompt_history_search_indicator(
        &self,
        history_search: PromptHistorySearch,
    ) -> Cow<'_, str> {
        let prefix = match history_search.status {
            PromptHistorySearchStatus::Passing => "",
            PromptHistorySearchStatus::Failing => "failing ",
        };
        Cow::Owned(format!(
            "({prefix}reverse-search: {}) ",
            history_search.term
        ))
    }
}

/// The file that keeps the history of the lines typed.
fn history_file() -> Option<PathBuf> {
    let variable = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    let home = std::env::var_os(variable).filter(|value| !value.is_empty())?;
    let base = PathBuf::from(home);
    Some(if cfg!(windows) {
        base.join("AppData")
            .join("Roaming")
            .join("Microsoft")
            .join("Windows")
            .join("PowerShell")
            .join("PSReadLine")
            .join("ConsoleHost_history.txt")
    } else {
        base.join(".local")
            .join("share")
            .join("powershell")
            .join("PSReadLine")
            .join("ConsoleHost_history.txt")
    })
}

/// The line editor with its history.
fn editor() -> Reedline {
    let editor = Reedline::create();
    let Some(file) = history_file() else {
        return editor;
    };
    if let Some(parent) = file.parent()
        && std::fs::create_dir_all(parent).is_err()
    {
        return editor;
    }
    match FileBackedHistory::with_file(HISTORY_SIZE, file) {
        Ok(history) => editor.with_history(Box::new(history)),
        Err(_) => Reedline::create(),
    }
}

/// Whether the text of a statement is incomplete, so that the loop should
/// read another line instead of reporting the errors.
pub(crate) fn is_incomplete(parsed: &ParsedScript) -> bool {
    if parsed.is_valid() {
        return false;
    }
    let end = parsed.source.trim_end().len();
    parsed.errors.iter().any(|error| {
        let id: &str = &error.id;
        let at_end = (error.span.start.offset as usize) >= end;
        // An operand that is missing in the middle (`1 + * 2`) is an error of
        // the line; only a missing operand at the end waits for more input.
        if id.starts_with("MissingExpression") {
            return at_end;
        }
        id.starts_with("Missing")
            || id.starts_with("Incomplete")
            || id.starts_with("Terminator")
            || at_end
    })
}

/// The text of the prompt: `PS <location>`.
fn prompt_text(session: &mut Session) -> String {
    match session.variable("PWD") {
        Some(location) => format!("PS {}", session.text_of(&location)),
        None => "PS".to_owned(),
    }
}

/// Runs the interactive loop and returns the exit code of the process.
pub(crate) fn run(session: &mut Session) -> i32 {
    let mut editor = editor();
    let mut pending = String::new();
    loop {
        let left = if pending.is_empty() {
            prompt_text(session)
        } else {
            String::new()
        };
        let prompt = PsPrompt { left };
        match editor.read_line(&prompt) {
            Ok(Signal::Success(line)) => {
                if pending.is_empty() && line.trim().is_empty() {
                    continue;
                }
                if !pending.is_empty() {
                    pending.push('\n');
                }
                pending.push_str(&line);
                let parsed = nurt_ps_syntax::parse_input(&pending);
                if is_incomplete(&parsed) {
                    continue;
                }
                pending.clear();
                session.execute(&parsed, Vec::new());
                if session.exit_requested() {
                    return session.exit_code();
                }
            }
            Ok(Signal::CtrlC(_)) => pending.clear(),
            Ok(Signal::CtrlD) | Err(_) => return 0,
            Ok(_) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Covers the case: a complete statement is not incomplete.
    #[test]
    fn a_complete_statement_is_not_incomplete() {
        assert!(!is_incomplete(&nurt_ps_syntax::parse_input("1 + 1")));
    }

    /// Covers the case: an open brace is incomplete.
    #[test]
    fn an_open_brace_is_incomplete() {
        assert!(is_incomplete(&nurt_ps_syntax::parse_input("if ($true) {")));
    }

    /// Covers the case: an open string is incomplete.
    #[test]
    fn an_open_string_is_incomplete() {
        assert!(is_incomplete(&nurt_ps_syntax::parse_input("'abc")));
    }

    /// Covers the case: a here string without its end is incomplete.
    #[test]
    fn a_here_string_without_its_end_is_incomplete() {
        assert!(is_incomplete(&nurt_ps_syntax::parse_input("@'\nabc\n")));
    }

    /// Covers the case: a syntax error in the middle is not incomplete.
    #[test]
    fn a_syntax_error_in_the_middle_is_not_incomplete() {
        assert!(!is_incomplete(&nurt_ps_syntax::parse_input(
            "1 + * 2; Get-Date"
        )));
    }

    /// Covers the case: the prompt shows the indicator only with a location.
    #[test]
    fn the_prompt_shows_the_indicator_only_with_a_location() {
        let with = PsPrompt {
            left: "PS /tmp".to_owned(),
        };
        assert_eq!(with.render_prompt_indicator(PromptEditMode::Default), "> ");
        let without = PsPrompt {
            left: String::new(),
        };
        assert_eq!(without.render_prompt_indicator(PromptEditMode::Default), "");
        assert_eq!(without.render_prompt_multiline_indicator(), ">> ");
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
