// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-sys::admin::native::procsys
// Responsibility:   Kernel parameters read and written through the files below `/proc/sys`.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Kernel parameters read and written through the files below `/proc/sys`.
//!
//! The name of a parameter is converted to the path of its file as `sysctl(8)`
//! does: `net.ipv4.ip_forward` is `net/ipv4/ip_forward`, and a name that
//! starts with a slash separator (`net/ipv4/conf/eth0.100/rp_filter`) keeps
//! its dots, which belong to the name of an interface.

use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

use nurt_contracts::error::{Error, ErrorCode};

use super::{NativeError, NativeResult};

/// Directory of the kernel parameters.
pub(super) const ROOT: &str = "/proc/sys";

/// Path of the file of `key` below the root, `None` for a name that is not a
/// parameter: an empty part, `.` or `..`.
pub(super) fn relative_path(key: &str) -> Option<String> {
    let path: String = match key
        .find(['.', '/'])
        .and_then(|at| key.as_bytes().get(at).copied())
    {
        Some(b'.') => key
            .chars()
            .map(|c| match c {
                '.' => '/',
                '/' => '.',
                other => other,
            })
            .collect(),
        _ => key.to_owned(),
    };
    let good = path
        .split('/')
        .all(|part| !part.is_empty() && part != "." && part != "..");
    good.then_some(path)
}

/// Returns the path of the kernel parameter.
fn locate(root: &Path, key: &str) -> NativeResult<PathBuf> {
    if !root.is_dir() {
        return Err(NativeError::unavailable(format!(
            "`{}` is not available",
            root.display()
        )));
    }
    let relative = relative_path(key).ok_or_else(|| {
        NativeError::Failed(Error::new(
            ErrorCode::InvalidValue,
            format!("`{key}` is not a kernel parameter name"),
        ))
    })?;
    Ok(root.join(relative))
}

/// Value of `key`, `None` when the kernel has no such parameter.
///
/// Several values of one parameter keep the tabs of the file.
pub(super) fn read(root: &Path, key: &str) -> NativeResult<Option<String>> {
    let path = locate(root, key)?;
    match std::fs::read_to_string(&path) {
        Ok(text) => Ok(Some(text.trim().to_owned())),
        Err(error) => match error.kind() {
            ErrorKind::NotFound | ErrorKind::IsADirectory | ErrorKind::NotADirectory => Ok(None),
            ErrorKind::PermissionDenied => Err(NativeError::denied(format!(
                "cannot read the kernel parameter `{key}`: {error}"
            ))),
            _ => Err(NativeError::Failed(Error::new(
                ErrorCode::Io,
                format!("cannot read the kernel parameter `{key}`: {error}"),
            ))),
        },
    }
}

/// Writes `value` to the file of `key`.
pub(super) fn write(root: &Path, key: &str, value: &str) -> NativeResult<()> {
    let path = locate(root, key)?;
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .open(&path)
        .map_err(|error| failure(key, value, &error))?;
    let mut text = value.to_owned();
    text.push('\n');
    file.write_all(text.as_bytes())
        .map_err(|error| failure(key, value, &error))
}

/// Builds the error of a failed write of a kernel parameter.
fn failure(key: &str, value: &str, error: &std::io::Error) -> NativeError {
    if error.raw_os_error() == Some(libc::EROFS) {
        return NativeError::unavailable(format!("the kernel parameters are read-only: {error}"));
    }
    match error.kind() {
        ErrorKind::PermissionDenied => NativeError::denied(format!(
            "cannot write the kernel parameter `{key}`: {error}"
        )),
        ErrorKind::NotFound => NativeError::Failed(Error::new(
            ErrorCode::NotFound,
            format!("there is no kernel parameter `{key}`"),
        )),
        _ => NativeError::Failed(Error::new(
            ErrorCode::StageFailed,
            format!("the kernel did not accept `{value}` for `{key}`: {error}"),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Builds a directory tree of parameters for the tests.
    fn tree() -> tempfile::TempDir {
        let dir = tempfile::tempdir().expect("temporary directory");
        std::fs::create_dir_all(dir.path().join("net/ipv4/conf/eth0.100")).expect("directories");
        std::fs::write(dir.path().join("net/ipv4/ip_forward"), "0\n").expect("file");
        std::fs::write(
            dir.path().join("net/ipv4/tcp_rmem"),
            "4096\t131072\t6291456\n",
        )
        .expect("file");
        std::fs::write(dir.path().join("net/ipv4/conf/eth0.100/rp_filter"), "1\n").expect("file");
        dir
    }

    /// Covers the case: a dotted name becomes a path.
    #[test]
    fn a_dotted_name_becomes_a_path() {
        assert_eq!(
            relative_path("net.ipv4.ip_forward").as_deref(),
            Some("net/ipv4/ip_forward")
        );
        assert_eq!(
            relative_path("vm.swappiness").as_deref(),
            Some("vm/swappiness")
        );
    }

    /// Covers the case: a slashed name keeps the dots of its parts.
    #[test]
    fn a_slashed_name_keeps_the_dots_of_its_parts() {
        assert_eq!(
            relative_path("net/ipv4/conf/eth0.100/rp_filter").as_deref(),
            Some("net/ipv4/conf/eth0.100/rp_filter")
        );
    }

    /// Covers the case: a dotted name with a slash swaps both separators.
    #[test]
    fn a_dotted_name_with_a_slash_swaps_both_separators() {
        assert_eq!(
            relative_path("net.ipv4.conf.eth0/100.rp_filter").as_deref(),
            Some("net/ipv4/conf/eth0.100/rp_filter")
        );
    }

    /// Covers the case: names that leave the tree are refused.
    #[test]
    fn names_that_leave_the_tree_are_refused() {
        assert_eq!(relative_path("net..ipv4"), None);
        assert_eq!(relative_path("../etc/passwd"), None);
        assert_eq!(relative_path("net/./ipv4"), None);
        assert_eq!(relative_path("net.ipv4."), None);
        assert_eq!(relative_path(".net"), None);
    }

    /// Covers the case: a value is read and trimmed.
    #[test]
    fn a_value_is_read_and_trimmed() {
        let dir = tree();
        assert_eq!(
            read(dir.path(), "net.ipv4.ip_forward").expect("read"),
            Some("0".to_owned())
        );
        assert_eq!(
            read(dir.path(), "net.ipv4.tcp_rmem").expect("read"),
            Some("4096\t131072\t6291456".to_owned())
        );
        assert_eq!(
            read(dir.path(), "net/ipv4/conf/eth0.100/rp_filter").expect("read"),
            Some("1".to_owned())
        );
    }

    /// Covers the case: a missing parameter and a directory are not parameters.
    #[test]
    fn a_missing_parameter_and_a_directory_are_not_parameters() {
        let dir = tree();
        assert_eq!(read(dir.path(), "net.ipv4.nothing").expect("read"), None);
        assert_eq!(read(dir.path(), "net.ipv4").expect("read"), None);
        assert_eq!(read(dir.path(), "kernel.hostname").expect("read"), None);
    }

    /// Covers the case: an invalid name is an error and not a missing parameter.
    #[test]
    fn an_invalid_name_is_an_error_and_not_a_missing_parameter() {
        let dir = tree();
        let error = read(dir.path(), "net..ipv4").expect_err("an error");
        assert!(matches!(error, NativeError::Failed(_)), "{error:?}");
    }

    /// Covers the case: a value is written with a newline.
    #[test]
    fn a_value_is_written_with_a_newline() {
        let dir = tree();
        write(dir.path(), "net.ipv4.ip_forward", "1").expect("write");
        let text = std::fs::read_to_string(dir.path().join("net/ipv4/ip_forward")).expect("file");
        assert_eq!(text, "1\n");
    }

    /// Covers the case: writing a missing parameter fails with not found.
    #[test]
    fn writing_a_missing_parameter_fails_with_not_found() {
        let dir = tree();
        let error = write(dir.path(), "net.ipv4.nothing", "1").expect_err("an error");
        match error {
            NativeError::Failed(error) => assert_eq!(error.code(), ErrorCode::NotFound),
            other => panic!("unexpected {other:?}"),
        }
    }

    /// Covers the case: a missing root makes the interface unavailable.
    #[test]
    fn a_missing_root_makes_the_interface_unavailable() {
        let dir = tempfile::tempdir().expect("temporary directory");
        let missing = dir.path().join("absent");
        let error = read(&missing, "vm.swappiness").expect_err("an error");
        assert!(matches!(error, NativeError::Unavailable(_)), "{error:?}");
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
