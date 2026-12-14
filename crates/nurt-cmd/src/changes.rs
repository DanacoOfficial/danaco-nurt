// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cmd::changes
// Responsibility:   The file changes of the internal commands, replaceable by a recorded layer.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The file changes of the internal commands.
//!
//! The commands `del`, `erase`, `copy`, `move`, `ren`, `rename`, `md`,
//! `mkdir`, `rd`, `rmdir` and `mklink` change files only through a
//! [`FileChanges`]. The interpreter starts with [`DirectChanges`], which calls
//! the file system of the process. The host of the interpreter installs
//! another implementation with
//! [`Interpreter::set_file_changes`](crate::interp::Interpreter::set_file_changes),
//! for example one that sends each change to the file layer and the log
//! of Nurt so that `nurt undo` can reverse it.
//!
//! Every method receives full paths. An error is an [`std::io::Error`]; the
//! commands turn its kind into the message of `cmd.exe`.

use std::io;
use std::path::Path;

/// The kind of link that `mklink` makes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkKind {
    /// A symbolic link to a file (`mklink`).
    FileSymbolic,
    /// A symbolic link to a directory (`mklink /D`).
    DirectorySymbolic,
    /// A hard link (`mklink /H`).
    Hard,
    /// A junction (`mklink /J`); a directory symbolic link on systems
    /// without junctions.
    Junction,
}

/// The file changes of the internal commands.
pub trait FileChanges: Send + Sync {
    /// Creates the directory and the missing directories above it.
    ///
    /// # Errors
    ///
    /// The error of the file system.
    fn create_directory(&self, path: &Path) -> io::Result<()>;

    /// Removes an empty directory, or with `recursive` the directory and
    /// everything in it.
    ///
    /// # Errors
    ///
    /// The error of the file system.
    fn remove_directory(&self, path: &Path, recursive: bool) -> io::Result<()>;

    /// Removes a file.
    ///
    /// # Errors
    ///
    /// The error of the file system.
    fn remove_file(&self, path: &Path) -> io::Result<()>;

    /// Writes `content` to `target`, replacing the file when it exists.
    ///
    /// # Errors
    ///
    /// The error of the file system.
    fn write_file(&self, target: &Path, content: &[u8]) -> io::Result<()>;

    /// Copies the file `source` to `target`, replacing the file when it
    /// exists.
    ///
    /// # Errors
    ///
    /// The error of the file system.
    fn copy_file(&self, source: &Path, target: &Path) -> io::Result<()>;

    /// Moves or renames a file or a directory.
    ///
    /// # Errors
    ///
    /// The error of the file system.
    fn rename(&self, source: &Path, target: &Path) -> io::Result<()>;

    /// Creates a link at `link` that points to `target`.
    ///
    /// # Errors
    ///
    /// The error of the file system, or [`io::ErrorKind::Unsupported`] when the
    /// system has no such link.
    fn create_link(&self, link: &Path, target: &Path, kind: LinkKind) -> io::Result<()>;
}

/// The file changes made directly in the file system of the process, without
/// a log.
#[derive(Debug, Clone, Copy, Default)]
pub struct DirectChanges;

impl FileChanges for DirectChanges {
    /// Creates the directory with its parents.
    fn create_directory(&self, path: &Path) -> io::Result<()> {
        std::fs::create_dir_all(path)
    }

    /// Removes the directory, with its content when recursive.
    fn remove_directory(&self, path: &Path, recursive: bool) -> io::Result<()> {
        if recursive {
            std::fs::remove_dir_all(path)
        } else {
            std::fs::remove_dir(path)
        }
    }

    /// Removes the file.
    fn remove_file(&self, path: &Path) -> io::Result<()> {
        std::fs::remove_file(path)
    }

    /// Writes the content to the file.
    fn write_file(&self, target: &Path, content: &[u8]) -> io::Result<()> {
        std::fs::write(target, content)
    }

    /// Copies the file.
    fn copy_file(&self, source: &Path, target: &Path) -> io::Result<()> {
        std::fs::copy(source, target).map(|_| ())
    }

    /// Renames the path.
    fn rename(&self, source: &Path, target: &Path) -> io::Result<()> {
        std::fs::rename(source, target)
    }

    /// Creates the link of the given kind.
    fn create_link(&self, link: &Path, target: &Path, kind: LinkKind) -> io::Result<()> {
        if kind == LinkKind::Hard {
            return std::fs::hard_link(target, link);
        }
        symbolic_link(link, target, kind)
    }
}

/// Creates a symbolic link on a Unix system, where all kinds are the same.
#[cfg(unix)]
fn symbolic_link(link: &Path, target: &Path, _kind: LinkKind) -> io::Result<()> {
    std::os::unix::fs::symlink(target, link)
}

/// Creates a symbolic link or a junction on Windows, depending on the kind.
#[cfg(windows)]
fn symbolic_link(link: &Path, target: &Path, kind: LinkKind) -> io::Result<()> {
    match kind {
        LinkKind::FileSymbolic | LinkKind::Hard => std::os::windows::fs::symlink_file(target, link),
        LinkKind::DirectorySymbolic | LinkKind::Junction => {
            std::os::windows::fs::symlink_dir(target, link)
        }
    }
}

/// Reports that links are not supported on this platform.
#[cfg(not(any(unix, windows)))]
fn symbolic_link(_link: &Path, _target: &Path, _kind: LinkKind) -> io::Result<()> {
    Err(io::Error::from(io::ErrorKind::Unsupported))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "tests assert by unwrapping")]
mod tests {
    use super::*;

    /// Covers the case: direct changes create copy rename and remove.
    #[test]
    fn direct_changes_create_copy_rename_and_remove() {
        let directory = tempfile::tempdir().unwrap();
        let changes = DirectChanges;
        let nested = directory.path().join("a").join("b");
        changes.create_directory(&nested).unwrap();
        let file = nested.join("x.txt");
        changes.write_file(&file, b"data").unwrap();
        let copy = nested.join("y.txt");
        changes.copy_file(&file, &copy).unwrap();
        let moved = directory.path().join("z.txt");
        changes.rename(&copy, &moved).unwrap();
        assert_eq!(std::fs::read(&moved).unwrap(), b"data");
        changes.remove_file(&moved).unwrap();
        assert!(
            changes
                .remove_directory(&directory.path().join("a"), false)
                .is_err()
        );
        changes
            .remove_directory(&directory.path().join("a"), true)
            .unwrap();
        assert!(!directory.path().join("a").exists());
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
