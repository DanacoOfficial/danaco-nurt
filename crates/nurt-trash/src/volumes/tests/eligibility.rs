// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-trash/src/volumes/tests/eligibility.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (eligibility).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.9, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use nurt_contracts::config::{NurtTrashConfig, VolumeOverride};
use nurt_contracts::fs::{VolumeInfo, VolumeKind};
use nurt_contracts::journal::{Eligibility, InactiveReason};

use super::evaluate;
use crate::volumes::testfs::volume_info;

fn inactive(reason: InactiveReason) -> Eligibility {
    Eligibility::Inactive(reason)
}

fn with_override(mount: &str, enabled: bool) -> NurtTrashConfig {
    let mut config = NurtTrashConfig::default();
    let mut settings = VolumeOverride::default();
    settings.enabled = Some(enabled);
    let key = if mount.starts_with('/') {
        nurt_testkit::paths::abs(mount)
    } else {
        mount.to_owned()
    };
    config.volume.insert(key, settings);
    config
}

fn typed(fs_type: &str) -> VolumeInfo {
    volume_info(7, "/mnt/data", fs_type, VolumeKind::Other)
}

#[test]
fn applies_default_rules_to_every_volume_class() {
    let config = NurtTrashConfig::default();
    let cases = [
        (VolumeKind::Fixed, "ext4", Eligibility::Eligible),
        (VolumeKind::Overlay, "overlay", Eligibility::Eligible),
        (
            VolumeKind::Network,
            "nfs4",
            inactive(InactiveReason::NetworkVolume),
        ),
        (
            VolumeKind::Removable,
            "exfat",
            inactive(InactiveReason::RemovableVolume),
        ),
        (
            VolumeKind::Memory,
            "tmpfs",
            inactive(InactiveReason::MemoryVolume),
        ),
    ];
    for (kind, fs_type, expected) in cases {
        let volume = volume_info(1, "/mnt/data", fs_type, kind);
        assert_eq!(evaluate(&volume, &config), expected, "{fs_type}");
    }
}

#[test]
fn recognises_classes_by_file_system_type_name() {
    let config = NurtTrashConfig::default();
    for fs_type in ["nfs", "cifs", "smb3", "sshfs", "fuse.sshfs", "9p", "afs"] {
        assert_eq!(
            evaluate(&typed(fs_type), &config),
            inactive(InactiveReason::NetworkVolume),
            "{fs_type}"
        );
    }
    for fs_type in ["tmpfs", "ramfs", "devtmpfs"] {
        assert_eq!(
            evaluate(&typed(fs_type), &config),
            inactive(InactiveReason::MemoryVolume),
            "{fs_type}"
        );
    }
    for fs_type in ["vfat", "exFAT"] {
        assert_eq!(
            evaluate(&typed(fs_type), &config),
            inactive(InactiveReason::NotDurable),
            "{fs_type}"
        );
    }
    assert_eq!(evaluate(&typed("overlay"), &config), Eligibility::Eligible);
    assert_eq!(evaluate(&typed("btrfs"), &config), Eligibility::Eligible);
}

#[test]
fn excludes_volume_without_durable_metadata() {
    let mut volume = volume_info(1, "/mnt/share", "ntfs3", VolumeKind::Fixed);
    volume.features.durable_metadata = false;
    assert_eq!(
        evaluate(&volume, &NurtTrashConfig::default()),
        inactive(InactiveReason::NotDurable)
    );
}

#[test]
fn excludes_read_only_volume_as_without_anchor() {
    let mut volume = volume_info(1, "/mnt/ro", "ext4", VolumeKind::Fixed);
    volume.read_only = true;
    assert_eq!(
        evaluate(&volume, &NurtTrashConfig::default()),
        inactive(InactiveReason::NoAnchor)
    );
    assert_eq!(
        evaluate(&volume, &with_override("/mnt/ro", true)),
        inactive(InactiveReason::NoAnchor)
    );
}

#[test]
fn enables_network_and_removable_volumes_by_class_setting() {
    let mut config = NurtTrashConfig::default();
    config.volumes.network = true;
    config.volumes.removable = true;
    let network = volume_info(1, "/mnt/nfs", "nfs", VolumeKind::Network);
    let removable = volume_info(2, "/media/usb", "ext4", VolumeKind::Removable);
    assert_eq!(evaluate(&network, &config), Eligibility::Eligible);
    assert_eq!(evaluate(&removable, &config), Eligibility::Eligible);

    let mut share = network;
    share.features.durable_metadata = false;
    assert_eq!(
        evaluate(&share, &config),
        inactive(InactiveReason::NotDurable)
    );
}

#[test]
fn tmpfs_is_a_memory_volume_whatever_kind_the_back_end_reports() {
    let config = NurtTrashConfig::default();
    for kind in [VolumeKind::Fixed, VolumeKind::Other, VolumeKind::Memory] {
        for fs_type in ["tmpfs", "TMPFS", "Ramfs", "devtmpfs"] {
            let volume = volume_info(1, "/tmp", fs_type, kind);
            assert_eq!(
                evaluate(&volume, &config),
                inactive(InactiveReason::MemoryVolume),
                "{fs_type} {kind:?}"
            );
        }
    }
}

#[test]
fn memory_volumes_stay_inactive_when_network_and_removable_volumes_are_enabled() {
    let mut config = NurtTrashConfig::default();
    config.volumes.network = true;
    config.volumes.removable = true;
    let volume = volume_info(1, "/dev/shm", "tmpfs", VolumeKind::Memory);
    assert_eq!(
        evaluate(&volume, &config),
        inactive(InactiveReason::MemoryVolume)
    );
}

#[test]
fn memory_volume_is_enabled_only_by_its_own_setting_and_never_when_read_only() {
    let config = with_override("/dev/shm", true);
    let mut volume = volume_info(1, "/dev/shm", "tmpfs", VolumeKind::Memory);
    assert_eq!(evaluate(&volume, &config), Eligibility::Eligible);
    volume.read_only = true;
    assert_eq!(
        evaluate(&volume, &config),
        inactive(InactiveReason::NoAnchor)
    );
    let other = volume_info(2, "/run/user/1000", "tmpfs", VolumeKind::Memory);
    assert_eq!(
        evaluate(&other, &config),
        inactive(InactiveReason::MemoryVolume)
    );
}

#[test]
fn disabling_a_volume_wins_over_every_class_rule() {
    let config = with_override("/mnt/data", false);
    for kind in [VolumeKind::Fixed, VolumeKind::Overlay, VolumeKind::Network] {
        let volume = volume_info(1, "/mnt/data", "ext4", kind);
        assert_eq!(
            evaluate(&volume, &config),
            inactive(InactiveReason::Disabled),
            "{kind:?}"
        );
    }
}

#[test]
fn recognises_remote_fuse_and_upper_case_type_names() {
    let config = NurtTrashConfig::default();
    for fs_type in [
        "fuse.rclone",
        "fuse.s3fs",
        "fuse.gcsfuse",
        "FUSE.SSHFS",
        "NFS4",
        "webdav",
        "afpfs",
        "smbfs",
    ] {
        assert_eq!(
            evaluate(&typed(fs_type), &config),
            inactive(InactiveReason::NetworkVolume),
            "{fs_type}"
        );
    }
    for fs_type in ["fuse.gvfsd-fuse", "fuseblk", "zfs", "ntfs3", "OverlayFS"] {
        assert_eq!(
            evaluate(&typed(fs_type), &config),
            Eligibility::Eligible,
            "{fs_type}"
        );
    }
}

#[test]
fn fat_family_volumes_are_not_durable_even_when_they_claim_durable_metadata() {
    let config = NurtTrashConfig::default();
    for fs_type in ["vfat", "msdos", "fat", "exfat", "EXFAT"] {
        let volume = volume_info(1, "/mnt/stick", fs_type, VolumeKind::Fixed);
        assert!(volume.features.durable_metadata);
        assert_eq!(
            evaluate(&volume, &config),
            inactive(InactiveReason::NotDurable),
            "{fs_type}"
        );
    }
}

#[test]
fn overlay_volumes_follow_the_read_only_and_durability_rules() {
    let config = NurtTrashConfig::default();
    let mut volume = volume_info(1, "/", "overlay", VolumeKind::Overlay);
    assert_eq!(evaluate(&volume, &config), Eligibility::Eligible);
    volume.features.durable_metadata = false;
    assert_eq!(
        evaluate(&volume, &config),
        inactive(InactiveReason::NotDurable)
    );
    volume.features.durable_metadata = true;
    volume.read_only = true;
    assert_eq!(
        evaluate(&volume, &config),
        inactive(InactiveReason::NoAnchor)
    );
}

#[test]
fn override_keys_match_mount_points_in_language_form() {
    let volume = volume_info(1, "/mnt/zażółć", "tmpfs", VolumeKind::Memory);
    for key in ["/mnt/zażółć", "/mnt/zażółć/"] {
        assert_eq!(
            evaluate(&volume, &with_override(key, true)),
            Eligibility::Eligible,
            "{key}"
        );
    }
    for key in ["/mnt/zazolc", "/mnt", "", "mnt/zażółć"] {
        assert_eq!(
            evaluate(&volume, &with_override(key, true)),
            inactive(InactiveReason::MemoryVolume),
            "{key:?}"
        );
    }
}

#[test]
fn disables_journal_by_global_setting() {
    let mut config = NurtTrashConfig::default();
    config.enabled = false;
    let volume = volume_info(1, "/home", "ext4", VolumeKind::Fixed);
    assert_eq!(
        evaluate(&volume, &config),
        inactive(InactiveReason::Disabled)
    );
}

#[test]
fn per_volume_setting_overrides_class_and_global_setting() {
    let memory = volume_info(1, "/mnt/scratch", "tmpfs", VolumeKind::Memory);
    assert_eq!(
        evaluate(&memory, &with_override("/mnt/scratch/", true)),
        Eligibility::Eligible
    );

    let mut config = with_override("/home", true);
    config.enabled = false;
    let home = volume_info(2, "/home", "ext4", VolumeKind::Fixed);
    assert_eq!(evaluate(&home, &config), Eligibility::Eligible);

    let data = volume_info(3, "/mnt/data", "ext4", VolumeKind::Fixed);
    assert_eq!(
        evaluate(&data, &with_override("/mnt/data", false)),
        inactive(InactiveReason::Disabled)
    );
    assert_eq!(
        evaluate(&data, &with_override("relative/path", false)),
        Eligibility::Eligible
    );
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
