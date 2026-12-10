// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cli::repl
// Responsibility:   The interactive session (`nurt repl`).
// Dependencies:     crossterm, nurt_contracts, nurt_core, reedline, serde_json
// Author:           Danaco Official
// Version:          0.1.9, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The interactive session (`nurt repl`).
//!
//! On a terminal the session uses the line editor with a history file in the
//! state directory, completion from the command catalog and highlighting.
//! Input that is not a terminal is read line by line without the editor and
//! without the banner, so that a script can be piped into the session.
//!
//! Besides programs the session understands `help`, `jobs`, `bg <program>`,
//! `fg [id]`, `bg [id]`, `kill [id]` and `exit`, and the words of the shell of
//! [`crate::shell::command`]: `alias`, `unalias`, `prompt`, `edit_mode`,
//! `bind`, `source`, `shell_history` and `fc`. An interactive session reads
//! its startup files before the first prompt, expands the history references
//! `!!`, `!$`, `!n`, `!prefix` and `^old^new`, and expands the aliases of the
//! first word of every stage.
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
use std::process::Command as Process;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, PoisonError};
use std::time::Duration;

use crossterm::cursor::SetCursorStyle;
use nurt_contracts::envelope::{OutputFormat, Request, RequestOptions};
use nurt_core::terminal as tty;
use nurt_core::{DeliveredEvent, Engine, EventListener, ExecHandle};
use nurt_correct::shellrc::{self, Dialect};
use reedline::{
    Color, ColumnarMenu, CompletionResult, CursorConfig, DefaultPrompt, DefaultPromptSegment,
    Emacs, FileBackedHistory, Highlighter, MenuBuilder, Prompt, PromptEditMode,
    PromptHistorySearch, Reedline, ReedlineMenu, Signal, Span, StyledText, Suggestion,
    ValidationResult, Validator, Vi,
};

use crate::EngineSource;
use crate::app::{CliError, Context, Io, Terminal};
use crate::banner;
use crate::complete::{TokenKind, Vocabulary, stage_context};
use crate::exit;
use crate::output::{self, Style as Palette};
use crate::shell::command::{self, Command, CompleteCommand, FcArgs};
use crate::shell::completion::{self, Candidate, ProcessHelp, Surroundings};
use crate::shell::keys::{self, EditMode};
use crate::shell::{
    EditorSettings, PromptSource, Reply, ShellState, fish, history::History, persist, prompt, scan,
    startup, trust,
};
use crate::text;
use crate::theme::Theme;

/// Number of lines kept in the history file.
const HISTORY_LINES: usize = 1000;
/// Name of the history file in the state directory.
const HISTORY_FILE: &str = "history.txt";
/// Interval at which a running program is checked for an interrupt.
const INTERRUPT_POLL: Duration = Duration::from_millis(50);
/// Name of the completion menu of the line editor.
pub(crate) const MENU_NAME: &str = "completion_menu";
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

    /// The words that open the message of the failure of this source.
    fn failure_label(&self) -> &'static str {
        "the line editor stopped"
    }

    /// Tells the source the base directory of the session before a line is
    /// read. A line editor shows it in its prompt; a source without a prompt
    /// does nothing.
    fn show_base(&mut self, _base: Option<&str>) {}

    /// Tells the source the texts of the prompt of the session before a line
    /// is read; a source without a prompt does nothing.
    fn show_prompt(&mut self, _prompt: &PromptView) {}

    /// Tells the source the settings of the line editor when they change; a
    /// source without a line editor does nothing.
    fn configure(&mut self, _settings: &EditorSettings) {}
}

/// Lines read from a stream without editing.
pub struct PlainLines<'a> {
    input: &'a mut dyn BufRead,
    failure: Option<String>,
}

impl<'a> PlainLines<'a> {
    /// Reads lines from `input`.
    #[must_use]
    pub fn new(input: &'a mut dyn BufRead) -> Self {
        Self {
            input,
            failure: None,
        }
    }
}

impl LineSource for PlainLines<'_> {
    fn read_line(&mut self) -> Input {
        let mut line = String::new();
        match self.input.read_line(&mut line) {
            Ok(0) => Input::End,
            Err(error) => {
                self.failure = Some(error.to_string());
                Input::End
            }
            Ok(_) => Input::Line(line.trim_end_matches(['\n', '\r']).to_owned()),
        }
    }

    fn failure(&self) -> Option<String> {
        self.failure.clone()
    }

    fn failure_label(&self) -> &'static str {
        "the input cannot be read"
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

/// The completion of the line editor: the catalog for the commands of the
/// language, the rules of the session for other programs and the files for
/// the text of a program.
struct Suggestions {
    vocabulary: Vocabulary,
    shared: completion::Shared,
}

impl Suggestions {
    fn new(vocabulary: Vocabulary) -> Self {
        Self {
            vocabulary,
            shared: completion::Shared::new(),
        }
    }

    /// The candidates and the byte offset at which the word they replace
    /// starts.
    fn candidates(&self, line: &str, pos: usize) -> (usize, Vec<Candidate>) {
        let mut pos = pos.min(line.len());
        while !line.is_char_boundary(pos) {
            pos -= 1;
        }
        let around = Surroundings::from_process(self.shared.base());
        if let Some(text_start) = scan::open_text_start(&line[..pos]) {
            let found = completion::files(&line[text_start..pos], false, &around)
                .into_iter()
                .filter(|candidate| !candidate.value.contains(['"', '\\']))
                .collect();
            return (text_start, found);
        }
        let (start, names) = self.vocabulary.complete(line, pos);
        if !names.is_empty() {
            let found = names
                .into_iter()
                .map(|value| Candidate {
                    value,
                    description: None,
                })
                .collect();
            return (start, found);
        }
        let context = stage_context(line, pos);
        match context.words.first() {
            Some(first) if !self.vocabulary.owns(first) => {
                let help = ProcessHelp {
                    search: around.path.clone(),
                };
                let mut specs = self
                    .shared
                    .specs
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner);
                let found = completion::candidates(
                    &mut specs,
                    &context.words,
                    &context.prefix,
                    &around,
                    Some(&help),
                );
                (context.start, found)
            }
            _ => (start, Vec::new()),
        }
    }
}

impl reedline::Completer for Suggestions {
    fn complete(&mut self, line: &str, pos: usize) -> CompletionResult {
        let (start, found) = self.candidates(line, pos);
        let suggestions: Vec<Suggestion> = found
            .into_iter()
            .map(|candidate| Suggestion {
                value: candidate.value,
                description: candidate.description,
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

/// The texts of the prompt that the session gives to the line editor. A text
/// that is `None` is the default one.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PromptView {
    /// The left prompt, with its indicator.
    pub left: Option<String>,
    /// The right prompt.
    pub right: Option<String>,
}

/// Decides whether the line editor takes the Enter key as the end of the
/// statement or as a line break inside it.
struct Completeness;

impl Validator for Completeness {
    fn validate(&self, line: &str) -> ValidationResult {
        if scan::balance(line).is_incomplete() {
            ValidationResult::Incomplete
        } else {
            ValidationResult::Complete
        }
    }
}

/// The edit mode of the line editor for `settings`.
fn line_edit_mode(settings: &EditorSettings) -> Box<dyn reedline::EditMode> {
    match settings.mode {
        EditMode::Emacs => Box::new(Emacs::new(keys::emacs_keybindings(&settings.bindings))),
        EditMode::Vi => {
            let (insert, normal, visual) = keys::vi_keybindings(&settings.bindings);
            Box::new(Vi::new(insert, normal, visual))
        }
    }
}

/// A blinking underscore while a line is typed in the emacs mode and in the
/// insert state of the vi mode, a block in the normal state; the line editor
/// restores the shape of the terminal when the line is read.
fn cursor_config() -> CursorConfig {
    CursorConfig {
        emacs: Some(SetCursorStyle::BlinkingUnderScore),
        vi_insert: Some(SetCursorStyle::BlinkingUnderScore),
        vi_normal: Some(SetCursorStyle::SteadyBlock),
        ..CursorConfig::default()
    }
}

/// The program that edits a line on request: `VISUAL`, `EDITOR`, else `vi` on
/// Linux and macOS and `notepad` on Windows.
fn buffer_editor() -> Process {
    let name = std::env::var("VISUAL")
        .ok()
        .filter(|name| !name.is_empty())
        .or_else(|| std::env::var("EDITOR").ok().filter(|name| !name.is_empty()))
        .unwrap_or_else(|| if cfg!(windows) { "notepad" } else { "vi" }.to_owned());
    Process::new(name)
}

/// Lines read with the line editor.
pub struct EditorLines {
    editor: Reedline,
    vocabulary: Vocabulary,
    prompt: ShellPrompt,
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
            vocabulary: self.vocabulary,
            prompt: self.prompt,
            failure: self.failure,
            shown_base: self.shown_base,
        }
    }

    /// Completes the arguments of other programs from the rules in `shared`,
    /// which the session changes with the word `complete`.
    #[must_use]
    pub fn with_completion(self, shared: completion::Shared) -> Self {
        let completer = Suggestions {
            vocabulary: self.vocabulary.clone(),
            shared,
        };
        Self {
            editor: self.editor.with_completer(Box::new(completer)),
            vocabulary: self.vocabulary,
            prompt: self.prompt,
            failure: self.failure,
            shown_base: self.shown_base,
        }
    }

    fn build(vocabulary: &Vocabulary, history: Option<Box<FileBackedHistory>>) -> Self {
        let theme = Theme::detect();
        let edit_file = std::env::temp_dir().join(format!("nurt-edit-{}.nurt", std::process::id()));
        let mut editor = Reedline::create()
            .with_completer(Box::new(Suggestions::new(vocabulary.clone())))
            .with_highlighter(Box::new(Coloured(vocabulary.clone(), theme)))
            .with_menu(ReedlineMenu::EngineCompleter(Box::new(
                ColumnarMenu::default().with_name(MENU_NAME),
            )))
            .with_validator(Box::new(Completeness))
            .with_buffer_editor(buffer_editor(), edit_file)
            .with_edit_mode(line_edit_mode(&EditorSettings::default()))
            .with_cursor_config(cursor_config());
        if let Some(history) = history {
            editor = editor.with_history(history);
        }
        Self {
            editor,
            vocabulary: vocabulary.clone(),
            prompt: ShellPrompt {
                inner: DefaultPrompt::new(
                    DefaultPromptSegment::Basic(prompt_text(None)),
                    DefaultPromptSegment::Empty,
                ),
                view: PromptView::default(),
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

    fn show_prompt(&mut self, view: &PromptView) {
        self.prompt.view = view.clone();
    }

    fn configure(&mut self, settings: &EditorSettings) {
        let editor = std::mem::replace(&mut self.editor, Reedline::create());
        self.editor = editor
            .with_edit_mode(line_edit_mode(settings))
            .with_cursor_config(cursor_config());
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
    shell: ShellState,
    interactive: bool,
    colour: bool,
    replacement: Option<nurt_core::Replacement>,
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

/// Does what a word `complete` asks on the rules `specs` and returns the text
/// to write, or the reason it failed.
fn run_complete(
    specs: &mut completion::Specs,
    command: CompleteCommand,
    around: &Surroundings,
    base: Option<&Path>,
) -> Result<String, String> {
    match command {
        CompleteCommand::Summary => Ok(specs.summary()),
        CompleteCommand::Show(program) => Ok(specs.listing_for(&program)),
        CompleteCommand::Declare(declaration) => {
            let rules = declaration.rules();
            let lines: Vec<String> = rules.iter().map(completion::declaration).collect();
            specs.add_all(rules);
            if declaration.save {
                save_declarations(&lines)
            } else {
                Ok(String::new())
            }
        }
        CompleteCommand::Import(path) => import_completions(specs, &path, base),
        CompleteCommand::Learn(program) => {
            let help = ProcessHelp {
                search: around.path.clone(),
            };
            let added = specs.learn(&program, &help);
            Ok(format!(
                "{added} flags of `{program}` were read from its --help"
            ))
        }
        CompleteCommand::LearnSwitch(allowed) => {
            specs.set_learning(allowed);
            Ok(String::new())
        }
        CompleteCommand::Remove(program) => {
            let removed = specs.remove_program(&program);
            Ok(format!("{removed} rules of `{program}` were removed"))
        }
        CompleteCommand::List {
            words,
            sources,
            prefix,
        } => Ok(list_words(words, sources, &prefix, around)),
    }
}

/// The words that the sources, and the fixed `words` when given, offer for
/// `prefix`, one per line, each followed by its description after a tab.
fn list_words(
    words: Option<String>,
    mut sources: Vec<completion::Source>,
    prefix: &str,
    around: &Surroundings,
) -> String {
    if let Some(words) = words {
        sources.push(completion::Source::Words(
            words.split_whitespace().map(str::to_owned).collect(),
        ));
    }
    completion::list(&sources, prefix, around)
        .iter()
        .map(|candidate| match &candidate.description {
            Some(description) => format!("{}\t{description}", candidate.value),
            None => candidate.value.clone(),
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Appends the declarations `lines` to the startup file of the account and
/// returns the message that names the file.
fn save_declarations(lines: &[String]) -> Result<String, String> {
    let environment = |name: &str| std::env::var(name).ok();
    let path = startup::append_user_init(&environment, &lines.join("\n"))?;
    Ok(format!("saved in {}", path.display()))
}

/// Reads a completion file of fish, or every `.fish` file of a directory,
/// into `specs` and returns the message that counts what was read.
fn import_completions(
    specs: &mut completion::Specs,
    path: &str,
    base: Option<&Path>,
) -> Result<String, String> {
    let expanded = expand_home(path);
    let resolved = match base {
        Some(base) if expanded.is_relative() => base.join(&expanded),
        _ => expanded,
    };
    let files: Vec<PathBuf> = if resolved.is_dir() {
        let mut found: Vec<PathBuf> = std::fs::read_dir(&resolved)
            .map_err(|error| format!("cannot read {}: {error}", resolved.display()))?
            .flatten()
            .map(|entry| entry.path())
            .filter(|file| {
                file.extension()
                    .is_some_and(|extension| extension == "fish")
            })
            .collect();
        found.sort();
        found
    } else {
        vec![resolved.clone()]
    };
    let (mut added, mut skipped) = (0, 0);
    for file in &files {
        let text = std::fs::read_to_string(file)
            .map_err(|error| format!("cannot read {}: {error}", file.display()))?;
        let imported = fish::parse(&text);
        skipped += imported.skipped;
        added += specs.add_all(imported.rules);
    }
    Ok(format!(
        "{added} rules were imported from {} files; {skipped} statements were not imported",
        files.len()
    ))
}

/// The statement that configures the shell, written in the notation of bash
/// or PowerShell, translated into a word of the shell of `nurt`. `None` for
/// any other line, for a line that is already a word of `nurt` and for
/// `history`, which is a command of the language.
pub(crate) fn habit(line: &str) -> Option<shellrc::SessionStatement> {
    let found = shellrc::translate_bash(line).or_else(|| shellrc::translate_powershell(line))?;
    (found.rule != "S07" && found.text != line.trim()).then_some(found)
}

/// The dialect in which the file `path` is translated, or `None` for a file
/// of the language.
fn source_dialect(path: &Path) -> Option<Dialect> {
    let extension = path
        .extension()
        .map(|extension| extension.to_string_lossy().to_ascii_lowercase());
    match extension.as_deref() {
        Some("nurt") => None,
        Some("ps1") => Some(Dialect::PowerShell),
        _ => Some(Dialect::Bash),
    }
}

/// The path with a leading `~` replaced by the home directory of the
/// account.
fn expand_home(path: &str) -> PathBuf {
    let home = std::env::var("HOME")
        .ok()
        .or_else(|| std::env::var("USERPROFILE").ok())
        .filter(|home| !home.is_empty());
    match (path.strip_prefix('~'), home) {
        (Some(""), Some(home)) => PathBuf::from(home),
        (Some(tail), Some(home)) if tail.starts_with(['/', '\\']) => {
            PathBuf::from(home).join(tail.trim_start_matches(['/', '\\']))
        }
        _ => PathBuf::from(path),
    }
}

/// The argument for the parameter `name` of the function `prompt`, written
/// `name: value`; `None` for a parameter that the prompt does not know.
fn prompt_argument(name: &str, facts: &prompt::PromptFacts) -> Option<String> {
    Some(match name {
        "code" => format!("code: {}", facts.code),
        "jobs" => format!("jobs: {}", facts.jobs),
        "dir" => format!("dir: {}", scan::quote(&facts.dir)),
        "git" => format!(
            "git: {}",
            scan::quote(facts.branch.as_deref().unwrap_or_default())
        ),
        "time" => format!(
            "time: {}",
            scan::quote(&prompt::render("{time}", facts, false))
        ),
        "user" => format!("user: {}", scan::quote(&facts.user)),
        "host" => format!("host: {}", scan::quote(&facts.host)),
        _ => return None,
    })
}

/// Resolves a line designator of `fc`: a number, a negative offset from the
/// last line or the prefix of a line. Returns the index in `entries`.
fn fc_designator(entries: &[String], text: &str) -> Result<usize, String> {
    if let Ok(number) = text.parse::<isize>() {
        let index = if number < 0 {
            entries.len().checked_sub(number.unsigned_abs())
        } else {
            usize::try_from(number).ok().and_then(|n| n.checked_sub(1))
        };
        return index
            .filter(|index| *index < entries.len())
            .ok_or_else(|| format!("there is no line `{text}` in the history"));
    }
    entries
        .iter()
        .rposition(|entry| entry.starts_with(text))
        .ok_or_else(|| format!("there is no line that starts with `{text}`"))
}

/// The first and the last index of the lines that `fc` works on. Without
/// designators a listing shows the last 16 lines and the other forms the last
/// line.
fn fc_range(entries: &[String], args: &FcArgs) -> Result<(usize, usize), String> {
    if entries.is_empty() {
        return Err("the history is empty".to_owned());
    }
    let last = entries.len() - 1;
    let from = match &args.first {
        Some(text) => fc_designator(entries, text)?,
        None if args.list => last.saturating_sub(15),
        None => last,
    };
    let to = match &args.last {
        Some(text) => fc_designator(entries, text)?,
        None if args.list => last,
        None => from,
    };
    Ok((from, to))
}

/// The listing of `fc -l`.
fn fc_listing(entries: &[String], from: usize, to: usize, args: &FcArgs) -> String {
    let mut numbered: Vec<(usize, &String)> = (from.min(to)..=from.max(to))
        .filter_map(|index| entries.get(index).map(|entry| (index + 1, entry)))
        .collect();
    if args.reverse || from > to {
        numbered.reverse();
    }
    numbered
        .iter()
        .map(|(number, entry)| {
            if args.no_numbers {
                format!("\t{entry}")
            } else {
                format!("{number:>5}\t{entry}")
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Runs the editor of `fc` on `file` and waits for it. The editor is the one
/// named by `-e`, else the first of `FCEDIT`, `VISUAL` and `EDITOR`, else `vi`
/// (`notepad` on Windows).
fn run_editor(editor: Option<&str>, file: &Path) -> Result<(), String> {
    let name = editor
        .map(str::to_owned)
        .or_else(|| {
            ["FCEDIT", "VISUAL", "EDITOR"]
                .iter()
                .find_map(|variable| std::env::var(variable).ok().filter(|name| !name.is_empty()))
        })
        .unwrap_or_else(|| if cfg!(windows) { "notepad" } else { "vi" }.to_owned());
    let mut words = name.split_whitespace();
    let program = words
        .next()
        .ok_or_else(|| "the editor has no name".to_owned())?;
    let status = Process::new(program)
        .args(words)
        .arg(file)
        .status()
        .map_err(|error| format!("cannot start `{program}`: {error}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("`{program}` ended with {status}"))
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
            shell: ShellState::new(),
            interactive: false,
            colour: false,
            replacement: None,
        }
    }

    /// Makes the session interactive: lines are checked for history
    /// references, remembered in the history of the session, and the prompt is
    /// computed before each line.
    #[must_use]
    pub fn with_interactive(mut self, interactive: bool) -> Self {
        self.interactive = interactive;
        self
    }

    /// Lets the prompt of the session write colours.
    #[must_use]
    pub fn with_colour(mut self, colour: bool) -> Self {
        self.colour = colour;
        self
    }

    /// The shell state of the session: aliases, functions, history, prompt
    /// and key bindings.
    pub fn shell_mut(&mut self) -> &mut ShellState {
        &mut self.shell
    }

    /// The shell state of the session.
    #[must_use]
    pub fn shell(&self) -> &ShellState {
        &self.shell
    }

    /// Takes the state of a saved session: its base directory, when it still
    /// exists, its variables, its aliases and its functions.
    pub fn restore(&mut self, saved: &persist::Saved) {
        let base = saved
            .base
            .as_deref()
            .map(PathBuf::from)
            .filter(|path| path.is_absolute() && path.is_dir());
        if base.is_some() {
            self.base = base;
        }
        self.shell.restore(saved);
    }

    /// The state of the session that outlives one call.
    #[must_use]
    pub fn snapshot(&self) -> persist::Saved {
        self.shell
            .snapshot(self.base.as_ref().map(|base| base.display().to_string()))
    }

    /// Runs one line, as `nurt -c` does, and returns its exit code.
    ///
    /// # Errors
    ///
    /// Returns the error of writing to the output.
    pub fn run_once(
        &mut self,
        line: &str,
        out: &mut dyn Write,
        err: &mut dyn Write,
    ) -> io::Result<u8> {
        self.handle(line.trim(), out, err)?;
        self.cancel_all();
        Ok(self.last)
    }

    /// The program that replaces the console after the session, when a line
    /// ran `exec`: the session ends and the program takes its place, as in a
    /// shell.
    pub fn take_replacement(&mut self) -> Option<nurt_core::Replacement> {
        self.replacement.take()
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
            self.shell.completion.set_base(self.base.clone());
            lines.show_base(shown.as_deref());
            if self.interactive {
                let view = self.prompt_view(err);
                lines.show_prompt(&view);
            }
            let line = match lines.read_line() {
                Input::Line(line) => line,
                Input::Interrupted => continue,
                Input::End => {
                    if let Some(message) = lines.failure() {
                        writeln!(err, "nurt: {}: {message}", lines.failure_label())?;
                    }
                    break;
                }
            };
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            let flow = self.handle(line, out, err)?;
            if self.shell.take_editor_change() {
                lines.configure(&self.shell.editor_settings());
            }
            if matches!(flow, Flow::Exit) {
                break;
            }
        }
        Ok(())
    }

    /// Runs a line typed in the session: its history references are
    /// expanded, then it is run, then it is remembered.
    fn handle(&mut self, line: &str, out: &mut dyn Write, err: &mut dyn Write) -> io::Result<Flow> {
        let line = match self.expand_references(line, out, err)? {
            Some(line) => line,
            None => return Ok(Flow::Continue),
        };
        let flow = self.dispatch(&line, true, out, err)?;
        if self.interactive {
            self.shell.history.push(&line);
        }
        Ok(flow)
    }

    /// Expands the history references of an interactive line and writes the
    /// expanded line. `None` when a reference failed.
    fn expand_references(
        &mut self,
        line: &str,
        out: &mut dyn Write,
        err: &mut dyn Write,
    ) -> io::Result<Option<String>> {
        if !self.interactive {
            return Ok(Some(line.to_owned()));
        }
        match self.shell.history.expand(line) {
            Ok(None) => Ok(Some(line.to_owned())),
            Ok(Some(expanded)) => {
                writeln!(out, "{expanded}")?;
                Ok(Some(expanded))
            }
            Err(problem) => {
                writeln!(err, "nurt: {problem}")?;
                self.last = exit::FAILURE;
                Ok(None)
            }
        }
    }

    /// Runs a line: a word of the session, a word of the shell or a program.
    /// `aliases` tells whether the aliases of its first words are expanded.
    fn dispatch(
        &mut self,
        line: &str,
        aliases: bool,
        out: &mut dyn Write,
        err: &mut dyn Write,
    ) -> io::Result<Flow> {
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
            _ => return self.run_line(line, aliases, out, err),
        }
        Ok(Flow::Continue)
    }

    fn run_line(
        &mut self,
        line: &str,
        aliases: bool,
        out: &mut dyn Write,
        err: &mut dyn Write,
    ) -> io::Result<Flow> {
        if let Some(found) = habit(line) {
            if self.interactive {
                writeln!(out, "{}", found.text)?;
            }
            for translated in found.text.lines() {
                self.last = exit::SUCCESS;
                if matches!(self.dispatch(translated, false, out, err)?, Flow::Exit) {
                    return Ok(Flow::Exit);
                }
            }
            return Ok(Flow::Continue);
        }
        if let Some(parsed) = command::parse(line) {
            return match parsed {
                Ok(command) => self.apply_word(command, out, err),
                Err(problem) => {
                    writeln!(err, "nurt: {problem}")?;
                    self.last = exit::FAILURE;
                    Ok(Flow::Continue)
                }
            };
        }
        if aliases {
            let expanded = self.shell.aliases.expand(line);
            if expanded != line {
                return self.dispatch(&expanded, false, out, err);
            }
        }
        if self.defines_function(line) {
            return self.define_function(line, err);
        }
        let program = self.shell.functions.program(line);
        let handle = self.start(&program);
        self.finish(&handle, out)?;
        self.after_program(err)
    }

    fn defines_function(&self, line: &str) -> bool {
        line.trim_start()
            .strip_prefix("define")
            .is_some_and(|rest| rest.starts_with(char::is_whitespace))
            && !scan::balance(line).is_incomplete()
            && scan::raw_words(line).len() > 1
            && !line.contains("|>")
    }

    /// Keeps the function that `line` defines for the rest of the session.
    fn define_function(&mut self, line: &str, err: &mut dyn Write) -> io::Result<Flow> {
        let checked = self
            .engine
            .parse(line, None)
            .map_err(|error| error.to_string())
            .and_then(|_| self.shell.functions.define(line));
        match checked {
            Ok(_) => self.last = exit::SUCCESS,
            Err(problem) => {
                writeln!(err, "nurt: {problem}")?;
                self.last = exit::FAILURE;
            }
        }
        Ok(Flow::Continue)
    }

    fn apply_word(
        &mut self,
        command: Command,
        out: &mut dyn Write,
        err: &mut dyn Write,
    ) -> io::Result<Flow> {
        match self.shell.execute(command) {
            Reply::Done => self.last = exit::SUCCESS,
            Reply::Text(text) => {
                writeln!(out, "{text}")?;
                self.last = exit::SUCCESS;
            }
            Reply::Failed(problem) => {
                writeln!(err, "nurt: {problem}")?;
                self.last = exit::FAILURE;
            }
            Reply::Source(path) => return self.source(&path, out, err),
            Reply::Fc(args) => return self.fc(&args, out, err),
            Reply::Complete(command) => return self.complete_word(command, out, err),
        }
        Ok(Flow::Continue)
    }

    /// Takes the replacement a program asked for with `exec`: the session ends
    /// when the program succeeded, and continues when it failed.
    fn after_program(&mut self, err: &mut dyn Write) -> io::Result<Flow> {
        match nurt_core::take_replacement() {
            Some(replacement) if self.last == exit::SUCCESS => {
                self.replacement = Some(replacement);
                Ok(Flow::Exit)
            }
            Some(replacement) => {
                writeln!(
                    err,
                    "nurt: `exec` of {} is skipped because the program failed",
                    replacement.program().display()
                )?;
                Ok(Flow::Continue)
            }
            None => Ok(Flow::Continue),
        }
    }

    fn start(&self, program: &str) -> ExecHandle {
        self.interrupt.take();
        tty::set_foreign_job_numbers(self.jobs.iter().map(|job| job.id).collect());
        // A request left by a program of the background is not this line's.
        drop(nurt_core::take_replacement());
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

    /// The texts of the prompt for the next line.
    fn prompt_view(&mut self, err: &mut dyn Write) -> PromptView {
        let facts = self.prompt_facts();
        let left = match self.shell.prompt_source() {
            PromptSource::Default => None,
            PromptSource::Format(format) => Some(prompt::render(&format, &facts, self.colour)),
            PromptSource::Function => self.function_prompt(&facts, err),
        };
        let right = self
            .shell
            .right_format()
            .map(|format| prompt::render(format, &facts, self.colour));
        PromptView { left, right }
    }

    fn prompt_facts(&self) -> prompt::PromptFacts {
        let seconds = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |elapsed| i64::try_from(elapsed.as_secs()).unwrap_or(0));
        prompt::collect(
            self.base.as_deref(),
            self.last,
            self.jobs.len(),
            seconds,
            &|name| std::env::var(name).ok(),
        )
    }

    /// The left prompt that the function `prompt` of the session returns. The
    /// function gets the facts that it declares as parameters: `code`, `dir`,
    /// `git`, `jobs`, `time`, `user` and `host`. When it fails, the default
    /// prompt is used from then on.
    fn function_prompt(
        &mut self,
        facts: &prompt::PromptFacts,
        err: &mut dyn Write,
    ) -> Option<String> {
        let arguments: Vec<String> = self
            .shell
            .functions
            .parameters("prompt")
            .iter()
            .filter_map(|name| prompt_argument(name, facts))
            .collect();
        let call = format!("prompt({})", arguments.join(", "));
        let options = RequestOptions {
            base: self.base.as_ref().map(|base| base.display().to_string()),
            format: Some(OutputFormat::Compact),
            ..RequestOptions::default()
        };
        let request = Request::program(self.shell.functions.program(&call)).with_options(options);
        let response = self.engine.run(&request);
        if exit::for_report(&response.report) != exit::SUCCESS {
            writeln!(
                err,
                "nurt: the function `prompt` failed; the default prompt is used"
            )
            .ok();
            let _ = self
                .shell
                .execute(Command::Prompt(command::PromptCommand::Reset));
            return None;
        }
        let text = output::render(&response, OutputFormat::Compact, Palette::plain());
        Some(text.trim_end_matches(['\n', '\r']).to_owned())
    }

    /// Reads the startup files `files` into the session: each one that the
    /// account may trust is run statement by statement. A file that is not
    /// trusted is named on the error output and skipped.
    ///
    /// # Errors
    ///
    /// Returns the error of writing to the output.
    pub fn run_startup(
        &mut self,
        files: &[PathBuf],
        owner: Option<u32>,
        out: &mut dyn Write,
        err: &mut dyn Write,
    ) -> io::Result<()> {
        for file in files {
            if let Err(problem) = trust::check(file, owner) {
                writeln!(err, "nurt: {}: not read: {problem}", file.display())?;
                continue;
            }
            self.source(&file.display().to_string(), out, err)?;
        }
        self.last = exit::SUCCESS;
        Ok(())
    }

    /// `source`: runs the statements of a file in this session. A file of
    /// the language (`.nurt`) is run as it is; a PowerShell profile (`.ps1`)
    /// and any other file, such as `~/.bashrc`, is translated statement by
    /// statement by [`nurt_correct::shellrc`], and the statements that have
    /// no translation are counted and named once.
    fn source(&mut self, path: &str, out: &mut dyn Write, err: &mut dyn Write) -> io::Result<Flow> {
        let expanded = expand_home(path);
        let resolved = match &self.base {
            Some(base) if expanded.is_relative() => base.join(&expanded),
            _ => expanded,
        };
        let read = std::fs::read(&resolved)
            .map_err(|error| error.to_string())
            .and_then(|bytes| text::decode_file(&bytes));
        match read {
            Ok(content) => match source_dialect(&resolved) {
                None => self.run_statements(&content, &resolved.display().to_string(), out, err),
                Some(dialect) => self.run_translated(
                    &content,
                    dialect,
                    &resolved.display().to_string(),
                    out,
                    err,
                ),
            },
            Err(problem) => {
                writeln!(
                    err,
                    "nurt: source: cannot read `{}`: {problem}",
                    resolved.display()
                )?;
                self.last = exit::FAILURE;
                Ok(Flow::Continue)
            }
        }
    }

    /// Runs the statements that [`shellrc::translate_rc`] makes of `content`.
    fn run_translated(
        &mut self,
        content: &str,
        dialect: Dialect,
        name: &str,
        out: &mut dyn Write,
        err: &mut dyn Write,
    ) -> io::Result<Flow> {
        let translation = shellrc::translate_rc(content, dialect);
        for statement in &translation.statements {
            for line in statement.lines() {
                self.last = exit::SUCCESS;
                if matches!(self.dispatch(line, false, out, err)?, Flow::Exit) {
                    return Ok(Flow::Exit);
                }
            }
        }
        if let Some(first) = translation.skipped.first() {
            let example = first.text.lines().next().unwrap_or_default();
            writeln!(
                err,
                "nurt: source: {name}: {} statements have no translation, the first at line {}: {example}",
                translation.skipped.len(),
                first.line
            )?;
        }
        self.last = exit::SUCCESS;
        Ok(Flow::Continue)
    }

    /// Runs the statements of `content`, named `name` in the messages. A
    /// statement that fails is named with its line; the run goes on.
    fn run_statements(
        &mut self,
        content: &str,
        name: &str,
        out: &mut dyn Write,
        err: &mut dyn Write,
    ) -> io::Result<Flow> {
        for chunk in startup::chunks(content) {
            self.last = exit::SUCCESS;
            if matches!(self.dispatch(&chunk.text, true, out, err)?, Flow::Exit) {
                return Ok(Flow::Exit);
            }
            if self.last != exit::SUCCESS {
                writeln!(
                    err,
                    "nurt: {name}:{}: the statement ended with exit code {}",
                    chunk.line, self.last
                )?;
            }
        }
        Ok(Flow::Continue)
    }

    /// `fc`: lists lines of the history, runs one again with a substitution
    /// (`-s`) or edits lines in an editor and runs the result.
    fn fc(&mut self, args: &FcArgs, out: &mut dyn Write, err: &mut dyn Write) -> io::Result<Flow> {
        let entries = self.shell.history.entries().to_vec();
        let range = fc_range(&entries, args);
        let (from, to) = match range {
            Ok(range) => range,
            Err(problem) => {
                writeln!(err, "nurt: fc: {problem}")?;
                self.last = exit::FAILURE;
                return Ok(Flow::Continue);
            }
        };
        if args.list {
            writeln!(out, "{}", fc_listing(&entries, from, to, args))?;
            self.last = exit::SUCCESS;
            return Ok(Flow::Continue);
        }
        if args.rerun {
            let mut line = entries.get(from).cloned().unwrap_or_default();
            if let Some((old, new)) = &args.substitution {
                line = line.replacen(old.as_str(), new, 1);
            }
            writeln!(out, "{line}")?;
            return self.repeat(&line, out, err);
        }
        let lines = entries
            .get(from.min(to)..=from.max(to))
            .unwrap_or_default()
            .join("\n");
        let file = std::env::temp_dir().join(format!("nurt-fc-{}.nurt", std::process::id()));
        let edited = std::fs::write(&file, format!("{lines}\n"))
            .map_err(|error| error.to_string())
            .and_then(|()| run_editor(args.editor.as_deref(), &file))
            .and_then(|()| std::fs::read_to_string(&file).map_err(|error| error.to_string()));
        std::fs::remove_file(&file).ok();
        match edited {
            Ok(text) => {
                writeln!(out, "{}", text.trim_end())?;
                self.repeat(&text, out, err)
            }
            Err(problem) => {
                writeln!(err, "nurt: fc: {problem}")?;
                self.last = exit::FAILURE;
                Ok(Flow::Continue)
            }
        }
    }

    /// `complete`: declares, imports, lists or removes the rules of the
    /// completion of the arguments of other programs.
    fn complete_word(
        &mut self,
        command: CompleteCommand,
        out: &mut dyn Write,
        err: &mut dyn Write,
    ) -> io::Result<Flow> {
        let around = Surroundings::from_process(self.base.clone());
        let shared = self.shell.completion.specs.clone();
        let outcome = {
            let mut specs = shared.lock().unwrap_or_else(PoisonError::into_inner);
            run_complete(&mut specs, command, &around, self.base.as_deref())
        };
        match outcome {
            Ok(text) => {
                if !text.is_empty() {
                    writeln!(out, "{text}")?;
                }
                self.last = exit::SUCCESS;
            }
            Err(problem) => {
                writeln!(err, "nurt: complete: {problem}")?;
                self.last = exit::FAILURE;
            }
        }
        Ok(Flow::Continue)
    }

    /// Runs the statements of `text` as lines of the session and remembers
    /// them in the history.
    fn repeat(&mut self, text: &str, out: &mut dyn Write, err: &mut dyn Write) -> io::Result<Flow> {
        for chunk in startup::chunks(text) {
            let flow = self.dispatch(&chunk.text, true, out, err)?;
            self.shell.history.push(&chunk.text);
            if matches!(flow, Flow::Exit) {
                return Ok(flow);
            }
        }
        Ok(Flow::Continue)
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
        let expanded = self.shell.aliases.expand(program);
        let handle = self.start(&self.shell.functions.program(&expanded));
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
            let jobs: Vec<Job> = std::mem::take(&mut self.jobs);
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

/// The prompt of the session. By default it is the default prompt with the
/// colours of the identity, the name in gold and the indicator in silver; a
/// prompt that the session configures brings its own texts and colours.
struct ShellPrompt {
    inner: DefaultPrompt,
    view: PromptView,
    theme: Theme,
}

impl Prompt for ShellPrompt {
    fn render_prompt_left(&self) -> std::borrow::Cow<'_, str> {
        match &self.view.left {
            Some(left) => std::borrow::Cow::Borrowed(left),
            None => self.inner.render_prompt_left(),
        }
    }

    fn render_prompt_right(&self) -> std::borrow::Cow<'_, str> {
        match &self.view.right {
            Some(right) => std::borrow::Cow::Borrowed(right),
            None => self.inner.render_prompt_right(),
        }
    }

    fn render_prompt_indicator(&self, edit_mode: PromptEditMode) -> std::borrow::Cow<'_, str> {
        match &self.view.left {
            Some(_) => std::borrow::Cow::Borrowed(""),
            None => self.inner.render_prompt_indicator(edit_mode),
        }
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
        match self.view.left {
            Some(_) => Color::Default,
            None => self.theme.gold(),
        }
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
    run_shell(false, io, source)
}

/// Runs the interactive session as the shell of an account.
///
/// With `login` set, a session on a terminal reads the profile files before
/// its startup files, as a login shell does.
///
/// # Errors
///
/// Returns the reason the engine cannot be opened or the output cannot be
/// written.
pub fn run_shell(login: bool, io: &mut Io<'_>, source: &dyn EngineSource) -> Result<u8, CliError> {
    let context = Context::open(io.terminal, source)?;
    let Io {
        out,
        err,
        input,
        terminal,
    } = io;
    let interrupt = Interrupt::new();
    nurt_core::allow_replacement();
    let mut session =
        Session::new(&context.engine, context.out_style).with_interrupt(interrupt.clone());
    // Every session works in a place, as in every other shell: it starts in
    // the directory the program was started from, also when the lines come
    // from a pipe or a file. An explicit `base` and absolute paths still win.
    session = session.with_base(std::env::current_dir().ok());
    // A recorded volume that did not answer is skipped for the session. The
    // warning is shown once, also when the session is not interactive.
    if let Some(note) = context.engine.volume_note() {
        writeln!(err, "nurt: {note}").ok();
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
            writeln!(err, "nurt: Ctrl-C does not cancel programs: {problem}").ok();
        }
        // Programs that need a terminal get the terminal of the user, and a
        // program that stops becomes a job of the session.
        let _terminal = tty::enter_interactive_session(true);
        if let Some(problem) = context.engine.log_problem() {
            // The session runs, but nothing a change replaces is kept until
            // the journal starts again, so the person is told at once.
            writeln!(
                err,
                "nurt: the trash did not start, so changes cannot be undone: {problem}"
            )
            .ok();
            for cause in recovery_causes(problem) {
                writeln!(err, "nurt: cause: {cause}").ok();
            }
            writeln!(
                err,
                "nurt: `nurt trash salvage <volume>` lists the entries that need repair"
            )
            .ok();
        }
        let vocabulary = Vocabulary::from_engine(&context.engine);
        let editor = match context.engine.state_dir() {
            Some(state) => EditorLines::new(&vocabulary, state.root().join(HISTORY_FILE))
                .unwrap_or_else(|problem| {
                    // The session continues; the history is lost on exit.
                    writeln!(err, "nurt: the history is not saved: {problem}").ok();
                    EditorLines::without_history(&vocabulary)
                }),
            None => EditorLines::without_history(&vocabulary),
        };
        let mut editor = editor
            .with_colour(context.out_style.is_enabled())
            .with_completion(session.shell().completion.clone());
        session = session
            .with_interactive(true)
            .with_colour(context.out_style.is_enabled());
        session
            .shell_mut()
            .set_configured_prompt(context.engine.config().session.prompt.as_deref());
        if let Some(state) = context.engine.state_dir()
            && let Ok(saved) = std::fs::read_to_string(state.root().join(HISTORY_FILE))
        {
            session.shell_mut().history = History::from_file_text(&saved);
        }
        let state_root = context
            .engine
            .state_dir()
            .map(|state| state.root().to_path_buf());
        let home = source.host().info().home.clone();
        let owner = trust::account_uid(&[state_root.as_deref(), Some(home.as_path())]);
        let environment = |name: &str| std::env::var(name).ok();
        let mut files = if login {
            startup::profile_files(&environment)
        } else {
            Vec::new()
        };
        files.extend(startup::init_files(&environment));
        session.run_startup(&files, owner, *out, *err)?;
        if session.shell_mut().take_editor_change() {
            editor.configure(&session.shell().editor_settings());
        }
        session.run_with_plain_input(&mut editor, &mut PlainLines::new(*input), *out, *err)?;
    } else {
        session.run(&mut PlainLines::new(*input), *out, *err)?;
    }
    context.engine.end_session(Some(session.id()));
    let code = session.last_exit_code();
    match session.take_replacement() {
        Some(replacement) => {
            out.flush()?;
            drop(session);
            drop(context);
            crate::commands::replace_process(replacement)
        }
        None => Ok(code),
    }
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

    /// Checks that causes of a log problem are listed once and bounded.
    #[test]
    fn causes_of_a_log_problem_are_listed_once_and_bounded() {
        use nurt_contracts::error::{Error, ErrorCode};
        let problem = Error::new(ErrorCode::Io, "entries could not be recovered")
            .with_detail("causes", json!(["a", "a", "b", "c", "d", "e", "f"]));
        assert_eq!(recovery_causes(&problem), ["a", "b", "c", "d", "e"]);
        let plain = Error::new(ErrorCode::Io, "the trash directory cannot be read");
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
    fn a_file_is_translated_by_its_extension() {
        assert_eq!(source_dialect(Path::new("/a/init.nurt")), None);
        assert_eq!(source_dialect(Path::new("/a/INIT.NURT")), None);
        assert_eq!(
            source_dialect(Path::new("/a/profile.ps1")),
            Some(Dialect::PowerShell)
        );
        assert_eq!(source_dialect(Path::new("/a/.bashrc")), Some(Dialect::Bash));
        assert_eq!(
            source_dialect(Path::new("/a/setup.sh")),
            Some(Dialect::Bash)
        );
    }

    #[test]
    fn a_habit_is_a_session_statement_that_changes_the_line() {
        assert_eq!(
            habit("set -o vi").map(|found| found.text),
            Some("edit_mode vi".to_owned())
        );
        assert_eq!(habit("history 5"), None);
        assert_eq!(habit("fc -l -n 1 1"), None);
        assert_eq!(habit("edit_mode vi"), None);
        assert_eq!(habit("list \"/srv\""), None);
    }

    #[test]
    fn the_prompt_function_gets_the_facts_it_declares() {
        let facts = prompt::PromptFacts {
            dir: "/srv".to_owned(),
            code: 3,
            jobs: 2,
            ..prompt::PromptFacts::default()
        };
        assert_eq!(prompt_argument("code", &facts).as_deref(), Some("code: 3"));
        assert_eq!(
            prompt_argument("dir", &facts).as_deref(),
            Some("dir: \"/srv\"")
        );
        assert_eq!(prompt_argument("jobs", &facts).as_deref(), Some("jobs: 2"));
        assert_eq!(prompt_argument("other", &facts), None);
    }

    #[test]
    fn fc_designators_are_numbers_offsets_and_prefixes() {
        let entries: Vec<String> = ["list \"/a\"", "git.status", "remove \"/b\""]
            .iter()
            .map(|entry| (*entry).to_owned())
            .collect();
        assert_eq!(fc_designator(&entries, "2"), Ok(1));
        assert_eq!(fc_designator(&entries, "-1"), Ok(2));
        assert_eq!(fc_designator(&entries, "git"), Ok(1));
        assert!(fc_designator(&entries, "9").is_err());
        assert!(fc_designator(&entries, "zzz").is_err());
        let list = FcArgs {
            list: true,
            ..FcArgs::default()
        };
        assert_eq!(fc_range(&entries, &list), Ok((0, 2)));
        assert_eq!(fc_range(&entries, &FcArgs::default()), Ok((2, 2)));
        assert!(fc_range(&[], &list).is_err());
        let listing = fc_listing(&entries, 0, 1, &FcArgs::default());
        assert_eq!(listing, "    1\tlist \"/a\"\n    2\tgit.status");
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
        assert_eq!(lines.failure(), None);
    }

    #[test]
    fn plain_lines_report_input_that_cannot_be_read() {
        let mut input: &[u8] = b"ok\n\xff\xfe\n";
        let mut lines = PlainLines::new(&mut input);
        assert_eq!(lines.read_line(), Input::Line("ok".to_owned()));
        assert_eq!(lines.read_line(), Input::End);
        assert!(lines.failure().is_some());
        assert_eq!(lines.failure_label(), "the input cannot be read");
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
        let mut completer = Suggestions::new(vocabulary());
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
        _ = EditorLines::without_history(&vocabulary());
        assert!(EditorLines::new(&vocabulary(), temp.path().to_path_buf()).is_err());
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
