// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-files::common::entry
// Responsibility:   `entry` records from file metadata.
// Dependencies:     nurt_contracts, nurt_testkit, unicode_normalization
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! `entry` records from file metadata.
//!
//! [`entry_record`] fills the fields every listing and `info` share; fields
//! that need further reads (link targets, hashes, content details) are set by
//! the command that reads them.

use nurt_contracts::fs::{AbsPath, FileKind, FileMeta, Fs, SpecialKind};
use nurt_contracts::record::{Entry, EntryType, LinkType};
use nurt_contracts::value::{Bytes, Instant, Size};
use unicode_normalization::UnicodeNormalization;

use super::etag::etag_text;
use super::path::path_field;

/// Permission bits shown in `mode`, including the set-id and sticky bits.
const PERMISSION_BITS: u32 = 0o7777;

/// Write permission of the account, the group and others.
const WRITE_BITS: u32 = 0o222;

/// `FILE_ATTRIBUTE_HIDDEN` of Windows.
const WINDOWS_HIDDEN: u32 = 0x2;

/// Names starting with this character are hidden on Unix systems.
const HIDDEN_PREFIX: char = '.';

/// Separator of the last extension.
const EXTENSION_SEPARATOR: char = '.';

/// Type of a record entry for a kind of file system entry.
#[must_use]
pub fn entry_type(kind: FileKind) -> EntryType {
    match kind {
        FileKind::File => EntryType::File,
        FileKind::Directory => EntryType::Directory,
        FileKind::Symlink | FileKind::Junction => EntryType::Link,
        _ => EntryType::Other,
    }
}

/// Sets the type and the device numbers of a named pipe or a device node in
/// `entry`, read from `fs`.
///
/// Entries that are not special files are left as they are, and so is an
/// entry whose kind the volume does not report.
pub fn add_special_node(fs: &dyn Fs, path: &AbsPath, entry: &mut Entry) {
    if entry.kind != Some(EntryType::Other) {
        return;
    }
    let Ok(Some(node)) = fs.special_node(path) else {
        return;
    };
    match node.kind {
        SpecialKind::Fifo => entry.kind = Some(EntryType::Fifo),
        _ => {
            entry.kind = Some(EntryType::Device);
            entry.major = Some(u64::from(node.major));
            entry.minor = Some(u64::from(node.minor));
        }
    }
}

/// Kind of a link for a kind of file system entry; `None` for entries that
/// are not links.
#[must_use]
pub fn link_type(kind: FileKind) -> Option<LinkType> {
    match kind {
        FileKind::Symlink => Some(LinkType::Symbolic),
        FileKind::Junction => Some(LinkType::Junction),
        _ => None,
    }
}

/// Permission bits in the octal form of the `mode` field, for example
/// `0644`.
///
/// # Examples
///
/// ```
/// use nurt_files::common::entry::mode_text;
///
/// assert_eq!(mode_text(0o100644), "0644");
/// assert_eq!(mode_text(0o4755), "4755");
/// ```
/// The example shows the use of `mode_text`.
#[must_use]
pub fn mode_text(mode: u32) -> String {
    format!("{:04o}", mode & PERMISSION_BITS)
}

/// `entry` record of an existing entry.
///
/// Sets the path, the name fields, the type, size, times, mode, the
/// read-only and hidden flags, the kind of a link, the number of hard links
/// and the entity tag. The name is in NFC; `raw_name` holds the stored name
/// when it is not valid Unicode or differs from its NFC form, and `raw_path`
/// and `raw_parent` hold the native bytes of a path that is not valid Unicode.
#[must_use]
pub fn entry_record(path: &AbsPath, meta: &FileMeta) -> Entry {
    let names = Names::of(path, meta.kind == FileKind::Directory);
    let hidden =
        names.name.starts_with(HIDDEN_PREFIX) || meta.windows_attributes & WINDOWS_HIDDEN != 0;
    Entry {
        path: path_field(path),
        raw_path: path.raw_bytes(),
        parent: path.parent().map(|parent| path_field(&parent)),
        raw_parent: path.parent().and_then(|parent| parent.raw_bytes()),
        kind: Some(entry_type(meta.kind)),
        size: Some(Size::from_bytes(meta.size)),
        modified: Some(Instant::from_unix_nanos(meta.modified_ns)),
        created: meta.created_ns.map(Instant::from_unix_nanos),
        accessed: meta.accessed_ns.map(Instant::from_unix_nanos),
        mode: Some(mode_text(meta.mode)),
        readonly: Some(meta.mode & WRITE_BITS == 0),
        hidden: Some(hidden),
        link_type: link_type(meta.kind),
        links: Some(meta.links),
        etag: Some(etag_text(&meta.etag())),
        name: names.name,
        stem: names.stem,
        extension: names.extension,
        raw_name: names.raw,
        ..Entry::default()
    }
}

/// `entry` record of an entry that does not exist, as reported by `info`:
/// `exists: false` with the path and the name fields. A missing entry has no
/// type, size or modification time, and the characters of its name say
/// nothing about a stem or an extension, so those fields are absent.
#[must_use]
pub fn missing_entry(path: &AbsPath) -> Entry {
    let names = Names::of(path, false);
    Entry {
        path: path_field(path),
        raw_path: path.raw_bytes(),
        parent: path.parent().map(|parent| path_field(&parent)),
        raw_parent: path.parent().and_then(|parent| parent.raw_bytes()),
        exists: Some(false),
        name: names.name,
        raw_name: names.raw,
        ..Entry::default()
    }
}

/// Name fields of an entry.
struct Names {
    name: String,
    stem: Option<String>,
    extension: Option<String>,
    raw: Option<Bytes>,
}

impl Names {
    /// Creates the entry of the path, telling files from directories.
    fn of(path: &AbsPath, directory: bool) -> Self {
        let Some(stored) = path.file_name() else {
            return Self {
                name: path.to_language_string(),
                stem: None,
                extension: None,
                raw: None,
            };
        };
        let lossy = stored.to_string_lossy();
        let name: String = lossy.nfc().collect();
        let raw = (stored.to_str().is_none() || name != lossy)
            .then(|| Bytes::new(stored.as_encoded_bytes().to_vec()));
        let (stem, extension) = if directory {
            (None, None)
        } else {
            split_extension(&name)
        };
        Self {
            name,
            stem,
            extension,
            raw,
        }
    }
}

/// Stem and last extension of a file name; a leading separator, as in
/// `.profile`, does not start an extension.
fn split_extension(name: &str) -> (Option<String>, Option<String>) {
    match name.rsplit_once(EXTENSION_SEPARATOR) {
        Some((stem, extension)) if !stem.is_empty() && !extension.is_empty() => {
            (Some(stem.to_owned()), Some(extension.to_owned()))
        }
        _ => (Some(name.to_owned()), None),
    }
}

#[cfg(test)]
#[path = "tests/entry.rs"]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
