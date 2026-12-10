// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-trash::volumes::eligibility
// Responsibility:   Volume eligibility rules.
// Dependencies:     nurt_contracts, nurt_testkit
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Volume eligibility rules.
//!
//! The log is kept by default on local fixed volumes and on overlay
//! volumes. Network, removable and memory-backed volumes and file systems
//! without durable metadata are excluded unless configuration enables them.

use std::path::PathBuf;

use nurt_contracts::config::NurtTrashConfig;
use nurt_contracts::fs::{AbsPath, VolumeInfo, VolumeKind};
use nurt_contracts::log::{Eligibility, InactiveReason};

/// File system types of network volumes (Linux and macOS names).
const NETWORK_TYPES: &[&str] = &[
    "nfs", "nfs4", "cifs", "smb3", "smbfs", "sshfs", "9p", "afs", "afpfs", "webdav",
];

/// FUSE file systems that serve remote storage.
const REMOTE_FUSE_TYPES: &[&str] = &["fuse.sshfs", "fuse.rclone", "fuse.s3fs", "fuse.gcsfuse"];

/// Memory-backed file system types.
const MEMORY_TYPES: &[&str] = &["tmpfs", "ramfs", "devtmpfs"];

/// File system types without durable renames and metadata.
const NOT_DURABLE_TYPES: &[&str] = &["vfat", "msdos", "fat", "exfat"];

/// Overlay file system types.
const OVERLAY_TYPES: &[&str] = &["overlay", "overlayfs"];

/// Class of a volume for the eligibility rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum VolumeClass {
    Network,
    Removable,
    Memory,
    Overlay,
    Local,
}

/// Class of a volume: the kind reported by the back end decides first, the
/// file system type name second.
fn classify(volume: &VolumeInfo) -> VolumeClass {
    match volume.kind {
        VolumeKind::Network => return VolumeClass::Network,
        VolumeKind::Removable => return VolumeClass::Removable,
        VolumeKind::Memory => return VolumeClass::Memory,
        VolumeKind::Overlay => return VolumeClass::Overlay,
        _ => {}
    }
    let fs_type = volume.fs_type.to_ascii_lowercase();
    let fs_type = fs_type.as_str();
    if NETWORK_TYPES.contains(&fs_type) || REMOTE_FUSE_TYPES.contains(&fs_type) {
        VolumeClass::Network
    } else if MEMORY_TYPES.contains(&fs_type) {
        VolumeClass::Memory
    } else if OVERLAY_TYPES.contains(&fs_type) {
        VolumeClass::Overlay
    } else {
        VolumeClass::Local
    }
}

/// Whether the log is kept on a volume, and why not.
///
/// Rules, in order:
///
/// 1. `nurt-trash.volume."<mount point>".enabled` decides when set, in both
///    directions; an explicitly enabled volume is eligible whatever its class.
/// 2. `nurt-trash.enabled = false` disables the log ([`InactiveReason::Disabled`]).
/// 3. A read-only volume has no writable anchor ([`InactiveReason::NoAnchor`]).
/// 4. Network volumes need `nurt-trash.volumes.network`, removable volumes need
///    `nurt-trash.volumes.removable`; memory-backed volumes are excluded.
/// 5. A file system without durable metadata (FAT, exFAT, some network
///    shares) is excluded ([`InactiveReason::NotDurable`]).
///
/// Overlay volumes are eligible: the trash directory lives in the upper
/// layer and entries of the lower layer are preserved by copy.
///
/// # Examples
///
/// ```
/// use nurt_contracts::config::NurtTrashConfig;
/// use nurt_contracts::fs::{AbsPath, FsFeatures, VolumeId, VolumeInfo, VolumeKind};
/// use nurt_contracts::log::{Eligibility, InactiveReason};
/// use nurt_trash::volumes::evaluate_eligibility;
///
/// let volume = VolumeInfo {
///     id: VolumeId { dev: 41, uuid: None, subvolume: 0 },
///     mount: AbsPath::new(if cfg!(windows) { "C:/tmp" } else { "/tmp" }).unwrap(),
///     fs_type: "tmpfs".to_owned(),
///     kind: VolumeKind::Memory,
///     features: FsFeatures { durable_metadata: true, ..FsFeatures::default() },
///     rotational: false,
///     read_only: false,
/// };
/// let config = NurtTrashConfig::default();
/// assert_eq!(
///     evaluate_eligibility(&volume, &config),
///     Eligibility::Inactive(InactiveReason::MemoryVolume)
/// );
/// ```
///
/// The example evaluates a memory-backed volume, which is never eligible.
#[must_use]
pub fn evaluate(volume: &VolumeInfo, config: &NurtTrashConfig) -> Eligibility {
    match volume_override(volume, config) {
        Some(false) => return Eligibility::Inactive(InactiveReason::Disabled),
        Some(true) => return writability(volume),
        None => {}
    }
    if !config.enabled {
        return Eligibility::Inactive(InactiveReason::Disabled);
    }
    if volume.read_only {
        return Eligibility::Inactive(InactiveReason::NoAnchor);
    }
    match classify(volume) {
        VolumeClass::Network if !config.volumes.network => {
            Eligibility::Inactive(InactiveReason::NetworkVolume)
        }
        VolumeClass::Removable if !config.volumes.removable => {
            Eligibility::Inactive(InactiveReason::RemovableVolume)
        }
        VolumeClass::Memory => Eligibility::Inactive(InactiveReason::MemoryVolume),
        VolumeClass::Network
        | VolumeClass::Removable
        | VolumeClass::Overlay
        | VolumeClass::Local => durability(volume),
    }
}

/// Returns the eligibility of the volume with regard to writability.
fn writability(volume: &VolumeInfo) -> Eligibility {
    if volume.read_only {
        Eligibility::Inactive(InactiveReason::NoAnchor)
    } else {
        Eligibility::Eligible
    }
}

/// Returns the eligibility of the volume with regard to durability.
fn durability(volume: &VolumeInfo) -> Eligibility {
    let fs_type = volume.fs_type.to_ascii_lowercase();
    if !volume.features.durable_metadata || NOT_DURABLE_TYPES.contains(&fs_type.as_str()) {
        Eligibility::Inactive(InactiveReason::NotDurable)
    } else {
        Eligibility::Eligible
    }
}

/// Per-volume `enabled` setting whose key names the mount point of the volume.
fn volume_override(volume: &VolumeInfo, config: &NurtTrashConfig) -> Option<bool> {
    let mount = volume.mount.to_language_string();
    config
        .volume
        .iter()
        .find(|(key, _)| names_mount(key, &mount))
        .and_then(|(_, settings)| settings.enabled)
}

/// Whether a configuration key names a mount point; keys are compared in
/// language form, so trailing separators and `\` versus `/` do not matter.
fn names_mount(key: &str, mount: &str) -> bool {
    AbsPath::new(PathBuf::from(key)).is_ok_and(|path| path.to_language_string() == mount)
}

#[cfg(test)]
#[path = "tests/eligibility.rs"]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
