// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cmd::interp
// Responsibility:   Execution of batch files and cmd command lines: frames, operators, redirections and ERRORLEVEL.
// Dependencies:     builtins, env, expand, limits, parse, reader
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Execution of batch files and `cmd` command lines.
//!
//! An [`Interpreter`] runs the phases of `cmd.exe` on every logical line of a
//! batch file: percent expansion (phase 1, [`crate::expand`]), the syntax
//! tree (phase 2, [`crate::parse`]), delayed expansion (phase 3, when the
//! command runs), the display of the line when echo is on (phase 5), the
//! redirections (phase 6) and the execution of an internal command or of a
//! program (phase 7).
//!
//! # Entry points
//!
//! * [`Interpreter::run_script`], [`Interpreter::run_text`] and
//!   [`Interpreter::run_bytes`] run a batch file with its arguments;
//! * [`Interpreter::run_command_line`] runs one line as `cmd /C` does;
//! * [`Interpreter::run_interactive_line`] runs one line typed at the prompt,
//!   where `setlocal` stays in force until `endlocal`.
//!
//! Each returns a [`RunResult`] with the exit code and the ERRORLEVEL.
//!
//! # Programs and batch files
//!
//! The interpreter runs the internal commands itself. A name that is not an
//! internal command goes to the [`CommandLauncher`] of the interpreter. The
//! launcher that a new interpreter holds knows no program, so it reports the
//! message of `cmd.exe` for a command that is not found and sets ERRORLEVEL
//! 9009. [`ProcessLauncher`](crate::launch::ProcessLauncher), installed with
//! [`Interpreter::set_launcher`], resolves programs through `PATH` and
//! `PATHEXT`, starts them and runs batch files.
//!
//! # Pipes
//!
//! `a | b` runs `a` on a thread of its own, on a copy of the interpreter, with
//! its standard output connected to a pipe from `std::io::pipe`, and runs `b`
//! with the other end of the pipe as its standard input. The two sides run at
//! the same time, so a left side that never ends does not block the right
//! side. The side effects of both sides on the environment are discarded, as
//! with `cmd.exe`, and the status of the pipe is the status of `b`.
//!
//! # Stack
//!
//! `call` nests up to [`MAX_CALL_DEPTH`](crate::limits::MAX_CALL_DEPTH)
//! frames, and each frame is a level of
//! recursion, so the entry points run the work on a thread with a large
//! stack. When such a thread cannot be started the work runs on the stack of
//! the caller.
//!
//! # Examples
//!
//! ```
//! use nurt_cmd::env::Environment;
//! use nurt_cmd::interp::{Interpreter, Io};
//!
//! let captured = Io::captured("");
//! let mut interpreter = Interpreter::new(Environment::new(), captured.io);
//! let result = interpreter.run_text("@echo off\r\nset x=5\r\necho x is %x%\r\n", "demo.cmd", "");
//! assert_eq!(captured.stdout.text(), "x is 5\r\n");
//! assert_eq!(result.exit_code, 0);
//! ```

mod errorlevel;
mod frame;
mod io;
mod pipe;
mod redirect;
pub(crate) mod render;
mod setlocal;

use std::sync::Arc;

use crate::builtins;
use crate::env::{Environment, SystemDynamicVariables};
use crate::expand::paths::SystemPathQuery;
use crate::expand::{ExpansionContext, ExpansionError, expand_delayed, expand_percent};
use crate::limits::LINE_TOO_LONG;
use crate::parse::ast::{Block, Command, CommandKind, Compound, ForCommand, Operator};
use crate::parse::ast::{Redirection, RedirectionKind, SimpleCommand};
use crate::parse::{Line, ParseOptions, parse_line};
use crate::reader::{self, Script};

use errorlevel::{LEVEL_NOT_RECOGNIZED, not_recognized};
use setlocal::Snapshot;

pub use io::{Captured, HANDLE_COUNT, Io, SharedBuffer};

pub(crate) use errorlevel::{LEVEL_FAILURE, LEVEL_SYNTAX};
pub(crate) use frame::{Frame, FrameKind, split_arguments};

/// Size of the stack of the thread that runs a batch file, in bytes.
const LARGE_STACK_BYTES: usize = 512 * 1024 * 1024;

/// What the execution of a command asks of the loop that runs the lines.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Flow {
    /// Continue with the next command.
    Next,
    /// Continue at the logical line with this index of the current frame
    /// (`goto`).
    Jump(usize),
    /// End the current frame (`goto :eof`, `exit /b`, a missing label).
    EndFrame,
    /// End every frame of batch files: a line that cannot be parsed, or the
    /// calls nested too deeply.
    Abort,
    /// End the interpreter with this code (`exit`).
    Exit(i32),
}

/// Runs a `for` command; the value of `Interpreter::for_runner`, which a
/// copy of the interpreter for a pipe or `for /f` takes over.
pub(crate) type ForRunner = fn(&mut Interpreter, &ForCommand) -> Flow;

/// The result of running a batch file or a command line.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RunResult {
    /// The exit code of the run: the code of `exit`, or the ERRORLEVEL at the
    /// end when the run did not call `exit`.
    pub exit_code: i32,
    /// The ERRORLEVEL at the end of the run.
    pub error_level: i32,
    /// Whether the run ended with `exit` without `/b`, which ends the
    /// interpreter and not only the batch file.
    pub exited: bool,
}

/// A request to run what is not an internal command.
#[derive(Debug, Clone)]
pub struct LaunchRequest<'a> {
    /// The first word of the command as written, with its quotes.
    pub name: &'a str,
    /// The text after the name, redirections removed, with the delayed
    /// expansion applied. It begins with the character that ended the name.
    pub arguments: &'a str,
    /// The handles of the command, after its redirections.
    pub io: Io,
    /// Whether the command is the target of `call`. A batch file that is run
    /// without `call` replaces the rest of the calling file.
    pub via_call: bool,
}

impl LaunchRequest<'_> {
    /// The command line of a program: the name followed by the arguments.
    #[must_use]
    pub fn command_line(&self) -> String {
        format!("{}{}", self.name, self.arguments)
    }
}

/// What came of a [`LaunchRequest`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LaunchOutcome {
    /// The program or the batch file ran and ended with this exit code.
    Finished(i32),
    /// The program or the batch file asked to end the interpreter with this
    /// code, which is what `exit` without `/b` does in a called batch file.
    Exit(i32),
    /// A batch file that was run without `call` ended with this code; the
    /// batch file that ran it ends too, as in `cmd.exe`.
    Replaced(i32),
    /// Every batch file ends and the ERRORLEVEL is this code: the calls are
    /// nested too deeply.
    Aborted(i32),
    /// The name is not an internal command, a program or a batch file. The
    /// interpreter writes the message of `cmd.exe` and sets ERRORLEVEL 9009.
    NotFound,
}

/// Resolves and runs what is not an internal command: programs and batch
/// files.
///
/// The launcher receives the interpreter, so a batch file can run in a frame
/// of the same interpreter with [`Interpreter::run_script`]. The launcher is
/// shared by reference, so it can be used again while it runs a batch file
/// that launches further commands.
pub trait CommandLauncher: Send + Sync {
    /// Runs the command of `request`.
    fn launch(&self, interpreter: &mut Interpreter, request: &LaunchRequest<'_>) -> LaunchOutcome;
}

/// The launcher of the interpreter before another one is installed: it finds
/// nothing.
struct NotFoundLauncher;

impl CommandLauncher for NotFoundLauncher {
    /// Reports that the launcher cannot start any program.
    fn launch(
        &self,
        _interpreter: &mut Interpreter,
        _request: &LaunchRequest<'_>,
    ) -> LaunchOutcome {
        LaunchOutcome::NotFound
    }
}

/// The interpreter of batch files and command lines.
///
/// It owns the environment, the handles 0 to 9, the stack of frames of the
/// batch files being run, the stack of `setlocal` snapshots, the ERRORLEVEL
/// and the switches for echo, command extensions and delayed expansion.
pub struct Interpreter {
    pub(crate) env: Environment,
    pub(crate) dynamic: SystemDynamicVariables,
    pub(crate) paths: SystemPathQuery,
    pub(crate) io: Io,
    pub(crate) console: Io,
    pub(crate) frames: Vec<Frame>,
    pub(crate) setlocals: Vec<Snapshot>,
    pub(crate) error_level: i32,
    pub(crate) status: i32,
    pub(crate) extensions: bool,
    pub(crate) delayed_expansion: bool,
    pub(crate) echo: bool,
    pub(crate) launcher: Arc<dyn CommandLauncher>,
    pub(crate) calling: bool,
    pub(crate) for_runner: ForRunner,
    /// Set when the user answered `Y` to `Terminate batch job (Y/N)?`: every
    /// frame ends at its next line until the outermost run returns.
    pub(crate) aborted: bool,
    /// The state of the system commands: the code page and `verify`.
    pub(crate) system: builtins::SystemState,
    /// The layer through which the file commands change files.
    pub(crate) changes: Arc<dyn crate::changes::FileChanges>,
    /// The directories saved by `pushd`, the most recent last.
    pub(crate) directory_stack: Vec<std::path::PathBuf>,
    large_stack: bool,
}

impl Interpreter {
    /// Creates an interpreter with the given environment and handles. Echo is
    /// on, command extensions are on and delayed expansion is off, the
    /// defaults of `cmd.exe`; ERRORLEVEL is 0.
    #[must_use]
    pub fn new(environment: Environment, io: Io) -> Self {
        Self {
            env: environment,
            dynamic: SystemDynamicVariables::new(),
            paths: SystemPathQuery,
            console: io.clone(),
            io,
            frames: Vec::new(),
            setlocals: Vec::new(),
            error_level: 0,
            status: 0,
            extensions: true,
            delayed_expansion: false,
            echo: true,
            launcher: Arc::new(NotFoundLauncher),
            calling: false,
            for_runner: crate::for_loop::run_for,
            aborted: false,
            system: builtins::SystemState::new(),
            changes: Arc::new(crate::changes::DirectChanges),
            directory_stack: Vec::new(),
            large_stack: false,
        }
    }

    /// The environment variables.
    #[must_use]
    pub fn environment(&self) -> &Environment {
        &self.env
    }

    /// The environment variables, for change.
    pub fn environment_mut(&mut self) -> &mut Environment {
        &mut self.env
    }

    /// The handles 0 to 9 that commands use now.
    #[must_use]
    pub fn io(&self) -> &Io {
        &self.io
    }

    /// Replaces the handles. The new table is also the console: the handles
    /// that `con` and the trace of `NURT_CMD_TRACE` refer to.
    pub fn set_io(&mut self, io: Io) {
        self.console = io.clone();
        self.io = io;
    }

    /// Installs the launcher for programs and batch files.
    pub fn set_launcher(&mut self, launcher: Arc<dyn CommandLauncher>) {
        self.launcher = launcher;
    }

    /// Installs the layer through which the file commands (`del`, `copy`,
    /// `move`, `ren`, `md`, `rd`, `mklink`) change files.
    pub fn set_file_changes(&mut self, changes: Arc<dyn crate::changes::FileChanges>) {
        self.changes = changes;
    }

    /// Sets the text that `%CMDCMDLINE%` reads.
    pub fn set_command_line(&mut self, command_line: &str) {
        self.dynamic.set_command_line(command_line);
    }

    /// Whether echo is on.
    #[must_use]
    pub fn echo(&self) -> bool {
        self.echo
    }

    /// Turns echo on or off, as `echo on` and `echo off` do.
    pub fn set_echo(&mut self, echo: bool) {
        self.echo = echo;
    }

    /// Whether command extensions are enabled.
    #[must_use]
    pub fn extensions(&self) -> bool {
        self.extensions
    }

    /// Enables or disables command extensions (`cmd /E:ON`, `/E:OFF`).
    pub fn set_extensions(&mut self, extensions: bool) {
        self.extensions = extensions;
    }

    /// Whether delayed expansion is enabled.
    #[must_use]
    pub fn delayed_expansion(&self) -> bool {
        self.delayed_expansion
    }

    /// Enables or disables delayed expansion (`cmd /V:ON`, `/V:OFF`).
    pub fn set_delayed_expansion(&mut self, enabled: bool) {
        self.delayed_expansion = enabled;
    }

    /// Runs a batch file that was read by [`reader::read_text`] or
    /// [`reader::read_bytes`]. `name` is `%0`, `arguments` is the text after
    /// the name of the file, which is split into `%1` to `%9` and is `%*`.
    pub fn run_script(&mut self, script: Script, name: &str, arguments: &str) -> RunResult {
        self.on_large_stack(move |interpreter| {
            if interpreter.frames.is_empty() {
                interpreter.aborted = false;
            }
            let list = frame::split_arguments(arguments);
            let all = arguments.trim_start_matches([' ', '\t']);
            let setlocal_base = interpreter.setlocals.len();
            let saved_echo = interpreter.echo;
            interpreter.frames.push(Frame::batch(
                Arc::new(script),
                name,
                &list,
                all,
                setlocal_base,
                saved_echo,
            ));
            let flow = interpreter.run_frame();
            interpreter.finish_run(flow)
        })
    }

    /// Runs the batch file in `text`; see [`Interpreter::run_script`].
    pub fn run_text(&mut self, text: &str, name: &str, arguments: &str) -> RunResult {
        self.run_script(reader::read_text(text), name, arguments)
    }

    /// Runs the batch file in `bytes`, decoded with `code_page`; see
    /// [`Interpreter::run_script`].
    pub fn run_bytes(
        &mut self,
        bytes: &[u8],
        code_page: u16,
        name: &str,
        arguments: &str,
    ) -> RunResult {
        self.run_script(reader::read_bytes(bytes, code_page), name, arguments)
    }

    /// Runs one command line as `cmd /C` does: percent expansion leaves
    /// `%%`, `%1` and undefined variables as they are, the line is not
    /// displayed, and the `setlocal` calls of the line end with it.
    pub fn run_command_line(&mut self, line: &str) -> RunResult {
        self.run_one_line(line, false)
    }

    /// Runs one line typed at the prompt: as [`Interpreter::run_command_line`],
    /// except that a `setlocal` stays in force until `endlocal`.
    pub fn run_interactive_line(&mut self, line: &str) -> RunResult {
        self.run_one_line(line, true)
    }

    /// Runs one line and returns its result.
    fn run_one_line(&mut self, line: &str, interactive: bool) -> RunResult {
        self.on_large_stack(move |interpreter| {
            if interpreter.frames.is_empty() {
                interpreter.aborted = false;
            }
            let setlocal_base = if interactive {
                0
            } else {
                interpreter.setlocals.len()
            };
            interpreter
                .frames
                .push(Frame::line(interactive, setlocal_base));
            let flow = interpreter.process_line(line);
            interpreter.pop_frame();
            interpreter.finish_run(flow)
        })
    }

    /// The result of a run that ended with `flow`.
    fn finish_run(&self, flow: Flow) -> RunResult {
        match flow {
            Flow::Exit(code) => RunResult {
                exit_code: code,
                error_level: self.error_level,
                exited: true,
            },
            _ => RunResult {
                exit_code: self.error_level,
                error_level: self.error_level,
                exited: false,
            },
        }
    }

    /// Runs `work` on a thread with a large stack, or on the current thread
    /// when such a thread cannot be started or is already the current one.
    fn on_large_stack<T, F>(&mut self, work: F) -> T
    where
        T: Send + Default,
        F: FnOnce(&mut Self) -> T + Send,
    {
        if self.large_stack {
            return work(self);
        }
        let mut pending = Some(work);
        let mut produced: Option<T> = None;
        std::thread::scope(|scope| {
            let pending = &mut pending;
            let produced = &mut produced;
            let interpreter = &mut *self;
            let builder = std::thread::Builder::new().stack_size(LARGE_STACK_BYTES);
            builder
                .spawn_scoped(scope, move || {
                    if let Some(work) = pending.take() {
                        interpreter.large_stack = true;
                        *produced = Some(work(interpreter));
                        interpreter.large_stack = false;
                    }
                })
                .ok();
        });
        match (produced, pending) {
            (Some(value), _) => value,
            (None, Some(work)) => work(self),
            (None, None) => T::default(),
        }
    }
}

/// Whether the command, or the first command of a chain, begins with `@`.
fn is_silent(command: &Command) -> bool {
    match &command.kind {
        CommandKind::Compound(compound) => command.silent || is_silent(&compound.left),
        _ => command.silent,
    }
}

/// Splits the text of a command into the word that names an internal command
/// and the rest. The word ends at a blank, `,`, `;`, `=`, `/`, `\`, `:`, `(`,
/// `)`, `+`, `"` or `.`, so `echo.`, `cd..`, `dir/w` and `goto:eof` are each
/// a word and a rest.
fn split_command(line: &str) -> (&str, &str) {
    let end = line
        .find([
            ' ', '\t', ',', ';', '=', '/', '\\', ':', '(', ')', '+', '"', '.',
        ])
        .unwrap_or(line.len());
    line.split_at(end)
}

impl Interpreter {
    /// Percent expansion of `text` in the context of the current frame.
    pub(crate) fn percent_expand(&self, text: &str) -> Result<String, ExpansionError> {
        let Some(frame) = self.frames.last() else {
            return Ok(text.to_owned());
        };
        let context = ExpansionContext {
            mode: frame.mode,
            arguments: &frame.arguments,
            all_arguments: &frame.all_arguments,
            environment: &self.env,
            dynamic: &self.dynamic,
            paths: &self.paths,
            extensions: self.extensions,
        };
        expand_percent(text, &context)
    }

    /// Delayed expansion (phase 3) of `text` when it is on, otherwise `text`
    /// itself. Returns `None`, after the message and ERRORLEVEL 1, when the
    /// result is too long.
    pub(crate) fn delayed(&mut self, text: &str) -> Option<String> {
        if !self.delayed_expansion {
            return Some(text.to_owned());
        }
        match expand_delayed(text, &self.env, &self.dynamic, self.extensions) {
            Ok(expanded) => Some(expanded),
            Err(_) => {
                self.write_error(LINE_TOO_LONG);
                self.finish(LEVEL_FAILURE);
                None
            }
        }
    }

    /// Whether `NURT_CMD_TRACE` is `1`.
    fn tracing(&self) -> bool {
        self.env.get("NURT_CMD_TRACE") == Some("1")
    }

    /// Writes a command to the standard error of the interpreter, which no
    /// redirection changes, in the form `+<depth> <text>`.
    fn trace(&self, text: &str) {
        if self.tracing() {
            self.console
                .write_line(2, &format!("+{} {}", self.frames.len(), text.trim()))
                .ok();
        }
    }

    /// Runs the logical lines of the frame on top of the stack, then removes
    /// the frame. Returns the flow that ends the run: [`Flow::Next`] when the
    /// frame ended normally, [`Flow::Abort`] or [`Flow::Exit`] otherwise.
    pub(crate) fn run_frame(&mut self) -> Flow {
        let mut outcome = Flow::Next;
        loop {
            if self.aborted {
                outcome = Flow::Abort;
                break;
            }
            if let Some(flow) = self.poll_interrupt() {
                outcome = flow;
                break;
            }
            let Some(frame) = self.frames.last_mut() else {
                break;
            };
            let script = Arc::clone(&frame.script);
            let index = frame.position;
            frame.position += 1;
            let Some(line) = script.line(index) else {
                break;
            };
            match self.process_line(&line.text) {
                Flow::Next => {}
                Flow::Jump(target) => {
                    if let Some(frame) = self.frames.last_mut() {
                        frame.position = target;
                    }
                }
                Flow::EndFrame => break,
                other => {
                    outcome = other;
                    break;
                }
            }
        }
        self.pop_frame();
        outcome
    }

    /// Removes the frame on top: its `setlocal` calls end (except at the
    /// prompt) and a batch file puts echo back as it was.
    pub(crate) fn pop_frame(&mut self) {
        let Some(frame) = self.frames.pop() else {
            return;
        };
        if frame.unwinds_setlocal() {
            self.unwind_setlocals(frame.setlocal_base);
        }
        if frame.kind == FrameKind::Batch {
            self.echo = frame.saved_echo;
        }
    }

    /// Runs one logical line: phases 1 and 2, the display of phase 5 and the
    /// execution.
    pub(crate) fn process_line(&mut self, text: &str) -> Flow {
        let expanded = match self.percent_expand(text) {
            Ok(expanded) => expanded,
            Err(error) => {
                self.write_error(&error.to_string());
                return self.finish(LEVEL_FAILURE);
            }
        };
        let options = ParseOptions {
            extensions: self.extensions,
        };
        match parse_line(&expanded, &options) {
            Ok(Line::Command(command)) => {
                if !matches!(command.kind, CommandKind::Block(_)) {
                    let first = expanded.lines().next().unwrap_or("");
                    self.show_command(&command, first);
                }
                self.execute(&command)
            }
            Ok(_) => Flow::Next,
            Err(error) => {
                self.write_error(&error.to_string());
                self.set_error_level(LEVEL_SYNTAX);
                self.status = LEVEL_SYNTAX;
                Flow::Abort
            }
        }
    }

    /// Phase 5: writes the prompt and `text` when echo is on, the command
    /// does not begin with `@` and the frame displays its commands.
    pub(crate) fn show_command(&mut self, command: &Command, text: &str) {
        let display = self.frames.last().is_some_and(|frame| frame.display);
        if !self.echo || !display || is_silent(command) {
            return;
        }
        let prompt = self.prompt_text();
        let shown = text.trim_start_matches([' ', '\t']);
        self.io.write_line(1, &format!("{prompt}{shown}")).ok();
    }

    /// Executes a command and everything it holds.
    pub(crate) fn execute(&mut self, command: &Command) -> Flow {
        match &command.kind {
            CommandKind::Simple(simple) => self.execute_simple(simple),
            CommandKind::Rem(_) => self.finish_keep(),
            CommandKind::Block(block) => self.execute_block(block),
            CommandKind::If(statement) => builtins::flow::run_if(self, statement),
            CommandKind::For(statement) => {
                let runner = self.for_runner;
                runner(self, statement)
            }
            CommandKind::Compound(compound) => self.execute_compound(compound),
        }
    }

    /// Executes the commands of a group in order, each one displayed when it
    /// runs; the redirections written after `)` apply to the whole group.
    fn execute_block(&mut self, block: &Block) -> Flow {
        let Some(redirections) = self.expand_redirections(&block.redirections) else {
            return Flow::Next;
        };
        self.with_redirections(&redirections, |interpreter| {
            for command in &block.commands {
                let text = render::render(command);
                interpreter.show_command(command, &text);
                let flow = interpreter.execute(command);
                if flow != Flow::Next {
                    return flow;
                }
            }
            Flow::Next
        })
    }

    /// Executes two commands joined by `&`, `&&`, `||` or `|`.
    fn execute_compound(&mut self, compound: &Compound) -> Flow {
        if compound.operator == Operator::Pipe {
            return self.execute_pipe(compound);
        }
        let flow = self.execute(&compound.left);
        if flow != Flow::Next {
            return flow;
        }
        let run_right = match compound.operator {
            Operator::And => self.status == 0,
            Operator::Or => self.status != 0,
            Operator::Sequence | Operator::Pipe => true,
        };
        if run_right {
            self.execute(&compound.right)
        } else {
            Flow::Next
        }
    }

    /// Executes a command with a name: an internal command, a batch file or
    /// a program.
    fn execute_simple(&mut self, simple: &SimpleCommand) -> Flow {
        let Some(name) = self.delayed(&simple.name) else {
            return Flow::Next;
        };
        let Some(arguments) = self.delayed(&simple.arguments) else {
            return Flow::Next;
        };
        let Some(redirections) = self.expand_redirections(&simple.redirections) else {
            return Flow::Next;
        };
        self.with_redirections(&redirections, |interpreter| {
            interpreter.dispatch(&name, &arguments)
        })
    }

    /// Phase 7: runs an internal command or hands the command to the launcher.
    fn dispatch(&mut self, name: &str, arguments: &str) -> Flow {
        let line = format!("{name}{arguments}");
        self.trace(&line);
        if line.trim().is_empty() {
            return self.finish_keep();
        }
        let via_call = std::mem::take(&mut self.calling);
        let (word, rest) = split_command(&line);
        if let Some(builtin) = builtins::find(word, rest) {
            let invocation = builtins::Invocation {
                name: word,
                arguments: rest,
                io: self.io.clone(),
            };
            return builtin(self, &invocation);
        }
        self.launch(name, arguments, via_call)
    }

    /// Hands a command that is not internal to the launcher.
    fn launch(&mut self, name: &str, arguments: &str, via_call: bool) -> Flow {
        let request = LaunchRequest {
            name,
            arguments,
            io: self.io.clone(),
            via_call,
        };
        let launcher = Arc::clone(&self.launcher);
        match launcher.launch(self, &request) {
            LaunchOutcome::Finished(code) => self.finish(code),
            LaunchOutcome::Exit(code) => {
                self.finish(code);
                Flow::Exit(code)
            }
            LaunchOutcome::Replaced(code) => {
                self.finish(code);
                Flow::EndFrame
            }
            LaunchOutcome::Aborted(code) => {
                self.aborted = true;
                self.finish(code);
                Flow::Abort
            }
            LaunchOutcome::NotFound => {
                self.write_error(&not_recognized(name));
                self.finish(LEVEL_NOT_RECOGNIZED)
            }
        }
    }

    /// Applies delayed expansion to the targets of redirections. Returns
    /// `None` after the message when a target is too long.
    fn expand_redirections(&mut self, redirections: &[Redirection]) -> Option<Vec<Redirection>> {
        let mut expanded = Vec::with_capacity(redirections.len());
        for redirection in redirections {
            let kind = match &redirection.kind {
                RedirectionKind::Read(target) => RedirectionKind::Read(self.delayed(target)?),
                RedirectionKind::Write(target) => RedirectionKind::Write(self.delayed(target)?),
                RedirectionKind::Append(target) => RedirectionKind::Append(self.delayed(target)?),
                other => other.clone(),
            };
            expanded.push(Redirection {
                handle: redirection.handle,
                kind,
            });
        }
        Some(expanded)
    }

    /// Phase 6: opens the redirections, runs `run` with the handles that
    /// result and puts the handles back. A redirection that cannot be opened
    /// writes its message and skips `run`, with ERRORLEVEL 1.
    fn with_redirections<F>(&mut self, redirections: &[Redirection], run: F) -> Flow
    where
        F: FnOnce(&mut Self) -> Flow,
    {
        if redirections.is_empty() {
            return run(self);
        }
        match redirect::open_all(&self.io, &self.console, redirections) {
            Ok(opened) => {
                let outer = std::mem::replace(&mut self.io, opened);
                let flow = run(self);
                self.io = outer;
                flow
            }
            Err(message) => {
                self.write_error(&message);
                self.finish(LEVEL_FAILURE)
            }
        }
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
