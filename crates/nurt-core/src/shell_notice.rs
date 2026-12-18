// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-core::shell_notice
// Responsibility:   Notes of the report for a run that uses a shell, with the program of Nurt that replaces the line.
// Dependencies:     nurt_contracts, nurt_correct
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-05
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
use nurt_contracts::error::{Error, ErrorCode};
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

/// Programs that start another program given after their own options:
/// a denied shell behind one of them is still found.
const WRAPPERS: [&str; 10] = [
    "env", "sudo", "doas", "nice", "nohup", "timeout", "stdbuf", "setsid", "time", "exec",
];

/// Options of one wrapper that take the next word as their value. The same
/// letter is a flag for another wrapper (`-n` of `sudo` and `doas` takes no
/// value, `-n` of `nice` does), so the list is per wrapper; a flag taken for
/// an option with a value would skip the program that is started.
fn valued_options(wrapper: &str) -> &'static [&'static str] {
    match wrapper {
        "env" => &["-u", "-C"],
        "sudo" => &[
            "-u", "-g", "-C", "-h", "-p", "-r", "-t", "-U", "-D", "-R", "-T",
        ],
        "doas" => &["-u", "-C"],
        "nice" => &["-n"],
        "timeout" => &["-k", "-s"],
        "stdbuf" => &["-i", "-o", "-e"],
        "time" => &["-f", "-o"],
        "exec" => &["-a"],
        _ => &[],
    }
}

/// The refusal of the first `run` of the program that starts a shell named
/// in `denied` (`run.denied_shells`): by the first program of its command
/// list, also behind a wrapper such as `env` or `timeout`, by the first
/// program of a part of its `line`, or by its parameter `shell`. Nothing has
/// run when the refusal is given; its `fix` holds the program of Nurt that
/// replaces a line of `-c`, when the correction has one.
pub(crate) fn denial(document: &BoundDocument, denied: &[String]) -> Option<Error> {
    if denied.is_empty() {
        return None;
    }
    let mut found = None;
    statements_with(&document.program.statements, &mut |stage| {
        if found.is_none() && stage.name == "run" {
            found = stage_denial(stage, denied);
        }
    });
    found
}

/// The refusal of one stage `run`, or none.
fn stage_denial(stage: &BoundStage, denied: &[String]) -> Option<Error> {
    let shell = if let Some(word) = argument_word(stage, "shell").filter(|word| word != "none") {
        is_denied(&word, denied).then_some(word)
    } else if let Some(items) = command_items(stage) {
        started_program(&items).filter(|name| is_denied(name, denied))
    } else if let Some(line) = argument_word(stage, "line") {
        line_programs(&line)
            .into_iter()
            .find(|name| is_denied(name, denied))
    } else {
        None
    }?;
    let mut error = Error::new(
        ErrorCode::ShellDenied,
        format!(
            "`run` starts the shell `{shell}`, which `run.denied_shells` denies; Nurt replaces it: \
             run [\"program\", \"argument\"], a pipe without a shell with `line: \"a | b\"`, \
             or a command of Nurt"
        ),
    )
    .with_found(shell)
    .with_expected(serde_json::json!(denied));
    if let Some(program) = shell_line(stage)
        .and_then(|(dialect, line)| replacement(dialect, &line))
        .filter(|program| !program.contains('\n'))
    {
        error = error.with_fix(program);
    }
    Some(error)
}

/// The name of a program without its directory, `.exe` and case.
fn program_name(program: &str) -> String {
    let file = program
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(program)
        .to_ascii_lowercase();
    file.strip_suffix(".exe").map(str::to_owned).unwrap_or(file)
}

/// Whether the program is one of the denied shells.
fn is_denied(program: &str, denied: &[String]) -> bool {
    let name = program_name(program);
    denied.iter().any(|shell| program_name(shell) == name)
}

/// The program that a command list starts, past the wrappers, their options
/// and the assignments of `env`.
fn started_program(items: &[String]) -> Option<String> {
    let mut index = 0;
    while let Some(item) = items.get(index) {
        if !WRAPPERS.contains(&program_name(item).as_str()) {
            return Some(item.clone());
        }
        let valued = valued_options(&program_name(item));
        let split_string = program_name(item) == "env";
        index += 1;
        while let Some(word) = items.get(index) {
            if split_string && word == "-S" {
                return items
                    .get(index + 1)
                    .and_then(|text| text.split_whitespace().next())
                    .map(str::to_owned);
            }
            if valued.contains(&word.as_str()) {
                index += 2;
            } else if word.starts_with('-') || word.contains('=') || is_number_or_duration(word) {
                index += 1;
            } else {
                break;
            }
        }
    }
    None
}

/// Whether the word is a number or a duration such as `30`, `2.5` or `10s`,
/// the value of `timeout` or `nice`.
fn is_number_or_duration(word: &str) -> bool {
    let digits = word.trim_end_matches(['s', 'm', 'h', 'd']);
    !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit() || c == '.')
}

/// The programs that the parts of a `line` start: the first word of each
/// part between `|`, past the wrappers.
fn line_programs(line: &str) -> Vec<String> {
    line.split('|')
        .filter_map(|part| {
            let words: Vec<String> = part
                .split_whitespace()
                .map(|word| word.trim_matches(['\'', '"']).to_owned())
                .collect();
            started_program(&words)
        })
        .collect()
}

/// Calls `visit` for every stage of the statements, in order.
fn statements_with(list: &[BoundStatement], visit: &mut dyn FnMut(&BoundStage)) {
    for statement in list {
        match statement {
            BoundStatement::Let(binding) => pipeline_with(&binding.value, visit),
            BoundStatement::Pipeline(value) => pipeline_with(value, visit),
            BoundStatement::When(when) => {
                for branch in &when.branches {
                    statements_with(&branch.body, visit);
                }
                if let Some(otherwise) = &when.otherwise {
                    statements_with(otherwise, visit);
                }
            }
            BoundStatement::Each(each) => statements_with(&each.body, visit),
            BoundStatement::Repeat(repeat) => statements_with(&repeat.body, visit),
            BoundStatement::While(looped) => statements_with(&looped.body, visit),
            BoundStatement::Steps(steps) => statements_with(&steps.body, visit),
            BoundStatement::Define(define) => statements_with(&define.body, visit),
            _ => {}
        }
    }
}

/// Calls `visit` for every stage of the pipeline.
fn pipeline_with(value: &BoundPipeline, visit: &mut dyn FnMut(&BoundStage)) {
    if let BoundHead::Stage(stage) = &value.head {
        visit(stage);
    }
    for stage in &value.stages {
        visit(stage);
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

    /// Covers the case: the program started past the wrappers, their options,
    /// their values and the assignments of `env` is the one that is checked.
    #[test]
    fn the_started_program_is_found_past_the_wrappers() {
        use super::started_program;
        let started = |words: &[&str]| started_program(&items(words));
        assert_eq!(started(&["bash", "-c", "ls"]), Some("bash".to_owned()));
        assert_eq!(
            started(&["env", "A=1", "-i", "sh", "x.sh"]),
            Some("sh".to_owned())
        );
        assert_eq!(
            started(&["timeout", "-k", "5", "30s", "/bin/dash"]),
            Some("/bin/dash".to_owned())
        );
        assert_eq!(
            started(&["sudo", "-u", "bob", "bash"]),
            Some("bash".to_owned())
        );
        assert_eq!(
            started(&["nice", "-n", "10", "git", "gc"]),
            Some("git".to_owned())
        );
        assert_eq!(started(&["env"]), None);
    }

    /// Covers the case: a flag of one wrapper is not the option with a value of
    /// another, so `sudo -n` and `doas -n` do not hide the shell behind them.
    #[test]
    fn a_flag_of_a_wrapper_does_not_skip_the_started_program() {
        use super::started_program;
        let started = |words: &[&str]| started_program(&items(words));
        assert_eq!(
            started(&["timeout", "5", "sudo", "-n", "bash", "-c", "id"]),
            Some("bash".to_owned())
        );
        assert_eq!(started(&["doas", "-n", "sh"]), Some("sh".to_owned()));
        assert_eq!(started(&["sudo", "-s", "bash"]), Some("bash".to_owned()));
        assert_eq!(
            started(&["env", "-S", "bash -c id"]),
            Some("bash".to_owned())
        );
        assert_eq!(
            started(&["nice", "-n", "10", "bash"]),
            Some("bash".to_owned())
        );
    }

    /// Covers the case: the parts of a line are checked by their first program.
    #[test]
    fn every_part_of_a_line_names_its_program() {
        use super::line_programs;
        assert_eq!(
            line_programs("git log | grep fix | wc -l"),
            ["git", "grep", "wc"]
        );
        assert_eq!(line_programs("'bash' -c x"), ["bash"]);
    }

    /// Covers the case: the denied shells are compared by the name of the
    /// program without its directory, `.exe` and case, and other programs and
    /// shells pass.
    #[test]
    fn denied_shells_are_compared_by_the_name_of_the_program() {
        use super::is_denied;
        let denied = items(&["bash", "sh", "dash", "ash"]);
        assert!(is_denied("/usr/bin/bash", &denied));
        assert!(is_denied("C:\\msys64\\usr\\bin\\BASH.EXE", &denied));
        assert!(is_denied("sh", &denied));
        assert!(!is_denied("zsh", &denied));
        assert!(!is_denied("pwsh", &denied));
        assert!(!is_denied("shellcheck", &denied));
        assert!(!is_denied("bash", &[]));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
