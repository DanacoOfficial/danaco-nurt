// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-shcompat::cli
// Responsibility:   Reading of the command line of the shell into a request.
// Dependencies:     dialect, request
// Author:           Danaco Official
// Version:          0.1.9, 2026-12-08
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

fn version_text(dialect: Dialect) -> String {
    match dialect {
        Dialect::Bash => format!(
            "GNU bash, version 5.3.9(1)-release ({}-pc-linux-gnu)\nCopyright (C) 2026 Danaco Holding Group Sp. z o.o.\n",
            std::env::consts::ARCH
        ),
        Dialect::Sh => "sh (Danaco Nurt)\n".to_owned(),
    }
}

fn help_text(dialect: Dialect, program: &str) -> String {
    let name = if program.is_empty() {
        dialect.as_str()
    } else {
        program
    };
    format!(
        "Usage:\t{name} [option] ... [script-file [argument ...]]\n\t{name} [option] ... -c command [name [argument ...]]\n\t{name} [option] ... -s [argument ...]\n"
    )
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
        "braceexpand"
        | "emacs"
        | "hashall"
        | "histexpand"
        | "history"
        | "ignoreeof"
        | "interactive-comments"
        | "keyword"
        | "monitor"
        | "notify"
        | "nolog"
        | "onecmd"
        | "physical"
        | "privileged"
        | "vi"
        | "errtrace"
        | "functrace" => {}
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
    let mut options = ShellOptions {
        login: program
            .rsplit('/')
            .next()
            .is_some_and(|base| base.starts_with('-')),
        restricted: program
            .rsplit('/')
            .next()
            .is_some_and(|base| base.trim_start_matches('-') == "rbash"),
        ..ShellOptions::default()
    };
    let mut command_string = false;
    let mut from_stdin = false;
    let mut index = 0;
    while let Some(argument) = arguments.get(index) {
        if argument == "--" || argument == "-" {
            index += 1;
            break;
        }
        if let Some(long) = argument.strip_prefix("--") {
            match long {
                "login" => options.login = true,
                "posix" => options.posix = true,
                "verbose" => options.verbose = true,
                "norc" => options.no_rc = true,
                "noprofile" => options.no_profile = true,
                "restricted" => options.restricted = true,
                "noediting" | "debugger" | "dump-strings" | "dump-po-strings"
                | "rpm-requires" => {}
                "rcfile" | "init-file" => {
                    index += 1;
                    options.rcfile = arguments.get(index).map(std::path::PathBuf::from);
                }
                "version" => {
                    return Ok(CommandLine::Print {
                        text: version_text(dialect),
                        status: 0,
                    });
                }
                "help" => {
                    return Ok(CommandLine::Print {
                        text: help_text(dialect, program),
                        status: 0,
                    });
                }
                _ => return Err(format!("--{long}: invalid option")),
            }
            index += 1;
            continue;
        }
        let on = argument.starts_with('-');
        if !(on || argument.starts_with('+')) || argument.len() < 2 {
            break;
        }
        for letter in argument[1..].chars() {
            match letter {
                'c' => command_string = on,
                's' => from_stdin = on,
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
                'r' if on => options.restricted = true,
                'b' | 'h' | 'm' | 'B' | 'H' | 'P' | 'T' | 'E' | 'p' | 't' | 'k' | 'r' | 'D' => {}
                'o' => {
                    index += 1;
                    let Some(name) = arguments.get(index) else {
                        return Err("-o: option requires an argument".to_owned());
                    };
                    if !set_named_option(&mut options, name, on) {
                        return Err(format!("{name}: invalid option name"));
                    }
                }
                'O' => {
                    index += 1;
                    let Some(name) = arguments.get(index) else {
                        return Err("-O: option requires an argument".to_owned());
                    };
                    options.shopt.push((name.clone(), on));
                }
                other => return Err(format!("-{other}: invalid option")),
            }
        }
        index += 1;
    }
    let rest = arguments.get(index..).unwrap_or_default();
    let shell_name = dialect.as_str().to_owned();
    let mut request = if command_string {
        let Some(text) = rest.first() else {
            return Err("-c: option requires an argument".to_owned());
        };
        let mut request = Request::command(dialect, text.clone());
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
        Request::script(dialect, rest[0].clone(), rest[1..].to_vec())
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
