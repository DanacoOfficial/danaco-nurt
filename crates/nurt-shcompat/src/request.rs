// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-shcompat::request
// Responsibility:   The request to run shell text and the outcome of the run.
// Dependencies:     dialect
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The request to run shell text and the outcome of the run.

use std::path::PathBuf;

use crate::dialect::Dialect;

/// Text that the interpreter runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    /// A command line, as given to `-c`.
    Command(String),
    /// A script file; `$0` is the path as given.
    Script(PathBuf),
    /// Commands read from standard input, as with `-s`.
    Stdin,
}

/// Initial state of the options of a shell, as set by the command line options
/// `-e -u -x -f -C -n -v -a` and `-o NAME`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "each field is one independent option of the shell"
)]
pub struct ShellOptions {
    /// `set -e`: exit when a command fails.
    pub errexit: bool,
    /// `set -u`: expanding an unset variable is an error.
    pub nounset: bool,
    /// `set -x`: print each command before it runs.
    pub xtrace: bool,
    /// `set -f`: disable pathname expansion.
    pub noglob: bool,
    /// `set -C`: `>` does not overwrite an existing regular file.
    pub noclobber: bool,
    /// `set -n`: read commands without running them.
    pub noexec: bool,
    /// `set -v`: print each line as it is read.
    pub verbose: bool,
    /// `set -a`: export every variable that is assigned.
    pub allexport: bool,
    /// `set -o pipefail`: a pipeline fails when any command of it fails.
    pub pipefail: bool,
    /// `set -o posix`: bash follows the POSIX behaviour; `Sh` always does.
    pub posix: bool,
    /// The shell is interactive (`-i`).
    pub interactive: bool,
    /// The shell is a login shell (`-l`, `--login` or a leading `-` in `argv[0]`).
    pub login: bool,
    /// `shopt` options set from the command line with `-O`, in order; the flag
    /// is `false` for `+O`.
    pub shopt: Vec<(String, bool)>,
    /// `--noprofile`: a login shell does not read the profile files.
    pub no_profile: bool,
    /// `--norc`: an interactive shell does not read the startup file.
    pub no_rc: bool,
    /// `--rcfile FILE`: the startup file of an interactive shell.
    pub rcfile: Option<PathBuf>,
    /// `-r`, `--restricted` or the name `rbash`: the shell is restricted.
    pub restricted: bool,
    /// `set -k`: assignments anywhere in a command become part of its environment.
    pub keyword: bool,
    /// `set -p`: the shell is privileged.
    pub privileged: bool,
    /// `set -E`: the `ERR` trap is inherited by functions and substitutions.
    pub errtrace: bool,
    /// `set -T`: the `DEBUG` and `RETURN` traps are inherited.
    pub functrace: bool,
    /// `set -t`: exit after one command.
    pub onecmd: bool,
    /// `set -P`: `cd` and `pwd` resolve symbolic links.
    pub physical: bool,
    /// `set -b`: report the end of background jobs at once.
    pub notify: bool,
    /// `set -m`: job control is on.
    pub monitor: bool,
    /// `set -H`: history expansion is on.
    pub histexpand: bool,
    /// `-B` or `+B`: brace expansion is on or off; the default when `None`.
    pub braceexpand: Option<bool>,
    /// `-h` or `+h`: command lookups are remembered or not; the default when `None`.
    pub hashall: Option<bool>,
    /// `-o` or `+o` without a name: the options are listed in the format of
    /// `set -o` (`true`) or of `set +o` (`false`) before the commands run.
    pub list_options: Option<bool>,
    /// The name that the shell was started as, without a leading `-`: the
    /// first part of its messages and the base of `$BASH`.
    pub program: String,
}

/// A request to run shell text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    /// Dialect of the text.
    pub dialect: Dialect,
    /// The text to run.
    pub source: Source,
    /// Value of `$0`; for [`Source::Script`] it is the script path when empty.
    pub arg0: String,
    /// Positional parameters `$1`, `$2`, ...
    pub args: Vec<String>,
    /// Working directory; the working directory of the caller when `None`.
    pub cwd: Option<PathBuf>,
    /// Environment of the shell; the environment of the caller when `None`.
    pub env: Option<Vec<(String, String)>>,
    /// Bytes for standard input; the standard input of the caller when `None`.
    pub stdin: Option<Vec<u8>>,
    /// Initial options.
    pub options: ShellOptions,
    /// The program that `execute` starts; the running executable when `None`.
    pub executable: Option<PathBuf>,
}

impl Request {
    /// Creates a request that runs `command` as `-c` would, with no arguments, the
    /// working directory and the environment of the caller and default options.
    #[must_use]
    pub fn command(dialect: Dialect, command: impl Into<String>) -> Self {
        Self {
            dialect,
            source: Source::Command(command.into()),
            arg0: dialect.as_str().to_owned(),
            args: Vec::new(),
            cwd: None,
            env: None,
            stdin: None,
            options: ShellOptions::default(),
            executable: None,
        }
    }

    /// Creates a request that runs the script file `path` with `args`.
    #[must_use]
    pub fn script(dialect: Dialect, path: impl Into<PathBuf>, args: Vec<String>) -> Self {
        let path = path.into();
        Self {
            dialect,
            arg0: path.to_string_lossy().into_owned(),
            source: Source::Script(path),
            args,
            cwd: None,
            env: None,
            stdin: None,
            options: ShellOptions::default(),
            executable: None,
        }
    }
}

/// Result of a run that captured its output.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outcome {
    /// Exit status of the shell: the value of `$?` at exit, or 128 plus the
    /// number of the signal that ended it.
    pub status: i32,
    /// Bytes written to standard output.
    pub stdout: Vec<u8>,
    /// Bytes written to standard error.
    pub stderr: Vec<u8>,
    /// Dialect that ran the text.
    pub dialect: Dialect,
}

impl Outcome {
    /// Returns the note that a report carries for this run: `compat: sh` or
    /// `compat: bash`.
    #[must_use]
    pub const fn compat_label(&self) -> &'static str {
        self.dialect.compat_label()
    }
}

#[cfg(test)]
mod tests {
    use super::{Request, Source};
    use crate::dialect::Dialect;

    /// Covers the case: command request names the dialect as arg0.
    #[test]
    fn command_request_names_the_dialect_as_arg0() {
        let request = Request::command(Dialect::Bash, "echo hi");
        assert_eq!(request.arg0, "bash");
        assert_eq!(request.source, Source::Command("echo hi".to_owned()));
        assert!(request.args.is_empty());
    }

    /// Covers the case: script request uses the path as arg0.
    #[test]
    fn script_request_uses_the_path_as_arg0() {
        let request = Request::script(Dialect::Sh, "/home/user/run.sh", vec!["a".to_owned()]);
        assert_eq!(request.arg0, "/home/user/run.sh");
        assert_eq!(request.args, ["a"]);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
