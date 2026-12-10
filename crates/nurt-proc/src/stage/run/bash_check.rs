// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-proc::stage::run::bash_check
// Responsibility:   Refusal of a command of `run` and `exec` that starts bash, unless `run.allow_bash` allows it.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Refusal of a command of `run` and `exec` that starts bash, unless the key
//! `run.allow_bash` of the configuration allows it.
//!
//! A command starts bash when its program is bash (`bash`, `rbash`, a path
//! that ends in one of them, with or without `.exe`), when a program that
//! starts another program (`nohup`, `setsid`, `env`, `timeout`, `sudo`,
//! `xargs` and the others of [`LAUNCHERS`]) has bash among its arguments, when
//! `find` runs bash with `-exec`, `-execdir`, `-ok` or `-okdir`, and when a
//! shell or a program that takes a command line (`sh -c`, `su -c`,
//! `script -c`, `watch`) has bash as a word of that line. The parameter
//! `shell: "bash"` of `run` gives a command whose program is bash, so it is
//! refused the same way. Other shells are not refused.

use nurt_contracts::error::{Error, ErrorCode, Result};

/// Names of the bash executable, compared without the extension `.exe` and
/// without case.
const BASH_NAMES: &[&str] = &["bash", "rbash"];

/// Programs that start the program given among their arguments.
const LAUNCHERS: &[&str] = &[
    "nohup",
    "setsid",
    "env",
    "timeout",
    "nice",
    "ionice",
    "stdbuf",
    "time",
    "sudo",
    "doas",
    "xargs",
    "flock",
    "chrt",
    "taskset",
    "nsenter",
    "unshare",
    "systemd-run",
    "runuser",
    "chroot",
    "strace",
    "ltrace",
    "valgrind",
    "firejail",
    "busybox",
    "sshpass",
    "parallel",
    "caffeinate",
    "start-stop-daemon",
];

/// Programs that take a command line as the argument of `-c` or as their
/// arguments, and start it with a shell.
const LINE_RUNNERS: &[&str] = &[
    "sh", "dash", "zsh", "ksh", "mksh", "ash", "su", "script", "watch",
];

/// Options of `find` that run the program that follows them.
const FIND_ACTIONS: &[&str] = &["-exec", "-execdir", "-ok", "-okdir"];

/// Refuses `command` when it starts bash and `allowed` is false.
///
/// # Errors
///
/// Fails with `E_UNSUPPORTED` and the problem `bash_disconnected` when the
/// command starts bash and the key `run.allow_bash` is false.
pub(crate) fn refuse_bash(command: &[String], allowed: bool) -> Result<()> {
    if allowed || !starts_bash(command) {
        return Ok(());
    }
    Err(Error::new(
        ErrorCode::Unsupported,
        "bash is disconnected from Nurt (`run.allow_bash = false`) and the command starts it; start the program directly with run [\"program\", \"argument\"] or use a command of Nurt",
    )
    .with_problem("bash_disconnected")
    .with_fix("run.allow_bash"))
}

/// Returns whether `command` starts bash.
pub(crate) fn starts_bash(command: &[String]) -> bool {
    let Some((program, args)) = command.split_first() else {
        return false;
    };
    let name = program_name(program);
    if is_bash(&name) {
        return true;
    }
    if LAUNCHERS.contains(&name.as_str()) {
        return args
            .iter()
            .any(|arg| is_bash(&program_name(arg)) || line_has_bash(arg));
    }
    if name == "find" {
        return args.windows(2).any(|pair| {
            matches!(pair, [action, program]
                if FIND_ACTIONS.contains(&action.as_str()) && is_bash(&program_name(program)))
        });
    }
    if LINE_RUNNERS.contains(&name.as_str()) {
        return args.iter().any(|arg| line_has_bash(arg));
    }
    false
}

/// Returns whether a command line given as one text has bash among its words.
fn line_has_bash(line: &str) -> bool {
    line.split(|c: char| c.is_whitespace() || ";|&()`'\"{}<>".contains(c))
        .filter(|word| !word.is_empty())
        .any(|word| is_bash(&program_name(word)))
}

/// Returns whether the program name is a name of bash.
fn is_bash(name: &str) -> bool {
    BASH_NAMES.contains(&name)
}

/// The file name of a program without the directory, without the extension
/// `.exe` and in lower case.
fn program_name(program: &str) -> String {
    let file = program.rsplit(['/', '\\']).next().unwrap_or(program);
    let lower = file.to_ascii_lowercase();
    match lower.strip_suffix(".exe") {
        Some(stem) => stem.to_owned(),
        None => lower,
    }
}

#[cfg(test)]
mod tests {
    use super::{refuse_bash, starts_bash};

    /// Builds a command from words.
    fn command(words: &[&str]) -> Vec<String> {
        words.iter().map(|word| (*word).to_owned()).collect()
    }

    /// Bash given by name, by path or with `.exe` is found.
    #[test]
    fn finds_bash_as_the_program() {
        for program in [
            "bash",
            "/bin/bash",
            "/usr/local/bin/bash",
            "C:\\Git\\bin\\bash.exe",
            "BASH.EXE",
            "rbash",
        ] {
            assert!(starts_bash(&command(&[program, "-c", "ls"])), "{program}");
        }
    }

    /// Bash started by another program is found.
    #[test]
    fn finds_bash_behind_a_launcher() {
        assert!(starts_bash(&command(&["nohup", "bash", "script.sh"])));
        assert!(starts_bash(&command(&[
            "setsid",
            "nohup",
            "/bin/bash",
            "x.sh"
        ])));
        assert!(starts_bash(&command(&["env", "A=1", "bash", "-c", "ls"])));
        assert!(starts_bash(&command(&["timeout", "10", "bash", "x.sh"])));
        assert!(starts_bash(&command(&[
            "xargs", "-I{}", "bash", "-c", "echo {}"
        ])));
        assert!(starts_bash(&command(&[
            "find", ".", "-exec", "bash", "-c", "ls", ";"
        ])));
    }

    /// A shell line that starts bash is found.
    #[test]
    fn finds_bash_in_a_command_line() {
        assert!(starts_bash(&command(&["sh", "-c", "bash x.sh"])));
        assert!(starts_bash(&command(&[
            "sh",
            "-c",
            "cd /tmp && /usr/bin/bash -c ls"
        ])));
        assert!(starts_bash(&command(&["su", "-c", "bash x.sh", "user"])));
        assert!(starts_bash(&command(&[
            "sudo",
            "sh",
            "-c",
            "nohup bash x &"
        ])));
    }

    /// Other programs and other shells are not refused.
    #[test]
    fn leaves_other_programs() {
        assert!(!starts_bash(&command(&["git", "status"])));
        assert!(!starts_bash(&command(&["sh", "-c", "ls -l"])));
        assert!(!starts_bash(&command(&["zsh", "-c", "echo"])));
        assert!(!starts_bash(&command(&["pwsh", "-Command", "Get-Date"])));
        assert!(!starts_bash(&command(&["grep", "bash", "file.txt"])));
        assert!(!starts_bash(&command(&["bashful"])));
        assert!(!starts_bash(&command(&[])));
    }

    /// The key `run.allow_bash` lets bash run.
    #[test]
    fn the_configuration_allows_bash() {
        assert!(refuse_bash(&command(&["bash", "-c", "ls"]), true).is_ok());
        let error = refuse_bash(&command(&["bash", "-c", "ls"]), false).unwrap_err();
        assert_eq!(error.code(), nurt_contracts::error::ErrorCode::Unsupported);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
