// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-resolve/src/memory.rs
// Responsibility:   In-memory file system for the resolver, with files, directories and symbolic links.
// Dependencies:     std, crate::fs, crate::platform
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! In-memory file system.
//!
//! [`MemoryFs`] implements [`ResolverFs`] on a tree that lives in memory. It
//! follows the path conventions of a [`PathStyle`], so a test builds a Windows
//! tree (`C:\app\index.js`, UNC roots, case-insensitive names) on any host.
//! Parent directories are created implicitly. Symbolic links resolve with the
//! same rules as on disk: a relative target is relative to the directory of
//! the link, and a chain of more than 40 links fails.

use std::collections::{BTreeMap, VecDeque};
use std::io;

use crate::fs::{FileKind, ResolverFs};
use crate::platform::PathStyle;

#[derive(Clone, Debug)]
enum Entry {
    File(Vec<u8>),
    Directory,
    Symlink(String),
    Unreadable(io::ErrorKind),
}

/// File system that lives in memory.
#[derive(Clone, Debug)]
pub struct MemoryFs {
    style: PathStyle,
    entries: BTreeMap<String, Entry>,
}

const MAX_LINKS: usize = 40;

impl MemoryFs {
    /// Empty file system with the conventions of `style`. The root of the
    /// POSIX tree exists; a Windows tree gets its roots with the first entry.
    pub fn new(style: PathStyle) -> MemoryFs {
        let mut fs = MemoryFs {
            style,
            entries: BTreeMap::new(),
        };
        if !style.is_windows() {
            fs.entries.insert(style.cache_key("/"), Entry::Directory);
        }
        fs
    }

    /// Empty file system with POSIX conventions.
    pub fn posix() -> MemoryFs {
        MemoryFs::new(PathStyle::POSIX)
    }

    /// Conventions of the tree.
    pub fn style(&self) -> PathStyle {
        self.style
    }

    /// Adds a file; the missing parent directories are created.
    pub fn add_file(&mut self, path: &str, contents: impl AsRef<[u8]>) -> &mut MemoryFs {
        let normalized = self.style.normalize(path);
        self.ensure_parents(&normalized);
        self.entries.insert(
            self.style.cache_key(&normalized),
            Entry::File(contents.as_ref().to_vec()),
        );
        self
    }

    /// Adds a directory; the missing parent directories are created.
    pub fn add_directory(&mut self, path: &str) -> &mut MemoryFs {
        let normalized = self.style.normalize(path);
        self.ensure_parents(&normalized);
        self.entries
            .entry(self.style.cache_key(&normalized))
            .or_insert(Entry::Directory);
        self
    }

    /// Adds a symbolic link at `link` that points to `target`. A relative
    /// target is relative to the directory of the link.
    pub fn add_symlink(&mut self, link: &str, target: &str) -> &mut MemoryFs {
        let normalized = self.style.normalize(link);
        self.ensure_parents(&normalized);
        self.entries.insert(
            self.style.cache_key(&normalized),
            Entry::Symlink(target.to_string()),
        );
        self
    }

    /// Adds a file whose reading fails with `kind`, for example
    /// `PermissionDenied`.
    pub fn add_unreadable_file(&mut self, path: &str, kind: io::ErrorKind) -> &mut MemoryFs {
        let normalized = self.style.normalize(path);
        self.ensure_parents(&normalized);
        self.entries
            .insert(self.style.cache_key(&normalized), Entry::Unreadable(kind));
        self
    }

    /// Adds the missing parent directories of the path.
    fn ensure_parents(&mut self, normalized: &str) {
        let mut current = self.style.dirname(normalized);
        let mut previous = normalized.to_string();
        while current != previous {
            self.entries
                .entry(self.style.cache_key(&current))
                .or_insert(Entry::Directory);
            previous = current.clone();
            current = self.style.dirname(&current);
        }
    }

    /// Returns the entry of the path.
    fn entry(&self, path: &str) -> Option<&Entry> {
        self.entries
            .get(&self.style.cache_key(&self.style.normalize(path)))
    }

    /// Returns the target of the symbolic link, `None` for another entry, or a not found error.
    fn read_link(&self, path: &str) -> io::Result<Option<String>> {
        match self.entry(path) {
            Some(Entry::Symlink(target)) => Ok(Some(target.clone())),
            Some(_) => Ok(None),
            None => Err(io::Error::from(io::ErrorKind::NotFound)),
        }
    }
}

impl ResolverFs for MemoryFs {
    /// Returns the kind of the entry at the real path of the path.
    fn kind(&self, path: &str) -> Option<FileKind> {
        let real = self.realpath(path).ok()?;
        match self.entry(&real)? {
            Entry::Directory => Some(FileKind::Directory),
            Entry::File(_) | Entry::Unreadable(_) => Some(FileKind::File),
            Entry::Symlink(_) => None,
        }
    }

    /// Reads the file at the real path of the path.
    fn read(&self, path: &str) -> io::Result<Vec<u8>> {
        let real = self.realpath(path)?;
        match self.entry(&real) {
            Some(Entry::File(bytes)) => Ok(bytes.clone()),
            Some(Entry::Unreadable(kind)) => Err(io::Error::new(*kind, "the file cannot be read")),
            Some(Entry::Directory) => Err(io::Error::from(io::ErrorKind::IsADirectory)),
            Some(Entry::Symlink(_)) | None => Err(io::Error::from(io::ErrorKind::NotFound)),
        }
    }

    /// Returns the real path of the absolute path in the memory tree.
    fn realpath(&self, path: &str) -> io::Result<String> {
        let style = self.style;
        if !style.is_absolute(path) {
            return Err(io::Error::from(io::ErrorKind::InvalidInput));
        }
        let normalized = style.normalize(path);
        let (root, rest) = style.split_root(&normalized);
        let mut current = root;
        let mut pending: VecDeque<String> = rest
            .split(|c| style.is_separator(c))
            .filter(|segment| !segment.is_empty())
            .map(str::to_string)
            .collect();
        let mut links = 0usize;
        while let Some(segment) = pending.pop_front() {
            let candidate = style.join_segment(&current, &segment);
            match self.read_link(&candidate)? {
                None => current = candidate,
                Some(target) => {
                    links += 1;
                    if links > MAX_LINKS {
                        return Err(io::Error::other("too many levels of symbolic links"));
                    }
                    let resolved = style.resolve(&current, &target);
                    let (new_root, new_rest) = style.split_root(&resolved);
                    current = new_root;
                    let front: Vec<String> = new_rest
                        .split(|c| style.is_separator(c))
                        .filter(|part| !part.is_empty())
                        .map(str::to_string)
                        .collect();
                    for part in front.into_iter().rev() {
                        pending.push_front(part);
                    }
                }
            }
        }
        if self.entry(&current).is_none() {
            return Err(io::Error::from(io::ErrorKind::NotFound));
        }
        Ok(current)
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
