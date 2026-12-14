// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-shcompat::runtime::shell
// Responsibility:   The shell: its state, subshells, substitutions, traps and the reading of text.
// Dependencies:     expand, jobs, parser, state, sys
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The shell: its state, subshells, substitutions, traps and the reading of text.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::os::fd::RawFd;
use std::rc::Rc;

use super::completion::spec::CompTable;
use super::exec::read_input_line;
use super::history::History;
use super::jobs::{JobState, Jobs};
use super::readline::Readline;
use super::sys::{self, ChildState, Disposition, Fork, Pid};
use crate::ast::{Command, List};
use crate::dialect::Dialect;
use crate::expand::Host;
use crate::flow::{Flow, Interrupt};
use crate::parser::Parser;
use crate::state::State;
use crate::vars::Value;

/// Deepest nesting of function calls, `eval` and `source`.
const MAX_NESTING: usize = 1000;

/// What a trap is set on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum TrapKey {
    /// `EXIT`: the shell ends.
    Exit,
    /// `ERR`: a command fails.
    Err,
    /// `DEBUG`: before each command.
    Debug,
    /// `RETURN`: a function or a sourced script returns.
    Return,
    /// A signal.
    Signal(i32),
}

/// A call of a function.
#[derive(Debug, Clone)]
pub(crate) struct Frame {
    /// The name of the function.
    pub(crate) function: String,
    /// The line of the call.
    pub(crate) call_line: u32,
    /// The name of the file that the function was called from.
    pub(crate) source: String,
    /// The options to put back when the function returns, saved by `local -`.
    pub(crate) saved_options: Option<crate::state::Options>,
}

/// A running shell.
#[derive(Debug)]
pub(crate) struct Shell {
    pub(crate) state: State,
    pub(crate) functions: HashMap<String, Rc<Command>>,
    /// The text of each function as it was written, for `declare -f`.
    pub(crate) function_sources: HashMap<String, String>,
    /// The functions that `export -f` marked for the environment.
    pub(crate) exported_functions: BTreeSet<String>,
    /// The functions that `readonly -f` protects.
    pub(crate) readonly_functions: BTreeSet<String>,
    pub(crate) aliases: HashMap<String, String>,
    pub(crate) traps: BTreeMap<TrapKey, String>,
    pub(crate) hashed: HashMap<String, String>,
    pub(crate) jobs: Jobs,
    pub(crate) dir_stack: Vec<String>,
    pub(crate) frames: Vec<Frame>,
    /// Greater than 0 while a failure does not end the shell under `set -e`.
    pub(crate) suppress_errexit: u32,
    pub(crate) subshell_level: u32,
    pub(crate) procsub_fds: Vec<RawFd>,
    pub(crate) last_substitution_status: Option<i32>,
    pub(crate) trap_depth: u32,
    pub(crate) nesting: usize,
    pub(crate) loop_depth: u32,
    pub(crate) source_names: Vec<String>,
    pub(crate) disabled_builtins: BTreeSet<String>,
    pub(crate) coprocess_count: u32,
    /// The specifications of `complete` for each command.
    pub(crate) completions: CompTable,
    /// The options of the specification that runs while a completion function
    /// is called; `compopt` changes them.
    pub(crate) completion_options: Option<u32>,
    /// The history list that `history` and `fc` show.
    pub(crate) history: History,
    /// The key maps and variables of the line editor.
    pub(crate) readline: Readline,
    /// Set when a login shell leaves with `exit` or at the end of its input: the
    /// file `~/.bash_logout` runs after the `EXIT` trap.
    pub(crate) run_logout: bool,
    /// Set once the init file of the line editor was read.
    pub(crate) readline_ready: bool,
    /// Depth of command substitutions, for the repeated first character of `PS4`.
    pub(crate) indirection: u32,
    /// Number of function frames where the `RETURN` trap was set; the trap runs
    /// when a function of that depth returns, and for every function under
    /// `set -T`.
    pub(crate) return_trap_depth: Option<usize>,
    /// The traps of the parent shell that a subshell reports for `trap -p`
    /// until it sets a trap of its own.
    pub(crate) inherited_traps: BTreeMap<TrapKey, String>,
    /// Set while a pipeline element is forked: bash keeps the job table there,
    /// so that `jobs | cmd` still lists the jobs of the parent.
    pub(crate) keep_jobs: bool,
    /// Set in a process of a pipeline that runs one simple command: when the
    /// command is a program, the process becomes that program.
    pub(crate) exec_directly: bool,
    /// Set when a command string is one simple command: bash starts that
    /// program in place of the shell, so the level of nesting does not grow.
    pub(crate) oneshot: bool,
}

impl Shell {
    /// Creates a shell. `environment` replaces the environment of the process.
    pub(crate) fn new(
        dialect: Dialect,
        arg0: &str,
        environment: Option<Vec<(String, String)>>,
    ) -> Self {
        let state = match environment {
            Some(environment) => State::with_environment(dialect, arg0, environment),
            None => State::new(dialect, arg0),
        };
        Self {
            state,
            functions: HashMap::new(),
            function_sources: HashMap::new(),
            exported_functions: BTreeSet::new(),
            readonly_functions: BTreeSet::new(),
            aliases: HashMap::new(),
            traps: BTreeMap::new(),
            inherited_traps: BTreeMap::new(),
            keep_jobs: false,
            exec_directly: false,
            oneshot: false,
            hashed: HashMap::new(),
            jobs: Jobs::new(),
            dir_stack: Vec::new(),
            frames: Vec::new(),
            suppress_errexit: 0,
            subshell_level: 0,
            procsub_fds: Vec::new(),
            last_substitution_status: None,
            trap_depth: 0,
            nesting: 0,
            loop_depth: 0,
            source_names: vec![arg0.to_owned()],
            disabled_builtins: BTreeSet::new(),
            coprocess_count: 0,
            completions: CompTable::default(),
            completion_options: None,
            history: History::default(),
            readline: Readline::default(),
            run_logout: false,
            readline_ready: false,
            indirection: 0,
            return_trap_depth: None,
        }
    }

    /// Runs the `RETURN` trap for the function or the sourced file that ends
    /// with `status`, when the trap applies at this depth.
    pub(crate) fn run_return_trap(&mut self, status: i32) -> Flow<()> {
        let Some(command) = self.traps.get(&TrapKey::Return).cloned() else {
            return Ok(());
        };
        if command.is_empty()
            || self.trap_depth > 0
            || !(self.state.options.functrace || self.return_trap_depth == Some(self.frames.len()))
        {
            return Ok(());
        }
        // Without `set -T` the trap belongs to the function that set it.
        if !self.state.options.functrace {
            self.return_trap_depth = None;
        }
        let saved = self.state.status;
        self.state.status = status;
        let result = self.run_trap_command(&command, true);
        self.state.status = saved;
        result
    }

    /// Writes to standard output.
    pub(crate) fn out(&self, text: &str) {
        sys::write_all_fd(1, text.as_bytes()).ok();
    }

    /// Writes the output of a builtin. A failed write is reported as
    /// `name: write error: reason` and gives the status 1; success gives 0.
    pub(crate) fn out_status(&self, name: &str, bytes: &[u8]) -> i32 {
        match sys::write_all_fd(1, bytes) {
            Ok(()) => 0,
            Err(error) => {
                self.builtin_error(
                    name,
                    &format!("write error: {}", super::exec::os_message(&error)),
                );
                1
            }
        }
    }

    /// Writes to standard error without a prefix.
    pub(crate) fn err_text(&self, text: &str) {
        sys::write_all_fd(2, text.as_bytes()).ok();
    }

    /// Prints an error message with the name of the shell and the line.
    pub(crate) fn error(&self, message: &str) {
        self.state.report(message);
    }

    /// Prints an error message of a builtin: `name: message`.
    pub(crate) fn builtin_error(&self, name: &str, message: &str) {
        self.state.report(&format!("{name}: {message}"));
    }

    /// The status of a command whose redirection failed: 1 in bash, 2 in dash.
    pub(crate) fn redirect_failure_status(&self) -> i32 {
        if self.state.dialect == Dialect::Bash {
            1
        } else {
            2
        }
    }

    /// Converts the outcome of an evaluation to an exit status.
    pub(crate) fn interrupt_status(&self, result: Flow<i32>) -> i32 {
        match result {
            Ok(status)
            | Err(
                Interrupt::Exit(status) | Interrupt::Discard(status) | Interrupt::Return(status),
            ) => status,
            Err(Interrupt::Break(_) | Interrupt::Continue(_)) => self.state.status,
        }
    }

    /// Prepares a child process that runs as a subshell.
    pub(crate) fn enter_subshell(&mut self) {
        self.subshell_level += 1;
        self.state.bash_subshell += 1;
        self.exec_directly = false;
        if !std::mem::take(&mut self.keep_jobs) {
            self.jobs.clear();
        }
        let caught: Vec<i32> = self
            .traps
            .iter()
            .filter_map(|(key, command)| match key {
                TrapKey::Signal(signal) if !command.is_empty() => Some(*signal),
                _ => None,
            })
            .collect();
        for signal in caught {
            sys::set_signal(signal, Disposition::Default).ok();
        }
        // Nested subshells keep reporting the traps of the outermost parent.
        let current: Vec<(TrapKey, String)> = self
            .traps
            .iter()
            .filter(|(_, command)| !command.is_empty())
            .map(|(key, command)| (*key, command.clone()))
            .collect();
        self.inherited_traps.extend(current);
        self.traps.retain(|_, command| command.is_empty());
        sys::set_signal(libc::SIGPIPE, Disposition::Default).ok();
        if self.state.options.interactive {
            for signal in [
                libc::SIGINT,
                libc::SIGQUIT,
                libc::SIGTERM,
                libc::SIGTSTP,
                libc::SIGTTIN,
                libc::SIGTTOU,
            ] {
                if !self.traps.contains_key(&TrapKey::Signal(signal)) {
                    sys::set_signal(signal, Disposition::Default).ok();
                }
            }
        }
        self.close_process_substitutions();
    }

    /// Runs `body` in a forked child and returns the exit status that the child
    /// reports, after the traps of the child ran.
    pub(crate) fn run_in_child(&mut self, body: impl FnOnce(&mut Self) -> Flow<i32>) -> i32 {
        let result = body(self);
        let mut status = self.interrupt_status(result);
        if let Some(code) = self.run_exit_trap() {
            status = code;
        }
        status
    }

    /// Waits for a foreground child and returns its status.
    pub(crate) fn wait_foreground(&mut self, pid: Pid, text: &dyn Fn() -> String) -> Flow<i32> {
        loop {
            let monitor = self.state.options.monitor;
            match sys::wait_pid(pid, false, monitor) {
                Ok(Some((reaped, state))) => {
                    self.jobs.record(reaped, state);
                    match state {
                        ChildState::Exited(_) => return Ok(sys::status_of(state)),
                        ChildState::Signaled(signal) => {
                            self.report_signal_death(pid, signal, text);
                            return Ok(sys::status_of(state));
                        }
                        ChildState::Stopped(_) => return Ok(sys::status_of(state)),
                        ChildState::Continued => {}
                    }
                }
                Ok(None) => {}
                Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {
                    self.run_pending_traps()?;
                }
                Err(_) => {
                    let status = self.jobs.finished_status(pid).unwrap_or(127);
                    self.jobs.forget_status(pid);
                    return Ok(status);
                }
            }
        }
    }

    /// Gives the terminal to the process group `group` when job control is on.
    pub(crate) fn give_terminal(&self, group: Pid) {
        if self.state.options.monitor {
            sys::tcsetpgrp(0, group).ok();
        }
    }

    /// Takes the terminal back for the shell when job control is on.
    pub(crate) fn reclaim_terminal(&self) {
        if self.state.options.monitor {
            sys::tcsetpgrp(0, sys::getpgrp()).ok();
        }
    }

    /// Waits for the processes of a foreground job, for the case that the job
    /// can be stopped. A stopped job is put in the table of jobs. Returns the
    /// statuses of the processes that were waited for.
    pub(crate) fn wait_foreground_job(
        &mut self,
        group: Pid,
        pids: &[Pid],
        text: &str,
    ) -> Flow<Vec<i32>> {
        let mut statuses = Vec::with_capacity(pids.len());
        for &pid in pids {
            loop {
                match sys::wait_pid(pid, false, true) {
                    Ok(Some((reaped, state))) => {
                        self.jobs.record(reaped, state);
                        match state {
                            ChildState::Exited(_) => {
                                statuses.push(sys::status_of(state));
                                break;
                            }
                            ChildState::Signaled(signal) => {
                                self.report_signal_death(pid, signal, &|| text.to_owned());
                                statuses.push(sys::status_of(state));
                                break;
                            }
                            ChildState::Stopped(signal) => {
                                self.register_stopped_job(group, pids, text, signal);
                                statuses.push(128 + signal);
                                return Ok(statuses);
                            }
                            ChildState::Continued => {}
                        }
                    }
                    Ok(None) => {}
                    Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {
                        self.run_pending_traps()?;
                    }
                    Err(_) => {
                        statuses.push(self.jobs.finished_status(pid).unwrap_or(127));
                        self.jobs.forget_status(pid);
                        break;
                    }
                }
            }
        }
        Ok(statuses)
    }

    /// Registers the stopped job.
    fn register_stopped_job(&mut self, group: Pid, pids: &[Pid], text: &str, signal: i32) {
        let id = match pids.first().and_then(|pid| self.jobs.find_by_pid(*pid)) {
            Some(id) => id,
            None => self.jobs.add(group, pids.to_vec(), text.to_owned()),
        };
        if let Some(job) = self.jobs.get_mut(id) {
            job.state = JobState::Stopped(signal);
            job.notified = true;
        }
        self.jobs.make_current(id);
        self.err_text(&format!("\n[{id}]+  Stopped                 {text}\n"));
    }

    /// Tells that a foreground child was killed by `signal`, as bash does
    /// for a script: the description of the signal in a column of 27
    /// characters and then the text of the command. A signal that the shell
    /// has a trap for, and `SIGTERM`, give the line without the name of the
    /// script, the line number and the process number.
    fn report_signal_death(&self, pid: Pid, signal: i32, text: &dyn Fn() -> String) {
        let description = match signal {
            libc::SIGINT | libc::SIGPIPE => return,
            libc::SIGKILL => "Killed",
            libc::SIGTERM => "Terminated",
            libc::SIGSEGV => "Segmentation fault",
            libc::SIGABRT => "Aborted",
            libc::SIGHUP => "Hangup",
            libc::SIGQUIT => "Quit",
            libc::SIGILL => "Illegal instruction",
            libc::SIGFPE => "Floating point exception",
            libc::SIGBUS => "Bus error",
            libc::SIGALRM => "Alarm clock",
            libc::SIGUSR1 => "User defined signal 1",
            libc::SIGUSR2 => "User defined signal 2",
            libc::SIGTRAP => "Trace/breakpoint trap",
            libc::SIGXCPU => "CPU time limit exceeded",
            libc::SIGXFSZ => "File size limit exceeded",
            libc::SIGVTALRM => "Virtual timer expired",
            libc::SIGPROF => "Profiling timer expired",
            libc::SIGSYS => "Bad system call",
            libc::SIGIO => "I/O possible",
            #[cfg(target_os = "linux")]
            libc::SIGPWR => "Power failure",
            #[cfg(target_os = "linux")]
            libc::SIGSTKFLT => "Stack fault",
            _ => return,
        };
        let core = if sys::last_core_dumped() {
            "(core dumped) "
        } else {
            ""
        };
        let body = format!("{description:<27}{core}{}", text());
        let trapped = self
            .traps
            .get(&TrapKey::Signal(signal))
            .is_some_and(|command| !command.is_empty());
        if signal == libc::SIGTERM || trapped {
            self.err_text(&format!("{body}\n"));
        } else {
            self.state.report(&format!("{pid:>5} {body}"));
        }
    }

    /// Runs the traps of the signals that arrived.
    pub(crate) fn run_pending_traps(&mut self) -> Flow<()> {
        if !sys::has_pending() {
            return Ok(());
        }
        for signal in sys::take_pending() {
            let command = self.traps.get(&TrapKey::Signal(signal)).cloned();
            if let Some(command) = command
                && !command.is_empty()
            {
                self.run_trap_command(&command, true)?;
            }
        }
        Ok(())
    }

    /// Runs the text of a trap and keeps `$?` of the interrupted command.
    pub(crate) fn run_trap_command(&mut self, command: &str, keep_line: bool) -> Flow<()> {
        let saved = self.state.status;
        let line = self.state.line;
        let previous = self.state.trap_line;
        self.state.trap_line = if keep_line {
            previous.or(Some(line))
        } else {
            None
        };
        self.trap_depth += 1;
        let result = self.run_script_text(command, false);
        self.trap_depth -= 1;
        self.state.trap_line = previous;
        self.state.line = line;
        result?;
        self.state.status = saved;
        Ok(())
    }

    /// Runs the `EXIT` trap once and returns the status that `exit` inside it gave.
    pub(crate) fn run_exit_trap(&mut self) -> Option<i32> {
        let command = self.traps.remove(&TrapKey::Exit)?;
        if command.is_empty() {
            return None;
        }
        // The text of the `EXIT` trap counts its own lines.
        match self.run_trap_command(&command, false) {
            Err(Interrupt::Exit(code)) => Some(code),
            _ => None,
        }
    }

    /// Runs the `ERR` trap when it is set.
    pub(crate) fn run_err_trap(&mut self) -> Flow<()> {
        if self.trap_depth > 0 {
            return Ok(());
        }
        // Functions and subshells do not inherit the trap unless `set -E` asks.
        let inside_function = self.frames.iter().any(|frame| frame.function != "source");
        if (inside_function || self.subshell_level > 0) && !self.state.options.errtrace {
            return Ok(());
        }
        match self.traps.get(&TrapKey::Err).cloned() {
            Some(command) if !command.is_empty() => self.run_trap_command(&command, true),
            _ => Ok(()),
        }
    }

    /// Runs the `DEBUG` trap when it is set.
    pub(crate) fn run_debug_trap(&mut self) -> Flow<()> {
        // Functions and sourced files do not inherit the trap without `set -T`.
        if self.trap_depth > 0 || (!self.frames.is_empty() && !self.state.options.functrace) {
            return Ok(());
        }
        match self.traps.get(&TrapKey::Debug).cloned() {
            Some(command) if !command.is_empty() => self.run_trap_command(&command, true),
            _ => Ok(()),
        }
    }

    /// Reports the failure of the fork and returns the interrupt.
    fn fork_failure(&self, error: &std::io::Error) -> Interrupt {
        self.state.report(&format!("fork: {error}"));
        Interrupt::Discard(1)
    }

    /// Runs `list` in a subshell, collects its standard output and returns it
    /// without the trailing line breaks.
    pub(crate) fn capture_output(&mut self, list: &List) -> Flow<String> {
        if self.state.dialect == Dialect::Bash
            && let Some(word) = bare_input_redirect(list)
        {
            // `$(< file)` reads the file without a process.
            let path = crate::expand::expand_word(self, word)?;
            return Ok(match std::fs::read(&path) {
                Ok(bytes) => {
                    let mut text = String::from_utf8_lossy(&bytes).into_owned();
                    while text.ends_with('\n') {
                        text.pop();
                    }
                    self.last_substitution_status = Some(0);
                    self.state.status = 0;
                    text
                }
                Err(error) => {
                    self.error(&format!("{path}: {}", super::exec::os_message(&error)));
                    self.last_substitution_status = Some(1);
                    self.state.status = 1;
                    String::new()
                }
            });
        }
        let (read_end, write_end) = sys::pipe().map_err(|error| self.fork_failure(&error))?;
        match sys::fork() {
            Ok(Fork::Child) => {
                sys::close(read_end);
                sys::dup2(write_end, 1).ok();
                sys::close(write_end);
                self.enter_subshell();
                self.indirection += 1;
                let inherit = self.state.options.shopt("inherit_errexit");
                if !inherit {
                    self.state.options.errexit = false;
                }
                let status = self.run_in_child(|shell| shell.run_list(list));
                sys::exit_now(status)
            }
            Ok(Fork::Parent(pid)) => {
                sys::close(write_end);
                let data = sys::read_all(read_end).unwrap_or_default();
                sys::close(read_end);
                let status = self.wait_foreground(pid, &String::new)?;
                self.last_substitution_status = Some(status);
                self.state.status = status;
                let mut text = String::from_utf8_lossy(&data).into_owned();
                while text.ends_with('\n') {
                    text.pop();
                }
                Ok(text)
            }
            Err(error) => {
                sys::close(read_end);
                sys::close(write_end);
                Err(self.fork_failure(&error))
            }
        }
    }

    /// Starts `list` for a process substitution and returns the path of the
    /// pipe that connects it to the command.
    pub(crate) fn spawn_process_substitution(&mut self, output: bool, list: &List) -> Flow<String> {
        let (read_end, write_end) = sys::pipe().map_err(|error| self.fork_failure(&error))?;
        match sys::fork() {
            Ok(Fork::Child) => {
                if output {
                    sys::dup2(read_end, 0).ok();
                } else {
                    sys::dup2(write_end, 1).ok();
                }
                sys::close(read_end);
                sys::close(write_end);
                self.enter_subshell();
                let status = self.run_in_child(|shell| shell.run_list(list));
                sys::exit_now(status)
            }
            Ok(Fork::Parent(_)) => {
                let keep = if output {
                    sys::close(read_end);
                    write_end
                } else {
                    sys::close(write_end);
                    read_end
                };
                sys::set_cloexec(keep, false).ok();
                self.procsub_fds.push(keep);
                Ok(format!("/dev/fd/{keep}"))
            }
            Err(error) => {
                sys::close(read_end);
                sys::close(write_end);
                Err(self.fork_failure(&error))
            }
        }
    }

    /// Closes the pipes of process substitutions after the command ended.
    pub(crate) fn close_process_substitutions(&mut self) {
        self.close_process_substitutions_from(0);
    }

    /// Closes the pipes of the process substitutions that were made after the
    /// first `mark` ones, so that a command inside a loop does not close the
    /// pipes of the command that holds the loop.
    pub(crate) fn close_process_substitutions_from(&mut self, mark: usize) {
        let keep = mark.min(self.procsub_fds.len());
        for fd in self.procsub_fds.split_off(keep) {
            sys::close(fd);
        }
    }

    /// Sets the arrays `FUNCNAME`, `BASH_SOURCE` and `BASH_LINENO` from the
    /// frames of the function calls.
    pub(crate) fn update_call_arrays(&mut self) {
        if self.state.dialect != Dialect::Bash {
            return;
        }
        if self.frames.iter().all(|frame| frame.function == "source") {
            self.state.vars.unset("FUNCNAME").ok();
        } else {
            let mut names: BTreeMap<i64, String> = self
                .frames
                .iter()
                .rev()
                .enumerate()
                .map(|(index, frame)| (i64::try_from(index).unwrap_or(0), frame.function.clone()))
                .collect();
            // The outermost entry is the script itself.
            names.insert(
                i64::try_from(self.frames.len()).unwrap_or(0),
                "main".to_owned(),
            );
            self.state
                .vars
                .set_value("FUNCNAME", Value::Indexed(names))
                .ok();
        }
        let mut sources: BTreeMap<i64, String> = self
            .frames
            .iter()
            .rev()
            .enumerate()
            .map(|(index, frame)| (i64::try_from(index).unwrap_or(0), frame.source.clone()))
            .collect();
        let top = i64::try_from(sources.len()).unwrap_or(0);
        sources.insert(top, self.source_names.first().cloned().unwrap_or_default());
        self.state
            .vars
            .set_value("BASH_SOURCE", Value::Indexed(sources))
            .ok();
        let mut lines: BTreeMap<i64, String> = self
            .frames
            .iter()
            .rev()
            .enumerate()
            .map(|(index, frame)| {
                (
                    i64::try_from(index).unwrap_or(0),
                    frame.call_line.to_string(),
                )
            })
            .collect();
        let end = i64::try_from(lines.len()).unwrap_or(0);
        lines.insert(end, "0".to_owned());
        self.state
            .vars
            .set_value("BASH_LINENO", Value::Indexed(lines))
            .ok();
    }

    /// Checks the nesting depth before a call, `eval` or `source`.
    pub(crate) fn enter_nesting(&mut self, what: &str) -> Flow<()> {
        if self.nesting >= MAX_NESTING {
            self.error(&format!(
                "{what}: maximum nesting level exceeded ({MAX_NESTING})"
            ));
            return Err(Interrupt::Discard(1));
        }
        self.nesting += 1;
        Ok(())
    }

    /// Leaves a level of nesting.
    pub(crate) fn leave_nesting(&mut self) {
        self.nesting = self.nesting.saturating_sub(1);
    }

    /// Reads `text` command by command and runs it.
    ///
    /// A syntax error ends the shell with status 2 when `top_level` is set
    /// and the shell is not interactive; otherwise the call returns 2.
    pub(crate) fn run_script_text(&mut self, text: &str, top_level: bool) -> Flow<i32> {
        self.run_text(text, top_level, None)
    }

    /// Reads a script from the standard input command by command, so that a
    /// command that reads the standard input takes the lines that follow it.
    pub(crate) fn run_standard_input(&mut self) -> Flow<i32> {
        let mut feed = || read_input_line(0);
        self.run_text("", true, Some(&mut feed))
    }

    /// Runs `text` like [`Shell::run_script_text`]; with a `feeder` the text
    /// grows by the lines that it returns, until it returns `None`.
    fn run_text(
        &mut self,
        text: &str,
        top_level: bool,
        mut feeder: Option<&mut dyn FnMut() -> Option<String>>,
    ) -> Flow<i32> {
        let mut parser = Parser::new(text, self.state.dialect);
        parser.set_streaming(feeder.is_some());
        let first_line = std::mem::replace(&mut self.state.next_text_line, 1);
        parser.set_first_line(first_line);
        let mut status = self.state.status;
        loop {
            parser.set_aliases(self.active_aliases());
            parser.set_extglob(self.state.options.shopt("extglob"));
            parser.set_comments(
                !self.state.options.interactive || self.state.options.shopt("interactive_comments"),
            );
            if let Some(feed) = feeder.as_mut()
                && parser.at_end()
            {
                match feed() {
                    Some(more) => {
                        parser.append(&more);
                        continue;
                    }
                    None => return Ok(status),
                }
            }
            let mark = parser.mark();
            let mut parsed = parser.next_line();
            if let Some(feed) = feeder.as_mut()
                && matches!(&parsed, Err(error) if error.incomplete)
            {
                if let Some(more) = feed() {
                    parser.rewind(mark);
                    parser.append(&more);
                    continue;
                }
                // The input ended inside a command: report it as it stands.
                feeder = None;
                parser.set_streaming(false);
                parser.rewind(mark);
                parsed = parser.next_line();
            }
            for warning in parser.take_warnings() {
                let name = self
                    .state
                    .source_name
                    .clone()
                    .unwrap_or_else(|| self.state.arg0.clone());
                self.err_text(&format!("{name}: {warning}\n"));
            }
            let items = match parsed {
                Ok(Some(items)) => items,
                Ok(None) => return Ok(status),
                Err(error) => {
                    self.state.line = error.line;
                    if self.state.options.interactive {
                        self.error(&error.message);
                    } else {
                        // The lines of an `eval` text are counted from the text.
                        let shown_line = if self.state.syntax_label == "eval" {
                            error.line + 1 - first_line
                        } else {
                            error.line
                        };
                        let rendered = self.state.format_syntax_error(
                            shown_line,
                            &error.message,
                            error.context.as_deref(),
                        );
                        self.err_text(&rendered);
                    }
                    self.state.status = 2;
                    if top_level && !self.state.options.interactive {
                        return Err(Interrupt::Exit(2));
                    }
                    return Ok(2);
                }
            };
            if self.state.options.verbose {
                // `set -v` shows the input as it is read.
                self.err_text(&format!("{}\n", parser.last_text()));
            }
            if self.state.options.noexec {
                continue;
            }
            for item in &items {
                match self.run_item(item) {
                    Ok(value) => status = value,
                    Err(Interrupt::Discard(value)) => {
                        status = value;
                        self.state.status = value;
                        let aborts = std::mem::take(&mut self.state.abort_under_errexit);
                        if (top_level && self.state.options.command_string)
                            || (aborts && self.state.options.errexit)
                        {
                            // A command string is one unit: nothing after the
                            // abandoned command runs. A shell with `set -e`
                            // ends after an error of the kind that sets the flag.
                            return Err(Interrupt::Exit(value));
                        }
                        if !top_level {
                            // The rest of the text of `eval`, of `source` or of a
                            // trap is abandoned; the command that started it
                            // goes on.
                            return Ok(value);
                        }
                        break;
                    }
                    Err(Interrupt::Break(_) | Interrupt::Continue(_)) => {
                        status = self.state.status;
                    }
                    Err(other) => return Err(other),
                }
            }
        }
    }

    /// Returns the aliases that the parser expands.
    pub(crate) fn active_aliases(&self) -> HashMap<String, String> {
        if self.state.dialect == Dialect::Bash && !self.state.options.shopt("expand_aliases") {
            return HashMap::new();
        }
        self.aliases.clone()
    }
}

/// Returns the file word when `list` is only a redirection from a file, the
/// form `$(< file)` of command substitution.
fn bare_input_redirect(list: &List) -> Option<&crate::ast::Word> {
    let [item] = list.items.as_slice() else {
        return None;
    };
    if item.background || !item.and_or.rest.is_empty() || item.and_or.first.negated {
        return None;
    }
    let [Command::Simple(simple)] = item.and_or.first.commands.as_slice() else {
        return None;
    };
    if !simple.words.is_empty() || !simple.assignments.is_empty() {
        return None;
    }
    match simple.redirects.as_slice() {
        [redirect] => match &redirect.kind {
            crate::ast::RedirKind::Input(word)
                if matches!(redirect.fd, crate::ast::RedirFd::Default) =>
            {
                Some(word)
            }
            _ => None,
        },
        _ => None,
    }
}

impl Host for Shell {
    /// Returns the state of the shell.
    fn state(&mut self) -> &mut State {
        &mut self.state
    }

    /// Runs the command substitution and returns its output.
    fn command_substitution(&mut self, list: &List) -> Flow<String> {
        self.capture_output(list)
    }

    /// Runs the process substitution and returns its path.
    fn process_substitution(&mut self, output: bool, list: &List) -> Flow<String> {
        self.spawn_process_substitution(output, list)
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
