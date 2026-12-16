// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-sys::admin::tool
// Responsibility:   Running the programs of the operating system for administration commands.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.11, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Running the programs of the operating system for administration commands.

use std::path::Path;
use std::sync::Arc;

use nurt_contracts::env::Os;
use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::report::NotableEntry;
use nurt_contracts::services::{ProcessHost, ProgramInput, ProgramOutcome, ProgramSpec};
use nurt_contracts::stage::{CancelToken, ExecCtx};

use super::native::{self, NativeAdmin, NativeOp, NativeResult, NoNative, hints};

/// Bytes of standard error kept in the message of a failure.
const STDERR_TAIL: usize = 400;

/// Phrases of the programs that report missing rights, in lower case.
///
/// `odmowa dost` is the start of the Polish text of the Windows error 5, cut
/// before the first letter outside ASCII; `reg`, `netsh`, `net` and `sc` print
/// the text of the system language.
///
/// The programs run with `LC_ALL=C`, so the English phrases decide; the Polish
/// and the root phrases cover a program that words its refusal in the language
/// of the account anyway (`ufw` prints `Skrypt wymaga uprawnień
/// administracyjnych`).
const DENIED: &[&str] = &[
    "permission denied",
    "operation not permitted",
    "must be root",
    "need to be root",
    "you need to be root",
    "run as root",
    "requires root",
    "root privileges",
    "access is denied",
    "requires elevation",
    "not authorized",
    "odmowa dost",
    "uprawnień administracyjnych",
    "wymaga uprawnień",
    "brak uprawnień",
];

/// Family of the operating system the programs run on.
///
/// The enumeration of the contracts is open; every system that is neither
/// macOS nor Windows is treated as Linux.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum System {
    /// Linux and the other Unix systems with the GNU tools.
    Linux,
    /// macOS.
    Macos,
    /// Windows.
    Windows,
}

impl System {
    /// System of the host.
    #[must_use]
    pub fn of(os: Os) -> Self {
        match os {
            Os::Macos => Self::Macos,
            Os::Windows => Self::Windows,
            _ => Self::Linux,
        }
    }
}

/// One program to run: name, arguments and optional standard input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Call {
    /// Program name.
    pub program: String,
    /// Arguments, without the program name.
    pub args: Vec<String>,
    /// Text written to the standard input of the program.
    pub stdin: Option<String>,
    /// The native operation that does what the program does; the program is
    /// the fallback when the system has no such interface.
    pub(crate) native: Option<NativeOp>,
}

impl Call {
    /// Call of `program` with `args`.
    #[must_use]
    pub fn new(program: &str, args: &[&str]) -> Self {
        Self {
            program: program.to_owned(),
            args: args.iter().map(|arg| (*arg).to_owned()).collect(),
            stdin: None,
            native: None,
        }
    }

    /// Call of `program` with owned arguments.
    #[must_use]
    pub fn owned(program: &str, args: Vec<String>) -> Self {
        Self {
            program: program.to_owned(),
            args,
            stdin: None,
            native: None,
        }
    }

    /// The same call with the native operation that runs before the program.
    #[must_use]
    pub(crate) fn with_native(mut self, op: NativeOp) -> Self {
        self.native = Some(op);
        self
    }

    /// The same call with `text` on standard input.
    #[must_use]
    pub fn with_stdin(mut self, text: String) -> Self {
        self.stdin = Some(text);
        self
    }

    /// Command line for messages: program and arguments separated by spaces.
    #[must_use]
    pub fn line(&self) -> String {
        std::iter::once(self.program.as_str())
            .chain(self.args.iter().map(String::as_str))
            .collect::<Vec<_>>()
            .join(" ")
    }
}

/// Result of a finished program.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Output {
    /// Exit code; `None` when the process was stopped.
    pub code: Option<i32>,
    /// Standard output as text.
    pub stdout: String,
    /// Standard error as text.
    pub stderr: String,
}

impl Output {
    /// The program exited with code zero.
    #[must_use]
    pub fn success(&self) -> bool {
        self.code == Some(0)
    }
}

/// Access to the programs of the system for one command.
pub struct Tool<'a> {
    process: &'a dyn ProcessHost,
    os: System,
    cancel: &'a CancelToken,
    timeout_ms: Option<u64>,
    ctx: Option<&'a ExecCtx>,
    native: Arc<dyn NativeAdmin>,
}

impl<'a> Tool<'a> {
    /// Tool over the process host and the operating system of `ctx`.
    ///
    /// # Errors
    ///
    /// `E_PROGRAM_NOT_FOUND` when the context has no process host.
    pub fn from_ctx(ctx: &'a ExecCtx) -> Result<Self> {
        let process = ctx.process().ok_or_else(|| {
            Error::new(
                ErrorCode::ProgramNotFound,
                "the context has no host to start system programs",
            )
        })?;
        let timeout_ms = ctx
            .remaining()
            .map(|left| u64::try_from(left.as_millis()).unwrap_or(u64::MAX));
        Ok(Self {
            process,
            os: System::of(ctx.host().info().os),
            cancel: ctx.cancel(),
            timeout_ms,
            ctx: Some(ctx),
            native: native::backend(ctx),
        })
    }

    /// Tool over an explicit process host.
    #[must_use]
    pub fn new(process: &'a dyn ProcessHost, os: System, cancel: &'a CancelToken) -> Self {
        Self {
            process,
            os,
            cancel,
            timeout_ms: None,
            ctx: None,
            native: Arc::new(NoNative),
        }
    }

    /// Asks the native interface for a read of `target`; `None` when the
    /// system has none and the program has to answer.
    ///
    /// # Errors
    ///
    /// `E_PRIVILEGE` when the interface refuses for lack of rights, otherwise
    /// the error of the read.
    pub(crate) fn attempt<T>(
        &self,
        target: &str,
        ask: impl FnOnce(&dyn NativeAdmin) -> NativeResult<T>,
    ) -> Result<Option<T>> {
        if self.os != System::Linux {
            return Ok(None);
        }
        native::settle(
            target,
            ask(self.native.as_ref()),
            privilege_error,
            |entry| self.note(entry),
        )
    }

    /// Whether the native interface reaches systemd-resolved.
    pub(crate) fn resolver_available(&self) -> bool {
        self.os == System::Linux && self.native.resolver_available()
    }

    /// Records a note for the report of the command, when there is one.
    fn note(&self, entry: NotableEntry) {
        if let Some(ctx) = self.ctx {
            ctx.note(entry);
        }
    }

    /// Performs `op` through the native interface; `false` when the system
    /// has none and the program has to run.
    fn perform(&self, op: &NativeOp) -> Result<bool> {
        let applies = self.os == System::Linux
            || (self.os == System::Windows
                && matches!(op, NativeOp::ClockSet(_) | NativeOp::PasswordSet { .. }));
        if !applies {
            return Ok(false);
        }
        let done = native::settle(
            &op.target(),
            self.native.perform(op),
            privilege_error,
            |entry| self.note(entry),
        )?;
        Ok(done.is_some())
    }

    /// Operating system the programs run on.
    #[must_use]
    pub fn os(&self) -> System {
        self.os
    }

    /// Whether `program` is found on the search path.
    #[must_use]
    pub fn available(&self, program: &str) -> bool {
        let cwd = if self.os == System::Windows {
            "C:\\"
        } else {
            "/"
        };
        self.process
            .resolve_program(program, Path::new(cwd))
            .is_ok()
    }

    /// Runs `call` to completion whatever its exit code.
    ///
    /// # Errors
    ///
    /// `E_EXTERNAL_MISSING`, with the correction that installs the package,
    /// when the program does not exist, and `E_CANCELLED` or `E_TIMEOUT` when
    /// the run was stopped.
    pub fn run(&self, call: &Call) -> Result<Output> {
        let cwd = if self.os == System::Windows {
            "C:\\"
        } else {
            "/"
        };
        let mut spec = ProgramSpec::new(call.program.clone(), call.args.clone(), cwd);
        // The messages that decide the error are English whatever the language
        // of the account: a program run in another language words its refusal
        // in that language.
        spec.env = vec![nurt_contracts::services::EnvVar {
            name: "LC_ALL".to_owned(),
            value: Some("C".to_owned()),
        }];
        spec.timeout_ms = self.timeout_ms;
        if let Some(text) = &call.stdin {
            spec.stdin = ProgramInput::Bytes(text.clone().into_bytes());
        }
        let outcome: ProgramOutcome =
            self.process
                .run_program(&spec, self.cancel)
                .map_err(|error| {
                    if hints::is_missing(&error) {
                        hints::missing_program_here(&call.program)
                    } else {
                        error
                    }
                })?;
        if outcome.cancelled || outcome.timed_out {
            self.cancel.check()?;
        }
        Ok(Output {
            code: outcome.exit_code,
            stdout: String::from_utf8_lossy(&outcome.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&outcome.stderr).into_owned(),
        })
    }

    /// Runs `call` and requires exit code zero.
    ///
    /// # Errors
    ///
    /// `E_PRIVILEGE` when the program reports missing rights, otherwise
    /// `E_STAGE_FAILED` with the exit code and the end of standard error.
    pub fn ok(&self, call: &Call) -> Result<Output> {
        if let Some(op) = &call.native
            && self.perform(op)?
        {
            return Ok(Output {
                code: Some(0),
                ..Output::default()
            });
        }
        let output = self.run(call)?;
        if output.success() {
            Ok(output)
        } else {
            Err(failure(call, &output))
        }
    }
}

/// Error of a native operation that the system refused for lack of rights.
fn privilege_error(message: String) -> Error {
    Error::new(
        ErrorCode::Privilege,
        format!("the operation needs administrator rights: {message}"),
    )
    .with_fix("repeat the call with `privilege: elevated`")
}

/// Error of a program that did not succeed.
#[must_use]
pub(crate) fn failure(call: &Call, output: &Output) -> Error {
    let text = format!("{}\n{}", output.stderr, output.stdout).to_lowercase();
    let tail = tail_of(&output.stderr, &output.stdout);
    let lines = lines_of(&tail);
    // A message is one line: the lines of the program are joined, and kept
    // one by one in the detail `output` when there are several.
    let said = lines.join(" ");
    let with_lines = |error: Error| {
        if lines.len() > 1 {
            error.with_detail("output", lines.clone().into())
        } else {
            error
        }
    };
    if DENIED.iter().any(|phrase| text.contains(phrase)) {
        return with_lines(
            Error::new(
                ErrorCode::Privilege,
                format!("`{}` needs administrator rights: {said}", call.program),
            )
            .with_fix("repeat the call with `privilege: elevated`")
            .with_detail("program", call.program.clone().into()),
        );
    }
    let status = output.code.map_or_else(
        || "was stopped".to_owned(),
        |code| format!("exited with code {code}"),
    );
    with_lines(
        Error::new(
            ErrorCode::StageFailed,
            format!("`{}` {status}: {said}", call.program),
        )
        .with_detail("program", call.program.clone().into()),
    )
}

/// The lines of the output of a program without the space around them and
/// without the empty ones.
fn lines_of(text: &str) -> Vec<String> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Returns the text of the tail of the error output, or of the output.
fn tail_of(stderr: &str, stdout: &str) -> String {
    let text = if stderr.trim().is_empty() {
        stdout
    } else {
        stderr
    };
    let text = text.trim();
    let mut start = text.len().saturating_sub(STDERR_TAIL);
    while !text.is_char_boundary(start) {
        start += 1;
    }
    text[start..].to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Standard error of `netsh` for a refused change, on a system with the
    /// Polish display language.
    const REFUSAL: &str = "B\u{141}\u{104}D: Odmowa dost\u{119}pu.\n\
        Nie mo\u{17c}na doda\u{107} regu\u{142}y.";

    /// Builds the error of a failed program for the tests.
    fn failed(stderr: &str) -> Error {
        let output = Output {
            code: Some(1),
            stdout: String::new(),
            stderr: stderr.to_owned(),
        };
        failure(
            &Call::new("netsh", &["advfirewall", "firewall", "add", "rule"]),
            &output,
        )
    }

    /// Covers the case: the message of a program that wrote several lines is
    /// one line, and the detail `output` keeps the lines one by one.
    #[test]
    fn the_lines_of_a_program_are_joined_in_the_message() {
        let error = failed(
            "mount: /mnt/a: special device /dev/x does not exist.\n       dmesg(1) may have more information.\n",
        );
        assert!(!error.message.contains('\n'), "{}", error.message);
        assert!(
            error
                .message
                .ends_with("does not exist. dmesg(1) may have more information."),
            "{}",
            error.message
        );
        let lines = error
            .details
            .get("output")
            .and_then(|value| value.as_array());
        assert_eq!(lines.map(Vec::len), Some(2));
        assert!(failed("one line\n").details.get("output").is_none());
    }

    /// Covers the case: a refusal is recognised in another display language.
    #[test]
    fn a_refusal_is_recognised_in_another_display_language() {
        assert_eq!(failed(REFUSAL).code(), ErrorCode::Privilege);
        let elevation = "The requested operation requires elevation (Run as administrator).";
        assert_eq!(failed(elevation).code(), ErrorCode::Privilege);
        let registry = "ERROR: Access is denied.";
        assert_eq!(failed(registry).code(), ErrorCode::Privilege);
    }

    /// Covers the case: a polish refusal of ufw is a privilege error with a fix.
    #[test]
    fn a_polish_refusal_of_ufw_is_a_privilege_error_with_a_fix() {
        let output = Output {
            code: Some(1),
            stdout: String::new(),
            stderr: "ERROR: Skrypt wymaga uprawnie\u{144} administracyjnych\n".to_owned(),
        };
        let error = failure(&Call::new("ufw", &["status"]), &output);
        assert_eq!(error.code(), ErrorCode::Privilege);
        assert!(
            error
                .data()
                .fix
                .iter()
                .any(|fix| fix.contains("privilege: elevated")),
            "{error:?}"
        );
        let english = Output {
            stderr: "ERROR: You need to be root to run this script".to_owned(),
            ..output
        };
        let error = failure(&Call::new("ufw", &["status"]), &english);
        assert_eq!(error.code(), ErrorCode::Privilege);
    }

    /// Covers the case: another failure is not a refusal.
    #[test]
    fn another_failure_is_not_a_refusal() {
        let missing = "The system cannot find the file specified.";
        assert_eq!(failed(missing).code(), ErrorCode::StageFailed);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
