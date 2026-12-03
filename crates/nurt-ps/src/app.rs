// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps::app
// Responsibility:   One start of pwsh: the options, the profile, the script, the loop and the exit code.
// Dependencies:     nurt_ps_runtime, nurt_ps_syntax
// Author:           Danaco Official
// Version:          0.1.6, 2026-12-03
// License:          see the LICENSE file or https://www.danaco-group.pl

//! One start of the `pwsh` personality.
//!
//! The steps: options with the immediate answers (`-Help`, `-Version`), the
//! working directory, the host and the session, the warnings, the standard
//! input as `$input` when `-InputFormat` was given, the profile of an
//! interactive session, the script, and the interactive loop when there is no
//! script or `-NoExit` was given on a terminal.
//!
//! Exit codes: 0 success; 1 terminating error, or a failed last statement of
//! a command; N for `exit N`; 64 an error of the command line.

use std::io::{IsTerminal, Read};
use std::path::Path;

use nurt_ps_runtime::{HostStream, Session, Value};
use nurt_ps_syntax::ParsedScript;

use crate::assembly;
use crate::clixml;
use crate::command;
use crate::help;
use crate::host::{ConsoleHost, write_stderr, write_stdout};
use crate::options::{Format, Options, Source};
use crate::repl;
use crate::version;

/// Exit code of an error in the command line.
pub(crate) const EXIT_USAGE: i32 = 64;

/// Exit code of a terminating error.
const EXIT_ERROR: i32 = 1;

/// The script to run and what decides its exit code.
struct Script {
    /// The text to parse and run.
    text: String,
    /// Whether a failed last statement makes the exit code 1 (`-Command`);
    /// a script file is judged by `exit` and terminating errors only.
    judged_by_last_statement: bool,
}

/// Reads the whole standard input.
fn read_stdin() -> String {
    let mut bytes = Vec::new();
    let _ = std::io::stdin().lock().read_to_end(&mut bytes);
    String::from_utf8_lossy(&bytes).into_owned()
}

/// The script of a source; `None` when there is nothing to run.
///
/// # Errors
///
/// The message for the standard error; the exit code is [`EXIT_USAGE`].
fn script_of(
    source: &Source,
    stdin_used: &mut bool,
    wants_loop: bool,
) -> Result<Option<Script>, String> {
    match source {
        Source::Command(text) => Ok(Some(Script {
            text: text.clone(),
            judged_by_last_statement: true,
        })),
        Source::CommandFromStdin => {
            *stdin_used = true;
            Ok(Some(Script {
                text: read_stdin(),
                judged_by_last_statement: true,
            }))
        }
        Source::Encoded(encoded) => Ok(Some(Script {
            text: command::decode_encoded(encoded)?,
            judged_by_last_statement: true,
        })),
        Source::File { path, args } => {
            let absolute = command::script_path(path)?;
            Ok(Some(Script {
                text: command::file_command(&absolute, args),
                judged_by_last_statement: false,
            }))
        }
        Source::Interactive => {
            if wants_loop {
                Ok(None)
            } else if std::io::stdin().is_terminal() {
                Ok(None)
            } else {
                *stdin_used = true;
                Ok(Some(Script {
                    text: read_stdin(),
                    judged_by_last_statement: true,
                }))
            }
        }
    }
}

/// The exit code of a native command that failed last, when there is one.
fn native_exit_code(session: &Session) -> Option<i32> {
    match session.variable("LASTEXITCODE")? {
        Value::Int32(code) if code != 0 => Some(code),
        Value::Int64(code) if code != 0 => i32::try_from(code).ok(),
        _ => None,
    }
}

/// The exit code of a finished script.
fn exit_code(session: &Session, judged_by_last_statement: bool) -> i32 {
    let code = session.exit_code();
    if code != 0 || session.exit_requested() || !judged_by_last_statement {
        return code;
    }
    if session.last_succeeded() {
        0
    } else {
        native_exit_code(session).unwrap_or(EXIT_ERROR)
    }
}

/// Runs a script with the output as text.
fn run_text(session: &mut Session, parsed: &ParsedScript, judged: bool) -> i32 {
    let code = session.execute(parsed, Vec::new());
    if code != 0 {
        return code;
    }
    exit_code(session, judged)
}

/// Runs a script and writes its output as CLIXML.
fn run_xml(session: &mut Session, parsed: &ParsedScript, judged: bool) -> i32 {
    if !parsed.is_valid() {
        for error in &parsed.errors {
            write_stderr(&clixml::error_document(&format!(
                "ParserError: {}\n",
                error.message
            )));
        }
        return EXIT_ERROR;
    }
    match session.run_script(parsed, Vec::new()) {
        Ok(values) => {
            write_stdout(&clixml::output_document(session, &values));
            exit_code(session, judged)
        }
        Err(error) => {
            write_stderr(&clixml::error_document(&format!("{}\n", error.message)));
            EXIT_ERROR
        }
    }
}

/// Makes the standard input the `$input` of the script.
///
/// # Errors
///
/// The message for the standard error when the CLIXML cannot be read.
fn provide_input(session: &mut Session, format: Format) -> Result<(), String> {
    let text = read_stdin();
    let values: Vec<Value> = match format {
        Format::Text => text
            .lines()
            .map(|line| Value::from(line.to_owned()))
            .collect(),
        Format::Xml => clixml::read_document(&text)
            .map_err(|error| format!("Cannot read the CLIXML input: {}", error.message))?,
    };
    session.set_variable("input", Value::array(values));
    Ok(())
}

/// Reads the profile of the user, if the file exists, in the global scope.
fn load_profile(session: &mut Session) {
    let Some(value) = session.variable("PROFILE") else {
        return;
    };
    let path = session.text_of(&value);
    if path.is_empty() || !Path::new(&path).is_file() {
        return;
    }
    let call = format!(". {}", command::quote_literal(&path));
    let parsed = nurt_ps_syntax::parse_input(&call);
    session.execute(&parsed, Vec::new());
}

/// Writes the banner of an interactive session.
fn write_banner(options: &Options) {
    let mut text = format!("{}\n", version::banner());
    if options.execution_policy.is_some() {
        text.push_str(
            "Note: -ExecutionPolicy is accepted and ignored; the effective policy is Bypass.\n",
        );
    }
    text.push('\n');
    write_stdout(&text);
}

/// Runs one start of `pwsh` and returns the exit code of the process.
pub(crate) fn execute(options: Options) -> i32 {
    if options.show_help {
        write_stdout(&help::text());
        return 0;
    }
    if options.show_version {
        write_stdout(&format!("{}\n", version::version_line()));
        return 0;
    }
    if let Some(directory) = &options.working_directory {
        if let Err(error) = std::env::set_current_dir(directory) {
            write_stderr(&format!(
                "Cannot set the working directory '{}': {error}\n",
                directory.display()
            ));
            return EXIT_USAGE;
        }
    }

    let xml_output = options.output_format == Format::Xml;
    let on_terminal = std::io::stdin().is_terminal() && std::io::stdout().is_terminal();
    let wants_loop = on_terminal
        && !options.non_interactive
        && (matches!(options.source, Source::Interactive) || options.no_exit);

    let mut stdin_used = false;
    let script = match script_of(&options.source, &mut stdin_used, wants_loop) {
        Ok(script) => script,
        Err(message) => {
            write_stderr(&format!("{message}\n"));
            return EXIT_USAGE;
        }
    };

    let host = ConsoleHost::new(xml_output, options.non_interactive);
    let assembly::Assembled {
        mut session,
        warnings,
    } = assembly::build(Box::new(host));
    for warning in warnings.iter().chain(options.warnings.iter()) {
        session
            .host()
            .write(HostStream::Warning, &format!("WARNING: {warning}\n"));
    }

    if let Some(format) = options.input_format {
        if !stdin_used {
            if let Err(message) = provide_input(&mut session, format) {
                write_stderr(&format!("{message}\n"));
                return EXIT_ERROR;
            }
        }
    }

    if wants_loop {
        if !options.no_logo {
            write_banner(&options);
        }
        if !options.no_profile {
            load_profile(&mut session);
        }
    }

    let mut code = 0;
    if let Some(script) = script {
        let parsed = nurt_ps_syntax::parse_input(&script.text);
        code = if xml_output {
            run_xml(&mut session, &parsed, script.judged_by_last_statement)
        } else {
            run_text(&mut session, &parsed, script.judged_by_last_statement)
        };
        if session.exit_requested() {
            return code;
        }
    }
    if wants_loop {
        return repl::run(&mut session);
    }
    code
}

#[cfg(test)]
mod tests {
    use super::*;
    use nurt_ps_runtime::BufferHost;

    fn session_with(host: &BufferHost) -> Session {
        assembly::build(Box::new(host.clone())).session
    }

    #[test]
    fn a_successful_command_exits_with_zero() {
        let host = BufferHost::new();
        let mut session = session_with(&host);
        let parsed = nurt_ps_syntax::parse_input("1 + 1");
        assert_eq!(run_text(&mut session, &parsed, true), 0);
        assert_eq!(host.output_text().trim(), "2");
    }

    #[test]
    fn exit_keeps_its_number() {
        let host = BufferHost::new();
        let mut session = session_with(&host);
        let parsed = nurt_ps_syntax::parse_input("exit 7");
        assert_eq!(run_text(&mut session, &parsed, true), 7);
        assert!(session.exit_requested());
    }

    #[test]
    fn a_terminating_error_exits_with_one() {
        let host = BufferHost::new();
        let mut session = session_with(&host);
        let parsed = nurt_ps_syntax::parse_input("throw 'boom'");
        assert_eq!(run_text(&mut session, &parsed, true), 1);
        assert!(host.other_text().contains("boom"));
    }

    #[test]
    fn a_failed_last_statement_exits_with_one_for_a_command_only() {
        let host = BufferHost::new();
        let mut session = session_with(&host);
        let parsed = nurt_ps_syntax::parse_input(
            "Get-Item /definitely/not/here -ErrorAction SilentlyContinue",
        );
        assert_eq!(run_text(&mut session, &parsed, true), 1);

        let host = BufferHost::new();
        let mut session = session_with(&host);
        let parsed = nurt_ps_syntax::parse_input(
            "Get-Item /definitely/not/here -ErrorAction SilentlyContinue",
        );
        assert_eq!(run_text(&mut session, &parsed, false), 0);
    }

    #[test]
    fn a_syntax_error_exits_with_one() {
        let host = BufferHost::new();
        let mut session = session_with(&host);
        let parsed = nurt_ps_syntax::parse_input("if (");
        assert_eq!(run_text(&mut session, &parsed, true), 1);
    }

    #[test]
    fn a_missing_script_file_is_a_usage_error() {
        let mut stdin_used = false;
        let source = Source::File {
            path: "/definitely/not/here.ps1".to_owned(),
            args: Vec::new(),
        };
        assert!(script_of(&source, &mut stdin_used, false).is_err());
    }

    #[test]
    fn a_file_is_run_by_a_call_and_judged_by_exit_only() {
        let path =
            std::env::temp_dir().join(format!("nurt-ps-app-test-{}.ps1", std::process::id()));
        std::fs::write(&path, "param($Name)\n").unwrap();
        let source = Source::File {
            path: path.to_string_lossy().into_owned(),
            args: vec!["-Name".to_owned(), "x".to_owned()],
        };
        let mut stdin_used = false;
        let script = script_of(&source, &mut stdin_used, false).unwrap().unwrap();
        std::fs::remove_file(&path).unwrap();
        assert!(script.text.starts_with("& '"));
        assert!(script.text.ends_with(" -Name 'x'"));
        assert!(!script.judged_by_last_statement);
    }

    #[test]
    fn input_text_is_split_into_lines() {
        let host = BufferHost::new();
        let mut session = session_with(&host);
        session.set_variable(
            "input",
            Value::array(vec![Value::from("a"), Value::from("b")]),
        );
        let parsed = nurt_ps_syntax::parse_input("$input.Count");
        assert_eq!(run_text(&mut session, &parsed, true), 0);
        assert_eq!(host.output_text().trim(), "2");
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
