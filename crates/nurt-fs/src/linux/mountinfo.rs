// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-fs::linux::mountinfo
// Responsibility:   Parser of the mount table of a process (`/proc/<pid>/mountinfo`).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Parser of the mount table of a process (`/proc/<pid>/mountinfo`).
//!
//! The line format is documented in `proc_pid_mountinfo(5)`:
//!
//! ```text
//! 36 35 98:0 /mnt1 /mnt2 rw,noatime master:1 - ext3 /dev/root rw,errors=continue
//! ```
//!
//! The kernel escapes space, tab, newline and backslash in paths and the
//! source as three-digit octal sequences (`\040`), and additionally commas in
//! option values written by `seq_show_option` (`\054`). Paths are kept as raw
//! bytes because Linux file names need not be valid UTF-8.

use std::error::Error;
use std::fmt;

/// Number of fields before the optional fields of a line.
const FIXED_FIELDS: usize = 6;
/// File system type of the kernel overlay file system.
const OVERLAY_TYPE: &str = "overlay";

/// One mount of the mount table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MountEntry {
    /// Unique mount identifier; equals `stx_mnt_id` reported by `statx`.
    pub mount_id: u64,
    /// Identifier of the parent mount.
    pub parent_id: u64,
    /// Major number of the device of the file system.
    pub major: u32,
    /// Minor number of the device of the file system.
    pub minor: u32,
    /// Directory of the file system that is the root of this mount (raw
    /// bytes, unescaped); differs from `/` for bind mounts and btrfs
    /// subvolumes.
    pub root: Vec<u8>,
    /// Mount point relative to the root directory of the process (raw bytes,
    /// unescaped).
    pub mount_point: Vec<u8>,
    /// Per-mount options (`rw`, `nosuid`, `relatime`).
    pub mount_options: Vec<String>,
    /// File system type, with the subtype for FUSE (`fuse.sshfs`).
    pub fs_type: String,
    /// Mount source (`/dev/sda1`, `server:/export`, `overlay`; raw bytes,
    /// unescaped).
    pub source: Vec<u8>,
    /// Per-superblock options (raw bytes, unescaped), for example
    /// `subvolid=256` or `upperdir=/var/lib/upper`.
    pub super_options: Vec<Vec<u8>>,
}

/// Layers of an overlay mount, taken from its superblock options.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OverlayLayers {
    /// Upper (writable) layer; `None` for a read-only overlay.
    pub upper: Option<Vec<u8>>,
    /// Lower layers from the top-most to the bottom-most, including
    /// data-only layers.
    pub lower: Vec<Vec<u8>>,
    /// Work directory of the upper layer.
    pub work: Option<Vec<u8>>,
}

impl MountEntry {
    /// Whether the mount or its superblock is read-only.
    #[must_use]
    pub fn is_read_only(&self) -> bool {
        self.mount_options.iter().any(|option| option == "ro") || self.has_super_option("ro")
    }

    /// Whether the superblock options contain `name`, either as a flag or as
    /// `name=value`.
    #[must_use]
    pub fn has_super_option(&self, name: &str) -> bool {
        self.super_option(name).is_some()
    }

    /// Value of the superblock option `name`; an empty slice for a flag
    /// without value, `None` when the option is absent.
    #[must_use]
    pub fn super_option(&self, name: &str) -> Option<&[u8]> {
        let name = name.as_bytes();
        self.super_options.iter().find_map(|option| {
            let rest = option.strip_prefix(name)?;
            match rest.split_first() {
                None => Some(rest),
                Some((b'=', value)) => Some(value),
                Some(_) => None,
            }
        })
    }

    /// Device number of the file system in the encoding of `st_dev`.
    #[must_use]
    pub fn device(&self) -> u64 {
        device_number(self.major, self.minor)
    }

    /// Layers of an overlay mount; `None` for other file system types.
    ///
    /// Lower layers are separated by `:` (`::` before data-only layers); a
    /// colon escaped as `\:` belongs to the path. Layers given one by one
    /// (`lowerdir+`, `datadir+`) are appended in order.
    #[must_use]
    pub fn overlay_layers(&self) -> Option<OverlayLayers> {
        if self.fs_type != OVERLAY_TYPE {
            return None;
        }
        let mut layers = OverlayLayers::default();
        for option in &self.super_options {
            if let Some(value) = option.strip_prefix(b"upperdir=") {
                layers.upper = Some(value.to_vec());
            } else if let Some(value) = option.strip_prefix(b"workdir=") {
                layers.work = Some(value.to_vec());
            } else if let Some(value) = option.strip_prefix(b"lowerdir=") {
                layers.lower.extend(split_layers(value));
            } else if let Some(value) = option
                .strip_prefix(b"lowerdir+=")
                .or_else(|| option.strip_prefix(b"datadir+="))
            {
                layers.lower.push(value.to_vec());
            }
        }
        Some(layers)
    }
}

/// Device number in the encoding used by `st_dev` on Linux (`makedev` of
/// glibc and of the kernel `new_encode_dev`).
///
/// # Examples
///
/// ```
/// use nurt_fs::linux::device_number;
///
/// assert_eq!(device_number(8, 1), 0x801);
/// ```
#[must_use]
pub fn device_number(major: u32, minor: u32) -> u64 {
    let major = u64::from(major);
    let minor = u64::from(minor);
    ((major & 0xffff_f000) << 32)
        | ((major & 0x0000_0fff) << 8)
        | ((minor & 0xffff_ff00) << 12)
        | (minor & 0x0000_00ff)
}

/// Mount table of a process.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MountTable {
    entries: Vec<MountEntry>,
}

impl MountTable {
    /// Parses the content of `/proc/<pid>/mountinfo`.
    ///
    /// Empty lines are ignored.
    ///
    /// # Errors
    ///
    /// Fails with [`MountinfoError`] naming the first line that does not
    /// follow the format.
    ///
    /// # Examples
    ///
    /// ```
    /// use nurt_fs::linux::MountTable;
    ///
    /// let text = b"25 1 8:1 / / rw,relatime shared:1 - ext4 /dev/sda1 rw\n\
    ///              30 25 0:40 / /dev/shm rw,nosuid - tmpfs shm rw,size=65536k\n";
    /// let table = MountTable::parse(text)?;
    /// let entry = table.containing(b"/dev/shm/data", None).map(|entry| entry.fs_type.as_str());
    /// assert_eq!(entry, Some("tmpfs"));
    /// # Ok::<(), nurt_fs::linux::MountinfoError>(())
    /// ```
    pub fn parse(text: &[u8]) -> Result<Self, MountinfoError> {
        let mut entries = Vec::new();
        for (index, line) in text.split(|&byte| byte == b'\n').enumerate() {
            if line.is_empty() {
                continue;
            }
            let entry = parse_line(line).ok_or(MountinfoError { line: index + 1 })?;
            entries.push(entry);
        }
        Ok(Self { entries })
    }

    /// Mounts in the order of the table (later mounts shadow earlier mounts
    /// on the same mount point).
    #[must_use]
    pub fn entries(&self) -> &[MountEntry] {
        &self.entries
    }

    /// Mount with the given identifier.
    #[must_use]
    pub fn by_mount_id(&self, mount_id: u64) -> Option<&MountEntry> {
        self.entries
            .iter()
            .rev()
            .find(|entry| entry.mount_id == mount_id)
    }

    /// Mount whose mount point is the longest component-wise prefix of
    /// `path` (an absolute path with symbolic links resolved).
    ///
    /// When `device` is given, mounts of that device (major and minor
    /// number) are preferred, which distinguishes a mount from mounts that
    /// shadow parts of it. Among equal candidates the later mount wins.
    #[must_use]
    pub fn containing(&self, path: &[u8], device: Option<(u32, u32)>) -> Option<&MountEntry> {
        let candidates = || {
            self.entries
                .iter()
                .filter(|entry| is_within(path, &entry.mount_point))
        };
        if let Some((major, minor)) = device {
            let same_device =
                candidates().filter(|entry| entry.major == major && entry.minor == minor);
            if let Some(entry) = longest_mount_point(same_device) {
                return Some(entry);
            }
        }
        longest_mount_point(candidates())
    }
}

/// Entry with the longest mount point; the later entry wins a tie.
fn longest_mount_point<'a>(
    entries: impl Iterator<Item = &'a MountEntry>,
) -> Option<&'a MountEntry> {
    entries.fold(None, |best, entry| match best {
        Some(best) if best.mount_point.len() > entry.mount_point.len() => Some(best),
        _ => Some(entry),
    })
}

/// Error of [`MountTable::parse`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MountinfoError {
    /// Line number, starting at 1.
    pub line: usize,
}

impl fmt::Display for MountinfoError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "malformed mount table line {}", self.line)
    }
}

impl Error for MountinfoError {}

fn parse_line(line: &[u8]) -> Option<MountEntry> {
    let fields: Vec<&[u8]> = line.split(|&byte| byte == b' ').collect();
    let separator = fields
        .iter()
        .skip(FIXED_FIELDS)
        .position(|field| *field == b"-")?
        + FIXED_FIELDS;
    let tail = fields.get(separator + 1..)?;
    let [fs_type, source, super_options] = tail else {
        return None;
    };
    let [
        mount_id,
        parent_id,
        device,
        root,
        mount_point,
        mount_options,
        ..,
    ] = fields.as_slice()
    else {
        return None;
    };
    let (major, minor) = parse_device(device)?;
    Some(MountEntry {
        mount_id: parse_number(mount_id)?,
        parent_id: parse_number(parent_id)?,
        major,
        minor,
        root: unescape(root),
        mount_point: unescape(mount_point),
        mount_options: mount_options
            .split(|&byte| byte == b',')
            .filter(|option| !option.is_empty())
            .map(|option| String::from_utf8_lossy(option).into_owned())
            .collect(),
        fs_type: String::from_utf8_lossy(fs_type).into_owned(),
        source: unescape(source),
        super_options: super_options
            .split(|&byte| byte == b',')
            .filter(|option| !option.is_empty())
            .map(unescape)
            .collect(),
    })
}

fn parse_number<T: std::str::FromStr>(field: &[u8]) -> Option<T> {
    std::str::from_utf8(field).ok()?.parse().ok()
}

fn parse_device(field: &[u8]) -> Option<(u32, u32)> {
    let colon = field.iter().position(|&byte| byte == b':')?;
    Some((
        parse_number(field.get(..colon)?)?,
        parse_number(field.get(colon + 1..)?)?,
    ))
}

/// Replaces three-digit octal escapes (`\040`) by the bytes they denote;
/// other backslashes are kept.
fn unescape(field: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(field.len());
    let mut rest = field;
    while let Some((&byte, tail)) = rest.split_first() {
        if byte == b'\\'
            && let Some(value) = octal_byte(tail)
        {
            out.push(value);
            rest = tail.get(3..).unwrap_or_default();
            continue;
        }
        out.push(byte);
        rest = tail;
    }
    out
}

fn octal_byte(digits: &[u8]) -> Option<u8> {
    let digits = digits.get(..3)?;
    let mut value: u16 = 0;
    for &digit in digits {
        if !(b'0'..=b'7').contains(&digit) {
            return None;
        }
        value = value * 8 + u16::from(digit - b'0');
    }
    u8::try_from(value).ok()
}

/// Splits the value of `lowerdir=` at unescaped colons, dropping the empty
/// segment of the `::` data-layer separator and removing the escapes.
fn split_layers(value: &[u8]) -> Vec<Vec<u8>> {
    let mut layers = Vec::new();
    let mut current = Vec::new();
    let mut rest = value;
    while let Some((&byte, tail)) = rest.split_first() {
        match byte {
            b'\\' if tail.first() == Some(&b':') => {
                current.push(b':');
                rest = tail.get(1..).unwrap_or_default();
                continue;
            }
            b':' => {
                if !current.is_empty() {
                    layers.push(std::mem::take(&mut current));
                }
            }
            _ => current.push(byte),
        }
        rest = tail;
    }
    if !current.is_empty() {
        layers.push(current);
    }
    layers
}

fn is_within(path: &[u8], mount_point: &[u8]) -> bool {
    if mount_point == b"/" {
        return path.first() == Some(&b'/');
    }
    path.strip_prefix(mount_point)
        .is_some_and(|rest| rest.is_empty() || rest.first() == Some(&b'/'))
}

#[cfg(test)]
#[path = "tests/mountinfo.rs"]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
