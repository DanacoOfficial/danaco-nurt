// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-shcompat::runtime::entry
// Responsibility:   Running a request in the current process: startup, the source of the text and the exit.
// Dependencies:     exec, shell, sys
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Running a request in the current process: startup, the source of the text
//! and the exit.

use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};

use super::builtins;
use super::exec::os_message;
use super::interactive;
use super::shell::Shell;
use super::sys::{self, Disposition};
use crate::ast::Command;
use crate::dialect::Dialect;
use crate::expand::expand_word;
use crate::flow::{Flow, Interrupt};
use crate::request::{Request, ShellOptions, Source};
use crate::vars::Value;

/// The stack size that deep recursion of functions may use.
const STACK_BYTES: u64 = 256 * 1024 * 1024;

/// The prefix and the suffix of the variable that carries an exported function.
const FUNCTION_PREFIX: &str = "BASH_FUNC_";
const FUNCTION_SUFFIX: &str = "%%";

/// Writes the text to the standard error.
fn write_stderr(text: &str) {
    std::io::stderr().write_all(text.as_bytes()).ok();
}

/// Makes the shell restricted, after the startup files ran: the variables
/// that select programs and files become read-only.
pub(crate) fn restrict(shell: &mut Shell) {
    shell.state.options.set_shopt("restricted_shell", true);
    shell.state.options.restricted = true;
    for name in ["SHELL", "PATH", "ENV", "BASH_ENV", "HISTFILE", "SHELLOPTS"] {
        shell.state.vars.attributes_mut(name).readonly = true;
    }
}

/// Applies the options of the invocation to the shell.
fn apply_options(shell: &mut Shell, options: &ShellOptions) {
    let target = &mut shell.state.options;
    target.errexit = options.errexit;
    target.nounset = options.nounset;
    target.xtrace = options.xtrace;
    target.noglob = options.noglob;
    target.noclobber = options.noclobber;
    target.noexec = options.noexec;
    target.verbose = options.verbose;
    target.allexport = options.allexport;
    target.pipefail = options.pipefail;
    if options.posix {
        target.posix = true;
    }
    target.interactive = options.interactive;
    target.login = options.login;
    target.set_shopt("login_shell", options.login);
    target.keyword |= options.keyword;
    target.privileged |= options.privileged;
    target.errtrace |= options.errtrace;
    target.functrace |= options.functrace;
    target.onecmd |= options.onecmd;
    target.physical |= options.physical;
    target.monitor |= options.monitor;
    if let Some(on) = options.braceexpand {
        target.braceexpand = on;
    }
    if let Some(on) = options.hashall {
        target.hashall = on;
    }
    if options.notify {
        target.set_shopt("set:notify", true);
    }
    if options.histexpand {
        target.set_shopt("set:histexpand", true);
    }
    for (name, on) in &options.shopt {
        target.set_shopt(name, *on);
    }
    if options.posix && shell.state.dialect == Dialect::Bash {
        // Bash in POSIX mode sets the variable that names the mode.
        shell
            .state
            .vars
            .set_scalar("POSIXLY_CORRECT", "y".to_owned())
            .ok();
    }
}

/// Defines the functions that the environment carries as `BASH_FUNC_name%%`.
fn import_functions(shell: &mut Shell) {
    if shell.state.dialect != Dialect::Bash {
        return;
    }
    let candidates: Vec<(String, String)> = shell
        .state
        .vars
        .exported()
        .into_iter()
        .filter(|(name, _)| name.starts_with(FUNCTION_PREFIX) && name.ends_with(FUNCTION_SUFFIX))
        .collect();
    for (variable, value) in candidates {
        let name = &variable[FUNCTION_PREFIX.len()..variable.len() - FUNCTION_SUFFIX.len()];
        shell.state.vars.unset(&variable).ok();
        if name.is_empty() || !value.starts_with("()") {
            continue;
        }
        let text = format!("{name} {value}");
        let defines_only_a_function =
            crate::parser::parse(&text, Dialect::Bash).is_ok_and(|program| {
                matches!(
                    program.items.as_slice(),
                    [item] if item.and_or.rest.is_empty()
                        && matches!(
                            item.and_or.first.commands.as_slice(),
                            [Command::Function(_)]
                        )
                )
            });
        if defines_only_a_function {
            shell.run_script_text(&text, false).ok();
        }
    }
}

/// Reads the file and runs it in the current shell; returns the status when the
/// file ends the shell with `exit`.
fn source_startup_file(shell: &mut Shell, path: &Path) -> Option<i32> {
    let bytes = std::fs::read(path).ok()?;
    match shell.run_script_text(&String::from_utf8_lossy(&bytes), false) {
        Err(Interrupt::Exit(code)) => Some(code),
        _ => None,
    }
}

/// Runs `~/.bash_logout` when a login shell leaves with `exit` or at the end of
/// its input.
pub(crate) fn run_logout_file(shell: &mut Shell) {
    if !shell.run_logout {
        return;
    }
    shell.run_logout = false;
    if let Some(home) = shell.state.vars.get_scalar("HOME") {
        let _ = source_startup_file(shell, &Path::new(&home).join(".bash_logout"));
    }
}

/// Returns the file named by the variable after the expansions of its value.
fn expanded_path(shell: &mut Shell, variable: &str) -> Option<PathBuf> {
    let value = shell.state.vars.get_scalar(variable)?;
    if value.is_empty() {
        return None;
    }
    let word = crate::parser::parse_quoted_text(&value, shell.state.dialect).ok()?;
    let path = expand_word(shell, &word).ok()?;
    (!path.is_empty()).then(|| PathBuf::from(path))
}

/// Reads the startup files of the shell in the order that bash and dash use;
/// returns the status when one of them ends the shell with `exit`.
fn run_startup_files(shell: &mut Shell, options: &ShellOptions, interactive: bool) -> Option<i32> {
    let bash = shell.state.dialect == Dialect::Bash;
    let home = shell.state.vars.get_scalar("HOME").map(PathBuf::from);
    let mut files: Vec<PathBuf> = Vec::new();
    if options.login {
        if !options.no_profile {
            files.push(PathBuf::from("/etc/profile"));
            let names: &[&str] = if bash {
                &[".bash_profile", ".bash_login", ".profile"]
            } else {
                &[".profile"]
            };
            if let Some(found) = home.as_ref().and_then(|home| {
                names
                    .iter()
                    .map(|name| home.join(name))
                    .find(|path| path.is_file())
            }) {
                files.push(found);
            }
        }
    } else if interactive && bash && !options.no_rc {
        match &options.rcfile {
            Some(file) => files.push(file.clone()),
            None => {
                files.push(PathBuf::from("/etc/bash.bashrc"));
                if let Some(home) = &home {
                    files.push(home.join(".bashrc"));
                }
            }
        }
    }
    for file in files {
        if let Some(code) = source_startup_file(shell, &file) {
            return Some(code);
        }
    }
    let variable = if !bash && interactive {
        "ENV"
    } else if bash && !interactive && !shell.state.options.posix {
        "BASH_ENV"
    } else {
        return None;
    };
    let path = expanded_path(shell, variable)?;
    source_startup_file(shell, &path)
}

/// Returns whether the shell reads its commands interactively.
fn is_interactive(request: &Request) -> bool {
    if request.options.interactive {
        return true;
    }
    matches!(request.source, Source::Stdin)
        && request.args.is_empty()
        && sys::isatty(0)
        && sys::isatty(2)
}

/// Runs the text as the top level of a shell and returns the exit status.
fn run_top(shell: &mut Shell, text: &str) -> i32 {
    let result = shell.run_script_text(text, true);
    finish_top(shell, result)
}

/// Ends the top level of a shell after its commands ran with `result`: the
/// exit status, then the `EXIT` trap.
fn finish_top(shell: &mut Shell, result: Flow<i32>) -> i32 {
    let mut status = match result {
        Ok(status)
        | Err(Interrupt::Exit(status) | Interrupt::Discard(status) | Interrupt::Return(status)) => {
            status
        }
        Err(Interrupt::Break(_) | Interrupt::Continue(_)) => shell.state.status,
    };
    // A command string that an expansion error such as an unbound variable
    // ended leaves with status 127, a script file with status 1.
    if shell.state.fatal_expansion && shell.state.options.command_string && status == 1 {
        status = 127;
    }
    shell.state.status = status;
    // A login shell that `exit` ends reads its logout file before the trap.
    run_logout_file(shell);
    if let Some(code) = shell.run_exit_trap() {
        status = code;
    }
    status & 0xff
}

/// Checks that the script is not a binary file.
fn check_script(shell_name: &str, path: &str, bytes: &[u8]) -> Result<(), i32> {
    if bytes.iter().take(80).any(|b| *b == 0) {
        write_stderr(&format!(
            "{shell_name}: {path}: cannot execute binary file\n"
        ));
        return Err(126);
    }
    Ok(())
}

/// Feeds the bytes to the standard input.
fn feed_standard_input(bytes: &[u8]) {
    match super::exec::temporary_file(bytes) {
        Ok(fd) => {
            sys::dup2(fd, 0).ok();
            if fd != 0 {
                sys::close(fd);
            }
        }
        Err(error) => write_stderr(&format!("stdin: {}\n", os_message(&error))),
    }
}

/// Returns whether the command string is one simple command, which bash starts
/// in place of the shell.
fn is_single_simple_command(text: &str, dialect: Dialect) -> bool {
    crate::parser::parse(text, dialect).is_ok_and(|program| {
        matches!(
            program.items.as_slice(),
            [item] if item.and_or.rest.is_empty()
                && matches!(
                    item.and_or.first.commands.as_slice(),
                    [Command::Simple(_)]
                )
        )
    })
}

/// Returns the full name of the shell program: the name as invoked when it holds
/// a `/`, else the first file of that name in the directories of `PATH`.
fn invoked_path(program: &str, shell: &Shell) -> String {
    let fallback = || {
        std::env::current_exe()
            .map(|path| path.to_string_lossy().into_owned())
            .unwrap_or_else(|_| "/bin/bash".to_owned())
    };
    if program.is_empty() {
        return fallback();
    }
    if program.contains('/') {
        return if program.starts_with('/') {
            program.to_owned()
        } else {
            std::env::current_dir()
                .map(|directory| {
                    directory
                        .join(program.trim_start_matches("./"))
                        .to_string_lossy()
                        .into_owned()
                })
                .unwrap_or_else(|_| program.to_owned())
        };
    }
    let search = shell
        .state
        .vars
        .get_scalar("PATH")
        .unwrap_or_else(|| "/usr/local/bin:/usr/bin:/bin".to_owned());
    search
        .split(':')
        .filter(|directory| !directory.is_empty())
        .map(|directory| Path::new(directory).join(program))
        .find(|candidate| candidate.is_file())
        .map(|candidate| candidate.to_string_lossy().into_owned())
        .unwrap_or_else(fallback)
}

/// Runs a request in the current process and returns the exit status.
#[allow(
    clippy::cognitive_complexity,
    reason = "the function prepares the shell, runs the request and ends the shell in order"
)]
/// Runs the request of the shell and returns the exit status.
pub(crate) fn run_request(request: &Request) -> i32 {
    sys::raise_stack_limit(STACK_BYTES);
    sys::set_signal(libc::SIGPIPE, Disposition::Default).ok();
    let shell_name = if request.options.program.is_empty() {
        request.dialect.as_str()
    } else {
        request.options.program.as_str()
    };
    if let Some(directory) = &request.cwd
        && let Err(error) = std::env::set_current_dir(directory)
    {
        write_stderr(&format!(
            "{shell_name}: {}: {}\n",
            directory.display(),
            os_message(&error)
        ));
        return 1;
    }
    if let Some(bytes) = &request.stdin {
        feed_standard_input(bytes);
    }
    let mut arg0 = request.arg0.clone();
    if let Source::Script(path) = &request.source
        && arg0.is_empty()
    {
        arg0 = path.to_string_lossy().into_owned();
    }
    if arg0.is_empty() {
        arg0 = shell_name.to_owned();
    }
    let mut shell = Shell::new(request.dialect, &arg0, request.env.clone());
    shell.state.options.command_string = matches!(request.source, Source::Command(_));
    if let Source::Command(text) = &request.source {
        shell.oneshot = is_single_simple_command(text, request.dialect);
    }
    if request.dialect == Dialect::Bash {
        let invoked = invoked_path(&request.options.program, &shell);
        shell.state.vars.set_scalar("BASH", invoked).ok();
        // `$_` starts as the name that the parent passes in the environment.
        let inherited = match &request.env {
            Some(pairs) => pairs
                .iter()
                .find(|(name, _)| name == "_")
                .map(|(_, value)| value.clone()),
            None => std::env::var("_").ok(),
        };
        shell.state.last_argument = inherited.unwrap_or_default();
    }
    if request.dialect == Dialect::Bash {
        // The options that the environment passes on are on from the start.
        if let Some(text) = shell.state.vars.get_scalar("SHELLOPTS") {
            builtins::import_shellopts(&mut shell.state.options, &text);
        }
        if let Some(text) = shell.state.vars.get_scalar("BASHOPTS") {
            builtins::import_bashopts(&mut shell.state.options, &text);
        }
        // Bash keeps both variables read-only: the shell alone changes them.
        for name in ["SHELLOPTS", "BASHOPTS"] {
            shell.state.vars.attributes_mut(name).readonly = true;
        }
    }
    if let Some(name) = request
        .options
        .shopt
        .iter()
        .map(|(name, _)| name)
        .find(|name| !builtins::SHOPT_NAMES.contains(&name.as_str()))
    {
        write_stderr(&format!(
            "{arg0}: line 0: {name}: invalid shell option name\n"
        ));
        return 2;
    }
    apply_options(&mut shell, &request.options);
    shell.state.options.stdin_commands = matches!(request.source, Source::Stdin);
    if let Some(minus) = request.options.list_options {
        // The list comes while the options are read, before bash turns the line
        // editor off for a shell that has no terminal.
        let editing = shell.state.options.shopt("set:emacs");
        shell.state.options.set_shopt("set:emacs", true);
        shell
            .run_script_text(if minus { "set -o\n" } else { "set +o\n" }, false)
            .ok();
        shell.state.options.set_shopt("set:emacs", editing);
    }
    let interactive = is_interactive(request);
    shell.state.options.interactive = interactive;
    if interactive {
        // Only an interactive shell has a prompt.
        let bash = request.dialect == Dialect::Bash;
        if !shell.state.vars.is_set("PS2") {
            shell.state.vars.set_scalar("PS2", "> ".to_owned()).ok();
        }
        if !shell.state.vars.is_set("PS1") {
            let default = if bash { "\\s-\\v\\$ " } else { "$ " };
            shell.state.vars.set_scalar("PS1", default.to_owned()).ok();
        }
        if bash {
            // An interactive bash keeps a history: the file, its size and the size
            // of the list have defaults.
            if !shell.state.vars.is_set("HISTFILE")
                && let Some(home) = shell.state.vars.get_scalar("HOME")
            {
                shell
                    .state
                    .vars
                    .set_scalar("HISTFILE", format!("{home}/.bash_history"))
                    .ok();
            }
            for name in ["HISTSIZE", "HISTFILESIZE"] {
                if !shell.state.vars.is_set(name) {
                    shell.state.vars.set_scalar(name, "500".to_owned()).ok();
                }
            }
            shell.state.options.set_shopt("set:history", true);
            shell.state.options.set_shopt("set:histexpand", true);
        }
    }
    if interactive && request.dialect == Dialect::Bash {
        shell.state.options.set_shopt("expand_aliases", true);
    }
    shell.state.positional = request.args.clone();
    if request.dialect == Dialect::Bash {
        // Without `extdebug` bash keeps the arguments of the program only: their
        // number and the list with the last one first.
        let count = BTreeMap::from([(0, request.args.len().to_string())]);
        let values: BTreeMap<i64, String> = (0..).zip(request.args.iter().rev().cloned()).collect();
        shell
            .state
            .vars
            .set_value("BASH_ARGC", Value::Indexed(count))
            .ok();
        shell
            .state
            .vars
            .set_value("BASH_ARGV", Value::Indexed(values))
            .ok();
    }
    if !request.options.restricted {
        import_functions(&mut shell);
    }
    if let Some(code) = run_startup_files(&mut shell, &request.options, interactive) {
        return code & 0xff;
    }
    if request.options.restricted {
        restrict(&mut shell);
    }
    match &request.source {
        Source::Command(text) => {
            shell.state.syntax_label = "-c".to_owned();
            if request.dialect == Dialect::Bash {
                shell
                    .state
                    .vars
                    .set_scalar("BASH_EXECUTION_STRING", text.clone())
                    .ok();
            }
            run_top(&mut shell, text)
        }
        Source::Script(path) => {
            let bytes = match std::fs::read(path) {
                Ok(bytes) => bytes,
                Err(error) => {
                    // A directory opens, and the failure comes when the shell reads
                    // it, so the message already carries the script as the shell name.
                    let prefix = if error.raw_os_error() == Some(libc::EISDIR) {
                        path.display().to_string()
                    } else {
                        shell_name.to_owned()
                    };
                    write_stderr(&format!(
                        "{prefix}: {}: {}\n",
                        path.display(),
                        os_message(&error)
                    ));
                    return if error.kind() == std::io::ErrorKind::NotFound {
                        127
                    } else {
                        126
                    };
                }
            };
            if let Err(status) = check_script(shell_name, &path.display().to_string(), &bytes) {
                return status;
            }
            shell.source_names = vec![arg0];
            // `BASH_SOURCE[0]` names the script from its first line, not only after
            // the first function call or `source`.
            shell.update_call_arrays();
            run_top(&mut shell, &String::from_utf8_lossy(&bytes))
        }
        Source::Stdin if interactive => interactive::run(&mut shell) & 0xff,
        Source::Stdin => {
            let result = shell.run_standard_input();
            finish_top(&mut shell, result)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::check_script;

    /// Covers the case: refuses binary files.
    #[test]
    fn refuses_binary_files() {
        assert!(check_script("bash", "x", b"#!/bin/sh\necho hi\n").is_ok());
        assert_eq!(check_script("bash", "x", b"\x7fELF\0\0"), Err(126));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
