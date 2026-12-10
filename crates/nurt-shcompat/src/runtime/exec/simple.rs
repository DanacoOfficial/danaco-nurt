// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-shcompat::runtime::exec::simple
// Responsibility:   Execution of simple commands: assignments, functions, builtins and programs.
// Dependencies:     builtins, expand, shell, sys
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Execution of simple commands: assignments, functions, builtins and programs.

use std::collections::BTreeMap;
use std::os::unix::process::CommandExt;
use std::process::Command as Process;

use crate::ast::{AssignValue, Assignment, Redirect, SimpleCommand};
use crate::dialect::Dialect;
use crate::expand::{
    assign_array, assign_element, assign_scalar, expand_argument, expand_array_elements,
    expand_word, expand_words, quote_for_reuse,
};
use crate::flow::{Flow, Interrupt};
use crate::parser::parse_quoted_text;
use crate::runtime::builtins;
use crate::runtime::shell::Shell;
use crate::runtime::sys::{self, Disposition, Fork};
use crate::vars::Variable;

/// The path that a shell searches when `PATH` is unset.
const DEFAULT_PATH: &str = "/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin";

/// An assignment whose value is expanded.
#[derive(Debug, Clone)]
pub(crate) struct EvalAssign {
    pub(crate) name: String,
    pub(crate) index: Option<String>,
    pub(crate) append: bool,
    pub(crate) value: EvalValue,
}

/// The expanded value of an assignment.
#[derive(Debug, Clone)]
pub(crate) enum EvalValue {
    Scalar(String),
    Array(Vec<(Option<String>, String)>),
}

/// The result of the search for a program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Lookup {
    /// The program is at this path.
    Found(String),
    /// No such program.
    NotFound,
    /// A file of that name exists but cannot be run.
    NotExecutable(String),
}

enum FileClass {
    Executable,
    Plain,
    Absent,
}

/// Classifies the file at the path.
fn classify(path: &str) -> FileClass {
    match std::fs::metadata(path) {
        Ok(metadata) if metadata.is_file() => {
            if sys::access(path, 1) {
                FileClass::Executable
            } else {
                FileClass::Plain
            }
        }
        Ok(_) | Err(_) => FileClass::Absent,
    }
}

/// Returns whether the word needs no quoting in the trace.
fn is_safe_for_trace(word: &str) -> bool {
    !word.is_empty()
        && word.chars().all(|c| {
            c.is_ascii_alphanumeric()
                || matches!(
                    c,
                    '%' | '+' | ',' | '-' | '.' | '/' | ':' | '=' | '@' | '_' | '^' | '~'
                )
        })
}

/// Returns the word quoted for the trace.
fn trace_word(word: &str) -> String {
    if word.is_empty() {
        "''".to_owned()
    } else if is_safe_for_trace(word) {
        word.to_owned()
    } else {
        quote_for_reuse(word)
    }
}

/// Reads a word of the form `name=value` as an assignment, for `set -k`.
fn keyword_assignment(word: &crate::ast::Word) -> Option<Assignment> {
    let crate::ast::WordPart::Literal(first) = word.parts.first()? else {
        return None;
    };
    let (name, rest) = first.split_once('=')?;
    if !crate::vars::is_valid_name(name) {
        return None;
    }
    let mut parts = Vec::new();
    if !rest.is_empty() {
        parts.push(crate::ast::WordPart::Literal(rest.to_owned()));
    }
    parts.extend(word.parts.get(1..).unwrap_or_default().iter().cloned());
    Some(Assignment {
        name: name.to_owned(),
        index: None,
        append: false,
        value: AssignValue::Scalar(crate::ast::Word::new(parts)),
    })
}

/// Returns whether `word` has the form `name=value`, `name+=value` or
/// `name[subscript]=value`.
fn is_assignment_word(word: &crate::ast::Word) -> bool {
    let Some(crate::ast::WordPart::Literal(first)) = word.parts.first() else {
        return false;
    };
    let Some((head, _)) = first.split_once('=') else {
        return false;
    };
    let head = head.strip_suffix('+').unwrap_or(head);
    let name = head.split_once('[').map_or(head, |(name, _)| name);
    crate::vars::is_valid_name(name)
}

impl Shell {
    /// Expands the words of a command. The arguments of `declare`, `local`,
    /// `export` and `readonly` that have the form of an assignment are not
    /// split into words and not matched against files, as bash does.
    fn expand_command_words(&mut self, words: &[crate::ast::Word]) -> Flow<Vec<String>> {
        let bash = self.state.dialect == Dialect::Bash;
        let declaration = words
            .first()
            .and_then(crate::ast::Word::static_text)
            .is_some_and(|name| match name.as_str() {
                "export" | "readonly" | "local" => true,
                "declare" | "typeset" => bash,
                _ => false,
            });
        if !declaration {
            return expand_words(self, words);
        }
        let mut result = Vec::new();
        for (index, word) in words.iter().enumerate() {
            if index > 0 && is_assignment_word(word) {
                result.push(expand_word(self, word)?);
            } else {
                result.extend(expand_argument(self, word)?);
            }
        }
        Ok(result)
    }

    /// Runs a simple command.
    pub(crate) fn run_simple(&mut self, command: &SimpleCommand) -> Flow<i32> {
        if self.state.options.keyword
            && command
                .words
                .iter()
                .any(|word| keyword_assignment(word).is_some())
        {
            // `set -k`: assignments anywhere in the command are placed in the
            // environment of the command.
            let mut adjusted = command.clone();
            adjusted.words.clear();
            for word in &command.words {
                match keyword_assignment(word) {
                    Some(assignment) => adjusted.assignments.push(assignment),
                    None => adjusted.words.push(word.clone()),
                }
            }
            return self.run_simple_command(&adjusted);
        }
        self.run_simple_command(command)
    }

    /// Runs the simple command.
    fn run_simple_command(&mut self, command: &SimpleCommand) -> Flow<i32> {
        self.state.line = command.line;
        self.last_substitution_status = None;
        if !command.text.is_empty() && self.trap_depth == 0 {
            self.state.bash_command.clone_from(&command.text);
        }
        self.run_debug_trap()?;
        let mark = self.procsub_fds.len();
        let words = self.expand_command_words(&command.words)?;
        if words.is_empty() {
            let result = self.run_assignment_statement(command);
            self.close_process_substitutions_from(mark);
            return result;
        }
        let mut assignments = Vec::with_capacity(command.assignments.len());
        for assignment in &command.assignments {
            assignments.push(self.evaluate_assignment(assignment)?);
        }
        self.trace_command(&words, &assignments);
        let result = self.dispatch(&words, &assignments, &command.redirects, true);
        self.close_process_substitutions_from(mark);
        if result.is_ok() {
            self.state.last_argument = words.last().cloned().unwrap_or_default();
        }
        result
    }

    /// Runs the command that consists of assignments only.
    fn run_assignment_statement(&mut self, command: &SimpleCommand) -> Flow<i32> {
        // Bash expands and stores the values first; the redirections only
        // create or truncate their files afterwards.
        for assignment in &command.assignments {
            let evaluated = self.evaluate_assignment(assignment)?;
            if self.state.options.xtrace {
                self.trace_command(&[], std::slice::from_ref(&evaluated));
            }
            if !self.perform_assignment(&evaluated)? {
                // A failed assignment abandons the command that holds it; a
                // POSIX shell ends instead.
                self.state.abort_under_errexit = true;
                return Err(if self.state.dialect != Dialect::Bash {
                    Interrupt::Exit(2)
                } else if self.state.options.posix && !self.state.options.interactive {
                    // Bash in POSIX mode ends the shell with status 1.
                    Interrupt::Exit(1)
                } else {
                    Interrupt::Discard(1)
                });
            }
        }
        if !command.redirects.is_empty() {
            let mut undo = Vec::new();
            let applied = self.apply_redirects(&command.redirects, &mut undo);
            self.restore_redirects(undo);
            if !applied? {
                return Ok(self.redirect_failure_status());
            }
        }
        Ok(self.last_substitution_status.unwrap_or(0))
    }

    /// Expands the value of an assignment.
    pub(crate) fn evaluate_assignment(&mut self, assignment: &Assignment) -> Flow<EvalAssign> {
        let index = match &assignment.index {
            Some(word) => Some(expand_word(self, word)?),
            None => None,
        };
        let value = match &assignment.value {
            AssignValue::Scalar(word) => EvalValue::Scalar(expand_word(self, word)?),
            AssignValue::Array(elements) => {
                EvalValue::Array(expand_array_elements(self, elements)?)
            }
        };
        Ok(EvalAssign {
            name: assignment.name.clone(),
            index,
            append: assignment.append,
            value,
        })
    }

    /// Stores an expanded assignment; returns `false` after an error message.
    pub(crate) fn perform_assignment(&mut self, assignment: &EvalAssign) -> Flow<bool> {
        match (&assignment.value, &assignment.index) {
            (EvalValue::Scalar(value), None) => {
                assign_scalar(self, &assignment.name, value.clone(), assignment.append)
            }
            (EvalValue::Scalar(value), Some(index)) => assign_element(
                self,
                &assignment.name,
                index,
                value.clone(),
                assignment.append,
            ),
            (EvalValue::Array(pairs), _) => {
                assign_array(self, &assignment.name, pairs.clone(), assignment.append)
            }
        }
    }

    /// Writes one line of the trace of `set -x`: the prompt `PS4` and `text`.
    pub(crate) fn trace_text(&mut self, text: &str) {
        if !self.state.options.xtrace {
            return;
        }
        let prefix = self.trace_prefix();
        self.err_text(&format!("{prefix}{text}\n"));
    }

    /// Returns the expanded `PS4`, with its first character repeated once for
    /// every level of command substitution.
    fn trace_prefix(&mut self) -> String {
        let ps4 = self
            .state
            .vars
            .get_scalar("PS4")
            .unwrap_or_else(|| "+ ".to_owned());
        self.state.options.xtrace = false;
        let expanded = match parse_quoted_text(&ps4, self.state.dialect) {
            Ok(word) => expand_word(self, &word).unwrap_or(ps4),
            Err(_) => ps4,
        };
        self.state.options.xtrace = true;
        let mut prefix = String::new();
        if let Some(first) = expanded.chars().next() {
            for _ in 0..=self.indirection {
                prefix.push(first);
            }
            prefix.push_str(&expanded[first.len_utf8()..]);
        }
        prefix
    }

    /// Prints the trace of the command.
    fn trace_command(&mut self, words: &[String], assignments: &[EvalAssign]) {
        if !self.state.options.xtrace {
            return;
        }
        let prefix = self.trace_prefix();
        let mut parts: Vec<String> = assignments
            .iter()
            .map(|assignment| match &assignment.value {
                EvalValue::Scalar(value) if value.is_empty() => format!("{}=", assignment.name),
                EvalValue::Scalar(value) => format!("{}={}", assignment.name, trace_word(value)),
                EvalValue::Array(_) => format!("{}=(...)", assignment.name),
            })
            .collect();
        parts.extend(words.iter().map(|word| trace_word(word)));
        self.err_text(&format!("{prefix}{}\n", parts.join(" ")));
    }

    /// Applies the temporary assignments of the command.
    fn apply_temporary_assignments(
        &mut self,
        assignments: &[EvalAssign],
    ) -> Flow<Vec<(String, Option<Variable>)>> {
        let mut saved = Vec::new();
        for assignment in assignments {
            saved.push((
                assignment.name.clone(),
                self.state.vars.snapshot(&assignment.name),
            ));
            if self.perform_assignment(assignment)? {
                self.state.vars.attributes_mut(&assignment.name).exported = true;
            }
        }
        Ok(saved)
    }

    /// Restores the variables changed by the temporary assignments.
    fn restore_temporary_assignments(&mut self, saved: Vec<(String, Option<Variable>)>) {
        for (name, variable) in saved.into_iter().rev() {
            self.state.vars.restore(&name, variable);
        }
    }

    /// Runs the command that `words` name: a function, a builtin or a program.
    ///
    /// With `allow_function` unset, functions are not considered, as for
    /// `command`.
    pub(crate) fn dispatch(
        &mut self,
        words: &[String],
        assignments: &[EvalAssign],
        redirects: &[Redirect],
        allow_function: bool,
    ) -> Flow<i32> {
        // A process of a pipeline runs a program in place; any other command
        // that the flag was set for ends the claim.
        let in_place = std::mem::take(&mut self.exec_directly);
        let Some((name, arguments)) = words.split_first() else {
            return Ok(0);
        };
        let name = name.as_str();
        let function = if allow_function {
            self.functions.get(name).cloned()
        } else {
            None
        };
        let builtin = if function.is_none() && !self.disabled_builtins.contains(name) {
            builtins::lookup(name, self.state.dialect)
        } else {
            None
        };
        if function.is_none() && builtin.is_none() {
            return self.run_external(words, assignments, redirects, in_place);
        }
        let mut undo = Vec::new();
        if !self.apply_redirects(redirects, &mut undo)? {
            self.restore_redirects(undo);
            return Ok(self.redirect_failure_status());
        }
        let special = builtin.as_ref().is_some_and(|b| b.special);
        let persist = special && self.state.options.posix;
        let saved = self.apply_temporary_assignments(assignments);
        let saved = match saved {
            Ok(saved) => saved,
            Err(interrupt) => {
                self.restore_redirects(undo);
                return Err(interrupt);
            }
        };
        let result = if let Some(body) = &function {
            self.call_function(name, body, arguments.to_vec())
        } else if let Some(found) = &builtin {
            builtins::invoke(found, self, name, arguments)
        } else {
            Ok(127)
        };
        if !persist {
            self.restore_temporary_assignments(saved);
        }
        let permanent = name == "exec" && words.len() == 1 && builtin.is_some();
        if permanent {
            self.keep_redirects(undo);
        } else {
            self.restore_redirects(undo);
        }
        result
    }

    /// Searches the program `name` in `PATH`.
    pub(crate) fn find_command(&mut self, name: &str, use_hash: bool) -> Lookup {
        if name.contains('/') {
            return match classify(name) {
                FileClass::Executable => Lookup::Found(name.to_owned()),
                FileClass::Plain => Lookup::NotExecutable(name.to_owned()),
                FileClass::Absent => {
                    if std::path::Path::new(name).exists() {
                        Lookup::NotExecutable(name.to_owned())
                    } else {
                        Lookup::NotFound
                    }
                }
            };
        }
        if use_hash && let Some(path) = self.hashed.get(name).cloned() {
            if matches!(classify(&path), FileClass::Executable) {
                return Lookup::Found(path);
            }
            self.hashed.remove(name);
        }
        let search = self
            .state
            .vars
            .get_scalar("PATH")
            .unwrap_or_else(|| DEFAULT_PATH.to_owned());
        let mut denied = None;
        for directory in search.split(':') {
            let directory = if directory.is_empty() { "." } else { directory };
            let candidate = format!("{directory}/{name}");
            match classify(&candidate) {
                FileClass::Executable => {
                    if self.state.options.hashall {
                        self.hashed.insert(name.to_owned(), candidate.clone());
                    }
                    return Lookup::Found(candidate);
                }
                FileClass::Plain => denied = Some(candidate),
                FileClass::Absent => {}
            }
        }
        match denied {
            Some(path) => Lookup::NotExecutable(path),
            None => Lookup::NotFound,
        }
    }

    /// Reports a command that cannot be started. Bash forks first and prints the
    /// message in the child, so the redirections of the command apply to it and
    /// a redirection that fails is reported instead.
    fn report_unrunnable(
        &mut self,
        redirects: &[Redirect],
        message: &str,
        status: i32,
    ) -> Flow<i32> {
        let mut undo = Vec::new();
        if self.apply_redirects(redirects, &mut undo)? {
            self.error(message);
            self.restore_redirects(undo);
            Ok(status)
        } else {
            self.restore_redirects(undo);
            Ok(self.redirect_failure_status())
        }
    }

    /// Returns the environment of a program that the shell starts: the exported
    /// variables, the assignments of the command and the exported functions.
    fn program_environment(
        &self,
        assignments: &[EvalAssign],
        path: &str,
    ) -> BTreeMap<String, String> {
        let mut environment: BTreeMap<String, String> =
            self.state.vars.exported().into_iter().collect();
        for assignment in assignments {
            if let EvalValue::Scalar(value) = &assignment.value
                && assignment.index.is_none()
            {
                if self
                    .state
                    .vars
                    .get(&assignment.name)
                    .is_some_and(|variable| variable.readonly)
                {
                    // The command still runs; it does not see the assignment.
                    self.error(&format!("{}: readonly variable", assignment.name));
                    continue;
                }
                environment.insert(assignment.name.clone(), value.clone());
            }
        }
        for function in &self.exported_functions {
            if let Some(source) = self.function_sources.get(function) {
                environment.insert(format!("BASH_FUNC_{function}%%"), format!("() {source}"));
            }
        }
        if self.state.dialect == Dialect::Bash {
            // Bash passes the full name of the command in the variable `_`.
            environment.insert("_".to_owned(), path.to_owned());
        }
        if self.oneshot
            && let Some(level) = environment
                .get("SHLVL")
                .and_then(|text| text.trim().parse::<i64>().ok())
        {
            // Bash starts the program in place of itself, so the level stays.
            environment.insert("SHLVL".to_owned(), (level - 1).max(0).to_string());
        }
        environment
    }

    /// Runs a program. With `in_place` the shell process itself becomes the
    /// program, as a process of a pipeline does, instead of a child.
    fn run_external(
        &mut self,
        words: &[String],
        assignments: &[EvalAssign],
        redirects: &[Redirect],
        in_place: bool,
    ) -> Flow<i32> {
        let Some((name, arguments)) = words.split_first() else {
            return Ok(0);
        };
        let name = name.as_str();
        if self.state.options.restricted && name.contains('/') {
            let message = format!("{name}: restricted: cannot specify `/' in command names");
            return self.report_unrunnable(redirects, &message, 1);
        }
        let path = match self.find_command(name, true) {
            Lookup::Found(path) => path,
            Lookup::NotFound => {
                if !name.contains('/')
                    && self.state.dialect == Dialect::Bash
                    && let Some(handler) = self.functions.get("command_not_found_handle").cloned()
                {
                    let mut undo = Vec::new();
                    let applied = self.apply_redirects(redirects, &mut undo);
                    let result = match applied {
                        Ok(true) => {
                            self.call_function("command_not_found_handle", &handler, words.to_vec())
                        }
                        Ok(false) => Ok(1),
                        Err(interrupt) => Err(interrupt),
                    };
                    self.restore_redirects(undo);
                    return result;
                }
                let message = if name.contains('/') {
                    format!("{name}: No such file or directory")
                } else {
                    format!("{name}: command not found")
                };
                return self.report_unrunnable(redirects, &message, 127);
            }
            Lookup::NotExecutable(path) => {
                let message = if std::path::Path::new(&path).is_dir() {
                    format!("{path}: Is a directory")
                } else {
                    format!("{path}: Permission denied")
                };
                return self.report_unrunnable(redirects, &message, 126);
            }
        };
        let environment = self.program_environment(assignments, &path);
        let forked = if in_place {
            Ok(Fork::Child)
        } else {
            sys::fork()
        };
        match forked {
            Ok(Fork::Child) => {
                let mut undo = Vec::new();
                match self.apply_redirects(redirects, &mut undo) {
                    Ok(true) => self.keep_redirects(undo),
                    Ok(false) | Err(_) => sys::exit_now(1),
                }
                if self.state.options.monitor && !in_place {
                    sys::setpgid(0, 0).ok();
                }
                if self.state.options.interactive {
                    for signal in [
                        libc::SIGINT,
                        libc::SIGQUIT,
                        libc::SIGTSTP,
                        libc::SIGTTIN,
                        libc::SIGTTOU,
                    ] {
                        let ignored_by_trap = self
                            .traps
                            .get(&crate::runtime::shell::TrapKey::Signal(signal))
                            .is_some_and(String::is_empty);
                        if !ignored_by_trap {
                            sys::set_signal(signal, Disposition::Default).ok();
                        }
                    }
                }
                sys::set_signal(libc::SIGPIPE, Disposition::Default).ok();
                let error = Process::new(&path)
                    .arg0(name)
                    .args(arguments)
                    .env_clear()
                    .envs(&environment)
                    .exec();
                let status = self.exec_failure(&path, &error, arguments);
                sys::exit_now(status)
            }
            Ok(Fork::Parent(pid)) => {
                if self.state.options.monitor {
                    sys::setpgid(pid, pid).ok();
                    self.give_terminal(pid);
                    let text = words.join(" ");
                    let waited = self.wait_foreground_job(pid, &[pid], &text);
                    self.reclaim_terminal();
                    Ok(waited?.first().copied().unwrap_or(0))
                } else {
                    // The text of the command as it was written.
                    let written = self.state.bash_command.clone();
                    self.wait_foreground(pid, &|| written.clone())
                }
            }
            Err(error) => {
                self.error(&format!("fork: {error}"));
                Ok(126)
            }
        }
    }

    /// Handles the failure of `exec` in a forked child and returns the status
    /// with which the child ends.
    fn exec_failure(&mut self, path: &str, error: &std::io::Error, args: &[String]) -> i32 {
        if error.raw_os_error() == Some(libc::ENOEXEC)
            && let Ok(bytes) = std::fs::read(path)
        {
            let head = bytes.get(..bytes.len().min(256)).unwrap_or_default();
            if !head.contains(&0) {
                let text = String::from_utf8_lossy(&bytes).into_owned();
                self.enter_subshell();
                self.state.positional = args.to_vec();
                self.state.arg0 = path.to_owned();
                self.source_names = vec![path.to_owned()];
                let result = self.run_script_text(&text, true);
                let status = self.interrupt_status(result);
                return self.run_exit_trap().unwrap_or(status);
            }
        }
        let message = super::redirect::os_message(error);
        if error.kind() == std::io::ErrorKind::NotFound
            && let Some(interpreter) = missing_interpreter(path)
        {
            let name = self
                .state
                .source_name
                .clone()
                .unwrap_or_else(|| self.state.arg0.clone());
            self.err_text(&format!(
                "{name}: {path}: {interpreter}: bad interpreter: {message}\n"
            ));
            return 126;
        }
        self.error(&format!("{path}: {message}"));
        if error.kind() == std::io::ErrorKind::NotFound {
            127
        } else {
            126
        }
    }
}

/// Returns the interpreter that the first line `#!` of the file names when
/// that interpreter does not exist.
fn missing_interpreter(path: &str) -> Option<String> {
    use std::io::Read;
    let mut head = [0_u8; 256];
    let count = std::fs::File::open(path).ok()?.read(&mut head).ok()?;
    let line = String::from_utf8_lossy(head.get(..count)?).into_owned();
    let interpreter = line
        .strip_prefix("#!")?
        .lines()
        .next()?
        .split_whitespace()
        .next()?
        .to_owned();
    (!std::path::Path::new(&interpreter).exists()).then_some(interpreter)
}

#[cfg(test)]
mod tests {
    use super::{is_safe_for_trace, trace_word};

    /// Covers the case: quotes trace words only when needed.
    #[test]
    fn quotes_trace_words_only_when_needed() {
        assert_eq!(trace_word("ls"), "ls");
        assert_eq!(trace_word("a b"), "'a b'");
        assert_eq!(trace_word(""), "''");
        assert!(is_safe_for_trace("/usr/bin/x-1.2"));
        assert!(!is_safe_for_trace("a;b"));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
