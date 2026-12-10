// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cmd::front
// Responsibility:   Command line of the cmd interpreter: switches, /C, /K and the interactive session.
// Dependencies:     nurt-interp-host
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The command line of the `cmd` interpreter.
//!
//! The switches stand before the command and are read up to `/C` or `/K`:
//!
//! | Switch | Effect |
//! |---|---|
//! | `/C command` | runs the command and ends with its exit code |
//! | `/K command` | runs the command and stays in the interactive session |
//! | `/S` | the quotes of the command are removed by rule 2 (see below) |
//! | `/Q` | echo off |
//! | `/D` | no AutoRun commands (the interpreter runs none in any case) |
//! | `/A`, `/U` | ANSI or Unicode output of the internal commands; accepted, the output stays in the code page of the console |
//! | `/E:ON`, `/E:OFF`, `/X`, `/Y` | command extensions on or off |
//! | `/V:ON`, `/V:OFF` | delayed expansion on or off |
//! | `/F:ON`, `/F:OFF`, `/T:fg` | accepted and ignored |
//! | `/?` | prints the usage |
//!
//! The text after `/C` or `/K` goes through the quote rule of `cmd.exe`
//! ([`crate::strip_quotes`]): the quotes are kept when the text starts with a
//! quote, holds exactly two, nothing special between them, a blank between
//! them, and the quoted text names an executable file; otherwise the first and
//! the last quote are removed.
//!
//! Without `/C` and `/K` the interpreter prints the version banner and reads
//! lines from standard input until its end or `exit`. The prompt is shown
//! while echo is on.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use nurt_interp_host::Invocation;

use crate::changes::FileChanges;
use crate::env::Environment;
use crate::interp::{Interpreter, Io};
use crate::launch::ProcessLauncher;
use crate::strip_quotes::strip_quotes;

/// The usage text of `/?`.
const USAGE: &str = "Starts a new instance of the Nurt command interpreter (cmd).\r\n\r\n\
CMD [/A | /U] [/Q] [/D] [/E:ON | /E:OFF] [/F:ON | /F:OFF] [/V:ON | /V:OFF]\r\n    [[/S] [/C | /K] string]\r\n\r\n\
/C      Carries out the command specified by string and then terminates\r\n\
/K      Carries out the command specified by string but remains\r\n\
/S      Modifies the treatment of string after /C or /K\r\n\
/Q      Turns echo off\r\n\
/D      Disable execution of AutoRun commands\r\n\
/A      Causes the output of internal commands to be ANSI\r\n\
/U      Causes the output of internal commands to be Unicode\r\n\
/E:ON   Enable command extensions\r\n\
/E:OFF  Disable command extensions\r\n\
/V:ON   Enable delayed environment variable expansion using ! as the delimiter\r\n\
/V:OFF  Disable delayed environment expansion.\r\n";

/// What the command line asks for.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Options {
    /// The text after `/C`, when given.
    pub(crate) run: Option<String>,
    /// Whether the session stays after the command (`/K`).
    pub(crate) keep: bool,
    /// `/S`.
    pub(crate) strip: bool,
    /// `/Q`.
    pub(crate) quiet: bool,
    /// `/E:OFF` or `/Y`.
    pub(crate) no_extensions: bool,
    /// `/V:ON`.
    pub(crate) delayed: bool,
    /// `/?`.
    pub(crate) help: bool,
}

/// Reads the switches of a command line (the text after the program name).
pub(crate) fn parse_options(line: &str) -> Options {
    let mut options = Options::default();
    let mut rest = line;
    loop {
        rest = rest.trim_start_matches([' ', '\t']);
        let Some(after) = rest.strip_prefix('/') else {
            break;
        };
        let letter = after.chars().next().map(|c| c.to_ascii_lowercase());
        let value_end = after.find([' ', '\t', '/']).unwrap_or(after.len());
        let switch = after[..value_end].to_ascii_lowercase();
        match letter {
            Some('c' | 'k') => {
                options.keep = letter == Some('k');
                options.run = Some(after[1..].to_owned());
                return options;
            }
            Some('?') => options.help = true,
            Some('s') => options.strip = true,
            Some('q') => options.quiet = true,
            Some('y') => options.no_extensions = true,
            Some('x') => options.no_extensions = false,
            Some('e') => options.no_extensions = switch.ends_with("off"),
            Some('v') => options.delayed = switch.ends_with("on"),
            _ => {}
        }
        rest = &after[value_end..];
    }
    options
}

/// The command line after the program name: the raw line of Windows, or
/// the arguments joined with quotes where they hold blanks.
fn command_line_of(invocation: &Invocation) -> String {
    if let Some(raw) = &invocation.raw_command_line {
        return raw.to_string_lossy().into_owned();
    }
    invocation
        .args
        .iter()
        .map(|argument| {
            let text = argument.to_string_lossy();
            if text.is_empty() || text.contains([' ', '\t']) {
                format!("\"{text}\"")
            } else {
                text.into_owned()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Whether `name` names an executable file: as given, or with an extension
/// of `PATHEXT`, in the current directory or in a directory of `PATH` when it
/// has no directory part.
fn is_executable(name: &str, environment: &Environment) -> bool {
    let extensions: Vec<String> = environment
        .get("PATHEXT")
        .unwrap_or(".COM;.EXE;.BAT;.CMD")
        .split(';')
        .filter(|extension| !extension.is_empty())
        .map(str::to_owned)
        .collect();
    let exists = |base: &Path| {
        base.is_file()
            || extensions.iter().any(|extension| {
                let mut with = base.as_os_str().to_owned();
                with.push(extension);
                PathBuf::from(with).is_file()
            })
    };
    let path = crate::builtins::core::native_path(name);
    if name.contains(['\\', '/', ':']) {
        return exists(&path);
    }
    if exists(&path) {
        return true;
    }
    environment.get("PATH").is_some_and(|value| {
        std::env::split_paths(value).any(|directory| exists(&directory.join(&path)))
    })
}

/// Runs the interpreter for one start of the program.
pub(crate) fn run(invocation: &Invocation, changes: Option<Arc<dyn FileChanges>>) -> i32 {
    let line = command_line_of(invocation);
    let program = invocation.program.to_string_lossy().into_owned();
    run_line(
        &line,
        &program,
        Environment::from_process(),
        Io::standard(),
        changes,
    )
}

/// Runs the interpreter for the command line `line` (the text after the
/// program name) with the given environment and handles; `program` is the
/// name that `%CMDCMDLINE%` begins with. Returns the exit code.
pub(crate) fn run_line(
    line: &str,
    program: &str,
    environment: Environment,
    io: Io,
    changes: Option<Arc<dyn FileChanges>>,
) -> i32 {
    let options = parse_options(line);
    if options.help {
        io.write_text(1, USAGE).ok();
        return 0;
    }
    let mut interpreter = Interpreter::new(environment, io);
    interpreter.set_launcher(Arc::new(ProcessLauncher::new()));
    if let Some(changes) = changes {
        interpreter.set_file_changes(changes);
    }
    interpreter.set_command_line(format!("{program} {line}").trim_end());
    interpreter.set_echo(!options.quiet);
    interpreter.set_extensions(!options.no_extensions);
    interpreter.set_delayed_expansion(options.delayed);
    if let Some(text) = &options.run {
        let command = {
            let environment = interpreter.environment().clone();
            strip_quotes(text, options.strip, &|name| {
                is_executable(name, &environment)
            })
            .into_owned()
        };
        let result = interpreter.run_command_line(&command);
        if !options.keep || result.exited {
            return result.exit_code;
        }
    } else {
        let banner = crate::builtins::version_banner();
        interpreter.io().write_line(1, &banner).ok();
        interpreter
            .io()
            .write_line(1, "(c) Danaco Holding Group Sp. z o.o. Danaco Nurt.")
            .ok();
        interpreter.io().write_line(1, "").ok();
    }
    interactive(&mut interpreter)
}

/// The interactive session: the prompt, a line, its execution, until the end
/// of the input or `exit`.
fn interactive(interpreter: &mut Interpreter) -> i32 {
    loop {
        if interpreter.echo() {
            let prompt = interpreter.prompt_text();
            interpreter.io().write_text(1, &prompt).ok();
        }
        let line = match interpreter.io().read_line(0) {
            Ok(Some(line)) => line,
            Ok(None) | Err(_) => return interpreter.error_level(),
        };
        let line = line.trim_end_matches(['\r', '\n']);
        let result = interpreter.run_interactive_line(line);
        if result.exited {
            return result.exit_code;
        }
        if interpreter.echo() {
            interpreter.io().write_line(1, "").ok();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Covers the case: switches are read up to c.
    #[test]
    fn switches_are_read_up_to_c() {
        let options = parse_options("/Q /V:ON /c echo hi /x");
        assert!(options.quiet && options.delayed);
        assert_eq!(options.run.as_deref(), Some(" echo hi /x"));
        assert!(!options.keep);
    }

    /// Covers the case: k keeps the session and glued switches are read.
    #[test]
    fn k_keeps_the_session_and_glued_switches_are_read() {
        let options = parse_options("/E:OFF/K\"dir\"");
        assert!(options.no_extensions && options.keep);
        assert_eq!(options.run.as_deref(), Some("\"dir\""));
    }

    /// Covers the case: no switch means an interactive session.
    #[test]
    fn no_switch_means_an_interactive_session() {
        assert_eq!(parse_options("   "), Options::default());
        assert!(parse_options("/?").help);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
