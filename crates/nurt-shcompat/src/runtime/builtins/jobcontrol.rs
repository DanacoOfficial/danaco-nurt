// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-shcompat::runtime::builtins::jobcontrol
// Responsibility:   The builtins for jobs and processes: wait, kill, jobs, fg, bg, disown and suspend.
// Dependencies:     jobs, shell, sys
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The builtins for jobs and processes: `wait`, `kill`, `jobs`, `fg`, `bg`,
//! `disown` and `suspend`.

use super::{invalid_option, parse_flags};
use crate::flow::Flow;
use crate::runtime::jobs::JobState;
use crate::runtime::shell::Shell;
use crate::runtime::sys::{self, ChildState};

/// Returns the list that `kill -l` and `trap -l` print.
pub(crate) fn signal_listing() -> String {
    let mut entries: Vec<(i32, &str)> = sys::SIGNALS
        .iter()
        .map(|(name, number)| (*number, *name))
        .collect();
    entries.sort_unstable();
    let mut out = String::new();
    for (index, (number, name)) in entries.iter().enumerate() {
        out.push_str(&format!("{number:2}) SIG{name}"));
        out.push(if (index + 1) % 5 == 0 { '\n' } else { '\t' });
    }
    if !out.ends_with('\n') {
        out.push('\n');
    }
    out
}

/// The outcome of waiting for one process.
enum Waited {
    /// The process ended with this status.
    Status(i32),
    /// The process is not a child of the shell.
    NotChild,
    /// A signal with a trap came; the status is 128 plus its number.
    Interrupted(i32),
}

/// Runs the traps of the signals that arrived while the shell waits and
/// returns the status that `wait` gives when one of them had a trap.
fn interrupted_by_trap(shell: &mut Shell) -> Flow<Option<i32>> {
    if !sys::has_pending() {
        return Ok(None);
    }
    let mut first = None;
    for signal in sys::take_pending() {
        let command = shell
            .traps
            .get(&crate::runtime::shell::TrapKey::Signal(signal))
            .cloned();
        if let Some(command) = command
            && !command.is_empty()
        {
            first.get_or_insert(signal);
            shell.run_trap_command(&command, true)?;
        }
    }
    Ok(first.map(|signal| 128 + signal))
}

/// Waits for a child and returns its outcome.
fn wait_for_pid(shell: &mut Shell, pid: i32) -> Flow<Waited> {
    if let Some(status) = shell.jobs.finished_status(pid) {
        shell.jobs.forget_status(pid);
        return Ok(Waited::Status(status));
    }
    loop {
        match sys::wait_pid(pid, false, false) {
            Ok(Some((reaped, state))) => {
                shell.jobs.record(reaped, state);
                match state {
                    ChildState::Exited(_) | ChildState::Signaled(_) => {
                        shell.jobs.forget_status(pid);
                        return Ok(Waited::Status(sys::status_of(state)));
                    }
                    ChildState::Stopped(_) | ChildState::Continued => {}
                }
            }
            Ok(None) => {}
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {
                if let Some(status) = interrupted_by_trap(shell)? {
                    return Ok(Waited::Interrupted(status));
                }
            }
            Err(_) => {
                let status = shell.jobs.finished_status(pid);
                shell.jobs.forget_status(pid);
                return Ok(status.map_or(Waited::NotChild, Waited::Status));
            }
        }
    }
}

/// The builtin `wait`.
pub(crate) fn wait(shell: &mut Shell, name: &str, args: &[String]) -> Flow<i32> {
    let (flags, rest) = match parse_flags(args, "nf") {
        Ok(parsed) => parsed,
        Err(letter) => return Ok(invalid_option(shell, name, letter)),
    };
    if rest.is_empty() {
        if flags.contains(&'n') {
            loop {
                match sys::wait_pid(-1, false, false) {
                    Ok(Some((pid, state))) => {
                        shell.jobs.record(pid, state);
                        if matches!(state, ChildState::Exited(_) | ChildState::Signaled(_)) {
                            shell.jobs.forget_status(pid);
                            return Ok(sys::status_of(state));
                        }
                    }
                    Ok(None) => {}
                    Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {
                        if let Some(status) = interrupted_by_trap(shell)? {
                            return Ok(status);
                        }
                    }
                    Err(_) => return Ok(127),
                }
            }
        }
        loop {
            match sys::wait_pid(-1, false, false) {
                Ok(Some((pid, state))) => shell.jobs.record(pid, state),
                Ok(None) => {}
                Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {
                    if let Some(status) = interrupted_by_trap(shell)? {
                        return Ok(status);
                    }
                }
                Err(_) => break,
            }
        }
        shell.jobs.mark_finished_notified();
        shell.jobs.remove_notified();
        return Ok(0);
    }
    let mut status = 0;
    for target in rest {
        let pids: Vec<i32> = if target.starts_with('%') {
            match shell
                .jobs
                .find(target)
                .and_then(|id| shell.jobs.get(id).map(|job| job.pids.clone()))
            {
                Some(pids) => pids,
                None => {
                    shell.builtin_error(name, &format!("{target}: no such job"));
                    status = 127;
                    continue;
                }
            }
        } else {
            match target.parse::<i32>() {
                Ok(pid) => vec![pid],
                Err(_) => {
                    shell.builtin_error(name, &format!("`{target}': not a pid or valid job spec"));
                    status = 1;
                    continue;
                }
            }
        };
        for pid in pids {
            match wait_for_pid(shell, pid)? {
                Waited::Status(result) => status = result,
                Waited::Interrupted(result) => return Ok(result),
                Waited::NotChild => {
                    shell.builtin_error(name, &format!("pid {pid} is not a child of this shell"));
                    status = 127;
                }
            }
        }
    }
    shell.jobs.mark_finished_notified();
    shell.jobs.remove_notified();
    Ok(status)
}

/// Parses the signal argument of the kill builtin.
fn parse_signal_argument(text: &str) -> Option<i32> {
    sys::signal_number(text).or_else(|| text.parse::<i32>().ok())
}

/// The builtin `kill`.
pub(crate) fn kill(shell: &mut Shell, name: &str, args: &[String]) -> Flow<i32> {
    let mut signal = libc::SIGTERM;
    let mut index = 0;
    let mut listing = false;
    let mut signal_given = false;
    while let Some(argument) = args.get(index) {
        if signal_given && argument != "--" {
            break;
        }
        match argument.as_str() {
            "--" => {
                index += 1;
                break;
            }
            "-l" | "-L" => {
                listing = true;
                index += 1;
            }
            "-s" | "-n" => {
                index += 1;
                match args.get(index).and_then(|text| parse_signal_argument(text)) {
                    Some(number) => {
                        signal = number;
                        signal_given = true;
                    }
                    None => {
                        shell.builtin_error(
                            name,
                            &format!(
                                "{}: invalid signal specification",
                                args.get(index).map_or("", String::as_str)
                            ),
                        );
                        return Ok(1);
                    }
                }
                index += 1;
            }
            other if other.starts_with('-') && other.len() > 1 && !other[1..].starts_with('%') => {
                signal_given = true;
                match parse_signal_argument(&other[1..]) {
                    Some(number) => signal = number,
                    None => {
                        shell.builtin_error(
                            name,
                            &format!("{}: invalid signal specification", &other[1..]),
                        );
                        return Ok(1);
                    }
                }
                index += 1;
            }
            _ => break,
        }
    }
    let targets = args.get(index..).unwrap_or_default();
    if listing {
        if targets.is_empty() {
            shell.out(&signal_listing());
            return Ok(0);
        }
        let mut status = 0;
        for target in targets {
            let number = target
                .parse::<i32>()
                .ok()
                .map(|n| if n > 128 { n - 128 } else { n });
            match number.and_then(sys::signal_name) {
                Some(signal_name) => shell.out(&format!("{signal_name}\n")),
                None => match sys::signal_number(target) {
                    Some(found) => shell.out(&format!("{found}\n")),
                    None => {
                        shell.builtin_error(
                            name,
                            &format!("{target}: invalid signal specification"),
                        );
                        status = 1;
                    }
                },
            }
        }
        return Ok(status);
    }
    if targets.is_empty() {
        // The usage line has no name of the script and no line number.
        shell.err_text(&format!(
            "{name}: usage: kill [-s sigspec | -n signum | -sigspec] pid | jobspec ... or kill -l [sigspec]\n"
        ));
        return Ok(2);
    }
    let mut status = 0;
    for target in targets {
        let pids: Vec<i32> = if target.starts_with('%') {
            match shell
                .jobs
                .find(target)
                .and_then(|id| shell.jobs.get(id).cloned())
            {
                Some(job) => {
                    if shell.state.options.monitor {
                        vec![-job.group]
                    } else {
                        job.pids
                    }
                }
                None => {
                    shell.builtin_error(name, &format!("{target}: no such job"));
                    status = 1;
                    continue;
                }
            }
        } else {
            match target.parse::<i32>() {
                Ok(pid) => vec![pid],
                Err(_) => {
                    shell.builtin_error(
                        name,
                        &format!("{target}: arguments must be process or job IDs"),
                    );
                    status = 1;
                    continue;
                }
            }
        };
        for pid in pids {
            if let Err(error) = sys::kill(pid, signal) {
                let message = crate::runtime::exec::os_message(&error);
                shell.builtin_error(name, &format!("({pid}) - {message}"));
                status = 1;
            }
        }
    }
    Ok(status)
}

/// Returns the words that `jobs` prints for the state of a job.
pub(crate) fn state_text(state: JobState) -> String {
    match state {
        JobState::Running => "Running".to_owned(),
        JobState::Stopped(signal) if signal == libc::SIGTSTP => "Stopped".to_owned(),
        JobState::Stopped(signal) => {
            format!("Stopped (SIG{})", sys::signal_name(signal).unwrap_or("?"))
        }
        JobState::Done(0) => "Done".to_owned(),
        JobState::Done(code) => format!("Exit {code}"),
    }
}

/// The builtin `jobs`.
#[allow(
    clippy::cognitive_complexity,
    reason = "the function handles the cases of the syntax or of the command one after another"
)]
/// Runs the jobs builtin.
pub(crate) fn jobs(shell: &mut Shell, name: &str, args: &[String]) -> Flow<i32> {
    let (flags, rest) = match parse_flags(args, "lnprsx") {
        Ok(parsed) => parsed,
        Err(letter) => return Ok(invalid_option(shell, name, letter)),
    };
    shell.jobs.reap();
    let wanted: Vec<usize> = if rest.is_empty() {
        shell.jobs.all().iter().map(|job| job.id).collect()
    } else {
        let mut ids = Vec::new();
        for spec in rest {
            match shell.jobs.find(spec) {
                Some(id) => ids.push(id),
                None => {
                    shell.builtin_error(name, &format!("{spec}: no such job"));
                    return Ok(1);
                }
            }
        }
        ids
    };
    let current = shell.jobs.current_id();
    let previous = shell.jobs.previous_id();
    for id in wanted {
        let Some(job) = shell.jobs.get(id).cloned() else {
            continue;
        };
        if flags.contains(&'r') && !matches!(job.state, JobState::Running) {
            continue;
        }
        if flags.contains(&'s') && !matches!(job.state, JobState::Stopped(_)) {
            continue;
        }
        if flags.contains(&'n') && job.notified {
            continue;
        }
        if flags.contains(&'p') {
            shell.out(&format!("{}\n", job.group));
            continue;
        }
        let marker = if Some(id) == current {
            '+'
        } else if Some(id) == previous {
            '-'
        } else {
            ' '
        };
        let suffix = if matches!(job.state, JobState::Running) {
            " &"
        } else {
            ""
        };
        let text = format!("{:<27}{}{suffix}", state_text(job.state), job.command);
        if flags.contains(&'l') {
            shell.out(&format!("[{}]{marker} {} {text}\n", job.id, job.group));
        } else {
            shell.out(&format!("[{}]{marker}  {text}\n", job.id));
        }
        if let Some(entry) = shell.jobs.get_mut(id) {
            entry.notified = true;
        }
    }
    shell.jobs.remove_notified();
    Ok(0)
}

/// Resumes the job in the foreground or in the background.
fn resume_job(shell: &mut Shell, name: &str, args: &[String], foreground: bool) -> Flow<i32> {
    if !shell.state.options.monitor {
        shell.builtin_error(name, "no job control");
        return Ok(1);
    }
    let spec = args.first().map_or("%+", String::as_str);
    let Some(id) = shell.jobs.find(spec) else {
        shell.builtin_error(name, &format!("{spec}: no such job"));
        return Ok(1);
    };
    let Some(job) = shell.jobs.get(id).cloned() else {
        return Ok(1);
    };
    shell.jobs.make_current(id);
    if foreground {
        shell.out(&format!("{}\n", job.command));
        sys::tcsetpgrp(0, job.group).ok();
    } else {
        shell.out(&format!("[{}]+ {} &\n", job.id, job.command));
    }
    sys::kill(-job.group, libc::SIGCONT).ok();
    if let Some(entry) = shell.jobs.get_mut(id) {
        entry.state = JobState::Running;
    }
    if !foreground {
        return Ok(0);
    }
    let mut status = 0;
    for pid in &job.pids {
        loop {
            match sys::wait_pid(*pid, false, true) {
                Ok(Some((reaped, state))) => {
                    shell.jobs.record(reaped, state);
                    match state {
                        ChildState::Exited(_)
                        | ChildState::Signaled(_)
                        | ChildState::Stopped(_) => {
                            status = sys::status_of(state);
                            break;
                        }
                        ChildState::Continued => {}
                    }
                }
                Ok(None) => {}
                Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
                Err(_) => {
                    status = shell.jobs.finished_status(*pid).unwrap_or(0);
                    break;
                }
            }
        }
    }
    sys::tcsetpgrp(0, sys::getpgrp()).ok();
    if shell
        .jobs
        .get(id)
        .is_some_and(|entry| matches!(entry.state, JobState::Done(_)))
    {
        shell.jobs.remove(id);
    }
    Ok(status)
}

/// The builtin `fg`.
pub(crate) fn fg(shell: &mut Shell, name: &str, args: &[String]) -> Flow<i32> {
    resume_job(shell, name, args, true)
}

/// The builtin `bg`.
pub(crate) fn bg(shell: &mut Shell, name: &str, args: &[String]) -> Flow<i32> {
    resume_job(shell, name, args, false)
}

/// The builtin `disown`.
pub(crate) fn disown(shell: &mut Shell, name: &str, args: &[String]) -> Flow<i32> {
    let (flags, rest) = match parse_flags(args, "ahr") {
        Ok(parsed) => parsed,
        Err(letter) => return Ok(invalid_option(shell, name, letter)),
    };
    let ids: Vec<usize> = if flags.contains(&'a') || rest.is_empty() {
        if flags.contains(&'a') {
            shell.jobs.all().iter().map(|job| job.id).collect()
        } else {
            shell.jobs.current_id().into_iter().collect()
        }
    } else {
        let mut ids = Vec::new();
        for spec in rest {
            match shell.jobs.find(spec) {
                Some(id) => ids.push(id),
                None => {
                    shell.builtin_error(name, &format!("{spec}: no such job"));
                    return Ok(1);
                }
            }
        }
        ids
    };
    for id in ids {
        if flags.contains(&'r')
            && !shell
                .jobs
                .get(id)
                .is_some_and(|job| matches!(job.state, JobState::Running))
        {
            continue;
        }
        shell.jobs.remove(id);
    }
    Ok(0)
}

/// The builtin `suspend`.
pub(crate) fn suspend(shell: &mut Shell, name: &str, args: &[String]) -> Flow<i32> {
    let (flags, _) = match parse_flags(args, "f") {
        Ok(parsed) => parsed,
        Err(letter) => return Ok(invalid_option(shell, name, letter)),
    };
    if shell.state.options.login && !flags.contains(&'f') {
        shell.builtin_error(name, "cannot suspend a login shell");
        return Ok(1);
    }
    let pid = i32::try_from(std::process::id()).unwrap_or(0);
    match sys::kill(pid, libc::SIGSTOP) {
        Ok(()) => Ok(0),
        Err(_) => Ok(1),
    }
}

#[cfg(test)]
mod tests {
    use super::{signal_listing, state_text};
    use crate::runtime::jobs::JobState;

    /// Covers the case: lists signals five per line.
    #[test]
    fn lists_signals_five_per_line() {
        let listing = signal_listing();
        assert!(listing.starts_with(" 1) SIGHUP\t 2) SIGINT"));
        assert_eq!(
            listing.lines().next().map(|l| l.matches("SIG").count()),
            Some(5)
        );
        assert!(listing.ends_with('\n'));
    }

    /// Covers the case: describes job states.
    #[test]
    fn describes_job_states() {
        assert_eq!(state_text(JobState::Running), "Running");
        assert_eq!(state_text(JobState::Done(0)), "Done");
        assert_eq!(state_text(JobState::Done(3)), "Exit 3");
        assert_eq!(state_text(JobState::Stopped(libc::SIGTSTP)), "Stopped");
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
