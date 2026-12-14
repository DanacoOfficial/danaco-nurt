// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-proc::replace
// Responsibility:   Replacement of the console process by a program, the equivalent of `exec`.
// Dependencies:     libc, nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Replacement of the console process by a program, the equivalent of `exec`.
//!
//! The command `exec` does not start the program itself. It resolves the
//! program, checks the limits and hands a [`Replacement`] to the process that
//! hosts the engine. The host takes it with [`take_replacement`] after the
//! program ended, the log entry was committed and the report was written,
//! and calls [`Replacement::run`]. Only a process that called
//! [`allow_replacement`] can be replaced: the command line does, a server
//! that answers many requests does not, and `exec` fails there.
//!
//! On Unix systems the process image is replaced (`execvp`): the program keeps
//! the process identifier, the standard streams and the parent, and nothing
//! of the console runs after it. On Windows, which cannot replace a process
//! image, the program starts in a new process, the console waits for it and
//! returns its exit code, so the console ends with the code of the program.
//! In both cases the changes the program makes are not detected and not
//! recorded: the entry of the program that contained `exec` is complete
//! before the replacement.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use nurt_contracts::error::{Error, ErrorCode, Result};

use crate::iface::ProcessLimits;

/// Whether the hosting process can be replaced.
static ALLOWED: AtomicBool = AtomicBool::new(false);

/// The replacement requested by the program that ran last.
static PENDING: Mutex<Option<Replacement>> = Mutex::new(None);

/// Program that replaces the console process.
#[derive(Debug)]
pub struct Replacement {
    /// File given to the operating system.
    executable: PathBuf,
    /// Arguments without the program name.
    args: Vec<OsString>,
    /// Complete command line of a batch file started through the interpreter.
    #[cfg_attr(
        unix,
        allow(
            dead_code,
            reason = "only Windows starts batch files through the interpreter"
        )
    )]
    command_line: Option<OsString>,
    /// Working directory of the program.
    cwd: PathBuf,
    /// Complete environment of the program.
    env: Vec<(OsString, OsString)>,
    /// Priority and limits of the program.
    limits: ProcessLimits,
}

impl Replacement {
    /// Replacement by `executable`; the fields are those of a start request.
    pub(crate) fn new(
        executable: PathBuf,
        args: Vec<OsString>,
        command_line: Option<OsString>,
        cwd: PathBuf,
        env: Vec<(OsString, OsString)>,
        limits: ProcessLimits,
    ) -> Self {
        Self {
            executable,
            args,
            command_line,
            cwd,
            env,
            limits,
        }
    }

    /// File that replaces the process.
    #[must_use]
    pub fn program(&self) -> &Path {
        &self.executable
    }

    /// Replaces the process by the program and, where the system cannot
    /// replace a process image, waits for it.
    ///
    /// On Unix systems a successful call does not return. On Windows it
    /// returns the exit code of the program.
    ///
    /// # Errors
    ///
    /// Fails with `E_SPAWN` when the program cannot be started, for example
    /// because the file lost its execute permission since `exec` checked it.
    #[cfg(unix)]
    pub fn run(self) -> Result<i32> {
        Err(crate::os::replace_process(
            &self.executable,
            &self.args,
            &self.cwd,
            &self.env,
            &self.limits,
        ))
    }

    /// Replaces the process by the program and, where the system cannot
    /// replace a process image, waits for it.
    ///
    /// On Unix systems a successful call does not return. On Windows it
    /// returns the exit code of the program; a program with a limit of memory,
    /// processor time or processes runs in a job object with those limits, as
    /// a program of `run` does.
    ///
    /// # Errors
    ///
    /// Fails with `E_SPAWN` when the program cannot be started or cannot join
    /// the job object.
    #[cfg(windows)]
    pub fn run(self) -> Result<i32> {
        use std::os::windows::process::CommandExt;
        use std::process::Command;

        const INTERPRETER_NAME: &str = "cmd.exe ";
        let mut command = Command::new(&self.executable);
        match &self.command_line {
            Some(line) => {
                let text = line.to_string_lossy();
                let rest = text.strip_prefix(INTERPRETER_NAME).unwrap_or(&text);
                command.raw_arg(rest);
            }
            None => {
                command.args(&self.args);
            }
        }
        command
            .current_dir(&self.cwd)
            .env_clear()
            .envs(self.env.iter().map(|(name, value)| (name, value)));
        crate::os::run_replacement(command, &self.executable, &self.limits)
    }
}

/// Declares that the hosting process can be replaced by `exec`. The command
/// line calls it before it runs a program; a process that serves many requests
/// does not.
pub fn allow_replacement() {
    ALLOWED.store(true, Ordering::Release);
}

/// Whether the hosting process can be replaced.
pub(crate) fn replacement_allowed() -> bool {
    ALLOWED.load(Ordering::Acquire)
}

/// Keeps `replacement` for the host.
///
/// # Errors
///
/// Fails with `E_INVALID_VALUE` when the program already requested a
/// replacement: a process is replaced once.
pub(crate) fn submit(replacement: Replacement) -> Result<()> {
    let mut pending = PENDING
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if pending.is_some() {
        return Err(Error::new(
            ErrorCode::InvalidValue,
            "the program already replaces the process by another program; a process is replaced once",
        )
        .with_problem("exec_twice"));
    }
    *pending = Some(replacement);
    Ok(())
}

/// Takes the replacement the program requested, if any. The host calls it
/// after the program ended and its report was written.
#[must_use]
pub fn take_replacement() -> Option<Replacement> {
    PENDING
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .take()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Builds a sample replacement for the tests.
    fn sample() -> Replacement {
        Replacement::new(
            PathBuf::from("/bin/true"),
            Vec::new(),
            None,
            PathBuf::from("/"),
            Vec::new(),
            ProcessLimits {
                timeout: None,
                idle_timeout: None,
                kill_grace: std::time::Duration::ZERO,
                max_cpu: None,
                max_memory: None,
                priority: crate::iface::Priority::Normal,
                rlimits: crate::iface::ResourceLimits::default(),
            },
        )
    }

    /// Covers the case: a replacement is kept once and taken once.
    #[test]
    fn a_replacement_is_kept_once_and_taken_once() {
        _ = take_replacement();
        submit(sample()).unwrap();
        let error = submit(sample()).unwrap_err();
        assert_eq!(error.code(), ErrorCode::InvalidValue);
        let taken = take_replacement().unwrap();
        assert_eq!(taken.program(), Path::new("/bin/true"));
        assert!(take_replacement().is_none());
    }

    /// Covers the case: a process is replaceable only after it allowed it.
    #[test]
    fn a_process_is_replaceable_only_after_it_allowed_it() {
        allow_replacement();
        assert!(replacement_allowed());
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
