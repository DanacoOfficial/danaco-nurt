// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-remote
// Responsibility:   The temporary engine of `remote.run` on a host without `nurt`: modes, triples and phase scripts.
// Dependencies:     nurt_contracts, serde_json
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-19
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The engine of `remote.run` on a host without `nurt`: the mode, the target
//! of the host, the scripts of the phases and the reading of their answers.
//!
//! A host without `nurt` gets a temporary engine. The phases run one
//! `sh -c '<script>'` each over `ssh`; every script is one line, so that the
//! login shells `bash`, `dash`, `zsh`, `fish`, `csh` and `tcsh` pass it to
//! `sh` unchanged.
//!
//! | Phase | Standard input | Script | Answer |
//! |---|---|---|---|
//! | A, `auto` only | the messages of the session | runs the installed `nurt`, or ends with 97 and the platform | the answer of the engine, or `OS=`, `ARCH=`, `TOOLS=` |
//! | P, `upload` only | none | the platform | `OS=`, `ARCH=`, `TOOLS=` |
//! | U | the engine compressed with gzip | creates a private directory, unpacks the engine with mode 0700 | `DIR=`, `SHA=`, `OK=` |
//! | R | the messages of the session | runs the engine with a durable state directory and removes the directory at the end | the answer of the engine |
//! | C | none | removes the directory after an error | none |
//!
//! The trash and the log of the temporary engine lie in the durable state
//! directory of the account on the host, never in the temporary directory,
//! so that `undo` on that host reverses the changes later.

use std::time::Duration;

use nurt_contracts::error::{Error, ErrorCode, Result};

pub mod session;
pub mod source;

/// Exit code of the phase A when the host has no `nurt`.
pub const MISSING_ENGINE: i32 = 97;

/// Exit code of the phase R when the account has no writable state directory.
pub const NO_STATE_DIR: i32 = 98;

/// Prefix of the temporary directories of the engines.
pub const DIR_PREFIX: &str = "nurt-rpc.";

/// Programs that the phases need on the host, besides one hash program.
pub const TOOLS: [&str; 7] = ["sh", "mktemp", "gzip", "chmod", "uname", "find", "wc"];

/// Hash programs, in the order they are tried.
pub const HASH_TOOLS: [&str; 3] = ["sha256sum", "shasum", "openssl"];

/// How `remote.run` gets an engine on the host.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EngineMode {
    /// The installed `nurt`, or a temporary engine when it is missing.
    #[default]
    Auto,
    /// The installed `nurt` only.
    Installed,
    /// Always a temporary engine.
    Upload,
}

impl EngineMode {
    /// Reads the mode from its name.
    ///
    /// Fails with `E_UNKNOWN_VALUE` for a name that is no mode.
    pub fn parse(name: &str) -> Result<Self> {
        match name {
            "auto" => Ok(Self::Auto),
            "installed" => Ok(Self::Installed),
            "upload" => Ok(Self::Upload),
            other => Err(Error::new(
                ErrorCode::UnknownValue,
                format!("`{other}` is no engine mode; use auto, installed or upload"),
            )
            .with_found(other)),
        }
    }

    /// Name of the mode.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Installed => "installed",
            Self::Upload => "upload",
        }
    }
}

/// The platform of a host, as the probe reports it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Platform {
    /// Output of `uname -s`.
    pub os: String,
    /// Output of `uname -m`.
    pub arch: String,
    /// Programs of [`TOOLS`] and [`HASH_TOOLS`] that the host has.
    pub tools: Vec<String>,
}

impl Platform {
    /// The hash program that the phase U uses, the first of [`HASH_TOOLS`]
    /// that the host has.
    #[must_use]
    pub fn hash_tool(&self) -> Option<&'static str> {
        HASH_TOOLS
            .iter()
            .copied()
            .find(|tool| self.tools.iter().any(|found| found == tool))
    }

    /// Whether the host runs macOS.
    #[must_use]
    pub fn darwin(&self) -> bool {
        self.os == "Darwin"
    }

    /// The first program that the phases need and the host lacks.
    #[must_use]
    pub fn missing_tool(&self) -> Option<&'static str> {
        if let Some(tool) = TOOLS
            .iter()
            .copied()
            .find(|tool| !self.tools.iter().any(|found| found == tool))
        {
            return Some(tool);
        }
        self.hash_tool().is_none().then_some("sha256sum")
    }
}

/// The target triple of the engine for a platform. Linux gets the static
/// build with musl, so the C library of the host does not matter.
///
/// Fails with `E_UNSUPPORTED` and `problem = engine_target` for a platform
/// without a build of the engine.
///
/// ```
/// use nurt_remote::engine::target_triple;
///
/// assert_eq!(target_triple("Linux", "x86_64").unwrap(), "x86_64-unknown-linux-musl");
/// assert_eq!(target_triple("Darwin", "arm64").unwrap(), "aarch64-apple-darwin");
/// assert!(target_triple("FreeBSD", "amd64").is_err());
/// ```
/// The example shows the use of `target_triple`.
pub fn target_triple(os: &str, arch: &str) -> Result<&'static str> {
    match (os, arch) {
        ("Linux", "x86_64" | "amd64") => Ok("x86_64-unknown-linux-musl"),
        ("Linux", "aarch64" | "arm64") => Ok("aarch64-unknown-linux-musl"),
        ("Darwin", "x86_64") => Ok("x86_64-apple-darwin"),
        ("Darwin", "arm64" | "aarch64") => Ok("aarch64-apple-darwin"),
        _ => Err(Error::new(
            ErrorCode::Unsupported,
            format!("no build of the engine runs on {os} {arch}; install `nurt` on the host"),
        )
        .with_problem("engine_target")
        .with_detail("os", serde_json::json!(os))
        .with_detail("arch", serde_json::json!(arch))),
    }
}

/// Quotes `text` as one word of `sh`.
///
/// ```
/// use nurt_remote::engine::sh_quote;
///
/// assert_eq!(sh_quote("nurt"), "'nurt'");
/// assert_eq!(sh_quote("it's"), r#"'it'"'"'s'"#);
/// ```
/// The example shows the use of `sh_quote`.
#[must_use]
pub fn sh_quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', r#"'"'"'"#))
}

/// The words that run `script` with `sh` on the host: the login shell of the
/// account reads them as one command `sh -c '<script>'`.
#[must_use]
pub fn sh_words(script: &str) -> Vec<String> {
    vec!["sh".to_owned(), "-c".to_owned(), sh_quote(script)]
}

/// The part of a script that prints the platform and the programs of the
/// host.
fn platform_script() -> String {
    let names: Vec<&str> = TOOLS.iter().chain(HASH_TOOLS.iter()).copied().collect();
    format!(
        "echo \"OS=$(uname -s)\"; echo \"ARCH=$(uname -m)\"; t=''; for p in {}; do command -v \"$p\" >/dev/null 2>&1 && t=\"$t $p\"; done; echo \"TOOLS=$t\"",
        names.join(" ")
    )
}

/// The script of the phase A: the installed `nurt` serves the session, or
/// the script prints the platform and ends with [`MISSING_ENGINE`] without
/// reading its input.
#[must_use]
pub fn phase_installed(nurt: &str) -> String {
    let quoted = sh_quote(nurt);
    format!(
        "command -v {quoted} >/dev/null 2>&1 || {{ {}; exit {MISSING_ENGINE}; }}; exec {quoted} serve --stdio --framing ndjson",
        platform_script()
    )
}

/// The script of the phase P: the platform only.
#[must_use]
pub fn phase_probe() -> String {
    platform_script()
}

/// The command of a hash program that prints the SHA-256 of a file.
fn hash_command(tool: &str, file: &str) -> String {
    match tool {
        "shasum" => format!("shasum -a 256 {file} | cut -d' ' -f1"),
        "openssl" => format!("openssl dgst -sha256 {file} | sed 's/.*= //'"),
        _ => format!("sha256sum {file} | cut -d' ' -f1"),
    }
}

/// Whole minutes of `age`, at least 1 for a positive age and 0 for none.
fn minutes(age: Duration) -> u64 {
    let secs = age.as_secs();
    if secs == 0 { 0 } else { secs.div_ceil(60) }
}

/// The script of the phase U: removes the abandoned directories of the
/// account older than `stale`, creates a private directory, unpacks the
/// engine from the standard input and prints the directory, the hash of the
/// engine and whether it belongs to the account with mode 0700.
#[must_use]
pub fn phase_upload(hash_tool: &str, stale: Duration) -> String {
    let age = minutes(stale);
    format!(
        "set -eu; umask 077; base=${{XDG_RUNTIME_DIR:-}}; {{ [ -n \"$base\" ] && [ -d \"$base\" ] && [ -w \"$base\" ]; }} || base=${{TMPDIR:-/tmp}}; base=${{base%/}}; find \"$base\" -maxdepth 1 -type d -name '{DIR_PREFIX}*' -user \"$(id -u)\" -mmin +{age} -exec rm -rf {{}} + 2>/dev/null || true; d=$(mktemp -d \"$base/{DIR_PREFIX}XXXXXXXXXX\"); gzip -dc > \"$d/nurt\"; chmod 0700 \"$d/nurt\"; echo \"DIR=$d\"; echo \"SHA=$({})\"; echo \"OK=$(find \"$d/nurt\" -type f -perm 0700 -user \"$(id -u)\" | wc -l)\"",
        hash_command(hash_tool, "\"$d/nurt\"")
    )
}

/// The script of the phase R: the engine in `dir` serves the session with
/// the durable state directory of the account, and the directory goes when
/// the engine ends.
#[must_use]
pub fn phase_run(dir: &str, darwin: bool) -> String {
    let quoted = sh_quote(dir);
    let home = if darwin {
        "h=$(dscl . -read \"/Users/$(id -un)\" NFSHomeDirectory 2>/dev/null | cut -d' ' -f2)"
    } else {
        "h=$(getent passwd \"$(id -u)\" 2>/dev/null | cut -d: -f6)"
    };
    format!(
        "d={quoted}; trap 'rm -rf \"$d\"' EXIT HUP INT TERM; h=${{HOME:-}}; {{ [ -n \"$h\" ] && [ -d \"$h\" ] && [ -w \"$h\" ]; }} || {home}; {{ [ -n \"$h\" ] && [ -w \"$h\" ]; }} || {{ echo NO_STATE_DIR >&2; exit {NO_STATE_DIR}; }}; export HOME=\"$h\"; s=${{XDG_STATE_HOME:-$h/.local/state}}/nurt; if mkdir -p \"$s\" 2>/dev/null; then :; else s=\"$h/.nurt\"; mkdir -p \"$s\" 2>/dev/null || exit {NO_STATE_DIR}; export NURT_STATE_DIR=\"$s\"; fi; echo \"STATE=$s\" >&2; \"$d/nurt\" serve --stdio --framing ndjson; rc=$?; exit $rc"
    )
}

/// The script of the phase C: removes the directory of an engine.
#[must_use]
pub fn phase_cleanup(dir: &str) -> String {
    format!("rm -rf {}", sh_quote(dir))
}

/// Reads the value of the line `NAME=value` of an answer.
fn field<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    text.lines()
        .filter_map(|line| line.trim().strip_prefix(name))
        .find_map(|rest| rest.strip_prefix('='))
        .map(str::trim)
}

/// Reads the platform from the answer of the phase A or P.
///
/// Fails with `E_EXTERNAL_FAILED` when the answer has no `OS=` or `ARCH=`
/// line.
pub fn read_platform(text: &str) -> Result<Platform> {
    match (field(text, "OS"), field(text, "ARCH")) {
        (Some(os), Some(arch)) if !os.is_empty() && !arch.is_empty() => Ok(Platform {
            os: os.to_owned(),
            arch: arch.to_owned(),
            tools: field(text, "TOOLS")
                .unwrap_or_default()
                .split_whitespace()
                .map(str::to_owned)
                .collect(),
        }),
        _ => Err(Error::new(
            ErrorCode::ExternalFailed,
            "the host did not report its system and architecture",
        )
        .with_detail("answer", serde_json::json!(text.trim()))),
    }
}

/// Whether `dir` is a directory the phase U could have made: an absolute
/// path of plain characters whose last part starts with [`DIR_PREFIX`].
#[must_use]
pub fn plausible_dir(dir: &str) -> bool {
    let plain = dir
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '/' | '-'));
    let last = dir.rsplit('/').next().unwrap_or_default();
    plain && dir.starts_with('/') && !dir.contains("..") && last.starts_with(DIR_PREFIX)
}

/// Reads the answer of the phase U and checks it against the hash of the
/// engine that was sent; returns the directory.
///
/// Fails with `E_EXTERNAL_FAILED` when the directory is missing or not
/// plausible, with `E_HASH_MISMATCH` and `problem = upload_corrupted` when
/// the hash differs, and with `E_PERMISSION` and `problem = upload_mode`
/// when the engine does not belong to the account or lacks mode 0700. The detail `dir` names the
/// directory whenever it is known, so that it can be removed.
pub fn read_upload(text: &str, expected_sha: &str) -> Result<String> {
    let dir = field(text, "DIR")
        .filter(|dir| plausible_dir(dir))
        .ok_or_else(|| {
            Error::new(
                ErrorCode::ExternalFailed,
                "the host did not report the directory of the engine",
            )
            .with_detail("answer", serde_json::json!(text.trim()))
        })?
        .to_owned();
    let sha = field(text, "SHA").unwrap_or_default();
    if !sha.eq_ignore_ascii_case(expected_sha) {
        return Err(Error::new(
            ErrorCode::HashMismatch,
            "the engine on the host differs from the engine that was sent",
        )
        .with_problem("upload_corrupted")
        .with_detail("expected", serde_json::json!(expected_sha))
        .with_detail("actual", serde_json::json!(sha))
        .with_detail("dir", serde_json::json!(dir)));
    }
    if field(text, "OK") != Some("1") {
        return Err(Error::new(
            ErrorCode::Permission,
            "the engine on the host does not belong to the account or lacks mode 0700",
        )
        .with_problem("upload_mode")
        .with_detail("dir", serde_json::json!(dir)));
    }
    Ok(dir)
}

/// Reads the state directory that the phase R printed to its standard
/// error.
#[must_use]
pub fn read_state_dir(stderr: &str) -> Option<String> {
    field(stderr, "STATE").map(str::to_owned)
}

#[cfg(test)]
#[path = "tests/engine.rs"]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
