// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-shcompat::runtime::exec
// Responsibility:   Execution of lists, pipelines and commands.
// Dependencies:     expand, jobs, shell, sys
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Execution of lists, pipelines and commands.

mod compound;
mod condition;
mod redirect;
mod simple;

use std::os::fd::RawFd;
use std::rc::Rc;
use std::time::Instant;

pub(crate) use compound::read_input_line;
pub(crate) use redirect::{os_message, temporary_file};
pub(crate) use simple::Lookup;

use super::shell::{Frame, Shell};
use super::sys::{self, Disposition, Fork};
use crate::ast::{AndOr, AndOrOp, Command, List, ListItem, Pipeline};
use crate::flow::{Flow, Interrupt};

impl Shell {
    /// Runs the items of a list in order and returns the status of the last.
    pub(crate) fn run_list(&mut self, list: &List) -> Flow<i32> {
        let mut status = self.state.status;
        for item in &list.items {
            status = self.run_item(item)?;
        }
        Ok(status)
    }

    /// Runs one item of a list, in the background when it ends with `&`.
    pub(crate) fn run_item(&mut self, item: &ListItem) -> Flow<i32> {
        self.state.line = item.line;
        let status = if item.background {
            self.run_background(item)?
        } else {
            self.run_and_or(&item.and_or)?
        };
        self.state.status = status;
        self.jobs.reap();
        self.state.job_count = self.jobs.live_count();
        self.run_pending_traps()?;
        Ok(status)
    }

    /// Runs the list item in the background.
    fn run_background(&mut self, item: &ListItem) -> Flow<i32> {
        let text = describe_and_or(&item.and_or);
        match sys::fork() {
            Ok(Fork::Child) => {
                self.enter_subshell();
                if self.state.options.monitor {
                    sys::setpgid(0, 0).ok();
                } else {
                    sys::set_signal(libc::SIGINT, Disposition::Ignore).ok();
                    sys::set_signal(libc::SIGQUIT, Disposition::Ignore).ok();
                    if let Ok(null) = std::fs::File::open("/dev/null") {
                        use std::os::fd::AsRawFd;
                        sys::dup2(null.as_raw_fd(), 0).ok();
                    }
                }
                let status = self.run_in_child(|shell| shell.run_and_or(&item.and_or));
                sys::exit_now(status)
            }
            Ok(Fork::Parent(pid)) => {
                if self.state.options.monitor {
                    sys::setpgid(pid, pid).ok();
                }
                let id = self.jobs.add(pid, vec![pid], text);
                self.state.background_pid = u32::try_from(pid).ok();
                if self.state.options.interactive {
                    self.err_text(&format!("[{id}] {pid}\n"));
                }
                Ok(0)
            }
            Err(error) => {
                self.error(&format!("fork: {error}"));
                Ok(1)
            }
        }
    }

    /// Runs the pipelines of an and-or list.
    pub(crate) fn run_and_or(&mut self, list: &AndOr) -> Flow<i32> {
        let more = !list.rest.is_empty();
        if more {
            self.suppress_errexit += 1;
        }
        let first = self.run_pipeline(&list.first);
        if more {
            self.suppress_errexit -= 1;
        }
        let mut status = first?;
        self.state.status = status;
        for (index, (operator, pipeline)) in list.rest.iter().enumerate() {
            let runs = match operator {
                AndOrOp::And => status == 0,
                AndOrOp::Or => status != 0,
            };
            if !runs {
                continue;
            }
            let last = index + 1 == list.rest.len();
            if !last {
                self.suppress_errexit += 1;
            }
            let result = self.run_pipeline(pipeline);
            if !last {
                self.suppress_errexit -= 1;
            }
            status = result?;
            self.state.status = status;
        }
        Ok(status)
    }

    /// Runs a pipeline and returns its status.
    pub(crate) fn run_pipeline(&mut self, pipeline: &Pipeline) -> Flow<i32> {
        let started = pipeline.timed.then(Instant::now);
        if pipeline.negated {
            self.suppress_errexit += 1;
        }
        let result = if let [only] = pipeline.commands.as_slice() {
            let outcome = self.run_command(only);
            if let Ok(status) = &outcome {
                self.set_pipe_status(&[*status]);
            }
            outcome
        } else {
            self.run_multi_pipeline(pipeline)
        };
        if pipeline.negated {
            self.suppress_errexit -= 1;
        }
        let mut status = result?;
        if pipeline.negated {
            status = i32::from(status == 0);
        } else if !is_structured_command(pipeline) {
            self.errexit_check(status)?;
        }
        if let Some(start) = started {
            self.report_time(start, pipeline.time_posix);
        }
        Ok(status)
    }

    /// Applies `set -e` and the `ERR` trap to the status of a pipeline.
    pub(crate) fn errexit_check(&mut self, status: i32) -> Flow<()> {
        if status != 0 && self.suppress_errexit == 0 {
            self.state.status = status;
            self.run_err_trap()?;
            if self.state.options.errexit {
                return Err(Interrupt::Exit(status));
            }
        }
        Ok(())
    }

    /// Reports the time of the pipeline.
    fn report_time(&mut self, start: Instant, posix: bool) {
        let elapsed = start.elapsed().as_secs_f64();
        let (user, system) = sys::children_times();
        let format = self.state.vars.get_scalar("TIMEFORMAT");
        let text = if posix {
            format!("real {elapsed:.2}\nuser {user:.2}\nsys {system:.2}\n")
        } else {
            match format {
                Some(template) => format_time(&template, elapsed, user, system),
                None => format!(
                    "\nreal\t{}\nuser\t{}\nsys\t{}\n",
                    clock(elapsed),
                    clock(user),
                    clock(system)
                ),
            }
        };
        self.err_text(&text);
    }

    /// Sets the array `PIPESTATUS`.
    pub(crate) fn set_pipe_status(&mut self, statuses: &[i32]) {
        let map = statuses
            .iter()
            .enumerate()
            .map(|(index, status)| (i64::try_from(index).unwrap_or(0), status.to_string()))
            .collect();
        self.state
            .vars
            .set_value("PIPESTATUS", crate::vars::Value::Indexed(map))
            .ok();
    }

    #[allow(
        clippy::cognitive_complexity,
        reason = "the function handles the cases of the syntax or of the command one after another"
    )]
    /// Runs the pipeline of several commands.
    fn run_multi_pipeline(&mut self, pipeline: &Pipeline) -> Flow<i32> {
        let count = pipeline.commands.len();
        let lastpipe = self.state.options.shopt("lastpipe") && !self.state.options.monitor;
        let mut pids: Vec<i32> = Vec::new();
        let mut previous_read: Option<RawFd> = None;
        let mut group: i32 = 0;
        let mut in_process_status: Option<i32> = None;
        for (index, command) in pipeline.commands.iter().enumerate() {
            let last = index + 1 == count;
            let (next_read, write_end) = if last {
                (None, None)
            } else {
                match sys::pipe() {
                    Ok((read_end, write_end)) => (Some(read_end), Some(write_end)),
                    Err(error) => {
                        self.error(&format!("pipe: {error}"));
                        self.finish_pipeline_children(&pids, previous_read);
                        return Ok(1);
                    }
                }
            };
            if last && lastpipe {
                in_process_status = Some(self.run_last_in_process(command, previous_read.take())?);
                break;
            }
            match sys::fork() {
                Ok(Fork::Child) => {
                    if let Some(read_end) = previous_read {
                        sys::dup2(read_end, 0).ok();
                    }
                    if let Some(write_end) = write_end {
                        sys::dup2(write_end, 1).ok();
                        if pipeline.stderr_pipes.get(index).copied().unwrap_or(false) {
                            sys::dup2(write_end, 2).ok();
                        }
                    }
                    for fd in [previous_read, next_read, write_end].into_iter().flatten() {
                        sys::close(fd);
                    }
                    if self.state.options.monitor {
                        sys::setpgid(0, group).ok();
                    }
                    self.keep_jobs = true;
                    self.enter_subshell();
                    self.exec_directly = matches!(command, Command::Simple(_));
                    let status = self.run_in_child(|shell| shell.run_command(command));
                    sys::exit_now(status)
                }
                Ok(Fork::Parent(pid)) => {
                    if index == 0 {
                        group = pid;
                    }
                    if self.state.options.monitor {
                        sys::setpgid(pid, group).ok();
                    }
                    pids.push(pid);
                    if let Some(read_end) = previous_read {
                        sys::close(read_end);
                    }
                    if let Some(write_end) = write_end {
                        sys::close(write_end);
                    }
                    previous_read = next_read;
                }
                Err(error) => {
                    self.error(&format!("fork: {error}"));
                    for fd in [previous_read, next_read, write_end].into_iter().flatten() {
                        sys::close(fd);
                    }
                    self.finish_pipeline_children(&pids, None);
                    return Ok(1);
                }
            }
        }
        if let Some(read_end) = previous_read {
            sys::close(read_end);
        }
        let mut statuses = if self.state.options.monitor {
            let text = describe_pipeline(pipeline);
            self.give_terminal(group);
            let waited = self.wait_foreground_job(group, &pids, &text);
            self.reclaim_terminal();
            waited?
        } else {
            let mut collected = Vec::with_capacity(count);
            for pid in &pids {
                collected.push(self.wait_foreground(*pid, &|| describe_pipeline(pipeline))?);
            }
            collected
        };
        if let Some(status) = in_process_status {
            statuses.push(status);
        }
        self.set_pipe_status(&statuses);
        let last = statuses.last().copied().unwrap_or(0);
        if self.state.options.pipefail {
            Ok(statuses
                .iter()
                .rev()
                .copied()
                .find(|s| *s != 0)
                .unwrap_or(0))
        } else {
            Ok(last)
        }
    }

    /// Waits for the children of the pipeline to finish.
    fn finish_pipeline_children(&mut self, pids: &[i32], read_end: Option<RawFd>) {
        if let Some(fd) = read_end {
            sys::close(fd);
        }
        for pid in pids {
            self.wait_foreground(*pid, &String::new).ok();
        }
    }

    /// Runs the last command of the pipeline in the current process.
    fn run_last_in_process(&mut self, command: &Command, read_end: Option<RawFd>) -> Flow<i32> {
        let saved = sys::dup_cloexec(0, 200).ok();
        if let Some(fd) = read_end {
            sys::dup2(fd, 0).ok();
            sys::close(fd);
        }
        let result = self.run_command(command);
        if let Some(fd) = saved {
            sys::dup2(fd, 0).ok();
            sys::close(fd);
        }
        result
    }

    /// Runs one command.
    pub(crate) fn run_command(&mut self, command: &Command) -> Flow<i32> {
        match command {
            Command::Simple(simple) => self.run_simple(simple),
            Command::Compound(compound) => self.run_compound(compound),
            Command::Function(definition) => {
                if self.readonly_functions.contains(&definition.name) {
                    self.error(&format!("{}: readonly function", definition.name));
                    return Ok(1);
                }
                self.functions
                    .insert(definition.name.clone(), Rc::clone(&definition.body));
                self.function_sources
                    .insert(definition.name.clone(), definition.source.clone());
                Ok(0)
            }
        }
    }

    /// Calls a function with the given arguments.
    pub(crate) fn call_function(
        &mut self,
        name: &str,
        body: &Rc<Command>,
        args: Vec<String>,
    ) -> Flow<i32> {
        if self.nesting >= 1000 {
            self.error(&format!(
                "{name}: maximum function nesting level exceeded (1000)"
            ));
            return Err(Interrupt::Discard(1));
        }
        self.nesting += 1;
        let saved = std::mem::replace(&mut self.state.positional, args);
        self.state.vars.push_scope();
        self.frames.push(Frame {
            function: name.to_owned(),
            call_line: self.state.line,
            source: self.source_names.last().cloned().unwrap_or_default(),
            saved_options: None,
        });
        self.update_call_arrays();
        let caller_line = self.state.line;
        // `break` and `continue` do not reach the loops of the caller.
        let caller_loops = std::mem::take(&mut self.loop_depth);
        let result = self.run_command(body);
        self.loop_depth = caller_loops;
        let returned = match &result {
            Ok(status) | Err(Interrupt::Return(status)) => Some(*status),
            Err(_) => None,
        };
        let trap_outcome = match returned {
            Some(status) => self.run_return_trap(status),
            None => Ok(()),
        };
        self.state.line = caller_line;
        if let Some(frame) = self.frames.pop()
            && let Some(options) = frame.saved_options
        {
            self.state.options = options;
        }
        self.state.vars.pop_scope();
        self.state.positional = saved;
        self.update_call_arrays();
        self.leave_nesting();
        trap_outcome?;
        match result {
            Err(Interrupt::Return(status)) => Ok(status),
            other => other,
        }
    }
}

/// Returns whether the pipeline is one group, conditional, loop or `case`.
/// Bash applies `set -e` and the `ERR` trap to the commands inside such a
/// command, not to its resulting status.
fn is_structured_command(pipeline: &Pipeline) -> bool {
    use crate::ast::Compound;
    match pipeline.commands.as_slice() {
        [Command::Compound(command)] => matches!(
            command.kind,
            Compound::Group(_)
                | Compound::If(_)
                | Compound::While { .. }
                | Compound::For { .. }
                | Compound::ArithFor { .. }
                | Compound::Select { .. }
                | Compound::Case { .. }
        ),
        _ => false,
    }
}

/// Formats a time in seconds as `0m1.234s`.
fn clock(seconds: f64) -> String {
    let minutes = (seconds / 60.0).floor();
    let rest = seconds - minutes * 60.0;
    format!("{minutes:.0}m{rest:.3}s")
}

/// Expands the `%` escapes of `TIMEFORMAT`.
fn format_time(template: &str, real: f64, user: f64, system: f64) -> String {
    let mut out = String::new();
    let mut chars = template.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '%' {
            out.push(c);
            continue;
        }
        let mut precision = 3_usize;
        let mut long = false;
        if let Some(digit) = chars.peek().and_then(|d| d.to_digit(10)) {
            precision = usize::try_from(digit.min(3)).unwrap_or(3);
            chars.next();
        }
        if chars.peek() == Some(&'l') {
            long = true;
            chars.next();
        }
        let value = match chars.next() {
            Some('R') => real,
            Some('U') => user,
            Some('S') => system,
            Some('P') => {
                let total = user + system;
                let percent = if real > 0.0 {
                    total / real * 100.0
                } else {
                    0.0
                };
                out.push_str(&format!("{percent:.precision$}"));
                continue;
            }
            Some('%') => {
                out.push('%');
                continue;
            }
            Some(other) => {
                out.push('%');
                out.push(other);
                continue;
            }
            None => {
                out.push('%');
                break;
            }
        };
        if long {
            let minutes = (value / 60.0).floor();
            let rest = value - minutes * 60.0;
            out.push_str(&format!("{minutes:.0}m{rest:.precision$}s"));
        } else {
            out.push_str(&format!("{value:.precision$}"));
        }
    }
    out.push('\n');
    out
}

/// Describes a pipeline for the table of jobs and for the report of a
/// process that a signal killed.
fn describe_pipeline(pipeline: &Pipeline) -> String {
    crate::format::pipeline_text(pipeline)
}

/// Describes the and-or list as text.
fn describe_and_or(list: &AndOr) -> String {
    let mut text = describe_pipeline(&list.first);
    for (operator, pipeline) in &list.rest {
        text.push_str(match operator {
            AndOrOp::And => " && ",
            AndOrOp::Or => " || ",
        });
        text.push_str(&describe_pipeline(pipeline));
    }
    text
}

#[cfg(test)]
mod tests {
    use super::{clock, format_time};

    /// Covers the case: formats clock values.
    #[test]
    fn formats_clock_values() {
        assert_eq!(clock(1.5), "0m1.500s");
        assert_eq!(clock(125.25), "2m5.250s");
    }

    /// Covers the case: expands time format escapes.
    #[test]
    fn expands_time_format_escapes() {
        assert_eq!(
            format_time("%R %U %S", 1.0, 0.5, 0.25),
            "1.000 0.500 0.250\n"
        );
        assert_eq!(
            format_time("%2lR|%P|%%", 61.0, 0.0, 0.0),
            "1m1.00s|0.000|%\n"
        );
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
