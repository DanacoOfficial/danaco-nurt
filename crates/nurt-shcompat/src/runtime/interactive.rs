// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-shcompat::runtime::interactive
// Responsibility:   The interactive shell: prompts, line editing, history, completion and job notices.
// Dependencies:     builtins, jobs, prompt, reedline, shell, sys
// Author:           Danaco Official
// Version:          0.1.6, 2026-12-03
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The interactive shell: prompts, line editing, history, completion and job
//! notices.
//!
//! On a terminal the shell reads lines with a line editor that has a history
//! file and completion of commands, variables and file names. When the input is
//! not a terminal the shell reads lines without the editor and still prints the
//! prompts, as bash does with `-i`.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use reedline::{
    ColumnarMenu, Completer, CompletionResult, Emacs, FileBackedHistory, KeyCode, KeyModifiers,
    MenuBuilder, Prompt, PromptEditMode, PromptHistorySearch, Reedline, ReedlineEvent,
    ReedlineMenu, Signal, Span, Suggestion, default_emacs_keybindings,
};

use super::builtins::{KEYWORDS, names, spec_words, state_text};
use super::jobs::JobState;
use super::shell::Shell;
use super::sys::{self, Disposition};
use crate::dialect::Dialect;
use crate::expand::expand_word;
use crate::flow::Interrupt;
use crate::prompt;

/// Name of the completion menu of the line editor.
const MENU_NAME: &str = "completion_menu";

/// Number of history lines kept when `HISTSIZE` is unset.
const DEFAULT_HISTORY_SIZE: usize = 500;

/// The signals that an interactive shell ignores.
const IGNORED_SIGNALS: [i32; 5] = [
    libc::SIGINT,
    libc::SIGQUIT,
    libc::SIGTERM,
    libc::SIGTSTP,
    libc::SIGTTOU,
];

/// The data that the completion of the line editor uses; the shell refreshes
/// it before each prompt.
#[derive(Debug, Default, Clone)]
struct CompletionData {
    commands: Vec<String>,
    variables: Vec<String>,
    specs: BTreeMap<String, Vec<String>>,
}

struct Suggestions {
    data: Arc<Mutex<CompletionData>>,
}

impl Suggestions {
    fn candidates(&self, line: &str, pos: usize) -> (usize, Vec<String>) {
        let before = &line[..pos.min(line.len())];
        let start = before
            .rfind(|c: char| {
                c.is_whitespace() || matches!(c, '|' | ';' | '&' | '(' | '<' | '>' | '=')
            })
            .map_or(0, |index| {
                index + before[index..].chars().next().map_or(1, char::len_utf8)
            });
        let word = &before[start..];
        let head = before[..start].trim_end();
        let at_command = head.is_empty()
            || head.ends_with('|')
            || head.ends_with(';')
            || head.ends_with('&')
            || head.ends_with('(')
            || head.ends_with('{');
        let Ok(data) = self.data.lock() else {
            return (start, Vec::new());
        };
        if let Some(name) = word.strip_prefix('$') {
            let name = name.trim_start_matches('{');
            let skip = word.len() - name.len();
            let found = data
                .variables
                .iter()
                .filter(|variable| variable.starts_with(name))
                .map(|variable| format!("{}{variable}", &word[..skip]))
                .collect();
            return (start, found);
        }
        if at_command && !word.contains('/') {
            let mut found: Vec<String> = data
                .commands
                .iter()
                .filter(|command| command.starts_with(word))
                .cloned()
                .collect();
            found.sort();
            found.dedup();
            return (start, found);
        }
        let first = head.split_whitespace().next().unwrap_or_default();
        let mut found: Vec<String> = data
            .specs
            .get(first)
            .map(|words| {
                words
                    .iter()
                    .filter(|w| w.starts_with(word))
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        if found.is_empty() {
            found = file_candidates(word);
        }
        (start, found)
    }
}

impl Completer for Suggestions {
    fn complete(&mut self, line: &str, pos: usize) -> CompletionResult {
        let (start, found) = self.candidates(line, pos);
        let suggestions: Vec<Suggestion> = found
            .into_iter()
            .map(|value| Suggestion {
                value,
                span: Span::new(start, pos),
                append_whitespace: false,
                ..Suggestion::default()
            })
            .collect();
        CompletionResult::fresh(suggestions)
    }
}

fn file_candidates(word: &str) -> Vec<String> {
    let (directory, prefix) = match word.rfind('/') {
        Some(slash) => (&word[..=slash], &word[slash + 1..]),
        None => ("", word),
    };
    let listing = if directory.is_empty() {
        ".".to_owned()
    } else if let Some(rest) = directory.strip_prefix("~/") {
        format!("{}/{rest}", std::env::var("HOME").unwrap_or_default())
    } else {
        directory.to_owned()
    };
    let Ok(entries) = std::fs::read_dir(&listing) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for entry in entries.filter_map(Result::ok) {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !name.starts_with(prefix) || (name.starts_with('.') && !prefix.starts_with('.')) {
            continue;
        }
        let suffix = if entry.path().is_dir() { "/" } else { "" };
        found.push(format!("{directory}{name}{suffix}"));
    }
    found.sort();
    found
}

struct ShellPrompt {
    text: String,
}

impl Prompt for ShellPrompt {
    fn render_prompt_left(&self) -> Cow<'_, str> {
        Cow::Borrowed(&self.text)
    }

    fn render_prompt_right(&self) -> Cow<'_, str> {
        Cow::Borrowed("")
    }

    fn render_prompt_indicator(&self, _edit_mode: PromptEditMode) -> Cow<'_, str> {
        Cow::Borrowed("")
    }

    fn render_prompt_multiline_indicator(&self) -> Cow<'_, str> {
        Cow::Borrowed("")
    }

    fn render_prompt_history_search_indicator(
        &self,
        _history_search: PromptHistorySearch,
    ) -> Cow<'_, str> {
        Cow::Borrowed("(reverse-i-search) ")
    }
}

/// One logical line read from the user.
enum Input {
    Line(String),
    Interrupted,
    End,
}

/// The way the shell reads lines.
enum Reader {
    Editor(Box<Reedline>),
    Plain,
}

fn setup_terminal(shell: &mut Shell) {
    for signal in IGNORED_SIGNALS {
        let _ = sys::set_signal(signal, Disposition::Ignore);
    }
    if !sys::isatty(0) {
        let _ = sys::set_signal(libc::SIGTTIN, Disposition::Ignore);
        return;
    }
    for _ in 0..16 {
        match sys::tcgetpgrp(0) {
            Ok(foreground) if foreground != sys::getpgrp() => {
                let _ = sys::kill(-sys::getpgrp(), libc::SIGTTIN);
            }
            _ => break,
        }
    }
    let _ = sys::set_signal(libc::SIGTTIN, Disposition::Ignore);
    let _ = sys::setpgid(0, 0);
    let _ = sys::tcsetpgrp(0, sys::getpgrp());
    shell.state.options.monitor = true;
}

fn history_file(shell: &Shell) -> Option<PathBuf> {
    if let Some(path) = shell.state.vars.get_scalar("HISTFILE") {
        return Some(PathBuf::from(path));
    }
    let home = shell.state.vars.get_scalar("HOME")?;
    let name = if shell.state.dialect == Dialect::Bash {
        ".bash_history"
    } else {
        ".sh_history"
    };
    Some(PathBuf::from(home).join(name))
}

fn build_editor(shell: &Shell, data: Arc<Mutex<CompletionData>>) -> Reedline {
    let mut keybindings = default_emacs_keybindings();
    keybindings.add_binding(
        KeyModifiers::NONE,
        KeyCode::Tab,
        ReedlineEvent::UntilFound(vec![
            ReedlineEvent::Menu(MENU_NAME.to_owned()),
            ReedlineEvent::MenuNext,
        ]),
    );
    let mut editor = Reedline::create()
        .with_completer(Box::new(Suggestions { data }))
        .with_menu(ReedlineMenu::EngineCompleter(Box::new(
            ColumnarMenu::default().with_name(MENU_NAME),
        )))
        .with_edit_mode(Box::new(Emacs::new(keybindings)));
    let size = shell
        .state
        .vars
        .get_scalar("HISTSIZE")
        .and_then(|text| text.trim().parse::<usize>().ok())
        .unwrap_or(DEFAULT_HISTORY_SIZE);
    if let Some(path) = history_file(shell) {
        if let Ok(history) = FileBackedHistory::with_file(size, path) {
            editor = editor.with_history(Box::new(history));
        }
    }
    editor
}

fn refresh_completion(
    shell: &Shell,
    data: &Arc<Mutex<CompletionData>>,
    cache: &mut (String, Vec<String>),
) {
    let path = shell.state.vars.get_scalar("PATH").unwrap_or_default();
    if cache.0 != path {
        let mut commands = Vec::new();
        for directory in path.split(':') {
            let directory = if directory.is_empty() { "." } else { directory };
            if let Ok(entries) = std::fs::read_dir(directory) {
                for entry in entries.filter_map(Result::ok) {
                    commands.push(entry.file_name().to_string_lossy().into_owned());
                }
            }
        }
        *cache = (path, commands);
    }
    let mut commands = cache.1.clone();
    commands.extend(names(shell.state.dialect).into_iter().map(str::to_owned));
    commands.extend(shell.functions.keys().cloned());
    commands.extend(shell.aliases.keys().cloned());
    commands.extend(KEYWORDS.iter().map(|keyword| (*keyword).to_owned()));
    let specs: BTreeMap<String, Vec<String>> = shell
        .completions
        .iter()
        .map(|(command, options)| (command.clone(), spec_words(shell, options)))
        .collect();
    if let Ok(mut guard) = data.lock() {
        *guard = CompletionData {
            commands,
            variables: shell.state.vars.names(),
            specs,
        };
    }
}

fn expand_prompt(shell: &mut Shell, variable: &str, default: &str) -> String {
    let raw = shell
        .state
        .vars
        .get_scalar(variable)
        .unwrap_or_else(|| default.to_owned());
    let escaped = prompt::expand(&shell.state, &raw);
    if shell.state.dialect == Dialect::Bash && !shell.state.options.shopt("promptvars") {
        return escaped;
    }
    match crate::parser::parse_quoted_text(&escaped, shell.state.dialect) {
        Ok(word) => expand_word(shell, &word).unwrap_or(escaped),
        Err(_) => escaped,
    }
}

fn is_complete(shell: &Shell, text: &str) -> bool {
    let backslashes = text.chars().rev().take_while(|c| *c == '\\').count();
    if backslashes % 2 == 1 {
        return false;
    }
    match crate::parser::parse(text, shell.state.dialect) {
        Ok(_) => true,
        Err(error) => !error.incomplete,
    }
}

fn read_plain_line(prompt_text: &str) -> Option<String> {
    use std::io::Write;
    let _ = std::io::stderr().write_all(prompt_text.as_bytes());
    let mut bytes = Vec::new();
    loop {
        match sys::read_byte(0) {
            Ok(Some(b'\n')) => break,
            Ok(Some(byte)) => bytes.push(byte),
            Ok(None) | Err(_) => {
                if bytes.is_empty() {
                    return None;
                }
                break;
            }
        }
    }
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

fn read_one(reader: &mut Reader, prompt_text: &str) -> Input {
    match reader {
        Reader::Editor(editor) => {
            let prompt = ShellPrompt {
                text: prompt_text.to_owned(),
            };
            match editor.read_line(&prompt) {
                Ok(Signal::Success(line)) => Input::Line(line),
                Ok(Signal::CtrlC(_)) => Input::Interrupted,
                Ok(_) | Err(_) => Input::End,
            }
        }
        Reader::Plain => match read_plain_line(prompt_text) {
            Some(line) => Input::Line(line),
            None => Input::End,
        },
    }
}

fn read_logical_line(shell: &mut Shell, reader: &mut Reader) -> Input {
    let first = expand_prompt(shell, "PS1", "\\s-\\v\\$ ");
    let mut buffer = String::new();
    let mut prompt_text = first;
    loop {
        match read_one(reader, &prompt_text) {
            Input::Line(line) => {
                if !buffer.is_empty() {
                    buffer.push('\n');
                }
                buffer.push_str(&line);
                if is_complete(shell, &buffer) {
                    return Input::Line(buffer);
                }
                prompt_text = expand_prompt(shell, "PS2", "> ");
            }
            Input::Interrupted => return Input::Interrupted,
            Input::End => {
                return if buffer.is_empty() {
                    Input::End
                } else {
                    Input::Line(buffer)
                };
            }
        }
    }
}

/// Prints the finished and the stopped jobs once, before the next prompt.
fn notify_jobs(shell: &mut Shell) {
    shell.jobs.reap();
    let current = shell.jobs.current_id();
    let previous = shell.jobs.previous_id();
    let pending: Vec<usize> = shell
        .jobs
        .all()
        .iter()
        .filter(|job| {
            !job.notified && matches!(job.state, JobState::Done(_) | JobState::Stopped(_))
        })
        .map(|job| job.id)
        .collect();
    for id in pending {
        let Some(job) = shell.jobs.get(id).cloned() else {
            continue;
        };
        let marker = if Some(id) == current {
            '+'
        } else if Some(id) == previous {
            '-'
        } else {
            ' '
        };
        shell.err_text(&format!(
            "[{id}]{marker}  {:<24}{}\n",
            state_text(job.state),
            job.command
        ));
        if let Some(entry) = shell.jobs.get_mut(id) {
            entry.notified = true;
        }
    }
    shell.jobs.remove_notified();
    shell.state.job_count = shell.jobs.live_count();
}

/// Expands the history references `!!`, `!$`, `!^`, `!*`, `!n`, `!-n` and
/// `!prefix` and the quick substitution `^old^new`. Returns the new line, or
/// `None` when the line has no reference, or the error of a reference that
/// finds nothing.
fn expand_history(line: &str, history: &[String]) -> Result<Option<String>, String> {
    if let Some(rest) = line.strip_prefix('^') {
        let mut parts = rest.splitn(3, '^');
        let (old, new) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
        let Some(last) = history.last() else {
            return Err("^: event not found".to_owned());
        };
        if !last.contains(old) || old.is_empty() {
            return Err(format!("^{old}: substitution failed"));
        }
        return Ok(Some(last.replacen(old, new, 1)));
    }
    let chars: Vec<char> = line.chars().collect();
    let mut out = String::new();
    let mut changed = false;
    let mut i = 0;
    let mut quote = None;
    while i < chars.len() {
        let c = chars[i];
        match (c, quote) {
            ('\'', None) => quote = Some('\''),
            ('\'', Some('\'')) => quote = None,
            ('"', None) => quote = Some('"'),
            ('"', Some('"')) => quote = None,
            ('\\', None) => {
                out.push(c);
                if let Some(next) = chars.get(i + 1) {
                    out.push(*next);
                    i += 1;
                }
                i += 1;
                continue;
            }
            ('!', None | Some('"')) => {
                let Some(&next) = chars.get(i + 1) else {
                    out.push(c);
                    i += 1;
                    continue;
                };
                if next.is_whitespace() || next == '=' || next == '(' {
                    out.push(c);
                    i += 1;
                    continue;
                }
                let (text, used) = history_event(&chars[i + 1..], history)?;
                out.push_str(&text);
                changed = true;
                i += 1 + used;
                continue;
            }
            _ => {}
        }
        out.push(c);
        i += 1;
    }
    Ok(changed.then_some(out))
}

fn history_event(chars: &[char], history: &[String]) -> Result<(String, usize), String> {
    let not_found = |text: &str| format!("!{text}: event not found");
    let last = history.last();
    match chars[0] {
        '!' => last
            .map(|line| (line.clone(), 1))
            .ok_or_else(|| not_found("!")),
        '$' => last
            .and_then(|line| line.split_whitespace().last().map(str::to_owned))
            .map(|word| (word, 1))
            .ok_or_else(|| not_found("$")),
        '^' => last
            .and_then(|line| line.split_whitespace().nth(1).map(str::to_owned))
            .map(|word| (word, 1))
            .ok_or_else(|| not_found("^")),
        '*' => last
            .map(|line| {
                let words: Vec<&str> = line.split_whitespace().skip(1).collect();
                (words.join(" "), 1)
            })
            .ok_or_else(|| not_found("*")),
        _ => {
            let negative = chars[0] == '-';
            let start = usize::from(negative);
            let digits: String = chars[start..]
                .iter()
                .take_while(|c| c.is_ascii_digit())
                .collect();
            if !digits.is_empty() {
                let number: usize = digits.parse().map_err(|_| not_found(&digits))?;
                let used = start + digits.len();
                let index = if negative {
                    history.len().checked_sub(number)
                } else {
                    number.checked_sub(1)
                };
                return index
                    .and_then(|i| history.get(i))
                    .map(|line| (line.clone(), used))
                    .ok_or_else(|| not_found(&digits));
            }
            let prefix: String = chars
                .iter()
                .take_while(|c| {
                    !c.is_whitespace() && !matches!(c, ';' | '&' | '|' | ')' | '"' | '\'')
                })
                .collect();
            let used = prefix.chars().count();
            history
                .iter()
                .rev()
                .find(|line| line.starts_with(&prefix))
                .map(|line| (line.clone(), used))
                .ok_or_else(|| not_found(&prefix))
        }
    }
}

/// Runs the interactive shell until the user ends it; returns the exit status.
pub(crate) fn run(shell: &mut Shell) -> i32 {
    setup_terminal(shell);
    if shell.state.dialect == Dialect::Bash {
        shell.state.options.set_shopt("set:histexpand", true);
    }
    let data = Arc::new(Mutex::new(CompletionData::default()));
    let mut reader = if sys::isatty(0) && sys::isatty(2) {
        Reader::Editor(Box::new(build_editor(shell, Arc::clone(&data))))
    } else {
        Reader::Plain
    };
    let mut path_cache: (String, Vec<String>) = (String::new(), Vec::new());
    let mut history: Vec<String> = Vec::new();
    let mut status = 0;
    loop {
        notify_jobs(shell);
        if let Some(command) = shell.state.vars.get_scalar("PROMPT_COMMAND") {
            let saved = shell.state.status;
            let _ = shell.run_script_text(&command, false);
            shell.state.status = saved;
        }
        if let Err(Interrupt::Exit(code)) = shell.run_pending_traps() {
            status = code;
            break;
        }
        refresh_completion(shell, &data, &mut path_cache);
        let line = match read_logical_line(shell, &mut reader) {
            Input::Line(line) => line,
            Input::Interrupted => {
                shell.err_text("\n");
                shell.state.status = 130;
                continue;
            }
            Input::End => {
                if shell.state.options.ignoreeof {
                    shell.err_text("Use \"exit\" to leave the shell.\n");
                    continue;
                }
                shell.err_text(if shell.state.options.login {
                    "logout\n"
                } else {
                    "exit\n"
                });
                break;
            }
        };
        if line.trim().is_empty() {
            continue;
        }
        let line = if shell.state.options.shopt("set:histexpand") {
            match expand_history(&line, &history) {
                Ok(Some(expanded)) => {
                    shell.err_text(&format!("{expanded}\n"));
                    expanded
                }
                Ok(None) => line,
                Err(message) => {
                    shell.error(&message);
                    continue;
                }
            }
        } else {
            line
        };
        history.push(line.clone());
        shell.state.history_number = history.len() + 1;
        shell.state.command_number += 1;
        match shell.run_script_text(&line, false) {
            Ok(value) | Err(Interrupt::Discard(value) | Interrupt::Return(value)) => {
                status = value;
                shell.state.status = value;
            }
            Err(Interrupt::Exit(code)) => {
                status = code;
                break;
            }
            Err(Interrupt::Break(_) | Interrupt::Continue(_)) => {}
        }
    }
    if let Some(code) = shell.run_exit_trap() {
        status = code;
    }
    status
}

#[cfg(test)]
mod tests {
    use super::{expand_history, file_candidates};

    fn history(lines: &[&str]) -> Vec<String> {
        lines.iter().map(|l| (*l).to_owned()).collect()
    }

    #[test]
    fn expands_history_references() {
        let past = history(&["ls -l /tmp", "echo one two", "make all"]);
        assert_eq!(
            expand_history("!!", &past).unwrap().as_deref(),
            Some("make all")
        );
        assert_eq!(
            expand_history("sudo !!", &past).unwrap().as_deref(),
            Some("sudo make all")
        );
        assert_eq!(
            expand_history("echo !$", &past).unwrap().as_deref(),
            Some("echo all")
        );
        assert_eq!(
            expand_history("!2", &past).unwrap().as_deref(),
            Some("echo one two")
        );
        assert_eq!(
            expand_history("!-3", &past).unwrap().as_deref(),
            Some("ls -l /tmp")
        );
        assert_eq!(
            expand_history("!ec", &past).unwrap().as_deref(),
            Some("echo one two")
        );
        assert_eq!(
            expand_history("^all^clean", &past).unwrap().as_deref(),
            Some("make clean")
        );
        assert_eq!(
            expand_history("echo !*", &past).unwrap().as_deref(),
            Some("echo all")
        );
    }

    #[test]
    fn leaves_quoted_and_plain_exclamation_marks() {
        let past = history(&["ls"]);
        assert_eq!(expand_history("echo 'a!!'", &past).unwrap(), None);
        assert_eq!(expand_history("echo a! b", &past).unwrap(), None);
        assert_eq!(expand_history("echo \\!!", &past).unwrap(), None);
        assert!(expand_history("!zzz", &past).is_err());
        assert!(expand_history("!!", &[]).is_err());
    }

    #[test]
    fn completes_file_names_with_a_slash_for_directories() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("sub")).unwrap();
        std::fs::write(dir.path().join("sample.txt"), "").unwrap();
        let base = format!("{}/", dir.path().display());
        let found = file_candidates(&format!("{base}s"));
        assert_eq!(found, [format!("{base}sample.txt"), format!("{base}sub/")]);
        assert!(file_candidates(&format!("{base}x")).is_empty());
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
