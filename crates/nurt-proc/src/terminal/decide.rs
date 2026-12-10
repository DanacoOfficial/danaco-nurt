// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-proc::terminal::decide
// Responsibility:   Which terminal a program gets: none, a captured one or the terminal of the user.
// Dependencies:     classify, nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Which terminal a program gets: none, a captured one or the terminal of the
//! user.
//!
//! The parameter `terminal` decides when it is given. Without it the console
//! decides from the command line, with the class `interactive` of the table
//! `argv-classes.toml`: a program that needs a terminal gets the terminal of
//! the user in an interactive session. A console without one (an agent, a
//! script) does not start a program that cannot work without a terminal; it
//! answers with `E_INTERACTIVE` and the non-interactive form of the command.
//! Pagers and container clients work without a terminal, and so does `sudo`
//! when its credentials are not needed, so they start as before.

use std::path::Path;

use nurt_contracts::error::{Error, ErrorCode};

use crate::classify::{Interactive, classify_argv};
use crate::iface::{StdinSource, TerminalUse};
use crate::spawn::text_literal;

/// Rules of the class table whose programs work without a terminal.
const TOLERATED_RULES: [&str; 2] = ["pager", "container terminal"];

/// Options of `sudo` after which it asks for no password.
const SILENT_SUDO_OPTIONS: [&str; 14] = [
    "-n",
    "--non-interactive",
    "-S",
    "--stdin",
    "-A",
    "--askpass",
    "-V",
    "--version",
    "-h",
    "--help",
    "-l",
    "--list",
    "-k",
    "-K",
];

/// What the call asks for and what the console offers.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Offer<'a> {
    /// The parameter `terminal`: `None` when the call did not give it.
    pub(crate) requested: Option<bool>,
    /// The call has answers to give to the program.
    pub(crate) has_answers: bool,
    /// The console may give the terminal of the user.
    pub(crate) interactive_session: bool,
    /// The environment of the program names an editor that needs no terminal
    /// (`GIT_EDITOR`, `GIT_SEQUENCE_EDITOR`, `EDITOR`, `VISUAL`).
    pub(crate) editor_in_environment: bool,
    /// Standard input of the program.
    pub(crate) stdin: &'a StdinSource,
}

/// The terminal of the program `command`.
///
/// # Errors
///
/// Fails with `E_INTERACTIVE` when the call gave no `terminal`, the program
/// cannot work without one and the console has none to give.
pub(crate) fn decide(command: &[String], offer: Offer<'_>) -> Result<TerminalUse, Error> {
    match offer.requested {
        Some(false) => return Ok(TerminalUse::None),
        Some(true) => return Ok(requested(offer)),
        None if offer.has_answers => return Ok(TerminalUse::Capture),
        None => {}
    }
    let Some(interactive) = classify_argv(command).interactive else {
        let asks = offer.interactive_session && asks_for_a_password(command);
        return Ok(if asks {
            TerminalUse::Attach
        } else {
            TerminalUse::None
        });
    };
    if interactive.without_input && !matches!(offer.stdin, StdinSource::Null) {
        return Ok(TerminalUse::None);
    }
    if offer.interactive_session {
        return Ok(TerminalUse::Attach);
    }
    if TOLERATED_RULES.contains(&interactive.rule.as_str())
        || (offer.editor_in_environment && program_name(command) == "git")
    {
        return Ok(TerminalUse::None);
    }
    Err(refusal(command, &interactive))
}

/// The terminal of a call with `terminal: true`: the terminal of the user
/// in an interactive session unless answers are given, else a captured one.
fn requested(offer: Offer<'_>) -> TerminalUse {
    if offer.interactive_session && !offer.has_answers {
        TerminalUse::Attach
    } else {
        TerminalUse::Capture
    }
}

/// Name of the program without its directory and extension.
fn program_name(command: &[String]) -> String {
    command
        .first()
        .and_then(|program| Path::new(program).file_stem())
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned())
}

/// Whether `command` is `sudo` in a form that can ask for a password.
fn asks_for_a_password(command: &[String]) -> bool {
    if program_name(command) != "sudo" {
        return false;
    }
    !command
        .iter()
        .skip(1)
        .take_while(|argument| argument.starts_with('-'))
        .any(|argument| SILENT_SUDO_OPTIONS.contains(&argument.as_str()))
}

/// The error of an interactive program started without a terminal.
fn refusal(command: &[String], interactive: &Interactive) -> Error {
    let program = program_name(command);
    let words: Vec<String> = command.iter().map(|word| text_literal(word)).collect();
    Error::new(
        ErrorCode::Interactive,
        format!(
            "`{}` needs a terminal and this call has none ({}); {}, or give it a terminal and answers",
            if program.is_empty() {
                "the program"
            } else {
                &program
            },
            interactive.rule,
            non_interactive_form(&program)
        ),
    )
    .with_problem("interactive_program")
    .with_fix(format!(
        "run [{}] terminal: true answers: [{{prompt: /question/, text: \"answer\"}}]",
        words.join(", ")
    ))
}

/// The form of the program that needs no terminal, as a sentence fragment.
fn non_interactive_form(program: &str) -> &'static str {
    match program {
        "vi" | "vim" | "nvim" | "nano" | "pico" | "emacs" | "joe" | "mcedit" | "ed" | "micro"
        | "hx" | "kak" => "change the file with `edit`, `replace` or `write`",
        "top" | "iotop" => "read the processes with `top -b -n 1` or the command `processes`",
        "htop" | "btop" | "nmon" | "glances" | "atop" => {
            "read the processes with the command `processes`"
        }
        "ssh" => "run one command on the host: `ssh host command`",
        "git" => {
            "give the message with `git commit -m \"message\"`, or name an editor that needs no terminal in `env`: `{GIT_EDITOR: \"true\", GIT_SEQUENCE_EDITOR: \"true\"}`"
        }
        "python" | "python2" | "python3" | "ipython" | "node" | "nodejs" | "deno" | "bun"
        | "irb" | "ruby" | "lua" | "perl" | "php" | "bash" | "sh" | "zsh" | "dash" | "ksh"
        | "fish" | "pwsh" | "powershell" | "cmd" => {
            "give the program with `-c` or `-e`, as a script file, or as text in `stdin`"
        }
        "mysql" | "mariadb" | "psql" | "sqlite3" => {
            "give the statement with `-e` or `-c`, or as text in `stdin`"
        }
        _ => "use the form of the command that takes everything from its arguments or from `stdin`",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Converts the parts to owned strings.
    fn words(parts: &[&str]) -> Vec<String> {
        parts.iter().map(|part| (*part).to_owned()).collect()
    }

    /// Builds the offer of the terminal for the standard input.
    fn offer(stdin: &StdinSource) -> Offer<'_> {
        Offer {
            requested: None,
            has_answers: false,
            interactive_session: false,
            editor_in_environment: false,
            stdin,
        }
    }

    /// Returns the terminal use that is decided for the command in a session.
    fn in_session(command: &[&str], stdin: &StdinSource) -> TerminalUse {
        decide(
            &words(command),
            Offer {
                interactive_session: true,
                ..offer(stdin)
            },
        )
        .expect("a session never refuses")
    }

    /// Covers the case: an ordinary program gets no terminal.
    #[test]
    fn an_ordinary_program_gets_no_terminal() {
        let decided = decide(&words(&["ls", "-l"]), offer(&StdinSource::Null));
        assert_eq!(decided.unwrap(), TerminalUse::None);
    }

    /// Covers the case: a session attaches the terminal to an interactive program.
    #[test]
    fn a_session_attaches_the_terminal_to_an_interactive_program() {
        for command in [
            &["vim", "notes.txt"][..],
            &["less", "log"],
            &["top"],
            &["ssh", "host"],
            &["sudo", "apt", "update"],
            &["git", "commit"],
            &["git", "rebase", "-i", "HEAD~3"],
            &["python3"],
            &["mysql"],
        ] {
            assert_eq!(
                in_session(command, &StdinSource::Null),
                TerminalUse::Attach,
                "{command:?}"
            );
        }
    }

    /// Covers the case: programs with their input or command need no terminal.
    #[test]
    fn programs_with_their_input_or_command_need_no_terminal() {
        let null = StdinSource::Null;
        let text = StdinSource::Bytes(b"print(1)".to_vec());
        assert_eq!(
            in_session(&["python3", "-c", "1"], &null),
            TerminalUse::None
        );
        assert_eq!(in_session(&["python3"], &text), TerminalUse::None);
        assert_eq!(
            in_session(&["ssh", "host", "uptime"], &null),
            TerminalUse::None
        );
        assert_eq!(
            in_session(&["git", "commit", "-m", "x"], &null),
            TerminalUse::None
        );
        assert_eq!(in_session(&["top", "-b"], &null), TerminalUse::None);
        assert_eq!(
            in_session(&["mysql", "-e", "select 1"], &null),
            TerminalUse::None
        );
        assert_eq!(in_session(&["sudo", "-n", "ls"], &null), TerminalUse::None);
        assert_eq!(in_session(&["ls"], &null), TerminalUse::None);
    }

    /// Covers the case: an agent gets the non interactive form instead of a hanging program.
    #[test]
    fn an_agent_gets_the_non_interactive_form_instead_of_a_hanging_program() {
        let stdin = StdinSource::Null;
        let error = decide(&words(&["vim", "notes.txt"]), offer(&stdin)).unwrap_err();
        assert_eq!(error.code, ErrorCode::Interactive);
        assert!(error.message.contains("`edit`"), "{}", error.message);
        let fix = error.fix.join(" ");
        assert!(
            fix.contains("run [\"vim\", \"notes.txt\"] terminal: true"),
            "{fix}"
        );
        let error = decide(&words(&["git", "commit"]), offer(&stdin)).unwrap_err();
        assert!(error.message.contains("git commit -m"), "{}", error.message);
        for command in [
            words(&["top"]),
            words(&["ssh", "host"]),
            words(&["git", "rebase", "-i", "HEAD~3"]),
            words(&["python3"]),
        ] {
            let error = decide(&command, offer(&stdin)).unwrap_err();
            assert_eq!(error.code, ErrorCode::Interactive, "{command:?}");
        }
    }

    /// Covers the case: pagers containers and sudo run without a terminal in agent mode.
    #[test]
    fn pagers_containers_and_sudo_run_without_a_terminal_in_agent_mode() {
        let stdin = StdinSource::Null;
        for command in [
            words(&["less", "log"]),
            words(&["man", "ls"]),
            words(&["sudo", "ls"]),
            words(&["docker", "exec", "-it", "app", "sh"]),
        ] {
            assert_eq!(
                decide(&command, offer(&stdin)).unwrap(),
                TerminalUse::None,
                "{command:?}"
            );
        }
    }

    /// Covers the case: an editor in the environment lets git run without a terminal.
    #[test]
    fn an_editor_in_the_environment_lets_git_run_without_a_terminal() {
        let stdin = StdinSource::Null;
        let decided = decide(
            &words(&["git", "commit"]),
            Offer {
                editor_in_environment: true,
                ..offer(&stdin)
            },
        );
        assert_eq!(decided.unwrap(), TerminalUse::None);
    }

    /// Covers the case: the parameter decides when it is given.
    #[test]
    fn the_parameter_decides_when_it_is_given() {
        let stdin = StdinSource::Null;
        let command = words(&["vim", "x"]);
        let with = |requested, interactive_session, has_answers| {
            decide(
                &command,
                Offer {
                    requested,
                    interactive_session,
                    has_answers,
                    ..offer(&stdin)
                },
            )
            .unwrap()
        };
        assert_eq!(with(Some(false), true, false), TerminalUse::None);
        assert_eq!(with(Some(true), true, false), TerminalUse::Attach);
        assert_eq!(with(Some(true), false, false), TerminalUse::Capture);
        assert_eq!(with(Some(true), true, true), TerminalUse::Capture);
        assert_eq!(with(None, false, true), TerminalUse::Capture);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
