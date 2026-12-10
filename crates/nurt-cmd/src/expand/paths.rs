// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-cmd::expand::paths
// Responsibility:   Implementations of PathQuery: the system file system and an in-memory tree.
// Dependencies:     jiff, os
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Implementations of [`PathQuery`]: the file system of the system and an
//! in-memory tree for tests and for hosts that evaluate references without
//! a file system.

use std::collections::BTreeMap;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::expand::modifiers::{ATTRIBUTE_DIRECTORY, FileTime, PathQuery, qualify_path};
use crate::os;

/// [`PathQuery`] backed by the file system of the system.
///
/// On Windows the full and short forms of a path come from
/// `GetFullPathNameW` and `GetShortPathNameW`. On other systems the full
/// form is computed on the text against the current directory and there is
/// no short form.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemPathQuery;

impl SystemPathQuery {
    /// Returns the current directory as text.
    fn current_directory() -> String {
        std::env::current_dir()
            .map(|directory| directory.to_string_lossy().into_owned())
            .unwrap_or_default()
    }
}

impl PathQuery for SystemPathQuery {
    /// Returns the full path of the path.
    fn full_path(&self, path: &str) -> String {
        os::full_path(path).unwrap_or_else(|| {
            qualify_path(
                path,
                &Self::current_directory(),
                &|_: char| -> Option<String> { None },
            )
        })
    }

    /// Returns the attributes of the file, if it exists.
    fn attributes(&self, full_path: &str) -> Option<u32> {
        let metadata = std::fs::metadata(full_path).ok()?;
        Some(os::attributes_of(&metadata))
    }

    /// Returns the modification time of the file, if it exists.
    fn modified(&self, full_path: &str) -> Option<FileTime> {
        let metadata = std::fs::metadata(full_path).ok()?;
        file_time(metadata.modified().ok()?)
    }

    /// Returns the size of the file, if it exists.
    fn size(&self, full_path: &str) -> Option<u64> {
        let metadata = std::fs::metadata(full_path).ok()?;
        Some(if metadata.is_dir() { 0 } else { metadata.len() })
    }

    /// Returns the short path of the file, if it exists.
    fn short_path(&self, full_path: &str) -> Option<String> {
        os::short_path(full_path)
    }
}

/// Local time of `time` to the minute, `None` outside the supported range.
fn file_time(time: SystemTime) -> Option<FileTime> {
    let seconds = match time.duration_since(UNIX_EPOCH) {
        Ok(after) => i64::try_from(after.as_secs()).ok()?,
        Err(before) => -i64::try_from(before.duration().as_secs()).ok()?,
    };
    let zoned = jiff::Timestamp::from_second(seconds)
        .ok()?
        .to_zoned_datetime(jiff::tz::TimeZone::system());
    Some(FileTime {
        year: u16::try_from(zoned.year()).ok()?,
        month: u8::try_from(zoned.month()).ok()?,
        day: u8::try_from(zoned.day()).ok()?,
        hour: u8::try_from(zoned.hour()).ok()?,
        minute: u8::try_from(zoned.minute()).ok()?,
    })
}

/// Facts about one file of a [`VirtualPathQuery`].
#[derive(Debug, Clone)]
struct VirtualEntry {
    attributes: u32,
    size: u64,
    modified: FileTime,
    short: Option<String>,
}

/// [`PathQuery`] over an in-memory tree of files and directories.
///
/// Paths are Windows paths and are compared without regard to case. The
/// current directory and the current directory of other drives are set
/// explicitly.
///
/// # Examples
///
/// ```
/// use nurt_cmd::expand::modifiers::{ATTRIBUTE_ARCHIVE, FileTime, PathQuery};
/// use nurt_cmd::expand::paths::VirtualPathQuery;
///
/// let mut tree = VirtualPathQuery::new("C:\\work");
/// let time = FileTime { year: 2026, month: 12, day: 3, hour: 10, minute: 30 };
/// tree.add_file("C:\\work\\a.txt", 12, ATTRIBUTE_ARCHIVE, time);
/// assert_eq!(tree.full_path("a.txt"), "C:\\work\\a.txt");
/// assert_eq!(tree.size("C:\\WORK\\A.TXT"), Some(12));
/// assert!(!tree.exists("C:\\work\\b.txt"));
/// ```
#[derive(Debug, Clone)]
pub struct VirtualPathQuery {
    current: String,
    drives: BTreeMap<char, String>,
    entries: BTreeMap<String, VirtualEntry>,
}

impl VirtualPathQuery {
    /// Creates an empty tree whose current directory is `current_directory`.
    #[must_use]
    pub fn new(current_directory: &str) -> Self {
        Self {
            current: current_directory.to_owned(),
            drives: BTreeMap::new(),
            entries: BTreeMap::new(),
        }
    }

    /// Sets the current directory.
    pub fn set_current_directory(&mut self, directory: &str) {
        directory.clone_into(&mut self.current);
    }

    /// Sets the current directory of `drive`, used for paths such as
    /// `D:name` when `drive` is not the drive of the current directory.
    pub fn set_drive_directory(&mut self, drive: char, directory: &str) {
        self.drives
            .insert(drive.to_ascii_uppercase(), directory.to_owned());
    }

    /// Adds a file with its size, attribute bits and modification time.
    pub fn add_file(&mut self, path: &str, size: u64, attributes: u32, modified: FileTime) {
        let key = self.key(path);
        self.entries.insert(
            key,
            VirtualEntry {
                attributes,
                size,
                modified,
                short: None,
            },
        );
    }

    /// Adds a directory with its modification time.
    pub fn add_directory(&mut self, path: &str, modified: FileTime) {
        self.add_file(path, 0, ATTRIBUTE_DIRECTORY, modified);
    }

    /// Sets the short (8.3) form of an entry that was added before.
    pub fn set_short_name(&mut self, path: &str, short: &str) {
        let key = self.key(path);
        if let Some(entry) = self.entries.get_mut(&key) {
            entry.short = Some(short.to_owned());
        }
    }

    /// Key of `path` in the tree: the fully qualified path in upper case
    /// without a trailing backslash, except for a drive root.
    fn key(&self, path: &str) -> String {
        let full = self.full_path(path);
        let trimmed = if full.len() > 3 {
            full.trim_end_matches('\\')
        } else {
            full.as_str()
        };
        trimmed.to_uppercase()
    }

    /// Returns the entry of the virtual file system for the path.
    fn entry(&self, full_path: &str) -> Option<&VirtualEntry> {
        self.entries.get(&self.key(full_path))
    }
}

impl PathQuery for VirtualPathQuery {
    /// Returns the full path of the path in the virtual file system.
    fn full_path(&self, path: &str) -> String {
        qualify_path(path, &self.current, &|drive: char| {
            self.drives.get(&drive).cloned()
        })
    }

    /// Returns the attributes of the virtual entry.
    fn attributes(&self, full_path: &str) -> Option<u32> {
        self.entry(full_path).map(|entry| entry.attributes)
    }

    /// Returns the modification time of the virtual entry.
    fn modified(&self, full_path: &str) -> Option<FileTime> {
        self.entry(full_path).map(|entry| entry.modified)
    }

    /// Returns the size of the virtual entry.
    fn size(&self, full_path: &str) -> Option<u64> {
        self.entry(full_path).map(|entry| entry.size)
    }

    /// Returns the short path of the virtual entry.
    fn short_path(&self, full_path: &str) -> Option<String> {
        self.entry(full_path).and_then(|entry| entry.short.clone())
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
