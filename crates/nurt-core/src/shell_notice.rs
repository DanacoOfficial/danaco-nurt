// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-core::shell_notice
// Responsibility:   Notes of the report for a run that uses a shell, with the program of Nurt that replaces the line.
// Dependencies:     nurt_contracts, nurt_correct
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Notes of the report for a run that uses a shell, with the program of Nurt
//! that replaces the line.
//!
//! A run uses a shell when it has the parameter `shell`, or when its command
//! is `bash -c`, `sh -c`, `zsh -c`, `dash -c`, `pwsh -Command`,
//! `powershell -Command` or `cmd /C` with one line of text. The form keeps
//! working; the report carries the note `deprecated_shell`, and its `detail`
//! holds the program of Nurt that the correction gives for the line, when it
//! has one, so that the caller learns the native form in the same call.

use nurt_contracts::bound::{
    BoundDocument, BoundExpr, BoundHead, BoundPipeline, BoundStage, BoundStatement,
};
use nurt_contracts::report::{Notable, NotableEntry};
use nurt_correct::{bash, powershell};

/// Text that starts the detail of the note.
const DETAIL: &str = "deprecated: shell";

/// Longest detail of the note, in characters: one line of a table.
const MAX_DETAIL: usize = 120;

/// Detail of the note when the replacement does not fit in one line.
const POINTER: &str = "deprecated: shell; see `help skill: \"bash-migration\"`";

/// Detail of the note when the line has no translation: the general
/// replacement, a program started without a shell or a command of Nurt.
const UNTRANSLATED: &str = "deprecated: shell; use: run [\"program\", \"argument\"] or a command of Nurt; see `help skill: \"bash-migration\"`";

/// The shell a line is written for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Dialect {
    /// POSIX shell (`sh`, `bash`, `zsh`, `dash`).
    Posix,
    /// PowerShell (`pwsh`, `powershell`).
    PowerShell,
    /// The command interpreter of Windows; its lines have no translation.
    Cmd,
}

/// The note for the first run of the program that uses a shell, or none: one
/// line is enough to tell the caller, and a program that uses a shell many
/// times does not repeat it.
pub(crate) fn notices(document: &BoundDocument) -> Vec<NotableEntry> {
    let mut notes = Vec::new();
    statements(&document.program.statements, &mut notes);
    notes.truncate(1);
    notes
}

/// The detail of the note for a line whose replacement is `replacement`: the
/// program of Nurt when it fits in one line of at most [`MAX_DETAIL`]
/// characters, a pointer to the guide of the migration otherwise.
fn detail_of(replacement: Option<String>) -> String {
    match replacement {
        Some(program) => {
            let text = format!("{DETAIL}; use: {program}");
            if text.contains('\n') || text.chars().count() > MAX_DETAIL {
                POINTER.to_owned()
            } else {
                text
            }
        }
        None => UNTRANSLATED.to_owned(),
    }
}

/// Collects the notes of the statements.
fn statements(list: &[BoundStatement], notes: &mut Vec<NotableEntry>) {
    for statement in list {
        match statement {
            BoundStatement::Let(binding) => pipeline(&binding.value, notes),
            BoundStatement::Pipeline(value) => pipeline(value, notes),
            BoundStatement::When(when) => {
                for branch in &when.branches {
                    statements(&branch.body, notes);
                }
                if let Some(otherwise) = &when.otherwise {
                    statements(otherwise, notes);
                }
            }
            BoundStatement::Each(each) => statements(&each.body, notes),
            BoundStatement::Repeat(repeat) => statements(&repeat.body, notes),
            BoundStatement::While(looped) => statements(&looped.body, notes),
            BoundStatement::Steps(steps) => statements(&steps.body, notes),
            BoundStatement::Define(define) => statements(&define.body, notes),
            _ => {}
        }
    }
}

/// Collects the notes of the pipeline.
fn pipeline(value: &BoundPipeline, notes: &mut Vec<NotableEntry>) {
    if let BoundHead::Stage(stage) = &value.head {
        stage_note(stage, notes);
    }
    for stage in &value.stages {
        stage_note(stage, notes);
    }
}

/// Adds the note of the stage.
fn stage_note(stage: &BoundStage, notes: &mut Vec<NotableEntry>) {
    if stage.name != "run" {
        return;
    }
    let Some((dialect, line)) = shell_line(stage) else {
        return;
    };
    let detail = detail_of(replacement(dialect, &line));
    let mut note = NotableEntry::new(Notable::DeprecatedShell);
    note.detail = Some(detail);
    notes.push(note);
}

/// The shell and the line of a `run` that uses a shell.
fn shell_line(stage: &BoundStage) -> Option<(Dialect, String)> {
    let items = command_items(stage)?;
    if let Some(shell) = argument_word(stage, "shell").filter(|word| word.as_str() != "none") {
        let dialect = match shell.as_str() {
            "powershell" => Dialect::PowerShell,
            "cmd" => Dialect::Cmd,
            _ => Dialect::Posix,
        };
        return match items.as_slice() {
            [line] => Some((dialect, line.clone())),
            _ => None,
        };
    }
    explicit_shell(&items)
}

/// The shell and the line of a command that starts a shell with one line.
fn explicit_shell(items: &[String]) -> Option<(Dialect, String)> {
    let program = items.first()?;
    let file = program
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(program)
        .to_ascii_lowercase();
    let name = file.strip_suffix(".exe").unwrap_or(&file);
    let (dialect, flags): (Dialect, &[&str]) = match name {
        "sh" | "bash" | "zsh" | "dash" => (Dialect::Posix, &["-c", "-lc", "-ec"]),
        "pwsh" | "powershell" => (Dialect::PowerShell, &["-command", "-c"]),
        "cmd" => (Dialect::Cmd, &["/c"]),
        _ => return None,
    };
    let position = items.iter().position(|item| {
        let lower = item.to_ascii_lowercase();
        flags.contains(&lower.as_str())
    })?;
    let line = items.get(position + 1)?;
    Some((dialect, line.clone()))
}

/// The texts of the constant list that is the `command` of the stage.
fn command_items(stage: &BoundStage) -> Option<Vec<String>> {
    let argument = stage
        .args
        .iter()
        .find(|argument| argument.name == "command")?;
    let BoundExpr::List { items } = &argument.value else {
        return None;
    };
    items
        .iter()
        .map(|item| match item {
            BoundExpr::Text { v } => Some(v.clone()),
            _ => None,
        })
        .collect()
}

/// The word or text written for a parameter, when it is not a default.
fn argument_word(stage: &BoundStage, name: &str) -> Option<String> {
    let argument = stage
        .args
        .iter()
        .find(|argument| argument.name == name && !argument.default)?;
    match &argument.value {
        BoundExpr::Enum { v } | BoundExpr::Text { v } => Some(v.clone()),
        _ => None,
    }
}

/// The program of Nurt that replaces the line, when the correction has one.
fn replacement(dialect: Dialect, line: &str) -> Option<String> {
    match dialect {
        Dialect::Posix => {
            let context = bash::TranslateContext {
                mode: bash::Mode::Script,
                ..bash::TranslateContext::default()
            };
            bash::translate_with(line, &context)?
                .ok()
                .map(|translation| translation.text())
        }
        Dialect::PowerShell => {
            let context = powershell::TranslateContext {
                mode: powershell::Mode::Script,
                ..powershell::TranslateContext::default()
            };
            powershell::translate_with(line, &context)?
                .ok()
                .map(|translation| translation.text())
        }
        Dialect::Cmd => None,
    }
}

/// The line of a program that is one `run` of bash with one line and nothing
/// after it: `run ["bash", "-c", "…"]`, `run ["/bin/bash", "-lc", "…"]` or
/// `run "…" shell: "bash"`. Bash is disconnected from Nurt, so the engine runs
/// the translation of such a line instead of starting bash.
pub(crate) fn bash_line(document: &BoundDocument) -> Option<String> {
    let [BoundStatement::Pipeline(value)] = document.program.statements.as_slice() else {
        return None;
    };
    let BoundHead::Stage(stage) = &value.head else {
        return None;
    };
    if stage.name != "run" || !value.stages.is_empty() {
        return None;
    }
    let items = command_items(stage)?;
    if let Some(shell) = argument_word(stage, "shell") {
        return match (shell.as_str(), items.as_slice()) {
            ("bash", [line]) => Some(line.clone()),
            _ => None,
        };
    }
    let program = items.first()?;
    let file = program
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(program)
        .to_ascii_lowercase();
    let name = file.strip_suffix(".exe").unwrap_or(&file);
    if !matches!(name, "bash" | "rbash") {
        return None;
    }
    explicit_shell(&items).map(|(_, line)| line)
}

/// The translation of a line of bash into a program of Nurt, with the
/// corrections it applied and the other interpretations of the line.
pub(crate) fn bash_translation(
    line: &str,
    base: Option<&str>,
) -> Option<Result<bash::Translation, nurt_contracts::error::Error>> {
    let context = bash::TranslateContext {
        base,
        mode: bash::Mode::Script,
        ..bash::TranslateContext::default()
    };
    bash::translate_with(line, &context)
}

#[cfg(test)]
mod tests {
    use super::{Dialect, MAX_DETAIL, POINTER, UNTRANSLATED, detail_of, explicit_shell};

    /// Checks the detail of the note: the program of Nurt when it fits in one
    /// line, the pointer when it does not, and the general replacement when
    /// the line has no translation.
    #[test]
    fn the_detail_names_the_replacement_only_when_it_fits_in_one_line() {
        assert_eq!(
            detail_of(Some("list \"/tmp\"".to_owned())),
            "deprecated: shell; use: list \"/tmp\""
        );
        assert_eq!(detail_of(None), UNTRANSLATED);
        assert!(UNTRANSLATED.starts_with("deprecated: shell; use: "));
        assert!(UNTRANSLATED.chars().count() <= MAX_DETAIL);
        let long = "x".repeat(MAX_DETAIL);
        assert_eq!(detail_of(Some(long)), POINTER);
        assert_eq!(detail_of(Some("a\nb".to_owned())), POINTER);
        assert!(POINTER.chars().count() <= MAX_DETAIL);
    }

    /// Converts the words into a list of strings.
    fn items(words: &[&str]) -> Vec<String> {
        words.iter().map(|word| (*word).to_owned()).collect()
    }

    /// Covers the case: posix shells are recognized with one line.
    #[test]
    fn posix_shells_are_recognized_with_one_line() {
        assert_eq!(
            explicit_shell(&items(&["bash", "-c", "make && make test"])),
            Some((Dialect::Posix, "make && make test".to_owned()))
        );
        assert_eq!(
            explicit_shell(&items(&["/bin/sh", "-c", "ls"])),
            Some((Dialect::Posix, "ls".to_owned()))
        );
    }

    /// Covers the case: powershell and cmd are recognized without case.
    #[test]
    fn powershell_and_cmd_are_recognized_without_case() {
        assert_eq!(
            explicit_shell(&items(&["pwsh", "-NoProfile", "-Command", "Get-Date"])),
            Some((Dialect::PowerShell, "Get-Date".to_owned()))
        );
        assert_eq!(
            explicit_shell(&items(&["C:\\Windows\\System32\\cmd.exe", "/C", "dir"])),
            Some((Dialect::Cmd, "dir".to_owned()))
        );
    }

    /// Covers the case: a program that is not a shell is not recognized.
    #[test]
    fn a_program_that_is_not_a_shell_is_not_recognized() {
        assert_eq!(explicit_shell(&items(&["make", "-c", "x"])), None);
        assert_eq!(explicit_shell(&items(&["bash", "script.sh"])), None);
        assert_eq!(explicit_shell(&items(&["bash", "-c"])), None);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
