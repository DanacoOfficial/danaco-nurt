// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cmd::launch::start
// Responsibility:   The start command: programs, batch files, documents and addresses in a window of their own or in the background.
// Dependencies:     interp, os, launch::process, launch::resolve
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The internal command `start`.
//!
//! ```text
//! start ["title"] [/D directory] [/I] [/MIN | /MAX] [/WAIT] [/B]
//!       [/LOW | /NORMAL | /HIGH | /REALTIME | /ABOVENORMAL | /BELOWNORMAL]
//!       [/AFFINITY mask] [/NODE n] [/SEPARATE | /SHARED] [command [parameters]]
//! ```
//!
//! As in `cmd.exe`, a first word in double quotes is the title, even when it
//! is the only word. What `command` names decides what starts:
//!
//! | `command` | What starts |
//! |---|---|
//! | a program | a process, in a new console window on Windows (`CREATE_NEW_CONSOLE`; not for a GUI program), with the title, the `/MIN` or `/MAX` state and the priority class; with `/B` it shares the console and ignores Ctrl+C |
//! | a `.bat` or `.cmd` file | a process of the interpreter itself, `cmd /c "file" parameters`, which needs the running executable to accept the `cmd` personality |
//! | a document, a directory, an address (`https://...`) | the program that the system associates with it |
//! | nothing | a new interpreter, `cmd` |
//!
//! The ERRORLEVEL is 0 after a start without `/WAIT` and the exit code of the
//! program with `/WAIT`. A program without `/B` and without `/WAIT` that the
//! interpreter reaches through a handle that is not the console gets the null
//! device for that handle.
//!
//! Systems other than Windows have no console windows: the title, `/MIN`,
//! `/MAX` and the priority classes are accepted and have no effect, and a
//! program without `/B` runs in a process group of its own. `/I`, `/AFFINITY`,
//! `/NODE`, `/SEPARATE` and `/SHARED` are accepted and have no effect on any
//! system.

use std::path::{Path, PathBuf};

use crate::builtins::core::native_path;
use crate::interp::{Flow, Interpreter, Io, LEVEL_FAILURE, LaunchOutcome};
use crate::launch::process::{self, Arguments, ProgramSpec};
use crate::launch::resolve::{self, Resolved, SearchContext};
use crate::launch::words;
use crate::os::{self, ChildKind};

/// The message for a directory that does not exist.
const PATH_NOT_FOUND: &str = "The system cannot find the path specified.";

/// The state of the window of the new program.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Show {
    /// The default state.
    Normal,
    /// `/MIN`.
    Minimized,
    /// `/MAX`.
    Maximized,
}

/// The priority class of the new program.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Priority {
    /// No switch: the class of the interpreter.
    Inherit,
    /// `/LOW`.
    Low,
    /// `/NORMAL`.
    Normal,
    /// `/HIGH`.
    High,
    /// `/REALTIME`.
    Realtime,
    /// `/ABOVENORMAL`.
    AboveNormal,
    /// `/BELOWNORMAL`.
    BelowNormal,
}

impl Priority {
    /// The process creation flag of the class: 0 for none.
    fn creation_flag(self) -> u32 {
        match self {
            Self::Inherit => 0,
            Self::Low => 0x0000_0040,
            Self::Normal => 0x0000_0020,
            Self::High => 0x0000_0080,
            Self::Realtime => 0x0000_0100,
            Self::AboveNormal => 0x0000_8000,
            Self::BelowNormal => 0x0000_4000,
        }
    }
}

/// What the text after `start` asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(
    not(windows),
    allow(dead_code, reason = "only Windows opens a console window with a title")
)]
pub(crate) struct StartOptions {
    /// The title, without its quotes.
    pub(crate) title: Option<String>,
    /// `/D`: the directory of the new program, as written.
    pub(crate) directory: Option<String>,
    /// `/B`: no new window.
    pub(crate) background: bool,
    /// `/WAIT`: wait for the program and take its exit code.
    pub(crate) wait: bool,
    /// `/MIN` or `/MAX`.
    pub(crate) show: Show,
    /// The priority class.
    pub(crate) priority: Priority,
    /// The command as written, with its quotes.
    pub(crate) command: Option<String>,
    /// The text after the command, as written.
    pub(crate) parameters: String,
}

/// Whether `token` is a switch of `start`: `/` and letters.
fn is_switch(token: &str) -> bool {
    token.len() > 1 && token.starts_with('/') && token[1..].chars().all(|c| c.is_ascii_alphabetic())
}

/// Parses the text after `start`. Returns `None` for a switch that `start`
/// does not know or a switch that lacks its value.
pub(crate) fn parse_options(text: &str) -> Option<StartOptions> {
    let mut options = StartOptions {
        title: None,
        directory: None,
        background: false,
        wait: false,
        show: Show::Normal,
        priority: Priority::Inherit,
        command: None,
        parameters: String::new(),
    };
    let mut rest = text;
    let (first, after_first) = words::first_word(rest);
    if first.starts_with('"') {
        options.title = Some(words::program_name(first));
        rest = after_first;
    }
    loop {
        let (token, after) = words::first_word(rest);
        if token.is_empty() {
            return Some(options);
        }
        if !is_switch(token) {
            options.command = Some(token.to_owned());
            options.parameters = words::trim_arguments(after).to_owned();
            return Some(options);
        }
        rest = after;
        match token[1..].to_ascii_lowercase().as_str() {
            "d" => {
                let (value, after_value) = words::first_word(rest);
                if value.is_empty() {
                    return None;
                }
                options.directory = Some(words::program_name(value));
                rest = after_value;
            }
            "affinity" | "node" => {
                let (value, after_value) = words::first_word(rest);
                if value.is_empty() {
                    return None;
                }
                rest = after_value;
            }
            "i" | "separate" | "shared" => {}
            "min" => options.show = Show::Minimized,
            "max" => options.show = Show::Maximized,
            "wait" => options.wait = true,
            "b" => options.background = true,
            "low" => options.priority = Priority::Low,
            "normal" => options.priority = Priority::Normal,
            "high" => options.priority = Priority::High,
            "realtime" => options.priority = Priority::Realtime,
            "abovenormal" => options.priority = Priority::AboveNormal,
            "belownormal" => options.priority = Priority::BelowNormal,
            _ => return None,
        }
    }
}

/// Whether `name` is an address that the system opens in a program of its
/// own: it has a scheme followed by `://`, or is a `mailto:` address.
fn is_address(name: &str) -> bool {
    name.contains("://") || name.to_ascii_lowercase().starts_with("mailto:")
}

/// The arguments of the interpreter that runs the batch file `file` with
/// `parameters` as `cmd /c`.
fn interpreter_arguments(file: Option<&Path>, parameters: &str) -> Arguments {
    let payload = file.map(|path| format!("\"{}\" {}", path.display(), parameters));
    match payload {
        None => {
            if cfg!(windows) {
                Arguments::Raw(String::from("cmd"))
            } else {
                Arguments::List(vec![String::from("cmd")])
            }
        }
        Some(payload) if cfg!(windows) => Arguments::Raw(format!("cmd /c \"{payload}\"")),
        Some(payload) => Arguments::List(vec![String::from("cmd"), String::from("/c"), payload]),
    }
}

/// The text of `arguments` for a command line.
#[cfg(windows)]
fn command_line_text(arguments: &Arguments) -> String {
    match arguments {
        Arguments::Raw(text) => text.clone(),
        Arguments::List(list) => list
            .iter()
            .map(|argument| {
                if argument.contains([' ', '\t']) {
                    format!("\"{argument}\"")
                } else {
                    argument.clone()
                }
            })
            .collect::<Vec<_>>()
            .join(" "),
    }
}

/// Starts the program `path` in a console window of its own and returns its
/// exit code when `wait` is set.
#[cfg(windows)]
fn launch_in_console(
    interpreter: &Interpreter,
    options: &StartOptions,
    path: &Path,
    arguments: &Arguments,
    directory: Option<&Path>,
) -> std::io::Result<Option<i32>> {
    const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;
    const SW_SHOWMAXIMIZED: u16 = 3;
    const SW_SHOWMINNOACTIVE: u16 = 7;
    let environment: Vec<(String, String)> = interpreter
        .environment()
        .visible()
        .map(|(name, value)| (name.to_owned(), value.to_owned()))
        .collect();
    let program = path.to_string_lossy().into_owned();
    let command_line = format!("\"{program}\" {}", command_line_text(arguments));
    let directory_text = directory.map(|dir| dir.to_string_lossy().into_owned());
    let console_flag = if resolve::is_gui_program(path) {
        0
    } else {
        CREATE_NEW_CONSOLE
    };
    let show = match options.show {
        Show::Normal => None,
        Show::Minimized => Some(SW_SHOWMINNOACTIVE),
        Show::Maximized => Some(SW_SHOWMAXIMIZED),
    };
    let process = os::start_in_console(&os::StartRequest {
        program: &program,
        command_line: &command_line,
        directory: directory_text.as_deref(),
        environment: &environment,
        title: options.title.as_deref(),
        show,
        flags: options.priority.creation_flag() | console_flag,
    })?;
    if options.wait {
        Ok(Some(process.wait()))
    } else {
        Ok(None)
    }
}

/// Starts the program `path` beside the interpreter: through the handles of
/// the interpreter with `/B` or `/WAIT`, otherwise with a handle that is
/// inherited or null. Returns its exit code when `wait` is set.
fn launch_beside(
    interpreter: &Interpreter,
    io: &Io,
    options: &StartOptions,
    path: &Path,
    arguments: &Arguments,
    directory: Option<&Path>,
) -> std::io::Result<Option<i32>> {
    let spec = ProgramSpec {
        path,
        arguments,
        kind: if options.background {
            ChildKind::Background
        } else {
            ChildKind::Detached
        },
        directory,
        connect: options.background || options.wait,
        flags: options.priority.creation_flag(),
    };
    let running = process::spawn(interpreter, &spec, io)?;
    if options.wait {
        Ok(Some(running.wait()))
    } else {
        running.detach();
        Ok(None)
    }
}

/// Starts a program, with the window of the platform.
fn launch_program(
    interpreter: &Interpreter,
    io: &Io,
    options: &StartOptions,
    path: &Path,
    arguments: &Arguments,
    directory: Option<&Path>,
) -> std::io::Result<Option<i32>> {
    #[cfg(windows)]
    {
        if !options.background {
            return launch_in_console(interpreter, options, path, arguments, directory);
        }
    }
    launch_beside(interpreter, io, options, path, arguments, directory)
}

/// Runs `start` with the text `arguments` that follows the name.
pub(crate) fn run(interpreter: &mut Interpreter, arguments: &str, io: &Io) -> Flow {
    let Some(options) = parse_options(arguments) else {
        return interpreter.syntax_error();
    };
    let current = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let directory: Option<PathBuf> = options
        .directory
        .as_deref()
        .map(|text| current.join(native_path(text)));
    if directory.as_ref().is_some_and(|dir| !dir.is_dir()) {
        interpreter.write_error(PATH_NOT_FOUND);
        return interpreter.finish(LEVEL_FAILURE);
    }
    let base = directory.clone().unwrap_or(current);
    let path_value = interpreter.environment().get("PATH").map(str::to_owned);
    let pathext_value = interpreter.environment().get("PATHEXT").map(str::to_owned);
    let name = options.command.as_deref().map(words::program_name);
    let resolved = match name.as_deref() {
        None => None,
        Some(text) if is_address(text) => Some(Resolved::Document(PathBuf::from(text))),
        Some(text) => Some(resolve::resolve(
            text,
            &SearchContext {
                directory: &base,
                path: path_value.as_deref(),
                pathext: pathext_value.as_deref(),
            },
        )),
    };
    let started = match resolved {
        None => interpreter_program().map(|program| {
            launch_program(
                interpreter,
                io,
                &options,
                &program,
                &interpreter_arguments(None, ""),
                directory.as_deref(),
            )
        }),
        Some(Resolved::Program(path)) => Some(launch_program(
            interpreter,
            io,
            &options,
            &path,
            &Arguments::Raw(options.parameters.clone()),
            directory.as_deref(),
        )),
        Some(Resolved::Batch(path)) => interpreter_program().map(|program| {
            launch_program(
                interpreter,
                io,
                &options,
                &program,
                &interpreter_arguments(Some(path.as_path()), &options.parameters),
                directory.as_deref(),
            )
        }),
        Some(Resolved::Document(path)) => {
            return open_target(interpreter, &path.to_string_lossy(), directory.as_deref());
        }
        Some(Resolved::NotFound) => {
            let text = name.unwrap_or_default();
            return open_target(interpreter, &text, directory.as_deref());
        }
    };
    match started {
        Some(Ok(Some(code))) => interpreter.finish(code),
        Some(Ok(None)) => interpreter.finish(0),
        Some(Err(error)) => match process::report_failure(interpreter, &error) {
            LaunchOutcome::Finished(code) => interpreter.finish(code),
            _ => {
                interpreter.write_error(&not_found_message(name.as_deref()));
                interpreter.finish(LEVEL_FAILURE)
            }
        },
        None => {
            interpreter.write_error("The system cannot find the file specified.");
            interpreter.finish(LEVEL_FAILURE)
        }
    }
}

/// The path of the executable that runs the interpreter, or `None`.
fn interpreter_program() -> Option<PathBuf> {
    std::env::current_exe().ok()
}

/// The message for a name that no program, document or address matches.
fn not_found_message(name: Option<&str>) -> String {
    format!(
        "The system cannot find the file {}.",
        name.unwrap_or_default()
    )
}

/// Opens `target` with the program that the system associates with it.
fn open_target(interpreter: &mut Interpreter, target: &str, directory: Option<&Path>) -> Flow {
    let directory_text = directory.map(|dir| dir.to_string_lossy().into_owned());
    if os::shell_open(target, directory_text.as_deref()) {
        interpreter.finish(0)
    } else {
        interpreter.write_error(&not_found_message(Some(target)));
        interpreter.finish(LEVEL_FAILURE)
    }
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::expect_used,
        reason = "tests report a failure by unwrapping"
    )]

    use super::*;

    /// Parses the options of the start command for the tests.
    fn parse(text: &str) -> StartOptions {
        parse_options(text).expect("the text parses")
    }

    /// Covers the case: a quoted first word is the title.
    #[test]
    fn a_quoted_first_word_is_the_title() {
        let options = parse(" \"My window\" prog.exe a b");
        assert_eq!(options.title.as_deref(), Some("My window"));
        assert_eq!(options.command.as_deref(), Some("prog.exe"));
        assert_eq!(options.parameters, "a b");
    }

    /// Covers the case: a lone quoted word is a title without a command.
    #[test]
    fn a_lone_quoted_word_is_a_title_without_a_command() {
        let options = parse(" \"C:\\Program Files\\x.exe\"");
        assert_eq!(options.title.as_deref(), Some("C:\\Program Files\\x.exe"));
        assert_eq!(options.command, None);
    }

    /// Covers the case: switches are read in any case and stop at the command.
    #[test]
    fn switches_are_read_in_any_case_and_stop_at_the_command() {
        let options = parse(" /B /WaIt /MIN /high prog /wait /b");
        assert!(options.background);
        assert!(options.wait);
        assert_eq!(options.show, Show::Minimized);
        assert_eq!(options.priority, Priority::High);
        assert_eq!(options.command.as_deref(), Some("prog"));
        assert_eq!(options.parameters, "/wait /b");
    }

    /// Covers the case: the directory switch takes the next word.
    #[test]
    fn the_directory_switch_takes_the_next_word() {
        let options = parse(" /D \"C:\\work dir\" prog");
        assert_eq!(options.directory.as_deref(), Some("C:\\work dir"));
        assert_eq!(options.command.as_deref(), Some("prog"));
    }

    /// Covers the case: affinity and node take a value and have no effect.
    #[test]
    fn affinity_and_node_take_a_value_and_have_no_effect() {
        let options = parse(" /AFFINITY 0x3 /NODE 1 /I /SEPARATE prog");
        assert_eq!(options.command.as_deref(), Some("prog"));
        assert_eq!(options.priority, Priority::Inherit);
    }

    /// Covers the case: an unknown switch or a missing value is a syntax error.
    #[test]
    fn an_unknown_switch_or_a_missing_value_is_a_syntax_error() {
        assert_eq!(parse_options(" /zzz prog"), None);
        assert_eq!(parse_options(" /D"), None);
        assert_eq!(parse_options(" /NODE"), None);
    }

    /// Covers the case: a path that begins with a slash is not a switch.
    #[test]
    fn a_path_that_begins_with_a_slash_is_not_a_switch() {
        let options = parse(" /usr/bin/tool x");
        assert_eq!(options.command.as_deref(), Some("/usr/bin/tool"));
        assert_eq!(options.parameters, "x");
    }

    /// Covers the case: the priority classes have the flags of windows.
    #[test]
    fn the_priority_classes_have_the_flags_of_windows() {
        assert_eq!(Priority::Inherit.creation_flag(), 0);
        assert_eq!(Priority::Low.creation_flag(), 0x40);
        assert_eq!(Priority::BelowNormal.creation_flag(), 0x4000);
        assert_eq!(Priority::Realtime.creation_flag(), 0x100);
    }

    /// Covers the case: addresses are recognised.
    #[test]
    fn addresses_are_recognised() {
        assert!(is_address("https://example.com/a"));
        assert!(is_address("MAILTO:a@b.c"));
        assert!(!is_address("C:\\dir\\file.txt"));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
