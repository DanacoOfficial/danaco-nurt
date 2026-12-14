// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-shcompat::runtime::testexpr
// Responsibility:   The operators of `test`, `[` and `[[`: file tests and comparisons.
// Dependencies:     state, sys
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The operators of `test`, `[` and `[[`: file tests and comparisons.

use std::os::unix::fs::{FileTypeExt, MetadataExt};

use super::sys;
use crate::state::effective_uid;

/// Runs a unary file test; `None` when `op` is not a file test.
pub(crate) fn file_test(op: &str, arg: &str) -> Option<bool> {
    let follow = || std::fs::metadata(arg).ok();
    Some(match op {
        "-e" | "-a" => follow().is_some(),
        "-f" => follow().is_some_and(|m| m.is_file()),
        "-d" => follow().is_some_and(|m| m.is_dir()),
        "-L" | "-h" => std::fs::symlink_metadata(arg).is_ok_and(|m| m.file_type().is_symlink()),
        "-s" => follow().is_some_and(|m| m.len() > 0),
        "-r" => sys::access(arg, 4),
        "-w" => sys::access(arg, 2),
        "-x" => sys::access(arg, 1),
        "-b" => follow().is_some_and(|m| m.file_type().is_block_device()),
        "-c" => follow().is_some_and(|m| m.file_type().is_char_device()),
        "-p" => follow().is_some_and(|m| m.file_type().is_fifo()),
        "-S" => follow().is_some_and(|m| m.file_type().is_socket()),
        "-u" => follow().is_some_and(|m| m.mode() & 0o4000 != 0),
        "-g" => follow().is_some_and(|m| m.mode() & 0o2000 != 0),
        "-k" => follow().is_some_and(|m| m.mode() & 0o1000 != 0),
        "-O" => follow().is_some_and(|m| m.uid() == effective_uid()),
        "-G" => follow().is_some_and(|m| m.gid() == sys::effective_gid()),
        "-N" => follow().is_some_and(|m| m.mtime() > m.atime()),
        "-t" => arg.trim().parse::<i32>().is_ok_and(sys::isatty),
        _ => return None,
    })
}

/// Compares two files: `-nt`, `-ot` and `-ef`; `None` for another operator.
pub(crate) fn file_compare(op: &str, left: &str, right: &str) -> Option<bool> {
    let a = std::fs::metadata(left).ok();
    let b = std::fs::metadata(right).ok();
    Some(match op {
        "-nt" => match (&a, &b) {
            (Some(a), Some(b)) => (a.mtime(), a.mtime_nsec()) > (b.mtime(), b.mtime_nsec()),
            (Some(_), None) => true,
            _ => false,
        },
        "-ot" => match (&a, &b) {
            (Some(a), Some(b)) => (a.mtime(), a.mtime_nsec()) < (b.mtime(), b.mtime_nsec()),
            (None, Some(_)) => true,
            _ => false,
        },
        "-ef" => match (&a, &b) {
            (Some(a), Some(b)) => a.dev() == b.dev() && a.ino() == b.ino(),
            _ => false,
        },
        _ => return None,
    })
}

/// Compares two integers with `-eq`, `-ne`, `-lt`, `-le`, `-gt` or `-ge`.
pub(crate) fn compare_numbers(op: &str, left: i64, right: i64) -> Option<bool> {
    Some(match op {
        "-eq" => left == right,
        "-ne" => left != right,
        "-lt" => left < right,
        "-le" => left <= right,
        "-gt" => left > right,
        "-ge" => left >= right,
        _ => return None,
    })
}

/// Parses the operand of an integer comparison in `test`: optional spaces and
/// sign, then decimal digits.
pub(crate) fn parse_integer(text: &str) -> Option<i64> {
    let trimmed = text.trim();
    let digits = trimmed
        .strip_prefix('-')
        .or_else(|| trimmed.strip_prefix('+'))
        .unwrap_or(trimmed);
    if digits.is_empty() || !digits.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    trimmed.parse::<i64>().ok()
}

#[cfg(test)]
mod tests {
    use super::{compare_numbers, file_compare, file_test, parse_integer};

    /// Covers the case: tests files and directories.
    #[test]
    fn tests_files_and_directories() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.txt");
        std::fs::write(&file, "x").unwrap();
        let file = file.to_string_lossy().into_owned();
        let directory = dir.path().to_string_lossy().into_owned();
        assert_eq!(file_test("-f", &file), Some(true));
        assert_eq!(file_test("-d", &file), Some(false));
        assert_eq!(file_test("-d", &directory), Some(true));
        assert_eq!(file_test("-s", &file), Some(true));
        assert_eq!(file_test("-e", "/nonexistent/path"), Some(false));
        assert_eq!(file_test("-r", &file), Some(true));
        assert_eq!(file_test("-z", &file), None);
    }

    /// Covers the case: compares files.
    #[test]
    fn compares_files() {
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("a");
        std::fs::write(&a, "").unwrap();
        let a = a.to_string_lossy().into_owned();
        assert_eq!(file_compare("-ef", &a, &a), Some(true));
        assert_eq!(file_compare("-nt", &a, "/nonexistent/path"), Some(true));
        assert_eq!(file_compare("-ot", &a, "/nonexistent/path"), Some(false));
    }

    /// Covers the case: compares and parses integers.
    #[test]
    fn compares_and_parses_integers() {
        assert_eq!(compare_numbers("-lt", 1, 2), Some(true));
        assert_eq!(compare_numbers("-ge", 1, 2), Some(false));
        assert_eq!(compare_numbers("-xx", 1, 2), None);
        assert_eq!(parse_integer(" -12 "), Some(-12));
        assert_eq!(parse_integer("+3"), Some(3));
        assert_eq!(parse_integer("1x"), None);
        assert_eq!(parse_integer(""), None);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
