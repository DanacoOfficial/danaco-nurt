// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-sandbox::mounts
// Responsibility:   The plan of the mounts of a layer from the mount table of the host.
// Dependencies:     nurt_contracts, nurt_fs, serde, base64
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-19
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The plan of the mounts of a layer: which mount of the host gets an
//! overlay, which one is a view of another, which one stays read-only and
//! which paths are hidden.
//!
//! The plan is a pure function of the mount table of the host and of the
//! settings of the layer, so that it is tested on recorded tables without a
//! kernel. The steps are ordered from a parent to its children.
//!
//! | Class | File systems | Step |
//! |---|---|---|
//! | `overlay` | `ext2`, `ext3`, `ext4`, `xfs`, `btrfs`, `f2fs`, `jfs`, `tmpfs`, `ramfs`, `zfs`, `squashfs`, `erofs`, `iso9660`, `overlay`, `nfs`, `nfs4`, `vfat`, `exfat`, `ntfs3`, `bcachefs` | an overlay over the mount, or a view of the overlay of the mount whose root holds it |
//! | `pseudo` | `proc`, `sysfs`, `cgroup`, `cgroup2`, `devtmpfs`, `devpts`, `mqueue` and the other kernel file systems | a fresh `/proc`, a read-only `/sys`, a fresh `/dev`, an empty read-only directory otherwise |
//! | `unsupported` | `fuse.*`, `fuseblk`, `cifs`, `smb3`, `9p`, `virtiofs`, `ecryptfs`, `ceph`, `glusterfs`, `lustre` and every unknown type | by the key `sandbox.unsupported_fs`: read-only, writable or refused |

mod classify;

use nurt_contracts::config::SandboxUnsupportedFs;
use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_fs::linux::{MountEntry, MountTable};
use serde::{Deserialize, Serialize};

pub use self::classify::{FsClass, classify};

/// Kind of a hidden path.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MaskKind {
    /// A directory, hidden by an empty read-only `tmpfs`.
    Dir,
    /// A file or a socket, hidden by `/dev/null`.
    File,
}

/// A path of the host that the layer hides; the caller names only paths
/// that exist.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mask {
    /// The absolute path.
    #[serde(with = "raw_path")]
    pub path: Vec<u8>,
    /// What the path is.
    pub kind: MaskKind,
}

/// The settings of a layer that the plan reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    /// The key `sandbox.unsupported_fs`.
    pub unsupported_fs: SandboxUnsupportedFs,
    /// The paths to hide.
    pub masks: Vec<Mask>,
}

/// A kernel file system that the layer builds afresh.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Pseudo {
    /// A fresh `procfs` of the process namespace of the layer.
    Proc,
    /// The `/sys` of the host, read-only.
    Sys,
    /// A fresh `tmpfs` with the devices of the host that a program needs.
    Dev,
    /// An empty read-only directory.
    Empty,
}

/// One step of the plan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "step", rename_all = "snake_case")]
pub enum MountStep {
    /// An overlay with the mount of the host as its lower layer.
    OverlayAt {
        /// Number of the overlay, from 0.
        k: usize,
        /// The mount point.
        #[serde(with = "raw_path")]
        mount_point: Vec<u8>,
        /// Device number of the file system.
        device: u64,
        /// Directory of the file system that is the root of the mount.
        #[serde(with = "raw_path")]
        root: Vec<u8>,
        /// Type of the file system.
        fs_type: String,
        /// The mount of the host is read-only.
        lower_readonly: bool,
    },
    /// A view of a part of an overlay at another mount point, for a bind
    /// mount of a part of the same file system.
    BindAlias {
        /// The overlay whose view is shown.
        of: usize,
        /// The part of the view, relative to the mount point of the overlay.
        #[serde(with = "raw_path")]
        subpath: Vec<u8>,
        /// The mount point of the view.
        #[serde(with = "raw_path")]
        mount_point: Vec<u8>,
    },
    /// The mount of the host, read-only: writes fail with `EROFS`.
    BindReadonly {
        /// The mount point.
        #[serde(with = "raw_path")]
        mount_point: Vec<u8>,
        /// Type of the file system.
        fs_type: String,
    },
    /// The mount of the host, writable: writes reach the real file system.
    Passthrough {
        /// The mount point.
        #[serde(with = "raw_path")]
        mount_point: Vec<u8>,
        /// Type of the file system.
        fs_type: String,
    },
    /// A kernel file system built afresh.
    Kernel {
        /// The mount point.
        #[serde(with = "raw_path")]
        mount_point: Vec<u8>,
        /// What is built.
        kind: Pseudo,
    },
    /// A hidden path.
    Hide(Mask),
}

/// The plan of the mounts of a layer.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MountPlan {
    /// The steps, from a parent to its children.
    pub steps: Vec<MountStep>,
    /// Mounts of the host that the layer does not show: under a kernel file
    /// system, under an unsupported one, or covered by a later mount.
    pub skipped: usize,
    /// Short notes for the report, such as `fs_readonly:/mnt/data`.
    pub notes: Vec<String>,
}

impl MountPlan {
    /// Number of overlays.
    #[must_use]
    pub fn overlaid(&self) -> usize {
        self.steps
            .iter()
            .filter(|step| matches!(step, MountStep::OverlayAt { .. }))
            .count()
    }

    /// Number of mounts shown read-only.
    #[must_use]
    pub fn readonly(&self) -> usize {
        self.steps
            .iter()
            .filter(|step| matches!(step, MountStep::BindReadonly { .. }))
            .count()
    }

    /// Number of hidden paths and of mounts that the layer does not show.
    #[must_use]
    pub fn hidden(&self) -> usize {
        self.skipped
            + self
                .steps
                .iter()
                .filter(|step| matches!(step, MountStep::Hide(_)))
                .count()
    }
}

/// Mount points that the layer always builds afresh.
const FRESH: [(&[u8], Pseudo); 2] = [(b"/proc", Pseudo::Proc), (b"/dev", Pseudo::Dev)];

/// Whether `path` lies within `prefix`, component-wise.
fn within(path: &[u8], prefix: &[u8]) -> bool {
    if prefix == b"/" {
        return path.starts_with(b"/");
    }
    path.strip_prefix(prefix)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with(b"/"))
}

/// The part of `path` below `prefix`, without the leading `/`; empty when
/// they are equal.
fn below<'a>(path: &'a [u8], prefix: &[u8]) -> &'a [u8] {
    let rest = if prefix == b"/" {
        path
    } else {
        path.strip_prefix(prefix).unwrap_or(path)
    };
    rest.strip_prefix(b"/").unwrap_or(rest)
}

/// Number of components of a mount point.
fn depth(path: &[u8]) -> usize {
    path.split(|&byte| byte == b'/')
        .filter(|part| !part.is_empty())
        .count()
}

/// The mounts that a process sees: the last mount on a mount point wins, and
/// the mounts under a covered mount are covered too. Returns them in the order
/// from a parent to its children and the number of covered mounts.
fn visible(table: &MountTable) -> (Vec<&MountEntry>, usize) {
    let entries = table.entries();
    let mut covered = vec![false; entries.len()];
    for (index, entry) in entries.iter().enumerate() {
        let later = entries
            .get(index + 1..)
            .unwrap_or_default()
            .iter()
            .any(|other| other.mount_point == entry.mount_point);
        if later && let Some(flag) = covered.get_mut(index) {
            *flag = true;
        }
    }
    let mut changed = true;
    while changed {
        changed = false;
        for index in 0..entries.len() {
            if covered.get(index).copied().unwrap_or(true) {
                continue;
            }
            let Some(entry) = entries.get(index) else {
                continue;
            };
            let parent_covered = entries.iter().enumerate().any(|(other, parent)| {
                parent.mount_id == entry.parent_id
                    && parent.mount_id != entry.mount_id
                    && covered.get(other).copied().unwrap_or(false)
            });
            if parent_covered && let Some(flag) = covered.get_mut(index) {
                *flag = true;
                changed = true;
            }
        }
    }
    let hidden = covered.iter().filter(|flag| **flag).count();
    let mut shown: Vec<&MountEntry> = entries
        .iter()
        .zip(&covered)
        .filter(|(_, covered)| !**covered)
        .map(|(entry, _)| entry)
        .collect();
    shown.sort_by_key(|entry| depth(&entry.mount_point));
    (shown, hidden)
}

/// The slot whose mount carries the overlay that shows the mount of the slot
/// `index`: among the mounts of the same file system whose root holds its
/// root, the one with the shortest root, the first of them on a tie.
fn primary_of(index: usize, slots: &[(usize, &MountEntry)]) -> usize {
    let Some((_, entry)) = slots.get(index) else {
        return index;
    };
    slots
        .iter()
        .enumerate()
        .filter(|(_, (_, other))| {
            other.device() == entry.device() && within(&entry.root, &other.root)
        })
        .min_by_key(|(position, (_, other))| (other.root.len(), *position))
        .map_or(index, |(position, _)| position)
}

/// Fills the slots of the mounts that can carry an overlay: a mount whose
/// file system no other mount shows from a shorter root gets an overlay,
/// numbered in the order of the steps; every other one is a view of that
/// overlay. A view may name an overlay of a later step: the overlays are
/// built before the steps are applied.
fn overlays(slots: &[(usize, &MountEntry)], result: &mut MountPlan) {
    let primaries: Vec<usize> = (0..slots.len())
        .map(|index| primary_of(index, slots))
        .collect();
    let mut numbers = vec![None; slots.len()];
    let mut next = 0;
    for (index, primary) in primaries.iter().enumerate() {
        if *primary == index
            && let Some(number) = numbers.get_mut(index)
        {
            *number = Some(next);
            next += 1;
        }
    }
    for (index, (step, entry)) in slots.iter().enumerate() {
        let primary = primaries.get(index).copied().unwrap_or(index);
        let k = numbers.get(primary).copied().flatten().unwrap_or_default();
        let point = entry.mount_point.clone();
        let filled = if primary == index {
            if entry.is_read_only() {
                result
                    .notes
                    .push(format!("lower_readonly:{}", String::from_utf8_lossy(&point)));
            }
            MountStep::OverlayAt {
                k,
                mount_point: point,
                device: entry.device(),
                root: entry.root.clone(),
                fs_type: entry.fs_type.clone(),
                lower_readonly: entry.is_read_only(),
            }
        } else {
            let root = slots.get(primary).map_or(&b"/"[..], |(_, other)| other.root.as_slice());
            MountStep::BindAlias {
                of: k,
                subpath: below(&entry.root, root).to_vec(),
                mount_point: point,
            }
        };
        if let Some(slot) = result.steps.get_mut(*step) {
            *slot = filled;
        }
    }
}

/// Builds the plan of the mounts of a layer from the mount table `table` of
/// the host.
///
/// Fails with `E_UNSUPPORTED` and the reason `unsupported_fs` when a mount
/// of a file system that cannot carry a layer meets
/// `sandbox.unsupported_fs = "fail"`.
pub fn plan(table: &MountTable, settings: &Settings) -> Result<MountPlan> {
    let (shown, covered) = visible(table);
    let mut result = MountPlan {
        skipped: covered,
        ..MountPlan::default()
    };
    let mut slots: Vec<(usize, &MountEntry)> = Vec::new();
    let mut barriers: Vec<&[u8]> = Vec::new();
    for entry in shown {
        let point = entry.mount_point.as_slice();
        if barriers.iter().any(|barrier| within(point, barrier)) {
            result.skipped += 1;
            continue;
        }
        if let Some((_, kind)) = FRESH.iter().find(|(fresh, _)| *fresh == point) {
            result.steps.push(MountStep::Kernel {
                mount_point: point.to_vec(),
                kind: *kind,
            });
            barriers.push(point);
            continue;
        }
        match classify(&entry.fs_type) {
            FsClass::Pseudo => {
                let kind = if point == b"/sys" {
                    Pseudo::Sys
                } else {
                    Pseudo::Empty
                };
                result.steps.push(MountStep::Kernel {
                    mount_point: point.to_vec(),
                    kind,
                });
                barriers.push(point);
            }
            FsClass::Unsupported => {
                unsupported(entry, settings, &mut result)?;
                barriers.push(point);
            }
            FsClass::Overlay => {
                slots.push((result.steps.len(), entry));
                result.steps.push(MountStep::Kernel {
                    mount_point: point.to_vec(),
                    kind: Pseudo::Empty,
                });
            }
        }
    }
    overlays(&slots, &mut result);
    for (fresh, kind) in FRESH {
        let present = result.steps.iter().any(|step| {
            matches!(step, MountStep::Kernel { mount_point, .. } if mount_point == fresh)
        });
        if !present {
            result.steps.push(MountStep::Kernel {
                mount_point: fresh.to_vec(),
                kind,
            });
        }
    }
    for mask in &settings.masks {
        if mask.path.starts_with(b"/") {
            result.steps.push(MountStep::Hide(mask.clone()));
        }
    }
    Ok(result)
}

/// Adds the step of a mount of an unsupported file system.
fn unsupported(entry: &MountEntry, settings: &Settings, result: &mut MountPlan) -> Result<()> {
    let point = String::from_utf8_lossy(&entry.mount_point).into_owned();
    match settings.unsupported_fs {
        SandboxUnsupportedFs::Fail => Err(Error::new(
            ErrorCode::Unsupported,
            format!(
                "`{point}` holds a file system of type {} that cannot carry a layer, and sandbox.unsupported_fs is fail",
                entry.fs_type
            ),
        )
        .with_detail("reason", serde_json::json!("unsupported_fs"))
        .with_detail("mount_point", serde_json::json!(point))
        .with_detail("fs_type", serde_json::json!(entry.fs_type))),
        SandboxUnsupportedFs::Passthrough => {
            result.steps.push(MountStep::Passthrough {
                mount_point: entry.mount_point.clone(),
                fs_type: entry.fs_type.clone(),
            });
            result.notes.push(format!("fs_passthrough:{point}"));
            Ok(())
        }
        _ => {
            result.steps.push(MountStep::BindReadonly {
                mount_point: entry.mount_point.clone(),
                fs_type: entry.fs_type.clone(),
            });
            result.notes.push(format!("fs_readonly:{point}"));
            Ok(())
        }
    }
}

/// Serialisation of a raw path: the text when it is UTF-8, otherwise
/// `b64:` and the bytes in base64; a path starts with `/`, so the two never
/// meet.
pub(crate) mod raw_path {
    use base64::Engine;
    use base64::engine::general_purpose::STANDARD;
    use serde::{Deserialize, Deserializer, Serializer};

    /// Prefix of a path written in base64.
    const PREFIX: &str = "b64:";

    /// Writes the path.
    pub(crate) fn serialize<S: Serializer>(path: &[u8], serializer: S) -> Result<S::Ok, S::Error> {
        match std::str::from_utf8(path) {
            Ok(text) if !text.starts_with(PREFIX) => serializer.serialize_str(text),
            _ => serializer.serialize_str(&format!("{PREFIX}{}", STANDARD.encode(path))),
        }
    }

    /// Reads the path.
    pub(crate) fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<u8>, D::Error> {
        let text = String::deserialize(deserializer)?;
        match text.strip_prefix(PREFIX) {
            Some(encoded) => STANDARD
                .decode(encoded)
                .map_err(serde::de::Error::custom),
            None => Ok(text.into_bytes()),
        }
    }
}

#[cfg(test)]
#[path = "tests/mounts.rs"]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
