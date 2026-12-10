// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-ps::options
// Responsibility:   The command line of pwsh and powershell.exe.
// Dependencies:     std
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The command line of the `pwsh` personality.
//!
//! [`parse`] reads the arguments after `argv[0]` the way `pwsh` does: option
//! names are not case sensitive, a unique prefix of a name is enough, a value
//! may follow after a colon (`-OutputFormat:xml`), `-Command` takes the rest
//! of the line and `-File` takes the path and the arguments of the script.
//! The first argument that is not an option is the path of a script.

use std::path::PathBuf;

/// Format of the standard input or the standard output.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Format {
    /// Plain text.
    Text,
    /// CLIXML.
    Xml,
}

/// What the process runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Source {
    /// No command: the interactive loop, or the script read from the
    /// standard input when it is not a terminal.
    Interactive,
    /// `-Command <text>`.
    Command(String),
    /// `-Command -` or a lone `-`: the script comes from the standard input.
    CommandFromStdin,
    /// `-File <path> [arguments]` or a script path without `-File`.
    File {
        /// Path of the script as written.
        path: String,
        /// Arguments after the path.
        args: Vec<String>,
    },
    /// `-EncodedCommand <base64>`.
    Encoded(String),
}

/// The parsed command line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Options {
    /// What to run.
    pub(crate) source: Source,
    /// `-NoProfile`.
    pub(crate) no_profile: bool,
    /// `-NoLogo`.
    pub(crate) no_logo: bool,
    /// `-NonInteractive`.
    pub(crate) non_interactive: bool,
    /// `-NoExit`.
    pub(crate) no_exit: bool,
    /// The value of `-ExecutionPolicy`, which is ignored.
    pub(crate) execution_policy: Option<String>,
    /// `-WorkingDirectory`.
    pub(crate) working_directory: Option<PathBuf>,
    /// `-InputFormat`; `None` when it was not given.
    pub(crate) input_format: Option<Format>,
    /// `-OutputFormat`.
    pub(crate) output_format: Format,
    /// `-Version`.
    pub(crate) show_version: bool,
    /// `-Help`, `-?` or `/?`.
    pub(crate) show_help: bool,
    /// Warnings about options that are accepted and have no effect.
    pub(crate) warnings: Vec<String>,
}

impl Default for Options {
    /// Returns the options of an interactive session that loads the profile and shows the logo.
    fn default() -> Self {
        Options {
            source: Source::Interactive,
            no_profile: false,
            no_logo: false,
            non_interactive: false,
            no_exit: false,
            execution_policy: None,
            working_directory: None,
            input_format: None,
            output_format: Format::Text,
            show_version: false,
            show_help: false,
            warnings: Vec::new(),
        }
    }
}

/// An option the parser knows.
struct Spec {
    /// Full name in lower case.
    name: &'static str,
    /// Short names in lower case.
    aliases: &'static [&'static str],
}

/// Every option of `pwsh` that is accepted.
const SPECS: &[Spec] = &[
    Spec {
        name: "command",
        aliases: &["c"],
    },
    Spec {
        name: "file",
        aliases: &["f"],
    },
    Spec {
        name: "encodedcommand",
        aliases: &["e", "ec"],
    },
    Spec {
        name: "noprofile",
        aliases: &[],
    },
    Spec {
        name: "nologo",
        aliases: &[],
    },
    Spec {
        name: "noninteractive",
        aliases: &[],
    },
    Spec {
        name: "noexit",
        aliases: &[],
    },
    Spec {
        name: "executionpolicy",
        aliases: &["ep"],
    },
    Spec {
        name: "workingdirectory",
        aliases: &["wd"],
    },
    Spec {
        name: "inputformat",
        aliases: &["in", "if"],
    },
    Spec {
        name: "outputformat",
        aliases: &["o", "of"],
    },
    Spec {
        name: "version",
        aliases: &["v"],
    },
    Spec {
        name: "help",
        aliases: &["?", "h"],
    },
    Spec {
        name: "interactive",
        aliases: &["i"],
    },
    Spec {
        name: "sta",
        aliases: &[],
    },
    Spec {
        name: "mta",
        aliases: &[],
    },
    Spec {
        name: "configurationname",
        aliases: &["config", "cn"],
    },
    Spec {
        name: "settingsfile",
        aliases: &["settings"],
    },
    Spec {
        name: "windowstyle",
        aliases: &["w"],
    },
    Spec {
        name: "custompipename",
        aliases: &[],
    },
    Spec {
        name: "sshservermode",
        aliases: &["sshs"],
    },
    Spec {
        name: "servermode",
        aliases: &["s"],
    },
];

/// The option a token names: an exact name or short name first, then a
/// unique prefix of a full name.
fn resolve(token: &str) -> Option<&'static Spec> {
    let lower = token.to_ascii_lowercase();
    if lower.is_empty() {
        return None;
    }
    if let Some(spec) = SPECS
        .iter()
        .find(|spec| spec.name == lower || spec.aliases.contains(&lower.as_str()))
    {
        return Some(spec);
    }
    let mut hits = SPECS.iter().filter(|spec| spec.name.starts_with(&lower));
    let first = hits.next()?;
    if hits.next().is_some() {
        None
    } else {
        Some(first)
    }
}

/// The text of an argument without its option marker, or `None` when the
/// argument is not an option.
fn option_text(argument: &str) -> Option<&str> {
    let mut text = argument.strip_prefix('-');
    if text.is_none() && cfg!(windows) {
        text = argument.strip_prefix('/');
    }
    let text = text?;
    let text = text.strip_prefix('-').unwrap_or(text);
    if text.is_empty() { None } else { Some(text) }
}

/// Reads a value of the format options.
fn parse_format(option: &str, value: &str) -> Result<Format, String> {
    match value.to_ascii_lowercase().as_str() {
        "text" => Ok(Format::Text),
        "xml" => Ok(Format::Xml),
        _ => Err(format!(
            "Invalid value '{value}' for -{option}: use Text or XML."
        )),
    }
}

/// The value of an option: the text after a colon, or the next argument.
fn take_value(
    option: &str,
    attached: Option<String>,
    args: &[String],
    index: &mut usize,
) -> Result<String, String> {
    if let Some(value) = attached {
        return Ok(value);
    }
    match args.get(*index) {
        Some(value) => {
            *index += 1;
            Ok(value.clone())
        }
        None => Err(format!(
            "Missing argument for the option -{option}. Specify -Help for a list of supported options."
        )),
    }
}

/// Parses the arguments that follow `argv[0]`.
///
/// # Errors
///
/// The message for the standard error; the caller exits with code 64.
pub(crate) fn parse(args: &[String]) -> Result<Options, String> {
    let mut options = Options::default();
    let mut index = 0;
    while let Some(argument) = args.get(index) {
        index += 1;
        if argument == "-" {
            options.source = Source::CommandFromStdin;
            break;
        }
        let Some(text) = option_text(argument) else {
            options.source = Source::File {
                path: argument.clone(),
                args: args.get(index..).unwrap_or_default().to_vec(),
            };
            break;
        };
        let (token, attached) = match text.split_once(':') {
            Some((name, value)) => (name, Some(value.to_owned())),
            None => (text, None),
        };
        let Some(spec) = resolve(token) else {
            return Err(format!(
                "Unrecognized option '{argument}'. Specify -Help for a list of supported options."
            ));
        };
        match spec.name {
            "command" => {
                let mut parts: Vec<String> = Vec::new();
                if let Some(value) = attached {
                    parts.push(value);
                }
                parts.extend(args.get(index..).unwrap_or_default().iter().cloned());
                index = args.len();
                if parts.is_empty() {
                    return Err(
                        "Missing argument for the option -Command. Specify -Help for a list of supported options."
                            .to_owned(),
                    );
                }
                let joined = parts.join(" ");
                options.source = if joined == "-" {
                    Source::CommandFromStdin
                } else {
                    Source::Command(joined)
                };
            }
            "file" => {
                let path = take_value("File", attached, args, &mut index)?;
                options.source = Source::File {
                    path,
                    args: args.get(index..).unwrap_or_default().to_vec(),
                };
                index = args.len();
            }
            "encodedcommand" => {
                let value = take_value("EncodedCommand", attached, args, &mut index)?;
                options.source = Source::Encoded(value);
            }
            "noprofile" => options.no_profile = true,
            "nologo" => options.no_logo = true,
            "noninteractive" => options.non_interactive = true,
            "noexit" => options.no_exit = true,
            "executionpolicy" => {
                options.execution_policy =
                    Some(take_value("ExecutionPolicy", attached, args, &mut index)?);
            }
            "workingdirectory" => {
                let value = take_value("WorkingDirectory", attached, args, &mut index)?;
                options.working_directory = Some(PathBuf::from(value));
            }
            "inputformat" => {
                let value = take_value("InputFormat", attached, args, &mut index)?;
                options.input_format = Some(parse_format("InputFormat", &value)?);
            }
            "outputformat" => {
                let value = take_value("OutputFormat", attached, args, &mut index)?;
                options.output_format = parse_format("OutputFormat", &value)?;
            }
            "version" => options.show_version = true,
            "help" => options.show_help = true,
            "interactive" | "sta" | "mta" => options.warnings.push(format!(
                "The option -{} has no effect and is ignored.",
                spec.name
            )),
            "configurationname" | "settingsfile" | "windowstyle" | "custompipename" => {
                take_value(spec.name, attached, args, &mut index)?;
                options.warnings.push(format!(
                    "The option -{} has no effect and is ignored.",
                    spec.name
                ));
            }
            _ => {
                return Err(format!(
                    "E_PSRP_UNSUPPORTED: the option -{} needs PowerShell remoting, which Danaco Nurt does not provide.",
                    spec.name
                ));
            }
        }
    }
    Ok(options)
}

#[cfg(test)]
#[path = "tests/options.rs"]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
