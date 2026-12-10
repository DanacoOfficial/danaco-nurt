// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-shcompat::runtime::interactive
// Responsibility:   The interactive shell: prompts, line editing, history, completion and job notices.
// Dependencies:     builtins, completion, history, jobs, prompt, reedline, shell, sys
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The interactive shell: prompts, line editing, history, completion and job
//! notices.
//!
//! On a terminal the shell reads lines with a line editor that has the history
//! list of the shell and completion of commands, variables and file names, and
//! the programmable completion of `complete`. When the input is not a terminal
//! the shell reads lines without the editor and still prints the prompts, as
//! bash does with `-i`. In both cases the lines go through history expansion
//! and into the history list of the shell, which `history` and `fc` use.

use std::borrow::Cow;
use std::sync::Arc;
use std::sync::atomic::{AtomicPtr, Ordering};

use reedline::{
    ColumnarMenu, Completer, CompletionResult, EditCommand, Emacs, FileBackedHistory, HistoryItem,
    MenuBuilder, Prompt, PromptEditMode, PromptHistorySearch, Reedline, ReedlineMenu, Signal, Span,
    Suggestion, Vi, default_vi_visual_keybindings,
};

use super::builtins::state_text;
use super::completion::engine::complete_line;
use super::history::expand::{Characters, Outcome, expand};
use super::history::{self, remember};
use super::jobs::JobState;
use super::readline::Action;
use super::readline::editor::{COMMAND_PREFIX, emacs_bindings, keys_of_command, vi_bindings};
use super::shell::Shell;
use super::sys::{self, Disposition};
use crate::dialect::Dialect;
use crate::expand::expand_word;
use crate::flow::Interrupt;
use crate::prompt;

/// Name of the completion menu of the line editor.
const MENU_NAME: &str = "completion_menu";

/// Number of history lines the line editor keeps when `HISTSIZE` is unset.
const DEFAULT_HISTORY_SIZE: usize = 500;

/// The signals that an interactive shell ignores.
const IGNORED_SIGNALS: [i32; 5] = [
    libc::SIGINT,
    libc::SIGQUIT,
    libc::SIGTERM,
    libc::SIGTSTP,
    libc::SIGTTOU,
];

/// The place where the completion of the line editor finds the shell: the
/// pointer is set right before the editor reads a line and cleared right after
/// it, and it is used only while the editor reads.
type ShellHandle = Arc<AtomicPtr<Shell>>;

struct Suggestions {
    shell: ShellHandle,
}

impl Completer for Suggestions {
    #[allow(
        unsafe_code,
        reason = "the completion runs shell code while the editor holds the shell"
    )]
    /// Completes the line at the position.
    fn complete(&mut self, line: &str, pos: usize) -> CompletionResult {
        let pointer = self.shell.load(Ordering::Acquire);
        if pointer.is_null() {
            return CompletionResult::fresh(Vec::new());
        }
        // The pointer comes from the `&mut Shell` that `read_one` holds for the
        // whole call of the editor, and the editor calls the completion on the
        // same thread from inside `read_line`.
        // SAFETY: nothing else uses the shell until `read_line` returns.
        let shell = unsafe { &mut *pointer };
        let completion = complete_line(shell, line, pos);
        let suggestions: Vec<Suggestion> = completion
            .items
            .into_iter()
            .map(|item| Suggestion {
                value: item.value,
                span: Span::new(completion.start, pos),
                append_whitespace: item.append_space,
                ..Suggestion::default()
            })
            .collect();
        CompletionResult::fresh(suggestions)
    }
}

struct ShellPrompt {
    text: String,
}

impl Prompt for ShellPrompt {
    /// Returns the left part of the prompt.
    fn render_prompt_left(&self) -> Cow<'_, str> {
        Cow::Borrowed(&self.text)
    }

    /// Returns the right part of the prompt, which is empty.
    fn render_prompt_right(&self) -> Cow<'_, str> {
        Cow::Borrowed("")
    }

    /// Returns the indicator of the prompt, which is empty.
    fn render_prompt_indicator(&self, _edit_mode: PromptEditMode) -> Cow<'_, str> {
        Cow::Borrowed("")
    }

    /// Returns the multiline indicator of the prompt, which is empty.
    fn render_prompt_multiline_indicator(&self) -> Cow<'_, str> {
        Cow::Borrowed("")
    }

    /// Returns the indicator of the history search of the prompt.
    fn render_prompt_history_search_indicator(
        &self,
        _history_search: PromptHistorySearch,
    ) -> Cow<'_, str> {
        Cow::Borrowed("(reverse-i-search) ")
    }
}

/// One logical line read from the user.
enum Input {
    /// A complete command.
    Line(String),
    /// A line that is not run: a reference that found nothing, or `:p`.
    Skipped,
    /// The user pressed Ctrl-C.
    Interrupted,
    /// The input ended.
    End,
}

/// The way the shell reads lines.
enum Reader {
    Editor(ShellHandle),
    Plain,
}

/// Prepares the terminal and the signals of the interactive shell.
fn setup_terminal(shell: &mut Shell) {
    for signal in IGNORED_SIGNALS {
        sys::set_signal(signal, Disposition::Ignore).ok();
    }
    if !sys::isatty(0) {
        sys::set_signal(libc::SIGTTIN, Disposition::Ignore).ok();
        return;
    }
    for _ in 0..16 {
        match sys::tcgetpgrp(0) {
            Ok(foreground) if foreground != sys::getpgrp() => {
                sys::kill(-sys::getpgrp(), libc::SIGTTIN).ok();
            }
            _ => break,
        }
    }
    sys::set_signal(libc::SIGTTIN, Disposition::Ignore).ok();
    sys::setpgid(0, 0).ok();
    sys::tcsetpgrp(0, sys::getpgrp()).ok();
    shell.state.options.monitor = true;
}

/// Builds the line editor of the shell.
fn build_editor(shell: &Shell, handle: ShellHandle) -> Reedline {
    let editor = Reedline::create()
        .with_completer(Box::new(Suggestions { shell: handle }))
        .with_menu(ReedlineMenu::EngineCompleter(Box::new(
            ColumnarMenu::default().with_name(MENU_NAME),
        )));
    let vi = shell.state.options.shopt("set:vi") || shell.readline.vi_mode();
    let mut editor = if vi {
        let (insert, normal) = vi_bindings(&shell.readline, MENU_NAME);
        editor.with_edit_mode(Box::new(Vi::new(
            insert,
            normal,
            default_vi_visual_keybindings(),
        )))
    } else {
        editor.with_edit_mode(Box::new(Emacs::new(emacs_bindings(
            &shell.readline,
            MENU_NAME,
        ))))
    };
    let size = history::size_limit(shell)
        .unwrap_or(DEFAULT_HISTORY_SIZE)
        .max(1);
    if let Ok(list) = FileBackedHistory::new(size) {
        editor = editor.with_history(Box::new(list));
    }
    editor
}

/// Gives the line editor the entries of the history list of the shell, so that
/// the keys that walk through the history see what `history` shows.
fn sync_editor_history(editor: &mut Reedline, shell: &Shell) {
    let list = editor.history_mut();
    list.clear().ok();
    for entry in &shell.history.entries {
        list.save(HistoryItem::from_command_line(entry.text.clone()))
            .ok();
    }
}

/// Runs the shell command that `bind -x` bound to the keys of a host command
/// of the editor: the command sees the line in `READLINE_LINE` and the cursor in
/// `READLINE_POINT`, and the editor takes both back afterwards.
fn run_bound_command(shell: &mut Shell, editor: &mut Reedline, host: &str) {
    let Some(keys) = keys_of_command(host) else {
        return;
    };
    let map = shell.readline.current_map();
    let command = match shell.readline.map(map).action_of(&keys) {
        Some(Action::Command(command)) => command.clone(),
        _ => return,
    };
    let line = editor.current_buffer_contents().to_owned();
    let point = editor.current_insertion_point();
    shell
        .state
        .vars
        .set_scalar("READLINE_LINE", line.clone())
        .ok();
    shell
        .state
        .vars
        .set_scalar("READLINE_POINT", point.to_string())
        .ok();
    let saved = shell.state.status;
    shell.run_script_text(&command, false).ok();
    shell.state.status = saved;
    let new_line = shell
        .state
        .vars
        .get_scalar("READLINE_LINE")
        .unwrap_or_default();
    let new_point = shell
        .state
        .vars
        .get_scalar("READLINE_POINT")
        .and_then(|text| text.trim().parse::<usize>().ok())
        .unwrap_or(point)
        .min(new_line.len());
    shell.state.vars.unset("READLINE_LINE").ok();
    shell.state.vars.unset("READLINE_POINT").ok();
    if new_line != line || new_point != point {
        editor.run_edit_commands(&[
            EditCommand::Clear,
            EditCommand::InsertString(new_line),
            EditCommand::MoveToPosition {
                position: new_point,
                select: false,
            },
        ]);
    }
}

/// Expands the prompt variable.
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

/// Returns whether the text forms a complete command.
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

/// Reads a line from a standard input that is not a terminal. Bash reads it
/// with its line editor, which shows the prompt and then echoes the line; this
/// does the same, to the standard error.
fn read_plain_line(prompt_text: &str, echo: bool) -> Option<String> {
    use std::io::Write;
    if echo {
        // Readline writes a line break inside a prompt as carriage return and
        // line feed, also when the output is not a terminal.
        let shown = prompt_text.replace('\n', "\r\n");
        std::io::stderr().write_all(shown.as_bytes()).ok();
    } else {
        std::io::stderr().write_all(prompt_text.as_bytes()).ok();
    }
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
    if echo {
        let mut shown = bytes.clone();
        shown.push(b'\n');
        std::io::stderr().write_all(&shown).ok();
    }
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// Reads one line of the input.
fn read_one(reader: &mut Reader, shell: &mut Shell, prompt_text: &str) -> Input {
    match reader {
        Reader::Editor(handle) => {
            let prompt = ShellPrompt {
                text: prompt_text.to_owned(),
            };
            let mut editor = build_editor(shell, Arc::clone(handle));
            sync_editor_history(&mut editor, shell);
            loop {
                handle.store(std::ptr::from_mut(shell), Ordering::Release);
                let read = editor.read_line(&prompt);
                handle.store(std::ptr::null_mut(), Ordering::Release);
                match read {
                    Ok(Signal::Success(line)) if line.starts_with(COMMAND_PREFIX) => {
                        run_bound_command(shell, &mut editor, &line);
                    }
                    Ok(Signal::Success(line)) => return Input::Line(line),
                    Ok(Signal::CtrlC(_)) => return Input::Interrupted,
                    Ok(_) | Err(_) => return Input::End,
                }
            }
        }
        Reader::Plain => match read_plain_line(prompt_text, shell.state.dialect == Dialect::Bash) {
            Some(line) => Input::Line(line),
            None => Input::End,
        },
    }
}

/// Returns the characters of `histchars`, `!^#` by default.
fn history_characters(shell: &Shell) -> Characters {
    let Some(text) = shell.state.vars.get_scalar("histchars") else {
        return Characters::default();
    };
    let mut chars = text.chars();
    let defaults = Characters::default();
    let event = chars.next().unwrap_or(defaults.event);
    let substitution = chars.next().unwrap_or(defaults.substitution);
    Characters {
        event,
        substitution,
        comment: chars.next(),
    }
}

/// Expands the history references of a line and keeps the result in the
/// history list. Returns the text to run, or `None` when the line is not run.
fn prepare_line(shell: &mut Shell, line: &str, continuation: bool) -> Option<String> {
    let mut text = line.to_owned();
    let mut print_only = false;
    let enabled = shell.state.dialect == Dialect::Bash
        && shell.state.options.shopt("set:histexpand")
        && shell.state.options.shopt("set:history");
    if enabled {
        let texts = shell.history.texts();
        let base = shell.history.base;
        match expand(line, &texts, base, history_characters(shell)) {
            Outcome::Unchanged => {}
            Outcome::Changed(expanded) => {
                shell.err_text(&format!("{expanded}\n"));
                text = expanded;
            }
            Outcome::Print(expanded) => {
                shell.err_text(&format!("{expanded}\n"));
                text = expanded;
                print_only = true;
            }
            Outcome::Error(message) => {
                shell.err_text(&format!("{}: {message}\n", shell.state.arg0));
                return None;
            }
        }
    }
    if !text.is_empty() && shell.state.options.shopt("set:history") {
        remember(shell, &text, continuation);
    }
    if print_only { None } else { Some(text) }
}

/// Reads the logical line that may span several physical lines.
fn read_logical_line(shell: &mut Shell, reader: &mut Reader) -> Input {
    shell.state.history_number = shell.history.next_number();
    let first = expand_prompt(shell, "PS1", "");
    let mut buffer = String::new();
    let mut prompt_text = first;
    loop {
        match read_one(reader, shell, &prompt_text) {
            Input::Line(raw) => {
                let continuation = !buffer.is_empty();
                let Some(line) = prepare_line(shell, &raw, continuation) else {
                    return Input::Skipped;
                };
                if continuation {
                    buffer.push('\n');
                }
                buffer.push_str(&line);
                if is_complete(shell, &buffer) {
                    return Input::Line(buffer);
                }
                prompt_text = expand_prompt(shell, "PS2", "> ");
            }
            Input::Interrupted => return Input::Interrupted,
            Input::Skipped => return Input::Skipped,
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

/// Returns how many ends of input the shell passes over before it leaves:
/// the value of `IGNOREEOF` (10 when it is empty or not a number) with
/// `set -o ignoreeof` or when the variable is set; 0 when neither is.
fn ignoreeof_limit(shell: &Shell) -> usize {
    let variable = shell.state.vars.get_scalar("IGNOREEOF");
    if variable.is_none() && !shell.state.options.ignoreeof {
        return 0;
    }
    variable
        .and_then(|text| text.trim().parse::<usize>().ok())
        .unwrap_or(10)
}

/// With `checkwinsize` on, sets `LINES` and `COLUMNS` to the size of the
/// terminal after a command, as bash does.
fn update_window_size(shell: &mut Shell) {
    if shell.state.dialect != Dialect::Bash || !shell.state.options.shopt("checkwinsize") {
        return;
    }
    if let Some((rows, columns)) = sys::window_size(2).or_else(|| sys::window_size(0)) {
        shell.state.vars.set_scalar("LINES", rows.to_string()).ok();
        shell
            .state
            .vars
            .set_scalar("COLUMNS", columns.to_string())
            .ok();
    }
}

/// Handles the end of the input. With `ignoreeof` the shell asks for `exit`
/// and stays, up to the limit; otherwise it says goodbye and prepares to leave.
/// Returns whether the shell stays.
fn stays_after_end_of_input(shell: &mut Shell, end_count: &mut usize) -> bool {
    let limit = ignoreeof_limit(shell);
    if limit > 0 && *end_count < limit {
        *end_count += 1;
        shell.err_text(if shell.state.options.login {
            "Use \"logout\" to leave the shell.\n"
        } else {
            "Use \"exit\" to leave the shell.\n"
        });
        return true;
    }
    shell.err_text(if shell.state.options.login {
        "logout\n"
    } else {
        "exit\n"
    });
    shell.run_logout = shell.state.options.login;
    false
}

/// Runs the interactive shell until the user ends it; returns the exit status.
pub(crate) fn run(shell: &mut Shell) -> i32 {
    setup_terminal(shell);
    if shell.state.dialect == Dialect::Bash {
        super::readline::initialize(shell);
        history::load(shell);
        if !sys::isatty(0) {
            let name = shell.state.arg0.clone();
            shell.err_text(&format!(
                "{name}: cannot set terminal process group (-1): Inappropriate ioctl for device\n{name}: no job control in this shell\n"
            ));
        }
    }
    let handle: ShellHandle = Arc::new(AtomicPtr::new(std::ptr::null_mut()));
    let mut reader = if sys::isatty(0) && sys::isatty(2) {
        Reader::Editor(handle)
    } else {
        Reader::Plain
    };
    let mut status = 0;
    let mut end_count: usize = 0;
    // The number of the next line of the input; `LINENO` counts the lines that
    // a shell reads from a pipe or a file.
    let mut input_line: u32 = 1;
    loop {
        notify_jobs(shell);
        let commands: Vec<String> = shell
            .state
            .vars
            .get("PROMPT_COMMAND")
            .and_then(|variable| variable.value.clone())
            .map(|value| value.values())
            .unwrap_or_default();
        for command in commands {
            let saved = shell.state.status;
            shell.run_script_text(&command, false).ok();
            shell.state.status = saved;
        }
        if let Err(Interrupt::Exit(code)) = shell.run_pending_traps() {
            status = code;
            break;
        }
        let line = match read_logical_line(shell, &mut reader) {
            Input::Line(line) => {
                end_count = 0;
                line
            }
            Input::Skipped => continue,
            Input::Interrupted => {
                shell.err_text("\n");
                shell.state.status = 130;
                continue;
            }
            Input::End => {
                if stays_after_end_of_input(shell, &mut end_count) {
                    continue;
                }
                break;
            }
        };
        let first_line = input_line;
        input_line =
            input_line.saturating_add(u32::try_from(line.lines().count().max(1)).unwrap_or(1));
        if line.trim().is_empty() {
            continue;
        }
        if matches!(reader, Reader::Plain) {
            shell.state.next_text_line = first_line;
        }
        if shell.state.dialect == Dialect::Bash && shell.state.vars.is_set("PS0") {
            let text = expand_prompt(shell, "PS0", "");
            shell.err_text(&text);
        }
        let outcome = shell.run_script_text(&line, false);
        shell.state.command_number += 1;
        update_window_size(shell);
        match outcome {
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
    if shell.state.dialect == Dialect::Bash && shell.state.options.shopt("set:history") {
        history::save(shell);
    }
    super::entry::run_logout_file(shell);
    status
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
