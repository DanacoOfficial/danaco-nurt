// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/fs/errmap.rs
// Responsibility:   Mapping of file system and log errors to libuv codes and Node errors.
// Dependencies:     nurt_contracts, nurt_js, crate::uv, crate::errors
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Mapping of errors to the errors that Node throws.
//!
//! The functions of the binding fail with an [`FsFailure`]: either the
//! description of a failed system call ([`UvException`], the error of
//! `UVException` in Node, with `errno`, `code`, `syscall`, `path` and `dest`)
//! or an error that Node raises with an `ERR_*` code of its own.

use nurt_contracts::error::Error as ContractError;
use nurt_contracts::fs::{FsError, FsErrorKind};
use nurt_js::{ErrorKind, ErrorSpec, Thrown};

use crate::errors;
use crate::uv::{self, UV_UNKNOWN, UvException};

/// Failure of an operation of the binding.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FsFailure {
    /// A failed system call.
    Uv(UvException),
    /// An error with an `ERR_*` code of Node.
    Coded {
        /// The `code` property.
        code: String,
        /// The message.
        message: String,
    },
}

/// Result of an operation of the binding.
pub type OpResult<T> = Result<T, FsFailure>;

impl From<UvException> for FsFailure {
    /// Converts the exception of the library to a failure.
    fn from(exception: UvException) -> FsFailure {
        FsFailure::Uv(exception)
    }
}

impl FsFailure {
    /// Failure with an `ERR_*` code.
    pub fn coded(code: &str, message: impl Into<String>) -> FsFailure {
        FsFailure::Coded {
            code: code.to_owned(),
            message: message.into(),
        }
    }

    /// The libuv code of the failure; `None` for a failure with an `ERR_*`
    /// code.
    pub fn errno(&self) -> Option<i32> {
        match self {
            FsFailure::Uv(exception) => Some(exception.errno),
            FsFailure::Coded { .. } => None,
        }
    }

    /// Name of the libuv error, for example `ENOENT`; the `ERR_*` code of a
    /// coded failure.
    pub fn code(&self) -> String {
        match self {
            FsFailure::Uv(exception) => exception.code(),
            FsFailure::Coded { code, .. } => code.clone(),
        }
    }

    /// Description of the error object.
    pub fn to_spec(&self) -> ErrorSpec {
        match self {
            FsFailure::Uv(exception) => exception.to_error_spec(),
            FsFailure::Coded { code, message } => {
                ErrorSpec::new(ErrorKind::Error, message.clone()).with_code(code.clone())
            }
        }
    }

    /// The failure that throws the error object.
    pub fn into_thrown(self) -> Thrown {
        match self {
            FsFailure::Uv(exception) => exception.into_thrown(),
            FsFailure::Coded { code, message } => {
                errors::node_error(ErrorKind::Error, &code, message)
            }
        }
    }
}

impl From<FsFailure> for Thrown {
    /// Converts the failure to a thrown error.
    fn from(failure: FsFailure) -> Thrown {
        failure.into_thrown()
    }
}

/// Code of the libuv error with the given name; the unknown code for a name
/// that libuv does not have.
pub fn named(name: &str) -> i32 {
    uv::code_of_name(name).unwrap_or(UV_UNKNOWN)
}

/// Returns the error number of the code on Unix.
#[cfg(unix)]
fn native_errno(code: i32) -> i32 {
    -code
}

/// Returns the error number of the code on Windows.
#[cfg(not(unix))]
fn native_errno(code: i32) -> i32 {
    uv::from_windows_error(u32::try_from(code).unwrap_or(u32::MAX))
}

/// The libuv code of a classified file system error: the code of the
/// operating system when the error carries one, otherwise the code of its
/// kind.
pub fn fs_errno(error: &FsError) -> i32 {
    if let Some(code) = error.os_code
        && code > 0 {
            return native_errno(code);
        }
    named(match error.kind {
        FsErrorKind::NotFound => "ENOENT",
        FsErrorKind::PermissionDenied => "EACCES",
        FsErrorKind::Privilege => "EPERM",
        FsErrorKind::Exists => "EEXIST",
        FsErrorKind::InUse | FsErrorKind::Stale => "EBUSY",
        FsErrorKind::NoSpace => "ENOSPC",
        FsErrorKind::QuotaExceeded => "EDQUOT",
        FsErrorKind::CrossDevice => "EXDEV",
        FsErrorKind::Unsupported => "ENOSYS",
        FsErrorKind::ReadOnly => "EROFS",
        FsErrorKind::InvalidPath => "EINVAL",
        FsErrorKind::NotADirectory => "ENOTDIR",
        FsErrorKind::IsADirectory => "EISDIR",
        FsErrorKind::NotEmpty => "ENOTEMPTY",
        FsErrorKind::NameTooLong => "ENAMETOOLONG",
        FsErrorKind::Loop => "ELOOP",
        FsErrorKind::Interrupted => "EINTR",
        _ => "EIO",
    })
}

/// The libuv code of an error of the log. The log reports the target
/// errors with the codes of the language, so only the classes survive.
pub fn contract_errno(error: &ContractError) -> i32 {
    named(match error.code().as_str() {
        "E_NOT_FOUND" => "ENOENT",
        "E_EXISTS" => "EEXIST",
        "E_PERMISSION" => "EACCES",
        "E_PRIVILEGE" => "EPERM",
        "E_IN_USE" | "E_STALE" => "EBUSY",
        "E_NO_SPACE" => "ENOSPC",
        "E_CANCELLED" => "ECANCELED",
        _ => "EIO",
    })
}

/// `true` for an error that says the log itself could not do its work,
/// as opposed to an error of the target. Such an error that arises before the
/// first change never refuses an operation: the operation is repeated
/// without the log.
pub fn is_log_failure(error: &ContractError) -> bool {
    let code = error.code().as_str();
    code.starts_with("E_LOG_") || code.starts_with("E_TRASH_")
}

/// Description of a failed system call.
pub fn uv_failure(errno: i32, syscall: &str, path: &str) -> FsFailure {
    FsFailure::Uv(UvException::new(errno, syscall).with_path(path))
}

/// Description of a failed system call with two paths.
pub fn uv_failure2(errno: i32, syscall: &str, path: &str, dest: &str) -> FsFailure {
    FsFailure::Uv(
        UvException::new(errno, syscall)
            .with_path(path)
            .with_dest(dest),
    )
}

#[cfg(test)]
mod tests {
    use super::{FsFailure, fs_errno, named};
    use nurt_contracts::fs::{FsError, FsErrorKind};

    /// Covers the case: kinds map to the codes of libuv.
    #[test]
    fn kinds_map_to_the_codes_of_libuv() {
        let missing = FsError::new(FsErrorKind::NotFound, "stat", None);
        assert_eq!(fs_errno(&missing), named("ENOENT"));
        let exists = FsError::new(FsErrorKind::Exists, "mkdir", None);
        assert_eq!(fs_errno(&exists), named("EEXIST"));
    }

    /// Covers the case: an operating system code wins over the kind.
    #[test]
    fn an_operating_system_code_wins_over_the_kind() {
        let mut error = FsError::new(FsErrorKind::Io, "rename", None);
        error.os_code = Some(if cfg!(unix) { 20 } else { 3 });
        let code = fs_errno(&error);
        assert!(code < 0);
        assert_ne!(code, named("EIO"));
    }

    /// Covers the case: a coded failure reports its code.
    #[test]
    fn a_coded_failure_reports_its_code() {
        let failure = FsFailure::coded("ERR_FS_EISDIR", "Path is a directory");
        assert_eq!(failure.code(), "ERR_FS_EISDIR");
        assert_eq!(failure.errno(), None);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
