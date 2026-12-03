// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-shcompat::runtime::shell
// Responsibility:   The shell: its state, subshells, substitutions, traps and the reading of text.
// Dependencies:     expand, jobs, parser, state, sys
// Author:           Danaco Official
// Version:          0.1.6, 2026-12-03
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The shell: its state, subshells, substitutions, traps and the reading of text.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::os::fd::RawFd;
use std::rc::Rc;

use super::jobs::{JobState, Jobs};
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
    /// The options of `complete` for each command.
    pub(crate) completions: BTreeMap<String, Vec<String>>,
    /// Depth of command substitutions, for the repeated first character of `PS4`.
    pub(crate) indirection: u32,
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
            aliases: HashMap::new(),
            traps: BTreeMap::new(),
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
            completions: BTreeMap::new(),
            indirection: 0,
        }
    }

    /// Writes to standard output.
    pub(crate) fn out(&self, text: &str) {
        let _ = sys::write_all_fd(1, text.as_bytes());
    }

    /// Writes raw bytes to standard output.
    pub(crate) fn out_bytes(&self, bytes: &[u8]) {
        let _ = sys::write_all_fd(1, bytes);
    }

    /// Writes to standard error without a prefix.
    pub(crate) fn err_text(&self, text: &str) {
        let _ = sys::write_all_fd(2, text.as_bytes());
    }

    /// Prints an error message with the name of the shell and the line.
    pub(crate) fn error(&self, message: &str) {
        self.state.report(message);
    }

    /// Prints an error message of a builtin: `name: message`.
    pub(crate) fn builtin_error(&self, name: &str, message: &str) {
        self.state.report(&format!("{name}: {message}"));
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
        self.jobs.clear();
        let caught: Vec<i32> = self
            .traps
            .iter()
            .filter_map(|(key, command)| match key {
                TrapKey::Signal(signal) if !command.is_empty() => Some(*signal),
                _ => None,
            })
            .collect();
        for signal in caught {
            let _ = sys::set_signal(signal, Disposition::Default);
        }
        self.traps.retain(|_, command| command.is_empty());
        let _ = sys::set_signal(libc::SIGPIPE, Disposition::Default);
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
                    let _ = sys::set_signal(signal, Disposition::Default);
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
    pub(crate) fn wait_foreground(&mut self, pid: Pid) -> Flow<i32> {
        loop {
            let monitor = self.state.options.monitor;
            match sys::wait_pid(pid, false, monitor) {
                Ok(Some((reaped, state))) => {
                    self.jobs.record(reaped, state);
                    match state {
                        ChildState::Exited(_) => return Ok(sys::status_of(state)),
                        ChildState::Signaled(signal) => {
                            self.report_signal_death(pid, signal);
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
            let _ = sys::tcsetpgrp(0, group);
        }
    }

    /// Takes the terminal back for the shell when job control is on.
    pub(crate) fn reclaim_terminal(&self) {
        if self.state.options.monitor {
            let _ = sys::tcsetpgrp(0, sys::getpgrp());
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
                                self.report_signal_death(pid, signal);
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

    fn report_signal_death(&self, pid: Pid, signal: i32) {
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
            _ => return,
        };
        self.state.report(&format!("{pid} {description}"));
    }

    /// Runs the traps of the signals that arrived.
    pub(crate) fn run_pending_traps(&mut self) -> Flow<()> {
        if !sys::has_pending() {
            return Ok(());
        }
        for signal in sys::take_pending() {
            let command = self.traps.get(&TrapKey::Signal(signal)).cloned();
            if let Some(command) = command {
                if !command.is_empty() {
                    self.run_trap_command(&command)?;
                }
            }
        }
        Ok(())
    }

    /// Runs the text of a trap and keeps `$?` of the interrupted command.
    pub(crate) fn run_trap_command(&mut self, command: &str) -> Flow<()> {
        let saved = self.state.status;
        self.trap_depth += 1;
        let result = self.run_script_text(command, false);
        self.trap_depth -= 1;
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
        match self.run_trap_command(&command) {
            Err(Interrupt::Exit(code)) => Some(code),
            _ => None,
        }
    }

    /// Runs the `ERR` trap when it is set.
    pub(crate) fn run_err_trap(&mut self) -> Flow<()> {
        if self.trap_depth > 0 {
            return Ok(());
        }
        match self.traps.get(&TrapKey::Err).cloned() {
            Some(command) if !command.is_empty() => self.run_trap_command(&command),
            _ => Ok(()),
        }
    }

    /// Runs the `DEBUG` trap when it is set.
    pub(crate) fn run_debug_trap(&mut self) -> Flow<()> {
        if self.trap_depth > 0 {
            return Ok(());
        }
        match self.traps.get(&TrapKey::Debug).cloned() {
            Some(command) if !command.is_empty() => self.run_trap_command(&command),
            _ => Ok(()),
        }
    }

    fn fork_failure(&self, error: &std::io::Error) -> Interrupt {
        self.state.report(&format!("fork: {error}"));
        Interrupt::Discard(1)
    }

    /// Runs `list` in a subshell, collects its standard output and returns it
    /// without the trailing line breaks.
    pub(crate) fn capture_output(&mut self, list: &List) -> Flow<String> {
        let (read_end, write_end) = sys::pipe().map_err(|error| self.fork_failure(&error))?;
        match sys::fork() {
            Ok(Fork::Child) => {
                sys::close(read_end);
                let _ = sys::dup2(write_end, 1);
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
                let status = self.wait_foreground(pid)?;
                self.last_substitution_status = Some(status);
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
                    let _ = sys::dup2(read_end, 0);
                } else {
                    let _ = sys::dup2(write_end, 1);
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
                let _ = sys::set_cloexec(keep, false);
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
        for fd in std::mem::take(&mut self.procsub_fds) {
            sys::close(fd);
        }
    }

    /// Sets the arrays `FUNCNAME`, `BASH_SOURCE` and `BASH_LINENO` from the
    /// frames of the function calls.
    pub(crate) fn update_call_arrays(&mut self) {
        if self.state.dialect != Dialect::Bash {
            return;
        }
        if self.frames.is_empty() {
            let _ = self.state.vars.unset("FUNCNAME");
        } else {
            let names: BTreeMap<i64, String> = self
                .frames
                .iter()
                .rev()
                .enumerate()
                .map(|(index, frame)| (i64::try_from(index).unwrap_or(0), frame.function.clone()))
                .collect();
            let _ = self.state.vars.set_value("FUNCNAME", Value::Indexed(names));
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
        let _ = self
            .state
            .vars
            .set_value("BASH_SOURCE", Value::Indexed(sources));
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
        let _ = self
            .state
            .vars
            .set_value("BASH_LINENO", Value::Indexed(lines));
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
        let mut parser = Parser::new(text, self.state.dialect);
        let mut status = self.state.status;
        loop {
            parser.set_aliases(self.active_aliases());
            let items = match parser.next_line() {
                Ok(Some(items)) => items,
                Ok(None) => return Ok(status),
                Err(error) => {
                    self.state.line = error.line;
                    self.error(&error.message);
                    self.state.status = 2;
                    if top_level && !self.state.options.interactive {
                        return Err(Interrupt::Exit(2));
                    }
                    return Ok(2);
                }
            };
            if self.state.options.noexec {
                continue;
            }
            for item in &items {
                match self.run_item(item) {
                    Ok(value) => status = value,
                    Err(Interrupt::Discard(value)) => {
                        status = value;
                        self.state.status = value;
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

impl Host for Shell {
    fn state(&mut self) -> &mut State {
        &mut self.state
    }

    fn command_substitution(&mut self, list: &List) -> Flow<String> {
        self.capture_output(list)
    }

    fn process_substitution(&mut self, output: bool, list: &List) -> Flow<String> {
        self.spawn_process_substitution(output, list)
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
