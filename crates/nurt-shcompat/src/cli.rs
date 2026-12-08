// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-shcompat::cli
// Responsibility:   Reading of the command line of the shell into a request.
// Dependencies:     dialect, request
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Reading of the command line of the shell into a request.

use crate::dialect::Dialect;
use crate::request::{Request, ShellOptions, Source};

/// The result of reading the command line of a shell.
#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(
    clippy::large_enum_variant,
    reason = "one command line is read per shell"
)]
pub enum CommandLine {
    /// Run the request.
    Run(Request),
    /// Print the text to standard output and end with the status.
    Print {
        /// The text, with its line breaks.
        text: String,
        /// The exit status.
        status: i32,
    },
}

/// Returns the text that `--version` prints.
fn version_text(dialect: Dialect) -> String {
    match dialect {
        Dialect::Bash => format!(
            "GNU bash, version 5.3.9(1)-release ({}-pc-linux-gnu)\nCopyright (C) 2026 Danaco Holding Group Sp. z o.o.\n\nThis is free software; you are free to change and redistribute it.\nThere is NO WARRANTY, to the extent permitted by law.\n",
            std::env::consts::ARCH
        ),
        Dialect::Sh => "sh (Danaco Nurt)\n".to_owned(),
    }
}

/// Returns the usage text of bash for the program `program`.
fn bash_usage(program: &str) -> String {
    format!(
        "Usage:\t{program} [GNU long option] [option] ...\n\t{program} [GNU long option] [option] script-file ...\nGNU long options:\n\t--debug\n\t--debugger\n\t--dump-po-strings\n\t--dump-strings\n\t--help\n\t--init-file\n\t--login\n\t--noediting\n\t--noprofile\n\t--norc\n\t--posix\n\t--pretty-print\n\t--rcfile\n\t--restricted\n\t--verbose\n\t--version\nShell options:\n\t-ilrsD or -c command or -O shopt_option\t\t(invocation only)\n\t-abefhkmnptuvxBCEHPT or -o option\n"
    )
}

/// Returns the text that `--help` prints.
fn help_text(dialect: Dialect, program: &str) -> String {
    let name = if program.is_empty() {
        dialect.as_str()
    } else {
        program
    };
    match dialect {
        Dialect::Bash => format!(
            "GNU bash, version 5.3.9(1)-release-({}-pc-linux-gnu)\n{}Type `{name} -c \"help set\"' for more information about shell options.\nType `{name} -c help' for more information about shell builtin commands.\nUse the `bashbug' command to report bugs.\n\nbash home page: <http://www.gnu.org/software/bash>\nGeneral help using GNU software: <http://www.gnu.org/gethelp/>\n",
            std::env::consts::ARCH,
            bash_usage(name)
        ),
        Dialect::Sh => format!(
            "Usage:\t{name} [option] ... [script-file [argument ...]]\n\t{name} [option] ... -c command [name [argument ...]]\n\t{name} [option] ... -s [argument ...]\n"
        ),
    }
}

/// Returns the message for an option that the shell does not know; bash adds
/// its usage text.
fn invalid_option(dialect: Dialect, program: &str, option: &str) -> String {
    match dialect {
        Dialect::Bash => format!(
            "{option}: invalid option\n{}",
            bash_usage(program).trim_end()
        ),
        Dialect::Sh => format!("{option}: invalid option"),
    }
}

/// Returns the message for an option that lacks its argument.
fn missing_argument(option: &str) -> String {
    format!("{option}: option requires an argument")
}

/// Applies the short option `letter` that has no argument; returns `false`
/// when the letter is not an option.
fn apply_letter(options: &mut ShellOptions, letter: char, on: bool) -> bool {
    match letter {
        'i' => options.interactive = on,
        'l' => options.login = on,
        'e' => options.errexit = on,
        'u' => options.nounset = on,
        'x' => options.xtrace = on,
        'f' => options.noglob = on,
        'C' => options.noclobber = on,
        'n' => options.noexec = on,
        'v' => options.verbose = on,
        'a' => options.allexport = on,
        'r' => options.restricted |= on,
        'b' => options.notify = on,
        'h' => options.hashall = Some(on),
        'B' => options.braceexpand = Some(on),
        'H' => options.histexpand = on,
        'P' => options.physical = on,
        'T' => options.functrace = on,
        'E' => options.errtrace = on,
        'p' => options.privileged = on,
        't' => options.onecmd = on,
        'k' => options.keyword = on,
        // Job control needs a terminal, which a shell started by a program lacks.
        'm' | 'D' => {}
        _ => return false,
    }
    true
}

/// Applies the option `set -o name` to the options; returns `false` when the
/// name is not known.
fn set_named_option(options: &mut ShellOptions, name: &str, on: bool) -> bool {
    match name {
        "errexit" => options.errexit = on,
        "nounset" => options.nounset = on,
        "xtrace" => options.xtrace = on,
        "noglob" => options.noglob = on,
        "noclobber" => options.noclobber = on,
        "noexec" => options.noexec = on,
        "verbose" => options.verbose = on,
        "allexport" => options.allexport = on,
        "pipefail" => options.pipefail = on,
        "posix" => options.posix = on,
        "braceexpand" => options.braceexpand = Some(on),
        "hashall" => options.hashall = Some(on),
        "histexpand" => options.histexpand = on,
        "keyword" => options.keyword = on,
        "notify" => options.notify = on,
        "onecmd" => options.onecmd = on,
        "physical" => options.physical = on,
        "privileged" => options.privileged = on,
        "errtrace" => options.errtrace = on,
        "functrace" => options.functrace = on,
        "emacs" | "history" | "ignoreeof" | "interactive-comments" | "monitor" | "nolog" | "vi" => {
        }
        _ => return false,
    }
    true
}

/// Reads the command line of the shell that `program` names.
///
/// `program` is `argv[0]`; a leading `-` makes the shell a login shell.
/// `arguments` are the arguments after it. The options of the command line are
/// those of bash: `-c`, `-s`, `-i`, `-l`, the options of `set`, `-o name`,
/// `-O shopt`, `--login`, `--posix`, `--norc`, `--noprofile`, `--rcfile file`,
/// `--version`, `--help` and `--`.
///
/// # Errors
///
/// Returns the message of the failure, without the name of the shell, for an
/// unknown option or a missing argument.
///
/// # Examples
///
/// ```
/// use nurt_shcompat::{CommandLine, Dialect, Source, parse_command_line};
///
/// let line = parse_command_line(Dialect::Bash, "bash", &["-ec".into(), "echo $1".into(), "name".into(), "x".into()])?;
/// let CommandLine::Run(request) = line else { panic!("expected a request") };
/// assert_eq!(request.source, Source::Command("echo $1".to_owned()));
/// assert_eq!(request.arg0, "name");
/// assert_eq!(request.args, ["x"]);
/// assert!(request.options.errexit);
/// # Ok::<(), String>(())
/// ```
pub fn parse_command_line(
    dialect: Dialect,
    program: &str,
    arguments: &[String],
) -> Result<CommandLine, String> {
    let base = program.rsplit('/').next().unwrap_or(program);
    let name = base.trim_start_matches('-');
    let mut options = ShellOptions {
        login: base.starts_with('-'),
        restricted: name == "rbash",
        program: program.trim_start_matches('-').to_owned(),
        ..ShellOptions::default()
    };
    let mut command_string = false;
    let mut from_stdin = false;
    let mut short_seen = false;
    let mut index = 0;
    while let Some(argument) = arguments.get(index) {
        if argument == "--" || argument == "-" {
            index += 1;
            break;
        }
        if let Some(long) = argument.strip_prefix("--") {
            if short_seen && dialect == Dialect::Bash {
                // Bash reads a long option only before the short ones.
                return Err(invalid_option(dialect, &options.program, "--"));
            }
            match long {
                "login" => options.login = true,
                "posix" => options.posix = true,
                "verbose" => options.verbose = true,
                "norc" => options.no_rc = true,
                "noprofile" => options.no_profile = true,
                "restricted" => options.restricted = true,
                "noediting" | "debugger" | "debug" | "pretty-print" | "dump-strings"
                | "dump-po-strings" | "rpm-requires" => {}
                "rcfile" | "init-file" => {
                    index += 1;
                    let Some(file) = arguments.get(index) else {
                        return Err(missing_argument(argument));
                    };
                    options.rcfile = Some(std::path::PathBuf::from(file));
                }
                "version" => {
                    return Ok(CommandLine::Print {
                        text: version_text(dialect),
                        status: 0,
                    });
                }
                "help" => {
                    return Ok(CommandLine::Print {
                        text: help_text(dialect, &options.program),
                        status: 0,
                    });
                }
                _ => return Err(invalid_option(dialect, &options.program, argument)),
            }
            index += 1;
            continue;
        }
        let on = argument.starts_with('-');
        if !(on || argument.starts_with('+')) || argument.len() < 2 {
            break;
        }
        short_seen = true;
        for letter in argument[1..].chars() {
            match letter {
                'c' => command_string = on,
                's' => from_stdin = on,
                'o' => {
                    let value = arguments
                        .get(index + 1)
                        .filter(|value| !(value.starts_with('-') || value.starts_with('+')));
                    let Some(value) = value else {
                        // Without a name, the option lists the settings.
                        options.list_options = Some(on);
                        continue;
                    };
                    index += 1;
                    if !set_named_option(&mut options, value, on) {
                        return Err(format!(
                            "line 0: {}: {value}: invalid option name",
                            options.program
                        ));
                    }
                }
                'O' => {
                    index += 1;
                    let Some(value) = arguments.get(index) else {
                        return Err(missing_argument("-O"));
                    };
                    options.shopt.push((value.clone(), on));
                }
                other => {
                    if !apply_letter(&mut options, other, on) {
                        let text = format!("-{other}");
                        return Err(invalid_option(dialect, &options.program, &text));
                    }
                }
            }
        }
        index += 1;
    }
    let rest = arguments.get(index..).unwrap_or_default();
    let shell_name = options.program.clone();
    let mut request = if command_string {
        let Some(text) = rest.first() else {
            return Err(missing_argument("-c"));
        };
        let mut request = Request::command(dialect, text.clone());
        request.arg0 = shell_name;
        if let Some(name) = rest.get(1) {
            request.arg0.clone_from(name);
        }
        request.args = rest.get(2..).unwrap_or_default().to_vec();
        request
    } else if from_stdin || rest.is_empty() {
        let mut request = Request::command(dialect, String::new());
        request.source = Source::Stdin;
        request.arg0 = shell_name;
        request.args = rest.to_vec();
        request
    } else {
        let (script, script_args) = rest
            .split_first()
            .map_or((String::new(), Vec::new()), |(script, tail)| {
                (script.clone(), tail.to_vec())
            });
        Request::script(dialect, script, script_args)
    };
    request.options = options;
    Ok(CommandLine::Run(request))
}

#[cfg(test)]
mod tests {
    use super::{CommandLine, parse_command_line};
    use crate::dialect::Dialect;
    use crate::request::Source;

    fn strings(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| (*s).to_owned()).collect()
    }

    fn request(args: &[&str]) -> crate::request::Request {
        match parse_command_line(Dialect::Bash, "bash", &strings(args)).unwrap() {
            CommandLine::Run(request) => request,
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn reads_command_string_with_name_and_arguments() {
        let request = request(&["-c", "echo hi", "me", "a", "b"]);
        assert_eq!(request.source, Source::Command("echo hi".to_owned()));
        assert_eq!(request.arg0, "me");
        assert_eq!(request.args, ["a", "b"]);
    }

    #[test]
    fn reads_scripts_and_standard_input() {
        let request = request(&["script.sh", "x"]);
        assert!(matches!(request.source, Source::Script(_)));
        assert_eq!(request.arg0, "script.sh");
        assert_eq!(request.args, ["x"]);
        let request = request_stdin();
        assert_eq!(request.source, Source::Stdin);
    }

    fn request_stdin() -> crate::request::Request {
        request(&["-s", "p"])
    }

    #[test]
    fn reads_options_and_named_options() {
        let request = request(&[
            "-eux", "-o", "pipefail", "-O", "extglob", "+O", "nullglob", "-c", "x",
        ]);
        assert!(request.options.errexit && request.options.nounset && request.options.xtrace);
        assert!(request.options.pipefail);
        assert_eq!(
            request.options.shopt,
            [("extglob".to_owned(), true), ("nullglob".to_owned(), false)]
        );
    }

    #[test]
    fn reads_login_names_and_long_options() {
        let line =
            parse_command_line(Dialect::Bash, "-bash", &strings(&["--norc", "--posix"])).unwrap();
        let CommandLine::Run(request) = line else {
            panic!("expected a request")
        };
        assert!(request.options.login && request.options.posix);
        assert!(matches!(
            parse_command_line(Dialect::Bash, "bash", &strings(&["--version"])).unwrap(),
            CommandLine::Print { status: 0, .. }
        ));
    }

    #[test]
    fn rejects_long_options_after_short_ones() {
        let error =
            parse_command_line(Dialect::Bash, "bash", &strings(&["-i", "--norc"])).unwrap_err();
        assert!(error.starts_with("--: invalid option\nUsage:\tbash "));
    }

    #[test]
    fn lists_the_options_when_the_name_is_missing() {
        assert_eq!(request(&["-o"]).options.list_options, Some(true));
        assert_eq!(request(&["+o"]).options.list_options, Some(false));
        assert_eq!(request(&["-c", "x"]).options.list_options, None);
    }

    #[test]
    fn takes_the_shell_name_from_the_program() {
        let line = parse_command_line(Dialect::Bash, "-rbash", &strings(&["-c", "x"])).unwrap();
        let CommandLine::Run(request) = line else {
            panic!("expected a request")
        };
        assert_eq!(request.arg0, "rbash");
        assert_eq!(request.options.program, "rbash");
        assert!(request.options.login && request.options.restricted);
    }

    #[test]
    fn reports_errors() {
        assert!(parse_command_line(Dialect::Bash, "bash", &strings(&["-c"])).is_err());
        assert!(parse_command_line(Dialect::Bash, "bash", &strings(&["-Z"])).is_err());
        assert!(parse_command_line(Dialect::Bash, "bash", &strings(&["--nonesuch"])).is_err());
        assert!(parse_command_line(Dialect::Bash, "bash", &strings(&["-o", "nonesuch"])).is_err());
        assert!(parse_command_line(Dialect::Bash, "bash", &strings(&["-O"])).is_err());
    }

    #[test]
    fn double_dash_ends_the_options() {
        let request = request(&["--", "-x"]);
        assert!(matches!(request.source, Source::Script(_)));
        assert!(!request.options.xtrace);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
