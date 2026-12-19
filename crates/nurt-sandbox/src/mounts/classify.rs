// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-sandbox::mounts::classify
// Responsibility:   The class of a file system type: overlay, kernel file system or unsupported.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-19
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The classes of the file systems of the host for the plan of the mounts.

/// How the layer treats a file system.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FsClass {
    /// The file system can be the lower layer of an overlay.
    Overlay,
    /// A kernel file system that the layer builds afresh or hides.
    Pseudo,
    /// A file system that cannot carry a layer.
    Unsupported,
}

/// File systems that can be the lower layer of an overlay.
const OVERLAY: [&str; 20] = [
    "ext2", "ext3", "ext4", "xfs", "btrfs", "f2fs", "jfs", "tmpfs", "ramfs", "zfs", "squashfs",
    "erofs", "iso9660", "overlay", "nfs", "nfs4", "vfat", "exfat", "ntfs3", "bcachefs",
];

/// Kernel file systems.
const PSEUDO: [&str; 23] = [
    "proc",
    "sysfs",
    "cgroup",
    "cgroup2",
    "devtmpfs",
    "devpts",
    "mqueue",
    "securityfs",
    "debugfs",
    "tracefs",
    "configfs",
    "fusectl",
    "binfmt_misc",
    "pstore",
    "bpf",
    "hugetlbfs",
    "efivarfs",
    "autofs",
    "resctrl",
    "selinuxfs",
    "rpc_pipefs",
    "nsfs",
    "nfsd",
];

/// The class of the file system type `fs_type`; an unknown type cannot
/// carry a layer.
///
/// ```
/// use nurt_sandbox::mounts::{FsClass, classify};
///
/// assert_eq!(classify("ext4"), FsClass::Overlay);
/// assert_eq!(classify("proc"), FsClass::Pseudo);
/// assert_eq!(classify("fuse.sshfs"), FsClass::Unsupported);
/// ```
/// The example shows the use of `classify`.
#[must_use]
pub fn classify(fs_type: &str) -> FsClass {
    if OVERLAY.contains(&fs_type) {
        FsClass::Overlay
    } else if PSEUDO.contains(&fs_type) {
        FsClass::Pseudo
    } else {
        FsClass::Unsupported
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
