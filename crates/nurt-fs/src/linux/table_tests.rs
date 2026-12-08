// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-fs/src/linux/table_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (table_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

#[test]
fn classifies_network_file_systems() {
    for fs_type in ["nfs", "nfs4", "cifs", "smb3", "smbfs", "sshfs", "9p", "afs"] {
        assert_eq!(
            volume_kind(fs_type, b"server:/x", false),
            VolumeKind::Network,
            "{fs_type}"
        );
    }
}

#[test]
fn classifies_fuse_mounts_by_subtype_and_source() {
    assert_eq!(volume_kind("fuse.sshfs", b"x", false), VolumeKind::Network);
    assert_eq!(
        volume_kind("fuse.rclone", b"drive:", false),
        VolumeKind::Network
    );
    assert_eq!(
        volume_kind("fuse.unknownfs", b"user@host:dir", false),
        VolumeKind::Network
    );
    assert_eq!(
        volume_kind("fuse.unknownfs", b"//server/share", false),
        VolumeKind::Network
    );
    assert_eq!(
        volume_kind("fuse.unknownfs", b"/dev/sdc1", false),
        VolumeKind::Fixed
    );
    assert_eq!(
        volume_kind("fuse.unknownfs", b"local", false),
        VolumeKind::Fixed
    );
    assert_eq!(
        volume_kind("fuse.unknownfs", b":x", false),
        VolumeKind::Fixed
    );
    assert_eq!(
        volume_kind("fuseblk", b"/dev/sdc1", true),
        VolumeKind::Removable
    );
    assert_eq!(
        volume_kind("fuse.lxcfs", b"lxcfs", false),
        VolumeKind::Other
    );
}

#[test]
fn classifies_memory_overlay_and_pseudo_file_systems() {
    for fs_type in ["tmpfs", "ramfs", "devtmpfs"] {
        assert_eq!(volume_kind(fs_type, b"none", false), VolumeKind::Memory);
    }
    assert_eq!(
        volume_kind("overlay", b"overlay", false),
        VolumeKind::Overlay
    );
    assert_eq!(
        volume_kind("fuse.fuse-overlayfs", b"fuse-overlayfs", false),
        VolumeKind::Overlay
    );
    for fs_type in ["proc", "sysfs", "cgroup2", "devpts"] {
        assert_eq!(volume_kind(fs_type, b"none", false), VolumeKind::Other);
    }
}

#[test]
fn classifies_disks_by_removable_flag() {
    assert_eq!(volume_kind("ext4", b"/dev/sda1", false), VolumeKind::Fixed);
    assert_eq!(volume_kind("xfs", b"/dev/sda2", false), VolumeKind::Fixed);
    assert_eq!(
        volume_kind("btrfs", b"/dev/nvme0n1p2", false),
        VolumeKind::Fixed
    );
    assert_eq!(
        volume_kind("vfat", b"/dev/sdb1", true),
        VolumeKind::Removable
    );
    assert_eq!(volume_kind("tmpfs", b"tmpfs", true), VolumeKind::Memory);
}

#[test]
fn describes_capabilities_of_local_disk_file_systems() {
    let ext4 = features_for("ext4", VolumeKind::Fixed, &[]);
    assert_eq!(
        ext4,
        FsFeatures {
            exchange: true,
            rename_noreplace: true,
            replace_with_backup: false,
            hardlink: true,
            reflink: false,
            xattr: true,
            acl: true,
            alternate_streams: false,
            durable_metadata: true,
            case_sensitive: true,
            decomposes_names: false,
        }
    );
    let btrfs = features_for("btrfs", VolumeKind::Fixed, &[]);
    assert!(btrfs.reflink && btrfs.exchange);
    let xfs = features_for("xfs", VolumeKind::Fixed, &[]);
    assert!(!xfs.reflink && xfs.exchange && xfs.acl);
    let ext2 = features_for("ext2", VolumeKind::Fixed, &[]);
    assert!(!ext2.exchange && ext2.rename_noreplace);
}

#[test]
fn reads_acl_and_case_options_from_superblock() {
    let options = |items: &[&str]| -> Vec<Vec<u8>> {
        items.iter().map(|item| item.as_bytes().to_vec()).collect()
    };
    assert!(!features_for("ext4", VolumeKind::Fixed, &options(&["noacl"])).acl);
    assert!(!features_for("zfs", VolumeKind::Fixed, &options(&["xattr"])).acl);
    let zfs = features_for(
        "zfs",
        VolumeKind::Fixed,
        &options(&["xattr", "posixacl", "casesensitive"]),
    );
    assert!(zfs.acl && zfs.xattr && zfs.case_sensitive);
    let mixed = features_for(
        "zfs",
        VolumeKind::Fixed,
        &options(&["noxattr", "casemixed"]),
    );
    assert!(!mixed.xattr && !mixed.case_sensitive);
    assert!(!features_for("zfs", VolumeKind::Fixed, &options(&["caseinsensitive"])).case_sensitive);
    assert!(features_for("ntfs3", VolumeKind::Fixed, &options(&["acl"])).acl);
}

#[test]
fn describes_fat_network_memory_and_overlay_volumes() {
    let fat = features_for("exfat", VolumeKind::Removable, &[]);
    assert!(!fat.hardlink && !fat.xattr && !fat.acl && !fat.durable_metadata);
    assert!(!fat.case_sensitive && !fat.exchange && fat.rename_noreplace);
    let nfs = features_for("nfs4", VolumeKind::Network, &[]);
    assert!(!nfs.durable_metadata && !nfs.xattr && !nfs.exchange && nfs.hardlink);
    let tmpfs = features_for("tmpfs", VolumeKind::Memory, &[]);
    assert!(tmpfs.exchange && tmpfs.xattr && tmpfs.acl && tmpfs.durable_metadata);
    let overlay = features_for("overlay", VolumeKind::Overlay, &[]);
    assert!(overlay.exchange && overlay.rename_noreplace && !overlay.reflink);
    let proc = features_for("proc", VolumeKind::Other, &[]);
    assert!(!proc.hardlink && !proc.xattr);
    let iso = features_for("iso9660", VolumeKind::Removable, &[]);
    assert!(!iso.hardlink && !iso.xattr);
}

#[test]
fn never_reports_windows_or_hfs_capabilities() {
    for fs_type in ["ext4", "btrfs", "vfat", "nfs4", "overlay"] {
        let features = features_for(fs_type, VolumeKind::Fixed, &[]);
        assert!(!features.replace_with_backup && !features.alternate_streams);
        assert!(!features.decomposes_names);
    }
}

#[test]
fn names_file_systems_by_magic_number() {
    assert_eq!(fs_type_from_magic(0xEF53), Some("ext4"));
    assert_eq!(fs_type_from_magic(0x794C_7630), Some("overlay"));
    assert_eq!(fs_type_from_magic(0x9123_683E), Some("btrfs"));
    assert_eq!(fs_type_from_magic(0), None);
    for (magic, name) in MAGIC_TYPES {
        assert_eq!(fs_type_from_magic(*magic), Some(*name));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
