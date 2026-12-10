// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-resolve/src/fs.rs
// Responsibility:   Read-only file system interface of the resolver and its implementation on std::fs.
// Dependencies:     std
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! File system access of the resolver.
//!
//! Resolution only reads: it tests whether a path is a file or a directory,
//! reads `package.json` files and computes real paths. The operations are the
//! trait [`ResolverFs`]. [`StdFs`] implements it on `std::fs`; the operations
//! never change a file, so they do not pass through the log of Nurt. The
//! tests of the crate use [`MemoryFs`](crate::MemoryFs).

use std::io::{self, Read};

/// Kind of an existing path, after following symbolic links.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FileKind {
    /// A file or any other entry that is not a directory.
    File,
    /// A directory.
    Directory,
}

/// Read-only file system operations that module resolution needs.
///
/// Paths are native path strings of the platform that the resolver is
/// configured for. An implementation may be shared between threads.
pub trait ResolverFs: Send + Sync {
    /// Kind of the entry at `path`, following symbolic links, or `None` when
    /// the path does not exist or cannot be examined.
    fn kind(&self, path: &str) -> Option<FileKind>;

    /// Whole content of the file at `path`.
    fn read(&self, path: &str) -> io::Result<Vec<u8>>;

    /// The first `max` bytes of the file at `path` (fewer for a shorter
    /// file). The default reads the whole file.
    fn read_prefix(&self, path: &str, max: usize) -> io::Result<Vec<u8>> {
        let mut bytes = self.read(path)?;
        bytes.truncate(max);
        Ok(bytes)
    }

    /// Real path of `path`: every symbolic link resolved.
    fn realpath(&self, path: &str) -> io::Result<String>;
}

/// [`ResolverFs`] on the file system of the host.
#[derive(Clone, Copy, Debug, Default)]
pub struct StdFs;

impl ResolverFs for StdFs {
    /// Returns whether the path is a file or a directory, or `None` when it does not exist.
    fn kind(&self, path: &str) -> Option<FileKind> {
        match std::fs::metadata(path) {
            Ok(metadata) if metadata.is_dir() => Some(FileKind::Directory),
            Ok(_) => Some(FileKind::File),
            Err(_) => None,
        }
    }

    /// Reads the whole file.
    fn read(&self, path: &str) -> io::Result<Vec<u8>> {
        std::fs::read(path)
    }

    /// Reads at most `max` bytes of the file.
    fn read_prefix(&self, path: &str, max: usize) -> io::Result<Vec<u8>> {
        let file = std::fs::File::open(path)?;
        let mut bytes = Vec::new();
        file.take(max as u64).read_to_end(&mut bytes)?;
        Ok(bytes)
    }

    /// Returns the real path of the file without the verbatim prefix.
    fn realpath(&self, path: &str) -> io::Result<String> {
        let real = std::fs::canonicalize(path)?;
        Ok(strip_verbatim_prefix(&real.to_string_lossy()))
    }
}

/// Removes the `\\?\` prefix that `canonicalize` adds on Windows:
/// `\\?\C:\dir` becomes `C:\dir` and `\\?\UNC\server\share` becomes
/// `\\server\share`.
pub(crate) fn strip_verbatim_prefix(path: &str) -> String {
    if let Some(rest) = path.strip_prefix("\\\\?\\UNC\\") {
        return format!("\\\\{rest}");
    }
    if let Some(rest) = path.strip_prefix("\\\\?\\") {
        return rest.to_string();
    }
    path.to_string()
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
