// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cli::login
// Responsibility:   The executable as a shell: login shell, `-c`, `-i`, `-` and the name under which it was called.
// Dependencies:     app, args, commands, params, repl, shell
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The executable as a shell.
//!
//! Other programs call a shell in four ways, and `nurt` answers all of them:
//!
//! | Call | Meaning |
//! |---|---|
//! | `nurt -c "<program>" [name: value ...]` | Run one program and end, as `bash -c`. |
//! | `nurt -l`, `nurt --login`, a name that starts with `-` | A login shell: read the profile files, then the startup files. |
//! | `nurt -i` | An interactive session. |
//! | `nurt -`, `nurt` with a program on the standard input | Read the program from the standard input. |
//!
//! The options may be written in a group (`-lc`). A name that starts with a
//! dash is what `login`, `su -` and `sshd` give to the shell of an account for
//! a login session; a name of `sh`, `bash`, `dash` or `ash` marks the
//! executable as the stand-in for the shell of the system.
//!
//! `-c` runs the line in this order:
//!
//! 1. a *protocol command* (`git-upload-pack`, `scp -t`, `rsync --server`,
//!    `sftp-server`) starts its program with the standard streams of the
//!    shell, so `scp`, `rsync` and `git` over `ssh` work with an account whose
//!    shell is `nurt`;
//! 2. the engine checks the line: a program of the language, or text in bash
//!    notation that the correction translates, is run and reported;
//! 3. a simple command that the engine does not know starts its program
//!    without a shell with the standard streams of the shell;
//! 4. other shell text goes to [`crate::shell::compat`].
//!
//! No step starts `/bin/sh`.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime};

use nurt_contracts::envelope::{Request, RequestOptions};

use crate::app::{CliError, Context, EngineSource, Io};
use crate::commands;
use crate::exit;
use crate::params;
use crate::repl;
use crate::shell::command;
use crate::shell::compat::{self, Dialect};
use crate::shell::persist::{self, Saved};
use crate::shell::posix;

/// The options of the shell entry.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ShellOptions {
    /// Login shell: `-l`, `--login` or a name that starts with `-`.
    pub login: bool,
    /// Interactive session: `-i`.
    pub interactive: bool,
    /// The line of `-c`.
    pub command: Option<String>,
    /// The program is read from the standard input: `-`.
    pub stdin: bool,
    /// The executable stands in for the shell of the system: `--posix`.
    pub posix: bool,
    /// The arguments after the options and after the line of `-c`.
    pub rest: Vec<String>,
}

/// Reads the arguments of the shell entry.
///
/// # Errors
///
/// Returns a usage error for `-c` without a line.
pub fn parse(args: &[String]) -> Result<ShellOptions, CliError> {
    let mut options = ShellOptions::default();
    let mut index = 0;
    let mut wants_command = false;
    while let Some(argument) = args.get(index) {
        match argument.as_str() {
            "--login" => options.login = true,
            "--posix" => options.posix = true,
            "-" => {
                options.stdin = true;
                index += 1;
                break;
            }
            "--" => {
                index += 1;
                break;
            }
            group if group.starts_with('-') && !group.starts_with("--") && group.len() > 1 => {
                for letter in group[1..].chars() {
                    match letter {
                        'l' => options.login = true,
                        'i' => options.interactive = true,
                        'c' => wants_command = true,
                        other => {
                            return Err(CliError::Usage(format!(
                                "unknown shell option `-{other}`"
                            )));
                        }
                    }
                }
            }
            _ => break,
        }
        index += 1;
    }
    let mut rest = args.get(index..).unwrap_or_default().to_vec();
    if wants_command {
        if rest.is_empty() {
            return Err(CliError::Usage("`-c` needs a program".to_owned()));
        }
        options.command = Some(rest.remove(0));
    }
    options.rest = rest;
    Ok(options)
}

/// The arguments with which the executable runs when it was started under
/// `program`: a name that starts with `-` adds `--login`, a name of a shell
/// of the system adds `--posix`.
#[must_use]
pub fn entry_arguments(program: &str, args: Vec<OsString>) -> Vec<OsString> {
    let name = program.rsplit(['/', '\\']).next().unwrap_or(program);
    let mut entry = Vec::with_capacity(args.len() + 2);
    if name.starts_with('-') {
        entry.push(OsString::from("--login"));
    }
    if Dialect::of_program(program) == Dialect::Posix {
        entry.push(OsString::from("--posix"));
    }
    entry.extend(args);
    entry
}

/// Runs the shell entry.
///
/// # Errors
///
/// Returns the reason the line did not complete.
pub fn run(args: &[String], io: &mut Io<'_>, source: &dyn EngineSource) -> Result<u8, CliError> {
    let options = parse(args)?;
    if let Some(line) = &options.command {
        return run_line(line, &options, io, source);
    }
    if let Some(file) = options.rest.first() {
        return run_file(file, &options, io, source);
    }
    if options.stdin || !(options.interactive || io.terminal.is_interactive()) {
        return commands::run_subcommand("script", &["-".to_owned()], io, source);
    }
    repl::run_shell(options.login, io, source)
}

/// Runs the file named after the options: a program file of the language, or
/// a shell script when the executable stands in for the shell of the system.
fn run_file(
    file: &str,
    options: &ShellOptions,
    io: &mut Io<'_>,
    source: &dyn EngineSource,
) -> Result<u8, CliError> {
    let is_program = std::path::Path::new(file)
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("nurt"));
    if options.posix && !is_program {
        return compat::run_script(file);
    }
    commands::run_subcommand("run", &options.rest, io, source)
}

/// What the calls of `-c` of one session share: the file of the session in
/// the state directory.
struct Persistence {
    state: PathBuf,
    id: String,
    ttl: Duration,
}

impl Persistence {
    /// The persistence of the session named by `session.id`, when the session
    /// has a name and the engine has a state directory.
    fn open(context: &Context) -> Option<Self> {
        let config = context.engine.config();
        let id = config.session.id.clone().filter(|id| !id.is_empty())?;
        let state = context.engine.state_dir()?.root().to_path_buf();
        Some(Self {
            state,
            id,
            ttl: config.session.ttl.as_std(),
        })
    }

    /// Loads the saved state of the login.
    fn load(&self) -> Saved {
        persist::load(&self.state, &self.id, self.ttl, SystemTime::now())
    }

    /// Saves the state of the login.
    fn save(&self, saved: &Saved) -> Result<(), CliError> {
        persist::save(&self.state, &self.id, saved).map_err(CliError::Failure)
    }
}

/// The directory that relative paths of the line are resolved against: the
/// directory of the session when it exists, else the directory of the process.
fn base_of(saved: &Saved) -> Option<String> {
    saved
        .base
        .clone()
        .filter(|base| Path::new(base).is_dir())
        .or_else(|| {
            std::env::current_dir()
                .ok()
                .map(|directory| directory.display().to_string())
        })
        .filter(|base| nurt_contracts::envelope::is_absolute_path(base))
}

/// Whether the line is a word of the shell that changes the state of the
/// session: `cd`, `export`, `unset`, `alias`, `source`, or a habit of another
/// shell that the shell translates into one of them.
fn is_session_line(line: &str) -> bool {
    let first = line.split_whitespace().next().unwrap_or_default();
    first == "cd" || command::parse(line).is_some() || repl::habit(line).is_some()
}

/// Runs the line of `-c`. With a session name (`NURT_SESSION`) the base
/// directory, the variables, the aliases and the functions that earlier calls
/// made are in force, and the changes of this call are kept for the next one.
fn run_line(
    line: &str,
    options: &ShellOptions,
    io: &mut Io<'_>,
    source: &dyn EngineSource,
) -> Result<u8, CliError> {
    let simple = posix::simple_command(line);
    if let Some(words) = simple.as_deref()
        && posix::is_protocol_command(words)
    {
        return start_program(words, &BTreeMap::new(), None);
    }
    let context = Context::open(io.terminal, source)?;
    let persistence = Persistence::open(&context);
    let saved = persistence
        .as_ref()
        .map(Persistence::load)
        .unwrap_or_default();
    if is_session_line(line) {
        return run_session_line(line, &context, persistence.as_ref(), &saved, io);
    }
    // A line of `-c` ends with the process, so `exec` may replace it.
    nurt_core::allow_replacement();
    let code = run_other_line(line, options, simple, &context, &saved, io);
    if let Some(store) = &persistence
        && saved != Saved::default()
    {
        store.save(&saved)?;
    }
    let succeeded = matches!(code, Ok(status) if status == exit::SUCCESS);
    match nurt_core::take_replacement() {
        Some(replacement) if succeeded => {
            io.out.flush()?;
            drop(persistence);
            drop(context);
            commands::replace_process(replacement)
        }
        Some(replacement) => {
            writeln!(
                io.err,
                "nurt: `exec` of {} is skipped because the line failed",
                replacement.program().display()
            )?;
            code
        }
        None => code,
    }
}

/// Runs a word of the shell on the state of the session and keeps the result.
fn run_session_line(
    line: &str,
    context: &Context,
    persistence: Option<&Persistence>,
    saved: &Saved,
    io: &mut Io<'_>,
) -> Result<u8, CliError> {
    let mut session = repl::Session::new(&context.engine, context.out_style)
        .with_base(base_of(saved).map(PathBuf::from));
    session.restore(saved);
    let code = session.run_once(line, &mut *io.out, &mut *io.err)?;
    match persistence {
        Some(store) => store.save(&session.snapshot())?,
        None if changes_state(line) => writeln!(
            io.err,
            "nurt: the change lasts only for this call; set NURT_SESSION to keep it"
        )?,
        None => {}
    }
    Ok(code)
}

/// Whether the line is `cd`, `export` or `unset`, whose effect a later call
/// needs.
fn changes_state(line: &str) -> bool {
    matches!(
        line.split_whitespace().next(),
        Some("cd" | "export" | "unset")
    )
}

/// Runs a line that is not a word of the shell, in the order described in
/// the module documentation, from step 2.
fn run_other_line(
    line: &str,
    options: &ShellOptions,
    simple: Option<Vec<String>>,
    context: &Context,
    saved: &Saved,
    io: &mut Io<'_>,
) -> Result<u8, CliError> {
    let base = base_of(saved);
    let request = line_request(line, options, base.clone())?;
    if context.engine.check(&request).is_ok() {
        return commands::run_in(context, &request, None, io);
    }
    if let Some(words) = simple
        && (words.first().is_some_and(|word| posix::is_program(word))
            || posix::looks_like_shell_text(line))
    {
        return start_program(&words, &saved.env, base.as_deref().map(Path::new));
    }
    if posix::looks_like_shell_text(line) || options.posix {
        return compat::run_unhandled(line);
    }
    commands::run_in(context, &request, None, io)
}

/// The request for a line of `-c`: the program, `base` as the base of
/// relative paths and the parameters given after the line.
fn line_request(
    line: &str,
    options: &ShellOptions,
    base: Option<String>,
) -> Result<Request, CliError> {
    let mut request = Request::program(line.to_owned()).with_options(RequestOptions {
        base,
        ..RequestOptions::default()
    });
    request.params = params::from_words(&options.rest)?;
    Ok(request)
}

/// Starts the program of the first word with the other words as arguments,
/// without a shell and with the standard streams of this process, and returns
/// its exit code. The program gets the variables `env` besides those of this
/// process and starts in `directory` when given.
///
/// # Errors
///
/// Returns the reason the program could not be started.
pub fn start_program(
    words: &[String],
    env: &BTreeMap<String, String>,
    directory: Option<&Path>,
) -> Result<u8, CliError> {
    let Some((program, arguments)) = words.split_first() else {
        return Err(CliError::Usage("there is no program to start".to_owned()));
    };
    let mut command = Command::new(program);
    command.args(arguments).envs(env);
    if let Some(directory) = directory {
        command.current_dir(directory);
    }
    let status = command
        .status()
        .map_err(|error| CliError::Failure(format!("cannot start `{program}`: {error}")))?;
    Ok(exit_code(status))
}

/// The exit code of a finished program: its code, or 128 plus the number of
/// the signal that ended it.
fn exit_code(status: std::process::ExitStatus) -> u8 {
    if let Some(code) = status.code() {
        return u8::try_from(code & 0xff).unwrap_or(exit::FAILURE);
    }
    signal_code(status).unwrap_or(exit::FAILURE)
}

/// Returns the signal code of the exit status.
#[cfg(unix)]
fn signal_code(status: std::process::ExitStatus) -> Option<u8> {
    use std::os::unix::process::ExitStatusExt;

    status
        .signal()
        .and_then(|signal| u8::try_from(128 + signal).ok())
}

/// Returns none because signals are not available on this platform.
#[cfg(not(unix))]
fn signal_code(status: std::process::ExitStatus) -> Option<u8> {
    let _ = status;
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Splits the text into words.
    fn words(text: &str) -> Vec<String> {
        text.split_whitespace().map(str::to_owned).collect()
    }

    /// Covers the case: a line follows the option c.
    #[test]
    fn a_line_follows_the_option_c() {
        let options =
            parse(&["-c".to_owned(), "list \"/a\"".to_owned(), "dry".to_owned()]).unwrap();
        assert_eq!(options.command.as_deref(), Some("list \"/a\""));
        assert_eq!(options.rest, ["dry"]);
        assert!(!options.login && !options.interactive && !options.stdin);
    }

    /// Covers the case: options may be grouped and repeated.
    #[test]
    fn options_may_be_grouped_and_repeated() {
        let options = parse(&words("-lc x")).unwrap();
        assert!(options.login);
        assert_eq!(options.command.as_deref(), Some("x"));
        let options = parse(&words("--login -i --posix")).unwrap();
        assert!(options.login && options.interactive && options.posix);
        assert_eq!(options.command, None);
    }

    /// Covers the case: a dash reads the standard input.
    #[test]
    fn a_dash_reads_the_standard_input() {
        let options = parse(&words("-")).unwrap();
        assert!(options.stdin);
        let options = parse(&words("-l - extra")).unwrap();
        assert!(options.login && options.stdin);
        assert_eq!(options.rest, ["extra"]);
    }

    /// Covers the case: the first operand ends the options.
    #[test]
    fn the_first_operand_ends_the_options() {
        let options = parse(&words("-l build.nurt dry -c")).unwrap();
        assert!(options.login);
        assert_eq!(options.rest, ["build.nurt", "dry", "-c"]);
        assert_eq!(options.command, None);
    }

    /// Covers the case: the option c without a line is a usage error.
    #[test]
    fn the_option_c_without_a_line_is_a_usage_error() {
        assert!(matches!(parse(&words("-c")), Err(CliError::Usage(_))));
        assert!(matches!(parse(&words("-lx")), Err(CliError::Usage(_))));
    }

    /// Covers the case: the name of the program adds options.
    #[test]
    fn the_name_of_the_program_adds_options() {
        let entry = |program: &str, args: &[&str]| -> Vec<String> {
            entry_arguments(program, args.iter().map(OsString::from).collect())
                .into_iter()
                .map(|argument| argument.to_string_lossy().into_owned())
                .collect()
        };
        assert_eq!(entry("nurt", &["-c", "x"]), ["-c", "x"]);
        assert_eq!(entry("-nurt", &[]), ["--login"]);
        assert_eq!(
            entry("/usr/bin/-nurt", &["-c", "x"]),
            ["--login", "-c", "x"]
        );
        assert_eq!(entry("/bin/sh", &["-c", "x"]), ["--posix", "-c", "x"]);
        assert_eq!(entry("-bash", &[]), ["--login", "--posix"]);
    }

    /// Covers the case: a program is started without a shell and its code is returned.
    #[cfg(unix)]
    #[test]
    fn a_program_is_started_without_a_shell_and_its_code_is_returned() {
        let none = BTreeMap::new();
        assert_eq!(start_program(&words("true"), &none, None), Ok(0));
        assert_eq!(start_program(&words("false"), &none, None), Ok(1));
        assert!(matches!(
            start_program(&words("nurt-no-such-program-xyz"), &none, None),
            Err(CliError::Failure(_))
        ));
        assert!(matches!(
            start_program(&[], &none, None),
            Err(CliError::Usage(_))
        ));
    }

    /// Covers the case: a program gets the variables and the directory of the session.
    #[cfg(unix)]
    #[test]
    fn a_program_gets_the_variables_and_the_directory_of_the_session() {
        let work = tempfile::tempdir().unwrap();
        let env = BTreeMap::from([("NURT_TEST_FLAG".to_owned(), "set".to_owned())]);
        assert_eq!(
            start_program(&words("test -n $NURT_TEST_FLAG"), &env, Some(work.path())),
            Ok(0)
        );
    }

    /// Covers the case: the base directory is the one of the session when it exists.
    #[test]
    fn the_base_directory_is_the_one_of_the_session_when_it_exists() {
        let work = tempfile::tempdir().unwrap();
        let saved = Saved {
            base: Some(work.path().display().to_string()),
            ..Saved::default()
        };
        assert_eq!(base_of(&saved), Some(work.path().display().to_string()));
        let missing = Saved {
            base: Some(work.path().join("gone").display().to_string()),
            ..Saved::default()
        };
        assert_eq!(
            base_of(&missing),
            std::env::current_dir()
                .ok()
                .map(|directory| directory.display().to_string())
        );
    }

    /// Covers the case: words of the shell and habits are session lines.
    #[test]
    fn words_of_the_shell_and_habits_are_session_lines() {
        for line in [
            "cd /srv",
            "export A=1",
            "unset A",
            "alias ll = \"list\"",
            "source \"/x\"",
            "set -o vi",
        ] {
            assert!(is_session_line(line), "{line}");
        }
        for line in ["list \"/srv\"", "ls -la", "git status"] {
            assert!(!is_session_line(line), "{line}");
        }
        assert!(changes_state("cd /x"));
        assert!(!changes_state("alias a = \"b\""));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
