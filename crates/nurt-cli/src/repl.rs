// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cli::repl
// Responsibility:   The interactive session (`nurt repl`).
// Dependencies:     crossterm, nurt_contracts, nurt_core, reedline, serde_json
// Author:           Danaco Official
// Version:          0.1.5, 2026-11-30
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The interactive session (`nurt repl`).
//!
//! On a terminal the session uses the line editor with a history file in the
//! state directory, completion from the command catalog and highlighting.
//! Input that is not a terminal is read line by line without the editor and
//! without the banner, so that a script can be piped into the session.
//!
//! Besides programs the session understands `help`, `jobs`, `bg <program>`,
//! `fg [id]`, `bg [id]`, `kill [id]` and `exit`.
//!
//! Ctrl-C while a program runs cancels that program and returns to the
//! prompt; the session continues. At the prompt Ctrl-C discards the line.
//!
//! A program that needs a terminal (an editor, a pager, `ssh`, `sudo`) gets the
//! terminal of the user. Ctrl-Z stops it and returns to the prompt; it stays in
//! the list of `jobs`, `fg` gives the terminal back to it and `bg` lets it run
//! without the terminal. Ctrl-C reaches the program, not the session.

use std::io::{self, BufRead, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use crossterm::cursor::SetCursorStyle;
use nurt_contracts::envelope::{OutputFormat, Request, RequestOptions};
use nurt_core::terminal as tty;
use nurt_core::{DeliveredEvent, Engine, EventListener, ExecHandle};
use reedline::{
    Color, ColumnarMenu, CompletionResult, CursorConfig, DefaultPrompt, DefaultPromptSegment,
    Emacs, FileBackedHistory, Highlighter, KeyCode, KeyModifiers, MenuBuilder, Prompt,
    PromptEditMode, PromptHistorySearch, Reedline, ReedlineEvent, ReedlineMenu, Signal, Span,
    StyledText, Suggestion, default_emacs_keybindings,
};

use crate::EngineSource;
use crate::app::{CliError, Context, Io, Terminal};
use crate::banner;
use crate::complete::{TokenKind, Vocabulary};
use crate::exit;
use crate::output::{self, Style as Palette};
use crate::text;
use crate::theme::Theme;

/// Number of lines kept in the history file.
const HISTORY_LINES: usize = 1000;
/// Name of the history file in the state directory.
const HISTORY_FILE: &str = "history.txt";
/// Interval at which a running program is checked for an interrupt.
const INTERRUPT_POLL: Duration = Duration::from_millis(50);
/// Name of the completion menu of the line editor.
const MENU_NAME: &str = "completion_menu";
/// Prompt of the session.
const PROMPT: &str = "nurt";
/// Notice written when the session goes on without the line editor.
const PLAIN_INPUT_NOTICE: &str = "nurt: the session continues without the line editor; \
     type a program and press Enter, `exit` ends the session";

/// One line read from the user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Input {
    /// A line of text, without the line ending.
    Line(String),
    /// The user interrupted the line (Ctrl-C); the session continues.
    Interrupted,
    /// The input ended.
    End,
}

/// Source of the lines of a session.
pub trait LineSource {
    /// Reads the next line.
    fn read_line(&mut self) -> Input;

    /// The message of the failure that ended the input, or `None` when the
    /// input ended in the regular way.
    fn failure(&self) -> Option<String> {
        None
    }

    /// Tells the source the base directory of the session before a line is
    /// read. A line editor shows it in its prompt; a source without a prompt
    /// does nothing.
    fn show_base(&mut self, _base: Option<&str>) {}
}

/// Lines read from a stream without editing.
pub struct PlainLines<'a> {
    input: &'a mut dyn BufRead,
}

impl<'a> PlainLines<'a> {
    /// Reads lines from `input`.
    #[must_use]
    pub fn new(input: &'a mut dyn BufRead) -> Self {
        Self { input }
    }
}

impl LineSource for PlainLines<'_> {
    fn read_line(&mut self) -> Input {
        let mut line = String::new();
        match self.input.read_line(&mut line) {
            Ok(0) | Err(_) => Input::End,
            Ok(_) => Input::Line(line.trim_end_matches(['\n', '\r']).to_owned()),
        }
    }
}

/// Interrupt event of the session: set by the Ctrl-C handler, read by the
/// session while a program runs.
#[derive(Debug, Clone, Default)]
pub struct Interrupt {
    raised: Arc<AtomicBool>,
}

impl Interrupt {
    /// Creates an interrupt that is not raised.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Raises the interrupt.
    pub fn raise(&self) {
        self.raised.store(true, Ordering::SeqCst);
    }

    /// Whether the interrupt is raised and not yet taken.
    #[must_use]
    pub fn is_raised(&self) -> bool {
        self.raised.load(Ordering::SeqCst)
    }

    /// Clears the interrupt and returns whether it was raised.
    pub fn take(&self) -> bool {
        self.raised.swap(false, Ordering::SeqCst)
    }

    /// Raises this interrupt on every Ctrl-C of the process.
    ///
    /// # Errors
    ///
    /// Returns the message of the problem when the process already has a
    /// Ctrl-C handler or the handler cannot be installed.
    pub fn install_handler(&self) -> Result<(), String> {
        let interrupt = self.clone();
        ctrlc::set_handler(move || interrupt.raise()).map_err(|error| error.to_string())
    }
}

struct Suggestions(Vocabulary);

impl reedline::Completer for Suggestions {
    fn complete(&mut self, line: &str, pos: usize) -> CompletionResult {
        let (start, found) = self.0.complete(line, pos);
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

struct Coloured(Vocabulary, Theme);

impl Highlighter for Coloured {
    fn highlight(&self, line: &str, _cursor: usize) -> StyledText {
        let mut styled = StyledText::new();
        for (kind, part) in self.0.tokens(line) {
            let style = match kind {
                TokenKind::Command => self.1.gold().bold(),
                TokenKind::Text => self.1.cyan().normal(),
                TokenKind::Pipe => self.1.silver().bold(),
                TokenKind::Space | TokenKind::Word => Default::default(),
            };
            styled.push((style, part));
        }
        styled
    }
}

/// Lines read with the line editor.
pub struct EditorLines {
    editor: Reedline,
    prompt: BrandPrompt,
    failure: Option<String>,
    /// Base directory that the prompt shows.
    shown_base: Option<String>,
}

impl EditorLines {
    /// Creates the editor with completion and highlighting from
    /// `vocabulary`; the history is kept in `history`.
    ///
    /// # Errors
    ///
    /// Returns the message of the problem when the history file cannot be
    /// opened; the editor is then created without a saved history by
    /// [`EditorLines::without_history`].
    pub fn new(vocabulary: &Vocabulary, history: PathBuf) -> Result<Self, String> {
        let file = FileBackedHistory::with_file(HISTORY_LINES, history)
            .map_err(|error| error.to_string())?;
        Ok(Self::build(vocabulary, Some(Box::new(file))))
    }

    /// Creates the editor with a history that is not saved.
    #[must_use]
    pub fn without_history(vocabulary: &Vocabulary) -> Self {
        Self::build(vocabulary, None)
    }

    /// Turns the colours of the prompt and of the highlighting on or off.
    #[must_use]
    pub fn with_colour(self, enabled: bool) -> Self {
        Self {
            editor: self.editor.with_ansi_colors(enabled),
            prompt: self.prompt,
            failure: self.failure,
            shown_base: self.shown_base,
        }
    }

    fn build(vocabulary: &Vocabulary, history: Option<Box<FileBackedHistory>>) -> Self {
        let mut keybindings = default_emacs_keybindings();
        keybindings.add_binding(
            KeyModifiers::NONE,
            KeyCode::Tab,
            ReedlineEvent::UntilFound(vec![
                ReedlineEvent::Menu(MENU_NAME.to_owned()),
                ReedlineEvent::MenuNext,
            ]),
        );
        let theme = Theme::detect();
        let mut editor = Reedline::create()
            .with_completer(Box::new(Suggestions(vocabulary.clone())))
            .with_highlighter(Box::new(Coloured(vocabulary.clone(), theme)))
            .with_menu(ReedlineMenu::EngineCompleter(Box::new(
                ColumnarMenu::default().with_name(MENU_NAME),
            )))
            .with_edit_mode(Box::new(Emacs::new(keybindings)))
            .with_cursor_config(CursorConfig {
                // A blinking underscore while a line is typed; the line editor
                // restores the shape of the terminal when the line is read.
                emacs: Some(SetCursorStyle::BlinkingUnderScore),
                ..CursorConfig::default()
            });
        if let Some(history) = history {
            editor = editor.with_history(history);
        }
        Self {
            editor,
            prompt: BrandPrompt {
                inner: DefaultPrompt::new(
                    DefaultPromptSegment::Basic(prompt_text(None)),
                    DefaultPromptSegment::Empty,
                ),
                theme,
            },
            failure: None,
            shown_base: None,
        }
    }
}

impl LineSource for EditorLines {
    fn read_line(&mut self) -> Input {
        match self.editor.read_line(&self.prompt) {
            Ok(Signal::Success(line)) => Input::Line(line),
            Ok(Signal::CtrlC(_)) => Input::Interrupted,
            Ok(_) => Input::End,
            Err(error) => {
                self.failure = Some(error.to_string());
                Input::End
            }
        }
    }

    fn failure(&self) -> Option<String> {
        self.failure.clone()
    }

    fn show_base(&mut self, base: Option<&str>) {
        if self.shown_base.as_deref() == base {
            return;
        }
        self.shown_base = base.map(str::to_owned);
        self.prompt.inner = DefaultPrompt::new(
            DefaultPromptSegment::Basic(prompt_text(base)),
            DefaultPromptSegment::Empty,
        );
    }
}

/// Text of the prompt before its indicator: the name of the program and,
/// when the session has a base directory, that directory.
fn prompt_text(base: Option<&str>) -> String {
    match base {
        Some(base) => format!("{PROMPT} {base}"),
        None => PROMPT.to_owned(),
    }
}

struct Discard;

impl EventListener for Discard {
    fn deliver(&self, _event: DeliveredEvent) {}
}

struct Job {
    id: u32,
    program: String,
    handle: ExecHandle,
}

/// State of a session: the engine, the background jobs, the exit code of
/// the last program and the base directory.
///
/// The base directory is the directory against which the session resolves
/// the relative paths of the programs typed in it: every program runs with it
/// as the call parameter `base`. It is a state of the session only; the
/// language has no current directory, and the journal records absolute paths.
pub struct Session<'a> {
    engine: &'a Engine,
    style: Palette,
    jobs: Vec<Job>,
    next_job: u32,
    last: u8,
    interrupt: Interrupt,
    id: String,
    base: Option<PathBuf>,
}

enum Flow {
    Continue,
    Exit,
}

/// The directory that `cd` makes the base directory: `target` itself when it
/// is absolute, else `target` below `base`, without `.` and `..` segments.
///
/// # Errors
///
/// Returns the reason when a relative `target` has no base directory to
/// start from or the result is not an existing directory.
fn resolve_base(base: Option<&Path>, target: &Path) -> Result<PathBuf, String> {
    let joined = if target.is_absolute() {
        target.to_path_buf()
    } else {
        match base {
            Some(base) => base.join(target),
            None => {
                return Err(format!(
                    "`{}` is relative and the session has no base directory; give an absolute path",
                    target.display()
                ));
            }
        }
    };
    let mut resolved = PathBuf::new();
    for component in joined.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                resolved.pop();
            }
            other => resolved.push(other),
        }
    }
    if resolved.is_dir() {
        Ok(resolved)
    } else {
        Err(format!("`{}` is not a directory", resolved.display()))
    }
}

fn split_word(line: &str) -> (&str, &str) {
    match line.split_once(char::is_whitespace) {
        Some((word, rest)) => (word, rest.trim()),
        None => (line, ""),
    }
}

impl<'a> Session<'a> {
    /// Creates a session on `engine`; `style` colours the output.
    #[must_use]
    pub fn new(engine: &'a Engine, style: Palette) -> Self {
        let id = format!(
            "repl:{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |elapsed| elapsed.as_nanos())
        );
        engine.set_console(Some(id.clone()));
        Self {
            engine,
            style,
            jobs: Vec::new(),
            next_job: 1,
            last: exit::SUCCESS,
            interrupt: Interrupt::new(),
            id,
            base: None,
        }
    }

    /// Starts the session with `base` as its base directory; a path that is
    /// not absolute is left out.
    #[must_use]
    pub fn with_base(mut self, base: Option<PathBuf>) -> Self {
        self.base = base.filter(|path| path.is_absolute());
        self
    }

    /// Base directory of the session, when it has one.
    #[must_use]
    pub fn base(&self) -> Option<&Path> {
        self.base.as_deref()
    }

    /// Uses `interrupt` as the event that cancels the program in the
    /// foreground.
    #[must_use]
    pub fn with_interrupt(mut self, interrupt: Interrupt) -> Self {
        self.interrupt = interrupt;
        self
    }

    /// Identifier of the session in the engine.
    #[must_use]
    pub fn id(&self) -> &str {
        &self.id
    }

    /// Exit code of the last program that ran.
    #[must_use]
    pub fn last_exit_code(&self) -> u8 {
        self.last
    }

    /// Reads and runs lines until the input ends or the user exits.
    ///
    /// # Errors
    ///
    /// Returns the error of writing to the output.
    pub fn run(
        &mut self,
        lines: &mut dyn LineSource,
        out: &mut dyn Write,
        err: &mut dyn Write,
    ) -> io::Result<()> {
        self.read_lines(lines, out, err)?;
        self.cancel_all();
        Ok(())
    }

    /// Reads and runs the lines of `editor` and, when the editor stops with a
    /// failure, the lines of `plain`: a terminal that the line editor cannot
    /// use still gets a session, without editing, completion and history.
    ///
    /// # Errors
    ///
    /// Returns the error of writing to the output.
    pub fn run_with_plain_input(
        &mut self,
        editor: &mut dyn LineSource,
        plain: &mut dyn LineSource,
        out: &mut dyn Write,
        err: &mut dyn Write,
    ) -> io::Result<()> {
        self.read_lines(editor, out, err)?;
        if editor.failure().is_some() {
            writeln!(err, "{PLAIN_INPUT_NOTICE}")?;
            self.read_lines(plain, out, err)?;
        }
        self.cancel_all();
        Ok(())
    }

    fn read_lines(
        &mut self,
        lines: &mut dyn LineSource,
        out: &mut dyn Write,
        err: &mut dyn Write,
    ) -> io::Result<()> {
        loop {
            self.report_terminal_jobs(out)?;
            let shown = self.base.as_ref().map(|base| base.display().to_string());
            lines.show_base(shown.as_deref());
            let line = match lines.read_line() {
                Input::Line(line) => line,
                Input::Interrupted => continue,
                Input::End => {
                    if let Some(message) = lines.failure() {
                        writeln!(err, "nurt: the line editor stopped: {message}")?;
                    }
                    break;
                }
            };
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            if matches!(self.handle(line, out, err)?, Flow::Exit) {
                break;
            }
        }
        Ok(())
    }

    fn handle(&mut self, line: &str, out: &mut dyn Write, err: &mut dyn Write) -> io::Result<Flow> {
        let (word, rest) = split_word(line);
        match word {
            "exit" | "quit" => return Ok(Flow::Exit),
            "help" => self.help(rest, out, err)?,
            "jobs" => self.list_jobs(out)?,
            "bg" => self.background(rest, out, err)?,
            "fg" => self.foreground(rest, out, err)?,
            "kill" => self.kill(rest, out, err)?,
            "wait" => self.wait(rest, out, err)?,
            "cd" if !rest.contains("&&") && !rest.contains(';') => {
                self.change_base(rest, out, err)?;
            }
            _ => {
                let handle = self.start(line);
                self.finish(&handle, out)?;
            }
        }
        Ok(Flow::Continue)
    }

    fn start(&self, program: &str) -> ExecHandle {
        self.interrupt.take();
        tty::set_foreign_job_numbers(self.jobs.iter().map(|job| job.id).collect());
        let options = RequestOptions {
            base: self.base.as_ref().map(|base| base.display().to_string()),
            ..RequestOptions::default()
        };
        self.engine.start(
            &Request::program(program).with_options(options),
            Arc::new(Discard),
        )
    }

    /// `cd`: without an argument writes the base directory of the session;
    /// with a directory makes it the base directory. A relative argument is
    /// resolved against the present base directory.
    fn change_base(
        &mut self,
        argument: &str,
        out: &mut dyn Write,
        err: &mut dyn Write,
    ) -> io::Result<()> {
        let argument = argument
            .strip_prefix('"')
            .and_then(|rest| rest.strip_suffix('"'))
            .unwrap_or(argument);
        if argument.is_empty() {
            match &self.base {
                Some(base) => writeln!(out, "{}", base.display())?,
                None => writeln!(out, "the session has no base directory")?,
            }
            return Ok(());
        }
        match resolve_base(self.base.as_deref(), Path::new(argument)) {
            Ok(base) => {
                self.base = Some(base);
                self.last = exit::SUCCESS;
            }
            Err(problem) => {
                writeln!(err, "nurt: cd: {problem}")?;
                self.last = exit::FAILURE;
            }
        }
        Ok(())
    }

    fn finish(&mut self, handle: &ExecHandle, out: &mut dyn Write) -> io::Result<()> {
        let response = loop {
            if self.interrupt.take() {
                handle.cancel();
            }
            if let Some(response) = handle.wait(Some(INTERRUPT_POLL)) {
                break response;
            }
        };
        let text = output::render(&response, OutputFormat::Text, self.style);
        writeln!(out, "{text}")?;
        self.last = exit::for_report(&response.report);
        Ok(())
    }

    fn help(&self, topic: &str, out: &mut dyn Write, err: &mut dyn Write) -> io::Result<()> {
        if topic.is_empty() {
            return writeln!(out, "{}", text::help_intro());
        }
        match self.engine.help(topic, None) {
            Ok(help) => writeln!(out, "{}", help.trim_end()),
            Err(error) => writeln!(err, "{}", self.style.error(&error.to_string())),
        }
    }

    fn list_jobs(&self, out: &mut dyn Write) -> io::Result<()> {
        for job in &self.jobs {
            let state = if job.handle.is_finished() {
                "finished"
            } else {
                "running"
            };
            writeln!(out, "[{}] {state} {}", job.id, job.program)?;
        }
        for job in tty::jobs() {
            let state = job.state.word().to_lowercase();
            writeln!(out, "[{}] {state} {}", job.number, job.command)?;
        }
        Ok(())
    }

    /// Writes the changes of state of the jobs on a terminal since the last
    /// prompt: a program that stopped, and one that ended without the
    /// terminal.
    fn report_terminal_jobs(&self, out: &mut dyn Write) -> io::Result<()> {
        for notice in tty::take_notices() {
            let marker = if notice.state == tty::TerminalJobState::Done {
                ' '
            } else {
                '+'
            };
            writeln!(
                out,
                "[{}]{marker} {:<8} {}",
                notice.number,
                notice.state.word(),
                notice.command
            )?;
        }
        Ok(())
    }

    /// The job on a terminal that `argument` names: `None` when the argument
    /// names no such job, `Some(None)` for the current one (an empty argument)
    /// and `Some(Some(number))` for a numbered one. A number that names a job
    /// of the session itself is not a terminal job.
    fn terminal_target(&self, argument: &str) -> Option<Option<u32>> {
        let live: Vec<tty::TerminalJob> = tty::jobs()
            .into_iter()
            .filter(|job| job.state != tty::TerminalJobState::Done)
            .collect();
        if argument.is_empty() {
            return (!live.is_empty()).then_some(None);
        }
        let number: u32 = argument.parse().ok()?;
        if self.jobs.iter().any(|job| job.id == number) {
            return None;
        }
        live.iter()
            .any(|job| job.number == number)
            .then_some(Some(number))
    }

    fn background(
        &mut self,
        program: &str,
        out: &mut dyn Write,
        err: &mut dyn Write,
    ) -> io::Result<()> {
        let argument = program.strip_prefix('%').unwrap_or(program);
        if argument.chars().all(|character| character.is_ascii_digit()) {
            return self.continue_terminal_job(argument, err);
        }
        let taken: Vec<u32> = tty::jobs().iter().map(|job| job.number).collect();
        while taken.contains(&self.next_job) {
            self.next_job += 1;
        }
        let handle = self.start(program);
        let id = self.next_job;
        self.next_job += 1;
        self.jobs.push(Job {
            id,
            program: program.to_owned(),
            handle,
        });
        writeln!(out, "[{id}] started")
    }

    /// `bg` without a program: lets the stopped job on a terminal named by
    /// `argument` (the current one when empty) run without the terminal.
    fn continue_terminal_job(&self, argument: &str, err: &mut dyn Write) -> io::Result<()> {
        let Some(number) = self.terminal_target(argument) else {
            return writeln!(err, "nurt: `bg` needs a program");
        };
        match tty::background(number) {
            Ok(()) => Ok(()),
            Err(error) => writeln!(err, "nurt: {}", error.data().message),
        }
    }

    /// Removes the job named by `argument`, or the newest job when the
    /// argument is empty.
    fn take_job(&mut self, argument: &str) -> Result<Job, String> {
        let index = if argument.is_empty() {
            self.jobs.len().checked_sub(1)
        } else {
            let id: u32 = argument
                .parse()
                .map_err(|_| format!("`{argument}` is not a job number"))?;
            self.jobs.iter().position(|job| job.id == id)
        };
        index
            .map(|index| self.jobs.remove(index))
            .ok_or_else(|| "no such job".to_owned())
    }

    fn foreground(
        &mut self,
        argument: &str,
        out: &mut dyn Write,
        err: &mut dyn Write,
    ) -> io::Result<()> {
        let argument = argument.strip_prefix('%').unwrap_or(argument);
        if let Some(number) = self.terminal_target(argument) {
            return match tty::foreground(number) {
                Ok(_) => Ok(()),
                Err(error) => writeln!(err, "nurt: {}", error.data().message),
            };
        }
        match self.take_job(argument) {
            Ok(job) => self.finish(&job.handle, out),
            Err(message) => writeln!(err, "nurt: {message}"),
        }
    }

    /// `wait`: waits for the job named by `argument`, or for every job of the
    /// session when the argument is empty, and shows their results.
    fn wait(&mut self, argument: &str, out: &mut dyn Write, err: &mut dyn Write) -> io::Result<()> {
        let argument = argument.strip_prefix('%').unwrap_or(argument);
        if argument.is_empty() {
            let jobs: Vec<Job> = self.jobs.drain(..).collect();
            for job in jobs {
                self.finish(&job.handle, out)?;
            }
            return Ok(());
        }
        match self.take_job(argument) {
            Ok(job) => self.finish(&job.handle, out),
            Err(message) => writeln!(err, "nurt: {message}"),
        }
    }

    fn kill(&mut self, argument: &str, out: &mut dyn Write, err: &mut dyn Write) -> io::Result<()> {
        let argument = argument.strip_prefix('%').unwrap_or(argument);
        if let Some(number) = self.terminal_target(argument) {
            return match tty::kill(number) {
                Ok(()) => Ok(()),
                Err(error) => writeln!(err, "nurt: {}", error.data().message),
            };
        }
        match self.take_job(argument) {
            Ok(job) => {
                job.handle.cancel();
                let _response = job.handle.wait(None);
                writeln!(out, "[{}] cancelled", job.id)
            }
            Err(message) => writeln!(err, "nurt: {message}"),
        }
    }

    fn cancel_all(&mut self) {
        for job in self.jobs.drain(..) {
            job.handle.cancel();
            let _response = job.handle.wait(None);
        }
    }
}

/// The prompt of the session: the default prompt with the colours of the
/// identity, the name in gold and the indicator in silver.
struct BrandPrompt {
    inner: DefaultPrompt,
    theme: Theme,
}

impl Prompt for BrandPrompt {
    fn render_prompt_left(&self) -> std::borrow::Cow<'_, str> {
        self.inner.render_prompt_left()
    }

    fn render_prompt_right(&self) -> std::borrow::Cow<'_, str> {
        self.inner.render_prompt_right()
    }

    fn render_prompt_indicator(&self, edit_mode: PromptEditMode) -> std::borrow::Cow<'_, str> {
        self.inner.render_prompt_indicator(edit_mode)
    }

    fn render_prompt_multiline_indicator(&self) -> std::borrow::Cow<'_, str> {
        self.inner.render_prompt_multiline_indicator()
    }

    fn render_prompt_history_search_indicator(
        &self,
        history_search: PromptHistorySearch,
    ) -> std::borrow::Cow<'_, str> {
        self.inner
            .render_prompt_history_search_indicator(history_search)
    }

    fn get_prompt_color(&self) -> Color {
        self.theme.gold()
    }

    fn get_indicator_color(&self) -> Color {
        self.theme.silver()
    }
}

/// Number of causes of a journal problem written below the banner.
const SHOWN_CAUSES: usize = 5;

/// Causes that the journal recorded for the entries it could not recover,
/// the first [`SHOWN_CAUSES`] of them without repetitions.
pub(crate) fn recovery_causes(problem: &nurt_contracts::error::Error) -> Vec<String> {
    let mut causes: Vec<String> = problem
        .data()
        .details
        .get("causes")
        .and_then(serde_json::Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(serde_json::Value::as_str)
        .map(str::to_owned)
        .collect();
    causes.dedup();
    causes.truncate(SHOWN_CAUSES);
    causes
}

/// The banner of the session; scripts, pipes and protocol servers receive
/// none, because the banner exists only on an interactive terminal.
#[must_use]
pub fn banner_for(terminal: Terminal) -> Option<String> {
    terminal.is_interactive().then(text::banner)
}

/// Runs the interactive session.
///
/// # Errors
///
/// Returns the reason the engine cannot be opened or the output cannot be
/// written.
pub fn run(args: &[String], io: &mut Io<'_>, source: &dyn EngineSource) -> Result<u8, CliError> {
    if !args.is_empty() {
        return Err(CliError::Usage("`repl` takes no arguments".to_owned()));
    }
    let context = Context::open(io.terminal, source)?;
    let Io {
        out,
        err,
        input,
        terminal,
    } = io;
    let interrupt = Interrupt::new();
    let mut session =
        Session::new(&context.engine, context.out_style).with_interrupt(interrupt.clone());
    // Every session works in a place, as in every other shell: it starts in
    // the directory the program was started from, also when the lines come
    // from a pipe or a file. An explicit `base` and absolute paths still win.
    session = session.with_base(std::env::current_dir().ok());
    // A recorded volume that did not answer is skipped for the session. The
    // warning is shown once, also when the session is not interactive.
    if let Some(note) = context.engine.volume_note() {
        let _ = writeln!(err, "nurt: {note}");
    }
    if banner_for(*terminal).is_some() {
        writeln!(
            out,
            "{}",
            banner::session_banner(
                text::VERSION,
                &|name| std::env::var(name).ok(),
                context.out_style.is_enabled(),
                Theme::detect(),
            )
        )?;
        if let Err(problem) = interrupt.install_handler() {
            let _ = writeln!(err, "nurt: Ctrl-C does not cancel programs: {problem}");
        }
        // Programs that need a terminal get the terminal of the user, and a
        // program that stops becomes a job of the session.
        let _terminal = tty::enter_interactive_session(true);
        if let Some(problem) = context.engine.journal_problem() {
            // The session runs, but nothing a change replaces is kept until
            // the journal starts again, so the person is told at once.
            let _ = writeln!(
                err,
                "nurt: the journal did not start, so changes cannot be undone: {problem}"
            );
            for cause in recovery_causes(problem) {
                let _ = writeln!(err, "nurt: cause: {cause}");
            }
            let _ = writeln!(
                err,
                "nurt: `nurt journal salvage <volume>` lists the entries that need repair"
            );
        }
        let vocabulary = Vocabulary::from_engine(&context.engine);
        let editor = match context.engine.state_dir() {
            Some(state) => EditorLines::new(&vocabulary, state.root().join(HISTORY_FILE))
                .unwrap_or_else(|problem| {
                    // The session continues; the history is lost on exit.
                    let _ = writeln!(err, "nurt: the history is not saved: {problem}");
                    EditorLines::without_history(&vocabulary)
                }),
            None => EditorLines::without_history(&vocabulary),
        };
        let mut editor = editor.with_colour(context.out_style.is_enabled());
        session.run_with_plain_input(&mut editor, &mut PlainLines::new(*input), *out, *err)?;
    } else {
        session.run(&mut PlainLines::new(*input), *out, *err)?;
    }
    context.engine.end_session(Some(session.id()));
    Ok(session.last_exit_code())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn vocabulary() -> Vocabulary {
        Vocabulary::from_documents(&[json!({
            "format": "nurt-catalog-result/1",
            "commands": [{"name": "find", "params": [{"name": "path"}]}]
        })])
    }

    #[test]
    fn interrupt_is_taken_once() {
        let interrupt = Interrupt::new();
        assert!(!interrupt.take());
        interrupt.raise();
        assert!(interrupt.is_raised());
        assert!(interrupt.take());
        assert!(!interrupt.is_raised());
        assert!(!interrupt.take());
    }

    #[test]
    fn interrupt_clones_share_the_event() {
        let interrupt = Interrupt::new();
        interrupt.clone().raise();
        assert!(interrupt.take());
    }

    #[test]
    fn causes_of_a_journal_problem_are_listed_once_and_bounded() {
        use nurt_contracts::error::{Error, ErrorCode};
        let problem = Error::new(ErrorCode::Io, "entries could not be recovered")
            .with_detail("causes", json!(["a", "a", "b", "c", "d", "e", "f"]));
        assert_eq!(recovery_causes(&problem), ["a", "b", "c", "d", "e"]);
        let plain = Error::new(ErrorCode::Io, "the journal directory cannot be read");
        assert!(recovery_causes(&plain).is_empty());
    }

    #[test]
    fn the_prompt_names_the_base_directory_of_the_session() {
        assert_eq!(prompt_text(None), "nurt");
        assert_eq!(prompt_text(Some("/srv/app")), "nurt /srv/app");
    }

    #[test]
    fn a_base_directory_is_resolved_without_dot_segments() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        std::fs::create_dir_all(root.join("a/b")).unwrap();
        std::fs::write(root.join("file"), b"x").unwrap();
        assert_eq!(
            resolve_base(Some(&root), Path::new("a/./b/..")),
            Ok(root.join("a"))
        );
        assert_eq!(resolve_base(None, &root.join("a/b")), Ok(root.join("a/b")));
        assert!(
            resolve_base(Some(&root), Path::new("file"))
                .unwrap_err()
                .ends_with("is not a directory")
        );
        assert!(
            resolve_base(None, Path::new("a"))
                .unwrap_err()
                .contains("the session has no base directory")
        );
    }

    #[test]
    fn a_line_is_split_at_its_first_white_space() {
        assert_eq!(split_word("find \"/srv\""), ("find", "\"/srv\""));
        assert_eq!(split_word("exit"), ("exit", ""));
        assert_eq!(split_word("fg   3 "), ("fg", "3"));
        assert_eq!(split_word("bg\tfind \"/srv\""), ("bg", "find \"/srv\""));
        assert_eq!(split_word("pom\u{f3}c  \u{15b}"), ("pom\u{f3}c", "\u{15b}"));
        assert_eq!(split_word(""), ("", ""));
    }

    #[test]
    fn plain_lines_keep_blank_lines_and_strip_only_line_endings() {
        let mut input: &[u8] = b"  a \r\n\n\xc5\x82\r";
        let mut lines = PlainLines::new(&mut input);
        assert_eq!(lines.read_line(), Input::Line("  a ".to_owned()));
        assert_eq!(lines.read_line(), Input::Line(String::new()));
        assert_eq!(lines.read_line(), Input::Line("\u{142}".to_owned()));
        assert_eq!(lines.read_line(), Input::End);
    }

    #[test]
    fn interrupt_is_not_raised_when_created_and_cannot_be_taken_twice() {
        let interrupt = Interrupt::default();
        assert!(!interrupt.is_raised());
        interrupt.raise();
        interrupt.raise();
        assert!(interrupt.take());
        assert!(!interrupt.take());
    }

    #[test]
    fn handler_is_installed_once_per_process() {
        let interrupt = Interrupt::new();
        assert!(interrupt.install_handler().is_ok());
        assert!(interrupt.install_handler().is_err());
    }

    #[test]
    fn completer_replaces_the_word_before_the_cursor() {
        let mut completer = Suggestions(vocabulary());
        let found = reedline::Completer::complete(&mut completer, "fi", 2);
        let values: Vec<String> = found
            .suggestions()
            .iter()
            .map(|s| s.value.clone())
            .collect();
        assert_eq!(values, vec!["find".to_owned()]);
    }

    #[test]
    fn highlighter_styles_every_part_of_the_line() {
        let highlighter = Coloured(vocabulary(), Theme::new(true));
        let styled = highlighter.highlight("find path: \"/srv\" | find", 0);
        assert_eq!(styled.raw_string(), "find path: \"/srv\" | find");
        assert!(styled.buffer.len() > 4);
    }

    #[test]
    fn editor_is_created_with_and_without_a_history_file() {
        let temp = tempfile::tempdir().unwrap();
        assert!(EditorLines::new(&vocabulary(), temp.path().join(HISTORY_FILE)).is_ok());
        let _ = EditorLines::without_history(&vocabulary());
        assert!(EditorLines::new(&vocabulary(), temp.path().to_path_buf()).is_err());
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
