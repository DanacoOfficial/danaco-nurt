// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-remote::ssh
// Responsibility:   A program run on a remote host through the `ssh` program of the system.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! A program run on a remote host through the `ssh` program of the system.
//!
//! The command line is built here and run through the process host of the
//! engine, so that the time limit and the cancellation of the engine apply.
//! The connection never asks a question (`BatchMode`): a password or the
//! confirmation of an unknown host key would block a program that no person
//! watches. The keys come from the agent or from `identity`, and an unknown
//! host key is refused unless `accept_new_host` is true.

use std::time::Duration;

use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::services::{ProgramInput, ProgramSpec};
use nurt_contracts::stage::{CancelToken, ExecCtx};

use crate::args::Target;
use crate::winrm::Outcome;

/// Seconds that `ssh` waits for the connection.
const CONNECT_TIMEOUT: &str = "20";

/// Exit code of `ssh` when the connection or the authentication failed.
const SSH_FAILURE: i32 = 255;

/// Bytes of the standard error that a message of an error shows.
const STDERR_TAIL: usize = 400;

/// The arguments of `ssh` for `remote`, the program and its arguments on the
/// remote host.
#[must_use]
pub fn arguments(target: &Target, remote: &[String]) -> Vec<String> {
    let mut args: Vec<String> = [
        "-T",
        "-o",
        "BatchMode=yes",
        "-o",
        "ClearAllForwardings=yes",
        "-o",
    ]
    .iter()
    .map(|text| (*text).to_owned())
    .collect();
    args.push(format!("ConnectTimeout={CONNECT_TIMEOUT}"));
    if target.accept_new_host {
        args.extend([
            "-o".to_owned(),
            "StrictHostKeyChecking=accept-new".to_owned(),
        ]);
    }
    if let Some(port) = target.port {
        args.extend(["-p".to_owned(), port.to_string()]);
    }
    if let Some(identity) = &target.identity {
        args.extend([
            "-i".to_owned(),
            identity.clone(),
            "-o".to_owned(),
            "IdentitiesOnly=yes".to_owned(),
        ]);
    }
    args.push("--".to_owned());
    args.push(match &target.user {
        Some(user) => format!("{user}@{}", target.host),
        None => target.host.clone(),
    });
    args.extend(remote.iter().cloned());
    args
}

/// Returns the last part of the standard error as trimmed text.
fn tail(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes);
    let text = text.trim();
    let mut start = text.len().saturating_sub(STDERR_TAIL);
    while !text.is_char_boundary(start) {
        start += 1;
    }
    text[start..].to_owned()
}

/// What one run of `ssh` sends and how long it waits.
#[derive(Debug, Clone, Copy)]
pub struct Call<'a> {
    /// The standard input of the remote program; `None` sends none.
    pub stdin: Option<&'a [u8]>,
    /// How long the run may take.
    pub wait: Duration,
    /// The token that stops the run.
    pub cancel: &'a CancelToken,
}

/// Runs `remote` on the host and waits for it, with the time and the
/// cancellation of the call.
///
/// # Errors
///
/// Fails as [`run_with`].
pub fn run(
    ctx: &ExecCtx,
    target: &Target,
    remote: &[String],
    stdin: Option<&str>,
) -> Result<Outcome> {
    let call = Call {
        stdin: stdin.map(str::as_bytes),
        wait: target.wait,
        cancel: ctx.cancel(),
    };
    run_with(ctx, target, remote, &call)
}

/// Runs `remote` on the host with the input, the time and the token of
/// `call`, and waits for it.
///
/// # Errors
///
/// `E_EXTERNAL_MISSING` when the engine has no process host or the system has
/// no `ssh`, `E_TIMEOUT` and `E_CANCELLED` when the time of the call passes or
/// it is cancelled, `E_PERMISSION` when the host refuses the login and
/// `E_NETWORK` when the connection fails.
pub fn run_with(
    ctx: &ExecCtx,
    target: &Target,
    remote: &[String],
    call: &Call<'_>,
) -> Result<Outcome> {
    let process = ctx.process().ok_or_else(|| {
        Error::new(
            ErrorCode::ExternalMissing,
            "`ssh` needs the process host of the engine",
        )
    })?;
    let cwd = if cfg!(windows) { "C:\\" } else { "/" };
    let mut spec = ProgramSpec::new("ssh", arguments(target, remote), cwd);
    spec.timeout_ms = Some(u64::try_from(call.wait.as_millis()).unwrap_or(u64::MAX));
    if let Some(bytes) = call.stdin {
        spec.stdin = ProgramInput::Bytes(bytes.to_vec());
    }
    let outcome = process
        .run_program(&spec, call.cancel)
        .map_err(|error| classify_start(&error))?;
    if outcome.cancelled || outcome.timed_out {
        ctx.checkpoint()?;
        return Err(Error::new(
            ErrorCode::Timeout,
            format!("`{}` did not answer in time", target.host),
        ));
    }
    if outcome.exit_code == Some(SSH_FAILURE) {
        return Err(connection_error(target, &tail(&outcome.stderr)));
    }
    Ok(Outcome {
        code: outcome.exit_code,
        stdout: outcome.stdout,
        stderr: outcome.stderr,
    })
}

/// Builds the error for a failure to start `ssh`, naming a missing program.
fn classify_start(error: &Error) -> Error {
    if error.code() == ErrorCode::ExternalMissing {
        Error::new(
            ErrorCode::ExternalMissing,
            "`ssh` is not installed; install the OpenSSH client or use `via: winrm`",
        )
    } else {
        error.clone()
    }
}

/// The error for an `ssh` that could not connect or log in.
pub(crate) fn connection_error(target: &Target, stderr: &str) -> Error {
    let lower = stderr.to_lowercase();
    let denied = lower.contains("permission denied") || lower.contains("authentication failed");
    let code = if denied {
        ErrorCode::Permission
    } else {
        ErrorCode::Network
    };
    let hint = if lower.contains("host key verification failed") {
        "; the key of the host is not in known_hosts: check it, or set `accept_new_host: true` for a first connection"
    } else if denied {
        "; ssh asks no password here, so use a key (`identity` or the agent)"
    } else {
        ""
    };
    Error::new(
        code,
        format!("ssh to `{}` failed: {stderr}{hint}", target.host),
    )
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::args::{Via, WinAuth};

    /// Builds the test target `web01` reached through SSH.
    fn target() -> Target {
        Target {
            host: "web01".to_owned(),
            via: Via::Ssh,
            user: None,
            port: None,
            identity: None,
            domain: String::new(),
            password: None,
            auth: WinAuth::Ntlm,
            verify_tls: true,
            accept_new_host: false,
            nurt: "nurt".to_owned(),
            wait: Duration::from_secs(10),
        }
    }

    /// Covers the case: the arguments never ask a question and end options before the host.
    #[test]
    fn the_arguments_never_ask_a_question_and_end_options_before_the_host() {
        let args = arguments(&target(), &["uname".to_owned(), "-a".to_owned()]);
        assert_eq!(
            args,
            [
                "-T",
                "-o",
                "BatchMode=yes",
                "-o",
                "ClearAllForwardings=yes",
                "-o",
                "ConnectTimeout=20",
                "--",
                "web01",
                "uname",
                "-a"
            ]
        );
    }

    /// Covers the case: the options of the target are passed in front of the host.
    #[test]
    fn the_options_of_the_target_are_passed_in_front_of_the_host() {
        let mut given = target();
        given.user = Some("deploy".to_owned());
        given.port = Some(2222);
        given.identity = Some("/keys/id".to_owned());
        given.accept_new_host = true;
        let args = arguments(&given, &["nurt".to_owned(), "serve".to_owned()]);
        let host_at = args.iter().position(|arg| arg == "deploy@web01").unwrap();
        assert_eq!(&args[host_at - 1], "--");
        assert!(args.windows(2).any(|pair| pair == ["-p", "2222"]));
        assert!(args.windows(2).any(|pair| pair == ["-i", "/keys/id"]));
        assert!(args.contains(&"StrictHostKeyChecking=accept-new".to_owned()));
        assert_eq!(&args[host_at + 1..], ["nurt", "serve"]);
    }

    /// Covers the case: a refused login and an unknown key get their advice.
    #[test]
    fn a_refused_login_and_an_unknown_key_get_their_advice() {
        let denied = connection_error(&target(), "deploy@web01: Permission denied (publickey).");
        assert_eq!(denied.code(), ErrorCode::Permission);
        assert!(denied.to_string().contains("use a key"));
        let key = connection_error(&target(), "Host key verification failed.");
        assert_eq!(key.code(), ErrorCode::Network);
        assert!(key.to_string().contains("accept_new_host"));
        let refused = connection_error(
            &target(),
            "ssh: connect to host web01 port 22: Connection refused",
        );
        assert_eq!(refused.code(), ErrorCode::Network);
    }

    /// Covers the case: the tail of the error text is bounded on a character.
    #[test]
    fn the_tail_of_the_error_text_is_bounded_on_a_character() {
        let long = "\u{105}".repeat(1_000);
        let shown = tail(long.as_bytes());
        assert!(shown.len() <= STDERR_TAIL);
        assert!(shown.chars().all(|c| c == '\u{105}'));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
