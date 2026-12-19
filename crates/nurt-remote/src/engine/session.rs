// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-remote::engine::session
// Responsibility:   The run of a session of `remote.run` over ssh in the mode of the engine: installed, auto or upload.
// Dependencies:     nurt_contracts, serde_json
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-19
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The run of a session of `remote.run` over `ssh` in the mode of the
//! engine: the installed `nurt`, or a temporary engine that is uploaded, run
//! and removed.
//!
//! | Mode | Connections |
//! |---|---|
//! | `installed` | one: the installed `nurt` |
//! | `auto`, host with `nurt` | one: the phase A runs the installed `nurt` |
//! | `auto`, host without `nurt` | three: the phase A ends with 97 and the platform, then the phases U and R |
//! | `upload` | three: the phases P, U and R |
//!
//! After an error of the phases U or R the phase C removes the directory of
//! the engine with its own token and 15 s, so that the cancellation of the
//! call does not stop the cleanup; when the cleanup fails, the error names
//! the directory in the detail `engine_dir_left`.

use std::time::Duration;

use nurt_contracts::error::{Error, ErrorCode, Result, STARTED_DETAIL};
use nurt_contracts::stage::{CancelToken, ExecCtx};

use super::source::{self, Prepared, SourceOptions};
use super::{
    EngineMode, MISSING_ENGINE, NO_STATE_DIR, Platform, phase_cleanup, phase_installed,
    phase_probe, phase_run, phase_upload, read_platform, read_state_dir, read_upload, sh_words,
    target_triple,
};
use crate::args::Target;
use crate::protocol;
use crate::ssh::{self, Call};
use crate::winrm::Outcome;

/// How long the phase C may take.
pub const CLEANUP_WAIT: Duration = Duration::from_secs(15);

/// How a call gets its engine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EngineOptions {
    /// The mode of the engine.
    pub mode: EngineMode,
    /// Where a temporary engine comes from.
    pub source: SourceOptions,
    /// Age after which the phase U removes abandoned directories.
    pub stale_after: Duration,
    /// How long the probe and the upload may take.
    pub transfer_wait: Duration,
}

/// What the report says of a temporary engine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Uploaded {
    /// The target triple of the host.
    pub triple: &'static str,
    /// Version of the engine, from its answer or from its source.
    pub version: Option<String>,
    /// SHA-256 of the engine.
    pub sha256: String,
    /// Size of the engine in bytes.
    pub bytes: u64,
    /// Where the engine came from.
    pub origin: source::Origin,
    /// The temporary directory on the host, removed when the engine ended.
    pub dir: String,
    /// The durable state directory of the engine on the host.
    pub state: Option<String>,
}

/// The outcome of a session and the temporary engine that served it.
#[derive(Debug, Clone)]
pub struct Served {
    /// The streams and the exit code of the engine.
    pub outcome: Outcome,
    /// The temporary engine, when one served the session.
    pub uploaded: Option<Uploaded>,
}

/// Runs the session `session` on the host in the mode of `options`;
/// `installed` are the words that start the installed `nurt`.
///
/// Fails as [`ssh::run`], and for a temporary engine as
/// [`source::prepare`], [`target_triple`] and [`read_upload`], with
/// `E_EXTERNAL_MISSING` and `problem = remote_tool_missing` when the host
/// lacks a program of the phases, and with `E_PERMISSION` and
/// `problem = remote_state_dir_unwritable` when the account has no writable
/// state directory.
pub fn serve(
    ctx: &ExecCtx,
    target: &Target,
    options: &EngineOptions,
    session: &str,
    installed: &[String],
) -> Result<Served> {
    match options.mode {
        EngineMode::Installed => Ok(Served {
            outcome: ssh::run(ctx, target, installed, Some(session))?,
            uploaded: None,
        }),
        EngineMode::Auto => {
            let words = sh_words(&phase_installed(&target.nurt));
            let first = ssh::run(ctx, target, &words, Some(session))?;
            if first.code != Some(MISSING_ENGINE) {
                if shell_without_sh(&first) {
                    return Ok(Served {
                        outcome: ssh::run(ctx, target, installed, Some(session))?,
                        uploaded: None,
                    });
                }
                return Ok(Served {
                    outcome: first,
                    uploaded: None,
                });
            }
            let platform = read_platform(&String::from_utf8_lossy(&first.stdout))?;
            upload_and_run(ctx, target, options, session, &platform)
        }
        EngineMode::Upload => {
            let call = Call {
                stdin: None,
                wait: options.transfer_wait,
                cancel: ctx.cancel(),
            };
            let probe = ssh::run_with(ctx, target, &sh_words(&phase_probe()), &call)?;
            let platform = read_platform(&String::from_utf8_lossy(&probe.stdout))?;
            upload_and_run(ctx, target, options, session, &platform)
        }
    }
}

/// Whether the login shell of the host has no `sh`, as `cmd.exe` and
/// PowerShell of Windows say, and no engine answered: the installed `nurt` of
/// such a host is started by its words without the script.
fn shell_without_sh(outcome: &Outcome) -> bool {
    let stderr = String::from_utf8_lossy(&outcome.stderr).to_lowercase();
    let answered = String::from_utf8_lossy(&outcome.stdout)
        .lines()
        .any(|line| line.trim_start().starts_with('{'));
    !answered && stderr.contains("'sh'") && stderr.contains("not recognized")
}

/// Uploads the engine for `platform`, runs the session with it and returns
/// its outcome.
fn upload_and_run(
    ctx: &ExecCtx,
    target: &Target,
    options: &EngineOptions,
    session: &str,
    platform: &Platform,
) -> Result<Served> {
    if let Some(tool) = platform.missing_tool() {
        return Err(Error::new(
            ErrorCode::ExternalMissing,
            format!(
                "`{}` lacks `{tool}`, which the temporary engine needs; install it or install `nurt` on the host",
                target.host
            ),
        )
        .with_problem("remote_tool_missing")
        .with_detail("tool", serde_json::json!(tool)));
    }
    let triple = target_triple(&platform.os, &platform.arch)?;
    let prepared = source::prepare(triple, &options.source)?;
    ctx.checkpoint()?;
    let hash_tool = platform.hash_tool().unwrap_or("sha256sum");
    let dir = upload(ctx, target, options, &prepared, hash_tool)?;
    let words = sh_words(&phase_run(&dir, platform.darwin()));
    let outcome = match ssh::run(ctx, target, &words, Some(session)) {
        Ok(outcome) => outcome,
        Err(error) => {
            return Err(cleanup(
                ctx,
                target,
                &dir,
                engine_detail(error, &prepared, &dir),
            ));
        }
    };
    if outcome.code == Some(NO_STATE_DIR) {
        return Err(Error::new(
            ErrorCode::Permission,
            format!(
                "the account on `{}` has no writable home directory for the log and the trash of the engine; nothing ran",
                target.host
            ),
        )
        .with_problem("remote_state_dir_unwritable")
        .with_detail(STARTED_DETAIL, serde_json::json!(false)));
    }
    let stderr = String::from_utf8_lossy(&outcome.stderr).into_owned();
    let version = protocol::engine_version(&String::from_utf8_lossy(&outcome.stdout))
        .or_else(|| prepared.version.clone());
    Ok(Served {
        uploaded: Some(Uploaded {
            triple,
            version,
            sha256: prepared.sha256.clone(),
            bytes: prepared.bytes,
            origin: prepared.origin,
            dir,
            state: read_state_dir(&stderr),
        }),
        outcome,
    })
}

/// Runs the phase U and returns the directory of the engine on the host.
fn upload(
    ctx: &ExecCtx,
    target: &Target,
    options: &EngineOptions,
    prepared: &Prepared,
    hash_tool: &str,
) -> Result<String> {
    let call = Call {
        stdin: Some(&prepared.gzip),
        wait: options.transfer_wait,
        cancel: ctx.cancel(),
    };
    let words = sh_words(&phase_upload(hash_tool, options.stale_after));
    let outcome = ssh::run_with(ctx, target, &words, &call)?;
    let stdout = String::from_utf8_lossy(&outcome.stdout);
    match read_upload(&stdout, &prepared.sha256) {
        Ok(dir) if outcome.code == Some(0) => Ok(dir),
        Ok(dir) => {
            let error = failed_upload(target, &outcome);
            Err(cleanup(ctx, target, &dir, error))
        }
        Err(error) => match error.details.get("dir").and_then(serde_json::Value::as_str) {
            Some(dir) => {
                let dir = dir.to_owned();
                Err(cleanup(ctx, target, &dir, error))
            }
            None if outcome.code == Some(0) => Err(error),
            None => Err(failed_upload(target, &outcome)),
        },
    }
}

/// The error of a phase U that ended with another exit code than 0.
fn failed_upload(target: &Target, outcome: &Outcome) -> Error {
    let stderr = String::from_utf8_lossy(&outcome.stderr);
    let first = stderr.lines().map(str::trim).find(|line| !line.is_empty());
    let mut message = format!("the upload of the engine to `{}` failed", target.host);
    if let Some(line) = first {
        message.push_str(": ");
        message.push_str(line);
    }
    let mut error = Error::new(ErrorCode::ExternalFailed, message)
        .with_detail(STARTED_DETAIL, serde_json::json!(false));
    if let Some(code) = outcome.code {
        error = error.with_detail("exit_code", serde_json::json!(code));
    }
    error
}

/// Adds the detail `engine` of an error after the upload.
fn engine_detail(error: Error, prepared: &Prepared, dir: &str) -> Error {
    error.with_detail(
        "engine",
        serde_json::json!({
            "uploaded": true,
            "target": prepared.triple,
            "sha256": prepared.sha256,
            "dir": dir,
        }),
    )
}

/// Runs the phase C for `dir` and returns `error`, with the detail
/// `engine_dir_left` when the directory may be left on the host.
fn cleanup(ctx: &ExecCtx, target: &Target, dir: &str, error: Error) -> Error {
    let token = CancelToken::new();
    let call = Call {
        stdin: None,
        wait: CLEANUP_WAIT,
        cancel: &token,
    };
    match ssh::run_with(ctx, target, &sh_words(&phase_cleanup(dir)), &call) {
        Ok(outcome) if outcome.code == Some(0) => error,
        _ => error.with_detail("engine_dir_left", serde_json::json!(dir)),
    }
}

#[cfg(test)]
#[path = "../tests/engine_session.rs"]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
