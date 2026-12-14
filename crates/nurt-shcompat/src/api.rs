// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-shcompat::api
// Responsibility:   The functions that run a request: in this process and in a new process.
// Dependencies:     request, runtime
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The functions that run a request: in this process and in a new process.

use std::io::{self, Write};
use std::process::{Command, Stdio};

use crate::request::{Outcome, Request, ShellOptions, Source};

/// Runs the request in the current process, on its standard descriptors, and
/// returns the exit status.
///
/// The interpreter changes the working directory, the descriptors and the
/// handling of signals of the process, and it forks. The caller must be
/// single-threaded and must end the process with the status after the call.
/// The interpreter needs a Unix system; elsewhere the call prints a message
/// and returns 1.
#[must_use]
pub fn execute_in_process(request: &Request) -> i32 {
    #[cfg(unix)]
    {
        crate::runtime::entry::run_request(request)
    }
    #[cfg(not(unix))]
    {
        let _ = request;
        let _ = io::stderr().write_all(b"the shell interpreter needs a Unix system\n");
        1
    }
}

/// Adds the options of the request to the command line of the shell. Bash reads
/// the long options only before the short ones, so they come first.
fn push_options(command: &mut Command, options: &ShellOptions) {
    if options.no_profile {
        command.arg("--noprofile");
    }
    if options.no_rc {
        command.arg("--norc");
    }
    if let Some(file) = &options.rcfile {
        command.arg("--rcfile").arg(file);
    }
    for (on, flag) in [
        (options.errexit, "-e"),
        (options.nounset, "-u"),
        (options.xtrace, "-x"),
        (options.noglob, "-f"),
        (options.noclobber, "-C"),
        (options.noexec, "-n"),
        (options.verbose, "-v"),
        (options.allexport, "-a"),
        (options.interactive, "-i"),
        (options.login, "-l"),
    ] {
        if on {
            command.arg(flag);
        }
    }
    if options.pipefail {
        command.arg("-o").arg("pipefail");
    }
    if options.posix {
        command.arg("-o").arg("posix");
    }
    for (name, on) in &options.shopt {
        command.arg(if *on { "-O" } else { "+O" }).arg(name);
    }
}

/// Returns the exit code of the status, including the code of the signal.
#[cfg(unix)]
fn exit_code(status: std::process::ExitStatus) -> i32 {
    use std::os::unix::process::ExitStatusExt;
    status
        .code()
        .unwrap_or_else(|| 128 + status.signal().unwrap_or(0))
}

/// Returns the exit code of the status or one when it is missing.
#[cfg(not(unix))]
fn exit_code(status: std::process::ExitStatus) -> i32 {
    status.code().unwrap_or(1)
}

/// Runs the request in a new process of the Nurt executable, which starts as
/// the shell of the dialect (`nurt sh` or `nurt bash`), and captures its output.
///
/// The call is safe in a process with threads, because it forks nothing. The
/// executable is [`Request::executable`] or the running executable.
///
/// # Errors
///
/// Returns the error of the system when the process cannot be started or its
/// output cannot be read.
pub fn execute(request: &Request) -> io::Result<Outcome> {
    let executable = match &request.executable {
        Some(path) => path.clone(),
        None => std::env::current_exe()?,
    };
    let mut command = Command::new(executable);
    command.arg(request.dialect.as_str());
    push_options(&mut command, &request.options);
    match &request.source {
        Source::Command(text) => {
            command.arg("-c").arg(text);
            let name = if request.arg0.is_empty() {
                request.dialect.as_str()
            } else {
                request.arg0.as_str()
            };
            command.arg(name).args(&request.args);
        }
        Source::Script(path) => {
            command.arg(path).args(&request.args);
        }
        Source::Stdin => {
            command.arg("-s").args(&request.args);
        }
    }
    if let Some(directory) = &request.cwd {
        command.current_dir(directory);
    }
    if let Some(environment) = &request.env {
        command.env_clear();
        command.envs(environment.iter().map(|(name, value)| (name, value)));
    }
    command
        .stdin(if request.stdin.is_some() {
            Stdio::piped()
        } else {
            Stdio::inherit()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = command.spawn()?;
    let pipe = child.stdin.take();
    let output = std::thread::scope(|scope| {
        if let (Some(bytes), Some(mut pipe)) = (&request.stdin, pipe) {
            scope.spawn(move || {
                pipe.write_all(bytes).ok();
            });
        }
        child.wait_with_output()
    })?;
    Ok(Outcome {
        status: exit_code(output.status),
        stdout: output.stdout,
        stderr: output.stderr,
        dialect: request.dialect,
    })
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
