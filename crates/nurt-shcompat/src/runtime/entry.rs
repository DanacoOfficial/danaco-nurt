// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-shcompat::runtime::entry
// Responsibility:   Running a request in the current process: startup, the source of the text and the exit.
// Dependencies:     exec, shell, sys
// Author:           Danaco Official
// Version:          0.1.7, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Running a request in the current process: startup, the source of the text
//! and the exit.

use std::io::Write;
use std::path::{Path, PathBuf};

use super::exec::os_message;
use super::interactive;
use super::shell::Shell;
use super::sys::{self, Disposition};
use crate::ast::Command;
use crate::dialect::Dialect;
use crate::expand::expand_word;
use crate::flow::Interrupt;
use crate::request::{Request, ShellOptions, Source};

/// The stack size that deep recursion of functions may use.
const STACK_BYTES: u64 = 256 * 1024 * 1024;

/// The prefix and the suffix of the variable that carries an exported function.
const FUNCTION_PREFIX: &str = "BASH_FUNC_";
const FUNCTION_SUFFIX: &str = "%%";

fn write_stderr(text: &str) {
    let _ = std::io::stderr().write_all(text.as_bytes());
}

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
    for (name, on) in &options.shopt {
        target.set_shopt(name, *on);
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
        let _ = shell.state.vars.unset(&variable);
        if name.is_empty() || !value.starts_with("()") {
            continue;
        }
        let text = format!("{name} {value}");
        let defines_only_a_function =
            crate::parser::parse(&text, Dialect::Bash).is_ok_and(|program| {
                program.items.len() == 1
                    && matches!(
                        program.items[0].and_or.first.commands.first(),
                        Some(Command::Function(_))
                    )
                    && program.items[0].and_or.rest.is_empty()
                    && program.items[0].and_or.first.commands.len() == 1
            });
        if defines_only_a_function {
            let _ = shell.run_script_text(&text, false);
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
    } else if bash && !interactive {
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
    let mut status = match result {
        Ok(status)
        | Err(Interrupt::Exit(status) | Interrupt::Discard(status) | Interrupt::Return(status)) => {
            status
        }
        Err(Interrupt::Break(_) | Interrupt::Continue(_)) => shell.state.status,
    };
    if let Some(code) = shell.run_exit_trap() {
        status = code;
    }
    status & 0xff
}

fn check_script(shell_name: &str, path: &str, bytes: &[u8]) -> Result<(), i32> {
    if bytes.iter().take(80).any(|b| *b == 0) {
        write_stderr(&format!(
            "{shell_name}: {path}: cannot execute binary file\n"
        ));
        return Err(126);
    }
    Ok(())
}

fn feed_standard_input(bytes: &[u8]) {
    match super::exec::temporary_file(bytes) {
        Ok(fd) => {
            let _ = sys::dup2(fd, 0);
            if fd != 0 {
                sys::close(fd);
            }
        }
        Err(error) => write_stderr(&format!("stdin: {}\n", os_message(&error))),
    }
}

/// Runs a request in the current process and returns the exit status.
pub(crate) fn run_request(request: &Request) -> i32 {
    sys::raise_stack_limit(STACK_BYTES);
    let _ = sys::set_signal(libc::SIGPIPE, Disposition::Default);
    let shell_name = request.dialect.as_str();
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
    apply_options(&mut shell, &request.options);
    let interactive = is_interactive(request);
    shell.state.options.interactive = interactive;
    if interactive && request.dialect == Dialect::Bash {
        shell.state.options.set_shopt("expand_aliases", true);
    }
    shell.state.positional = request.args.clone();
    import_functions(&mut shell);
    if let Some(code) = run_startup_files(&mut shell, &request.options, interactive) {
        return code & 0xff;
    }
    match &request.source {
        Source::Command(text) => run_top(&mut shell, text),
        Source::Script(path) => {
            let bytes = match std::fs::read(path) {
                Ok(bytes) => bytes,
                Err(error) => {
                    write_stderr(&format!(
                        "{shell_name}: {}: {}\n",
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
        Source::Stdin => match sys::read_all(0) {
            Ok(bytes) => run_top(&mut shell, &String::from_utf8_lossy(&bytes)),
            Err(error) => {
                write_stderr(&format!("{shell_name}: stdin: {}\n", os_message(&error)));
                1
            }
        },
    }
}

#[cfg(test)]
mod tests {
    use super::check_script;

    #[test]
    fn refuses_binary_files() {
        assert!(check_script("bash", "x", b"#!/bin/sh\necho hi\n").is_ok());
        assert_eq!(check_script("bash", "x", b"\x7fELF\0\0"), Err(126));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
