// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-node-bindings/src/bindings/fs/constants.rs
// Responsibility:   The constants of fs.constants, in the numbering of the platform.
// Dependencies:     libc (Unix)
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The file system part of `fs.constants`.
//!
//! `internalBinding('constants').fs` holds these values. The `constants`
//! binding belongs to another module of the crate; it takes the file system
//! part from [`entries`], so that the numbers that `fs.open` receives and the
//! numbers that the `constants` binding publishes come from one table.

/// Value of `UV_DIRENT_UNKNOWN`.
pub const UV_DIRENT_UNKNOWN: u8 = 0;
/// Value of `UV_DIRENT_FILE`.
pub const UV_DIRENT_FILE: u8 = 1;
/// Value of `UV_DIRENT_DIR`.
pub const UV_DIRENT_DIR: u8 = 2;
/// Value of `UV_DIRENT_LINK`.
pub const UV_DIRENT_LINK: u8 = 3;
/// Value of `UV_DIRENT_FIFO`.
pub const UV_DIRENT_FIFO: u8 = 4;
/// Value of `UV_DIRENT_SOCKET`.
pub const UV_DIRENT_SOCKET: u8 = 5;
/// Value of `UV_DIRENT_CHAR`.
pub const UV_DIRENT_CHAR: u8 = 6;
/// Value of `UV_DIRENT_BLOCK`.
pub const UV_DIRENT_BLOCK: u8 = 7;

/// `UV_FS_SYMLINK_DIR`: the target of a symbolic link is a directory.
pub const UV_FS_SYMLINK_DIR: i32 = 1;
/// `UV_FS_SYMLINK_JUNCTION`: create a junction.
pub const UV_FS_SYMLINK_JUNCTION: i32 = 2;
/// `COPYFILE_EXCL`: fail when the destination exists.
pub const COPYFILE_EXCL: i32 = 1;
/// `COPYFILE_FICLONE`: clone when the volume can, copy otherwise.
pub const COPYFILE_FICLONE: i32 = 2;
/// `COPYFILE_FICLONE_FORCE`: clone or fail.
pub const COPYFILE_FICLONE_FORCE: i32 = 4;

/// Flags and masks of `open(2)` and `stat(2)` that exist on every platform,
/// as pairs of the name and the value.
const COMMON: &[(&str, i64)] = &[
    ("UV_FS_SYMLINK_DIR", 1),
    ("UV_FS_SYMLINK_JUNCTION", 2),
    ("O_RDONLY", 0),
    ("O_WRONLY", 1),
    ("O_RDWR", 2),
    ("UV_DIRENT_UNKNOWN", 0),
    ("UV_DIRENT_FILE", 1),
    ("UV_DIRENT_DIR", 2),
    ("UV_DIRENT_LINK", 3),
    ("UV_DIRENT_FIFO", 4),
    ("UV_DIRENT_SOCKET", 5),
    ("UV_DIRENT_CHAR", 6),
    ("UV_DIRENT_BLOCK", 7),
    ("EXTENSIONLESS_FORMAT_JAVASCRIPT", 0),
    ("EXTENSIONLESS_FORMAT_WASM", 1),
    ("S_IFMT", 0o170_000),
    ("S_IFREG", 0o100_000),
    ("S_IFDIR", 0o040_000),
    ("S_IFCHR", 0o020_000),
    ("S_IFBLK", 0o060_000),
    ("S_IFIFO", 0o010_000),
    ("S_IFLNK", 0o120_000),
    ("S_IFSOCK", 0o140_000),
    ("F_OK", 0),
    ("R_OK", 4),
    ("W_OK", 2),
    ("X_OK", 1),
    ("UV_FS_COPYFILE_EXCL", 1),
    ("COPYFILE_EXCL", 1),
    ("UV_FS_COPYFILE_FICLONE", 2),
    ("COPYFILE_FICLONE", 2),
    ("UV_FS_COPYFILE_FICLONE_FORCE", 4),
    ("COPYFILE_FICLONE_FORCE", 4),
];

/// Permission bits of `stat(2)`; Windows exports the same names, so the
/// table is common.
const MODES: &[(&str, i64)] = &[
    ("S_IRWXU", 0o700),
    ("S_IRUSR", 0o400),
    ("S_IWUSR", 0o200),
    ("S_IXUSR", 0o100),
    ("S_IRWXG", 0o070),
    ("S_IRGRP", 0o040),
    ("S_IWGRP", 0o020),
    ("S_IXGRP", 0o010),
    ("S_IRWXO", 0o007),
    ("S_IROTH", 0o004),
    ("S_IWOTH", 0o002),
    ("S_IXOTH", 0o001),
];

/// Returns the open flags of the platform.
#[cfg(unix)]
fn open_flags() -> Vec<(&'static str, i64)> {
    let mut flags = vec![
        ("O_CREAT", i64::from(libc::O_CREAT)),
        ("O_EXCL", i64::from(libc::O_EXCL)),
        ("UV_FS_O_FILEMAP", 0),
        ("O_NOCTTY", i64::from(libc::O_NOCTTY)),
        ("O_TRUNC", i64::from(libc::O_TRUNC)),
        ("O_APPEND", i64::from(libc::O_APPEND)),
        ("O_DIRECTORY", i64::from(libc::O_DIRECTORY)),
        ("O_NOFOLLOW", i64::from(libc::O_NOFOLLOW)),
        ("O_SYNC", i64::from(libc::O_SYNC)),
        ("O_DSYNC", i64::from(libc::O_DSYNC)),
        ("O_NONBLOCK", i64::from(libc::O_NONBLOCK)),
    ];
    #[cfg(any(target_os = "linux", target_os = "android"))]
    {
        flags.push(("O_NOATIME", i64::from(libc::O_NOATIME)));
        flags.push(("O_DIRECT", i64::from(libc::O_DIRECT)));
    }
    #[cfg(target_os = "macos")]
    {
        flags.push(("O_SYMLINK", i64::from(libc::O_SYMLINK)));
    }
    flags
}

/// Returns the open flags for the platform.
#[cfg(windows)]
fn open_flags() -> Vec<(&'static str, i64)> {
    vec![
        ("O_CREAT", 0x100),
        ("O_EXCL", 0x400),
        ("UV_FS_O_FILEMAP", 0x2000_0000),
        ("O_TRUNC", 0x200),
        ("O_APPEND", 0x8),
        ("O_SYNC", 0x0800_0000),
        ("O_DSYNC", 0x0400_0000),
        ("O_DIRECT", 0x0200_0000),
    ]
}

/// Every constant of `fs.constants` that the platform has, as pairs of the
/// name and the value, in the order of Node.
pub fn entries() -> Vec<(&'static str, i64)> {
    let mut all: Vec<(&'static str, i64)> = COMMON.to_vec();
    all.extend(open_flags());
    all.extend_from_slice(MODES);
    all
}

#[cfg(test)]
mod tests {
    use super::entries;

    /// Returns the value of the constant with the name.
    fn value(name: &str) -> Option<i64> {
        entries()
            .into_iter()
            .find(|(entry, _)| *entry == name)
            .map(|(_, value)| value)
    }

    /// Covers the case: access modes and types have the values of posix.
    #[test]
    fn access_modes_and_types_have_the_values_of_posix() {
        assert_eq!(value("O_RDWR"), Some(2));
        assert_eq!(value("S_IFDIR"), Some(0o040_000));
        assert_eq!(value("R_OK"), Some(4));
        assert_eq!(value("COPYFILE_FICLONE_FORCE"), Some(4));
    }

    /// Covers the case: open flags come from the platform.
    #[test]
    fn open_flags_come_from_the_platform() {
        assert!(value("O_CREAT").is_some());
        assert!(value("O_EXCL").is_some());
        assert!(value("O_APPEND").is_some());
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
