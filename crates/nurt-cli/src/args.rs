// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cli::args
// Responsibility:   Resolution of the command line and parsing of the options.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Resolution of the command line and parsing of the options.
//!
//! The first argument selects a subcommand only when it equals a name of
//! [`SUBCOMMANDS`] exactly; any other first argument starts a program of the
//! language. `nurt exec` is always unambiguous.

use nurt_contracts::envelope::{OutputFormat, Privilege, Verbosity};
use nurt_contracts::kinds::SyntaxVariant;

use crate::app::CliError;

/// Names of the subcommands, in the order of the documentation.
pub const SUBCOMMANDS: &[&str] = &[
    "exec", "script", "test", "repl", "check", "fmt", "ast", "schema", "catalog", "help",
    "history", "undo", "redo", "serve", "mcp", "lsp", "migrate", "service", "trash", "ext", "sh",
    "bash", "cmd", "pwsh", "node", "npm", "npx", "doctor", "setup", "version",
];

/// Options of a program: `exec` and the shortcut `nurt <program>`.
pub const EXEC_FLAGS: &[&str] = &[
    "--variant",
    "--preview",
    "--approve",
    "--trace",
    "--answer",
    "--json",
    "--format",
    "--limit",
    "--cursor",
    "--verbosity",
    "--privilege",
    "--as-user",
];

/// Options of `script`.
pub const SCRIPT_FLAGS: &[&str] = &[
    "--preview",
    "--approve",
    "--trace",
    "--answer",
    "--json",
    "--format",
    "--limit",
    "--verbosity",
    "--privilege",
    "--as-user",
];

/// Options of `test` that the common parser handles; `--filter`, `--timeout`,
/// `--bail` and `--list` are split off by [`crate::script_tests::split_options`].
pub const TEST_FLAGS: &[&str] = &["--json", "--format", "--verbosity"];

/// Name of the form of `run` that runs a program file.
pub const RUN_FILE: &str = "run";

/// Options of `run`.
pub const RUN_FLAGS: &[&str] = &[
    "--variant",
    "--preview",
    "--approve",
    "--trace",
    "--answer",
    "--json",
    "--format",
    "--limit",
    "--verbosity",
];

/// Options of `check`.
pub const CHECK_FLAGS: &[&str] = &["-e", "--variant", "--json", "--format"];

/// Options of `fmt`.
pub const FMT_FLAGS: &[&str] = &["--variant", "--json", "--format"];

/// Options of `ast`.
pub const AST_FLAGS: &[&str] = &["--from", "--to", "--json", "--format"];

/// Options of `schema`.
pub const SCHEMA_FLAGS: &[&str] = &["--json", "--format"];

/// How the command line is interpreted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Invocation {
    /// The option `-V` (short form) or `--version` (full form).
    Version {
        /// Whether the full form is requested.
        full: bool,
    },
    /// The option `-h` or `--help`.
    Help,
    /// A subcommand with the arguments that follow its name.
    Subcommand {
        /// Name of the subcommand.
        name: &'static str,
        /// Arguments after the name.
        args: Vec<String>,
    },
    /// The executable called as a shell: `-c`, `-l`, `--login`, `-i`,
    /// `--posix` and `-`, alone or in a group such as `-lc`.
    Shell {
        /// All arguments, starting with the first option.
        args: Vec<String>,
    },
    /// A program of the language, given as the arguments.
    Program {
        /// All arguments.
        args: Vec<String>,
    },
}

/// Interprets the arguments after the name of the executable.
///
/// No arguments start an interactive session.
#[must_use]
pub fn resolve(args: &[String]) -> Invocation {
    let Some(first) = args.first() else {
        return Invocation::Subcommand {
            name: "repl",
            args: Vec::new(),
        };
    };
    match first.as_str() {
        "-V" => Invocation::Version { full: false },
        "--version" => Invocation::Version { full: true },
        "-h" | "--help" => Invocation::Help,
        option if is_shell_option(option) => Invocation::Shell {
            args: args.to_vec(),
        },
        // An existing program file as the first argument is run as a file, so
        // that a script that starts with `#!/usr/bin/env nurt` runs when the
        // kernel calls `nurt script.nurt arguments`.
        file if is_program_file(file) && std::path::Path::new(file).is_file() => {
            Invocation::Subcommand {
                name: RUN_FILE,
                args: args.to_vec(),
            }
        }
        // `run` is also a command of the language: `nurt run ["make"] cwd: "/x"` is
        // a program, `nurt run build.nurt` runs a program file with parameters.
        "run" if args.get(1).is_some_and(|file| is_program_file(file)) => Invocation::Subcommand {
            name: RUN_FILE,
            args: args.get(1..).unwrap_or_default().to_vec(),
        },
        name => match SUBCOMMANDS.iter().find(|known| **known == name) {
            Some(known) => Invocation::Subcommand {
                name: known,
                args: args.get(1..).unwrap_or_default().to_vec(),
            },
            None => Invocation::Program {
                args: args.to_vec(),
            },
        },
    }
}

/// Whether the argument is an option of the shell entry: `-`, `--login`,
/// `--posix` or a group of the letters `l`, `i` and `c` after one dash.
fn is_shell_option(argument: &str) -> bool {
    matches!(argument, "-" | "--login" | "--posix")
        || (argument.len() > 1
            && argument.starts_with('-')
            && !argument.starts_with("--")
            && argument[1..]
                .chars()
                .all(|letter| matches!(letter, 'l' | 'i' | 'c')))
}

/// Whether the argument names a program file for `nurt run`: it ends with
/// `.nurt`.
fn is_program_file(argument: &str) -> bool {
    std::path::Path::new(argument)
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("nurt"))
}

/// Whether the arguments after the name of a subcommand ask for its usage: the
/// first one is `-h` or `--help`.
#[must_use]
pub fn wants_help(args: &[String]) -> bool {
    matches!(args.first().map(String::as_str), Some("-h" | "--help"))
}

/// Values of the options of a command line.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Flags {
    /// Value of the option `--variant`.
    pub variant: Option<SyntaxVariant>,
    /// Value of the option `--preview`.
    pub preview: bool,
    /// Value of the option `--approve`.
    pub approve: bool,
    /// Value of the option `--trace`.
    pub trace: bool,
    /// Value of the option `--answer`.
    pub answer: bool,
    /// Value of the options `--format` and `--json`.
    pub format: Option<OutputFormat>,
    /// Value of the option `--limit`.
    pub limit: Option<u32>,
    /// Value of the option `--cursor`.
    pub cursor: Option<String>,
    /// Value of the option `--verbosity`.
    pub verbosity: Option<Verbosity>,
    /// Value of the option `--privilege`.
    pub privilege: Option<Privilege>,
    /// Value of the option `--as-user`.
    pub as_user: Option<String>,
    /// Program text given with the option `-e`.
    pub program: Option<String>,
    /// Value of the option `--from`.
    pub from: Option<String>,
    /// Value of the option `--to`.
    pub to: Option<String>,
}

/// Splits the arguments into options and positional arguments.
///
/// Options not listed in `allowed` are rejected. With `interleaved` false the
/// first positional argument and everything after it are positional, which
/// keeps the text of a program intact. The argument `--` ends the options.
///
/// # Errors
///
/// Returns a usage error for an unknown option, a missing or an invalid
/// value.
pub fn parse_flags(
    args: &[String],
    allowed: &[&str],
    interleaved: bool,
) -> Result<(Flags, Vec<String>), CliError> {
    let mut flags = Flags::default();
    let mut positional = Vec::new();
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        if arg == "--" {
            positional.extend(iter.by_ref().cloned());
            break;
        }
        if !arg.starts_with('-') || arg == "-" {
            positional.push(arg.clone());
            if !interleaved {
                positional.extend(iter.by_ref().cloned());
                break;
            }
            continue;
        }
        let (name, inline) = match arg.split_once('=') {
            Some((name, value)) => (name, Some(value.to_owned())),
            None => (arg.as_str(), None),
        };
        if !allowed.contains(&name) {
            return Err(CliError::Usage(format!("unknown option `{name}`")));
        }
        apply(&mut flags, name, inline, &mut iter)?;
    }
    Ok((flags, positional))
}

/// Applies one option to the flags: an option without a value sets its flag, and
/// any other option reads its value from the inline text or from the next argument.
///
/// # Errors
///
/// Returns a usage error when a flag option has a value, or when a value is
/// missing or invalid.
fn apply(
    flags: &mut Flags,
    name: &str,
    inline: Option<String>,
    rest: &mut std::slice::Iter<'_, String>,
) -> Result<(), CliError> {
    match name {
        "--preview" | "--approve" | "--trace" | "--answer" | "--json" => {
            if inline.is_some() {
                return Err(CliError::Usage(format!("option `{name}` takes no value")));
            }
            match name {
                "--preview" => flags.preview = true,
                "--approve" => flags.approve = true,
                "--trace" => flags.trace = true,
                "--answer" => flags.answer = true,
                _ => flags.format = Some(OutputFormat::Json),
            }
            return Ok(());
        }
        _ => {}
    }
    let value = match inline {
        Some(value) => value,
        None => rest
            .next()
            .cloned()
            .ok_or_else(|| CliError::Usage(format!("option `{name}` needs a value")))?,
    };
    store(flags, name, value)
}

/// Stores the value of the flag.
fn store(flags: &mut Flags, name: &str, value: String) -> Result<(), CliError> {
    match name {
        "--variant" => flags.variant = Some(variant(&value)?),
        "--format" => flags.format = Some(format(&value)?),
        "--verbosity" => flags.verbosity = Some(verbosity(&value)?),
        "--limit" => {
            flags.limit = Some(value.parse().map_err(|_| {
                CliError::Usage(format!("`{value}` is not a valid limit; expected a number"))
            })?);
        }
        "--cursor" => flags.cursor = Some(value),
        "--privilege" => flags.privilege = Some(privilege(&value)?),
        "--as-user" => flags.as_user = Some(value),
        "-e" => flags.program = Some(value),
        "--from" => flags.from = Some(value),
        "--to" => flags.to = Some(value),
        _ => return Err(CliError::Usage(format!("unknown option `{name}`"))),
    }
    Ok(())
}

/// Parses the name of a notation variant, which is `a`, `b` or `c`.
///
/// # Errors
///
/// Returns a usage error for another value.
pub fn variant(value: &str) -> Result<SyntaxVariant, CliError> {
    match value {
        "a" => Ok(SyntaxVariant::A),
        "b" => Ok(SyntaxVariant::B),
        "c" => Ok(SyntaxVariant::C),
        _ => Err(CliError::Usage(format!(
            "`{value}` is not a variant; expected a, b or c"
        ))),
    }
}

/// Parses the output format.
fn format(value: &str) -> Result<OutputFormat, CliError> {
    OutputFormat::ALL
        .iter()
        .copied()
        .find(|format| format.as_str() == value)
        .ok_or_else(|| {
            CliError::Usage(format!(
                "`{value}` is not a format; expected text, json, markdown or compact"
            ))
        })
}

/// Parses the privilege.
fn privilege(value: &str) -> Result<Privilege, CliError> {
    Privilege::ALL
        .iter()
        .copied()
        .find(|level| level.as_str() == value)
        .ok_or_else(|| {
            CliError::Usage(format!(
                "`{value}` is not a privilege; expected account, elevated or auto"
            ))
        })
}

/// Parses the verbosity.
fn verbosity(value: &str) -> Result<Verbosity, CliError> {
    Verbosity::ALL
        .iter()
        .copied()
        .find(|level| level.as_str() == value)
        .ok_or_else(|| {
            CliError::Usage(format!(
                "`{value}` is not a verbosity; expected quiet, normal or detailed"
            ))
        })
}

#[cfg(test)]
#[path = "tests/args.rs"]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
