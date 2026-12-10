// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-git-transport::sign::error
// Responsibility:   Errors of signing.
// Dependencies:     nurt_contracts, serde_json
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Errors of signing.

use std::path::Path;

use nurt_contracts::error::{Error, ErrorCode};
use nurt_contracts::record::SignatureFormat;
use serde_json::Value;

pub(crate) const NO_KEY: &str = "no_key";
pub(crate) const AGENT_UNAVAILABLE: &str = "agent_unavailable";
pub(crate) const KEY_LOCKED: &str = "key_locked";
pub(crate) const UNSUPPORTED_FORMAT: &str = "unsupported_format";
pub(crate) const PROGRAM_UNAVAILABLE: &str = "program_unavailable";
pub(crate) const PROGRAM_FAILED: &str = "program_failed";

/// Builds the signing error with the problem and the message.
pub(crate) fn sign_error(problem: &str, message: impl Into<String>) -> Error {
    Error::new(ErrorCode::GitSign, message).with_problem(problem)
}

/// Builds the error for the unsupported signature format.
pub(crate) fn unsupported_format(format: SignatureFormat) -> Error {
    sign_error(
        UNSUPPORTED_FORMAT,
        format!(
            "signature format `{format}` is not supported; set `gpg.format` to `openpgp` or `ssh`, or use a signer that runs `gpg.x509.program`"
        ),
    )
    .with_detail("format", Value::String(format.as_str().to_owned()))
}

/// Builds the error for the missing signing key.
pub(crate) fn no_key(message: impl Into<String>) -> Error {
    sign_error(NO_KEY, message)
}

/// Builds the error for the unavailable agent.
pub(crate) fn agent_unavailable(message: impl Into<String>) -> Error {
    sign_error(AGENT_UNAVAILABLE, message)
}

/// Builds the error for the unavailable signing program.
pub(crate) fn program_unavailable(message: impl Into<String>) -> Error {
    sign_error(PROGRAM_UNAVAILABLE, message)
}

/// Builds the error for the failed signing program.
pub(crate) fn program_failed(message: impl Into<String>) -> Error {
    sign_error(PROGRAM_FAILED, message)
}

/// Builds the error for the locked key.
pub(crate) fn key_locked(message: impl Into<String>) -> Error {
    sign_error(KEY_LOCKED, message)
}

/// Adds the path to the error as a detail.
pub(crate) fn with_path(error: Error, name: &str, path: &Path) -> Error {
    error.with_detail(name, Value::String(path.display().to_string()))
}

/// Builds the error for the failed access to the path.
pub(crate) fn io_error(path: &Path, source: &std::io::Error) -> Error {
    let code = match source.kind() {
        std::io::ErrorKind::PermissionDenied => ErrorCode::Permission,
        std::io::ErrorKind::NotFound => ErrorCode::NotFound,
        _ => ErrorCode::Io,
    };
    Error::new(code, format!("cannot read `{}`: {source}", path.display()))
        .with_detail("path", Value::String(path.display().to_string()))
}

/// Returns whether the error describes the problem.
pub(crate) fn is_problem(error: &Error, problem: &str) -> bool {
    error.code() == ErrorCode::GitSign && error.data().problem.as_deref() == Some(problem)
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
