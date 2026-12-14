// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/fs/stat.rs
// Responsibility:   Stat records in the field order of Node and their transfer to the stat arrays.
// Dependencies:     std, nurt_js
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Stat records in the field order of Node.
//!
//! `fs.stat` and its relatives do not return objects from the binding. They
//! fill an array of numbers (`statValues`, or `bigintStatValues` with the
//! `bigint` option) and `lib/internal/fs/utils.js` builds the `Stats` object
//! from it. The order of the 18 fields is the one of `FsStatsOffset` in
//! `node_file.h`; `statfs` uses the 8 fields of `FsStatFsOffset`.

use std::fs::Metadata;
use std::time::{SystemTime, UNIX_EPOCH};

use nurt_js::{JsResult, Scope, TypedArrayKind, Value};

/// Number of fields of one stat record (`kFsStatsFieldsNumber`).
pub const STAT_FIELDS: usize = 18;

/// Number of fields of one statfs record.
pub const STATFS_FIELDS: usize = 8;

/// Index of `st_dev`.
pub const DEV: usize = 0;
/// Index of `st_mode`.
pub const MODE: usize = 1;
/// Index of `st_nlink`.
pub const NLINK: usize = 2;
/// Index of `st_uid`.
pub const UID: usize = 3;
/// Index of `st_gid`.
pub const GID: usize = 4;
/// Index of `st_rdev`.
pub const RDEV: usize = 5;
/// Index of `st_blksize`.
pub const BLKSIZE: usize = 6;
/// Index of `st_ino`.
pub const INO: usize = 7;
/// Index of `st_size`.
pub const SIZE: usize = 8;
/// Index of `st_blocks`.
pub const BLOCKS: usize = 9;
/// Index of the seconds of the access time.
pub const ATIME_SEC: usize = 10;
/// Index of the nanoseconds of the access time.
pub const ATIME_NSEC: usize = 11;
/// Index of the seconds of the modification time.
pub const MTIME_SEC: usize = 12;
/// Index of the nanoseconds of the modification time.
pub const MTIME_NSEC: usize = 13;
/// Index of the seconds of the change time.
pub const CTIME_SEC: usize = 14;
/// Index of the nanoseconds of the change time.
pub const CTIME_NSEC: usize = 15;
/// Index of the seconds of the birth time.
pub const BIRTH_SEC: usize = 16;
/// Index of the nanoseconds of the birth time.
pub const BIRTH_NSEC: usize = 17;

/// File type bits of `st_mode`.
pub const S_IFMT: u32 = 0o170_000;
/// Regular file.
pub const S_IFREG: u32 = 0o100_000;
/// Directory.
pub const S_IFDIR: u32 = 0o040_000;
/// Symbolic link.
pub const S_IFLNK: u32 = 0o120_000;

/// One stat record: the 18 fields in the order of Node.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StatRecord {
    /// The fields; see the index constants of the module.
    pub fields: [i64; STAT_FIELDS],
}

impl StatRecord {
    /// Value of the field `index`.
    pub fn get(&self, index: usize) -> i64 {
        self.fields.get(index).copied().unwrap_or(0)
    }

    /// `st_mode`.
    pub fn mode(&self) -> u32 {
        num_traits::AsPrimitive::<u32>::as_(self.get(MODE))
    }

    /// `true` for a directory.
    pub fn is_dir(&self) -> bool {
        self.mode() & S_IFMT == S_IFDIR
    }

    /// `true` for a regular file.
    pub fn is_file(&self) -> bool {
        self.mode() & S_IFMT == S_IFREG
    }

    /// Size in bytes.
    pub fn size(&self) -> u64 {
        u64::try_from(self.get(SIZE)).unwrap_or(0)
    }

    /// Record of a platform stat result.
    #[cfg(unix)]
    pub fn from_metadata(meta: &Metadata) -> StatRecord {
        use std::os::unix::fs::MetadataExt;
        let (birth_sec, birth_nsec) = match meta.created() {
            Ok(time) => split_time(time),
            Err(_) => (meta.ctime(), meta.ctime_nsec()),
        };
        StatRecord {
            fields: [
                num_traits::AsPrimitive::<i64>::as_(meta.dev()),
                i64::from(meta.mode()),
                num_traits::AsPrimitive::<i64>::as_(meta.nlink()),
                i64::from(meta.uid()),
                i64::from(meta.gid()),
                num_traits::AsPrimitive::<i64>::as_(meta.rdev()),
                num_traits::AsPrimitive::<i64>::as_(meta.blksize()),
                num_traits::AsPrimitive::<i64>::as_(meta.ino()),
                num_traits::AsPrimitive::<i64>::as_(meta.size()),
                num_traits::AsPrimitive::<i64>::as_(meta.blocks()),
                meta.atime(),
                meta.atime_nsec(),
                meta.mtime(),
                meta.mtime_nsec(),
                meta.ctime(),
                meta.ctime_nsec(),
                birth_sec,
                birth_nsec,
            ],
        }
    }

    /// Record of a platform stat result, as libuv fills it on Windows: the
    /// mode comes from the type and the read-only attribute, the device and
    /// the inode are zero until [`StatRecord::with_identity`] sets them.
    #[cfg(windows)]
    pub fn from_metadata(meta: &Metadata) -> StatRecord {
        use std::os::windows::fs::MetadataExt;
        const READONLY: u32 = 0x1;
        let attributes = meta.file_attributes();
        let file_type = meta.file_type();
        let kind = if file_type.is_symlink() {
            S_IFLNK
        } else if meta.is_dir() {
            S_IFDIR
        } else {
            S_IFREG
        };
        let mut owner = 0o400u32;
        if attributes & READONLY == 0 {
            owner |= 0o200;
        }
        if meta.is_dir() {
            owner |= 0o100;
        }
        let mode = kind | owner | (owner >> 3) | (owner >> 6);
        let size = meta.file_size();
        let (atime, atime_nsec) = filetime_parts(meta.last_access_time());
        let (mtime, mtime_nsec) = filetime_parts(meta.last_write_time());
        let (birth, birth_nsec) = filetime_parts(meta.creation_time());
        StatRecord {
            fields: [
                0,
                i64::from(mode),
                1,
                0,
                0,
                0,
                4096,
                0,
                size as i64,
                size.div_ceil(512) as i64,
                atime,
                atime_nsec,
                mtime,
                mtime_nsec,
                mtime,
                mtime_nsec,
                birth,
                birth_nsec,
            ],
        }
    }

    /// Sets the device and the inode, the fields that the standard library
    /// does not report on Windows.
    #[must_use]
    pub fn with_identity(mut self, device: u64, inode: u64, links: u64) -> StatRecord {
        self.fields[DEV] = num_traits::AsPrimitive::<i64>::as_(device);
        self.fields[INO] = num_traits::AsPrimitive::<i64>::as_(inode);
        self.fields[NLINK] = num_traits::AsPrimitive::<i64>::as_(links);
        self
    }
}

/// Seconds and nanoseconds since the Unix epoch of a system time; times
/// before the epoch keep a non-negative nanosecond part.
pub fn split_time(time: SystemTime) -> (i64, i64) {
    match time.duration_since(UNIX_EPOCH) {
        Ok(after) => (num_traits::AsPrimitive::<i64>::as_(after.as_secs()), i64::from(after.subsec_nanos())),
        Err(error) => {
            let before = error.duration();
            let seconds = -num_traits::AsPrimitive::<i64>::as_(before.as_secs());
            let nanos = i64::from(before.subsec_nanos());
            if nanos > 0 {
                (seconds - 1, 1_000_000_000 - nanos)
            } else {
                (seconds, 0)
            }
        }
    }
}

/// Seconds and nanoseconds since the Unix epoch of a Windows `FILETIME`
/// value (100 ns intervals since 1601).
#[cfg(windows)]
fn filetime_parts(value: u64) -> (i64, i64) {
    const EPOCH_DIFFERENCE_SECONDS: i64 = 11_644_473_600;
    let seconds = (value / 10_000_000) as i64 - EPOCH_DIFFERENCE_SECONDS;
    let nanos = ((value % 10_000_000) * 100) as i64;
    (seconds, nanos)
}

/// One statfs record: the 8 fields of `FsStatFsOffset`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StatFsRecord {
    /// File system type, block size, fragment size, blocks, free blocks,
    /// blocks available to unprivileged users, files and free files.
    pub fields: [i64; STATFS_FIELDS],
}

/// Writes 8-byte values into the array behind `array`, starting at the
/// element `first`.
fn write_words(scope: &mut dyn Scope, array: Value, first: usize, words: &[[u8; 8]]) -> bool {
    scope.with_bytes(array, &mut |bytes: &mut [u8]| {
        for (index, word) in words.iter().enumerate() {
            let start = (first + index) * 8;
            if let Some(slot) = bytes.get_mut(start..start + 8) {
                slot.copy_from_slice(word);
            }
        }
    })
}

/// Stores a record into an array of doubles (`bigint` false) or of 64-bit
/// integers.
pub(crate) fn fill_array(
    scope: &mut dyn Scope,
    array: Value,
    first: usize,
    fields: &[i64],
    bigint: bool,
) -> bool {
    let words: Vec<[u8; 8]> = fields
        .iter()
        .map(|field| {
            if bigint {
                field.to_le_bytes()
            } else {
                (*field as f64).to_le_bytes()
            }
        })
        .collect();
    write_words(scope, array, first, &words)
}

/// Creates a fresh typed array for the result of a promise: a
/// `Float64Array` or a `BigInt64Array` with `length` elements.
pub(crate) fn new_stat_array(
    scope: &mut dyn Scope,
    length: usize,
    bigint: bool,
) -> JsResult<Value> {
    let buffer = scope.new_array_buffer(length * 8)?;
    let kind = if bigint {
        TypedArrayKind::BigInt64
    } else {
        TypedArrayKind::Float64
    };
    scope.new_typed_array(kind, buffer, 0, length)
}

#[cfg(test)]
mod tests {
    use super::{
        ATIME_SEC, BIRTH_NSEC, DEV, MODE, MTIME_SEC, S_IFDIR, SIZE, STAT_FIELDS, StatRecord,
        split_time,
    };
    use std::time::{Duration, UNIX_EPOCH};

    #[test]
    fn field_order_matches_node() {
        assert_eq!(DEV, 0);
        assert_eq!(MODE, 1);
        assert_eq!(SIZE, 8);
        assert_eq!(ATIME_SEC, 10);
        assert_eq!(MTIME_SEC, 12);
        assert_eq!(BIRTH_NSEC, STAT_FIELDS - 1);
    }

    #[test]
    fn directory_mode_is_recognised() {
        let mut record = StatRecord::default();
        record.fields[MODE] = i64::from(S_IFDIR | 0o755);
        assert!(record.is_dir());
        assert!(!record.is_file());
    }

    #[test]
    fn times_before_the_epoch_keep_a_positive_nanosecond_part() {
        let before = UNIX_EPOCH - Duration::new(1, 250_000_000);
        assert_eq!(split_time(before), (-2, 750_000_000));
        // A whole number of 100 ns, the resolution of the time of Windows.
        let after = UNIX_EPOCH + Duration::new(5, 700);
        assert_eq!(split_time(after), (5, 700));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
