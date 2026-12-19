// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-sandbox/src/tests/mounts.rs
// Responsibility:   Tests of the plan of the mounts on recorded mount tables.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-19
// License:          see the LICENSE file or https://www.danaco-group.pl

use nurt_contracts::config::SandboxUnsupportedFs;
use nurt_contracts::error::ErrorCode;
use nurt_fs::linux::MountTable;

use super::*;

/// A mount table like the one of a server with a separate volume, bind
/// mounts of its parts, FUSE, a loop volume and the kernel file systems.
const SERVER: &[u8] = b"\
22 1 9:2 / / rw,relatime shared:1 - ext4 /dev/md2 rw
23 22 0:21 / /proc rw,nosuid,nodev,noexec,relatime shared:12 - proc proc rw
24 22 0:22 / /sys rw,nosuid,nodev,noexec,relatime shared:2 - sysfs sysfs rw
25 24 0:26 / /sys/fs/cgroup rw,nosuid,nodev,noexec,relatime shared:4 - cgroup2 cgroup2 rw
26 22 0:5 / /dev rw,nosuid,relatime shared:8 - devtmpfs udev rw,size=4096k
27 26 0:23 / /dev/shm rw,nosuid,nodev shared:9 - tmpfs tmpfs rw
28 22 0:25 / /run rw,nosuid,nodev,noexec,relatime shared:5 - tmpfs tmpfs rw,size=1600m
40 22 9:5 / /danaco-nexus rw,relatime shared:20 - ext4 /dev/md5 rw
41 22 9:5 /danaco-nexus/danaco-cache/var-tmp /var/tmp rw,relatime shared:20 - ext4 /dev/md5 rw
42 22 9:5 /danaco-nexus/danaco-cache/root-cargo /root/.cargo rw,relatime shared:20 - ext4 /dev/md5 rw
43 40 7:2 / /danaco-nexus/danaco-vm/windows rw,relatime shared:21 - ext4 /dev/loop2 rw
44 40 0:50 / /danaco-nexus/private ro,relatime shared:22 - fuse.ciopfs ciopfs ro
45 44 0:51 / /danaco-nexus/private/inner rw,relatime shared:23 - ext4 /dev/sdb1 rw
46 22 0:52 / /mnt/My\\040Disk rw,relatime - xfs /dev/sdc1 rw
47 22 8:33 / /media/cd ro,relatime - iso9660 /dev/sr0 ro
";

/// The default settings: read-only unsupported file systems, no masks.
fn settings() -> Settings {
    Settings {
        unsupported_fs: SandboxUnsupportedFs::Readonly,
        masks: Vec::new(),
    }
}

/// The plan of the table `text` with `settings`.
fn plan_of(text: &[u8], settings: &Settings) -> MountPlan {
    plan(&MountTable::parse(text).unwrap(), settings).unwrap()
}

/// The mount points of the steps of the plan, as text.
fn points(plan: &MountPlan) -> Vec<String> {
    plan.steps
        .iter()
        .map(|step| match step {
            MountStep::OverlayAt { mount_point, .. }
            | MountStep::BindAlias { mount_point, .. }
            | MountStep::BindReadonly { mount_point, .. }
            | MountStep::Passthrough { mount_point, .. }
            | MountStep::Kernel { mount_point, .. } => String::from_utf8_lossy(mount_point).into_owned(),
            MountStep::Hide(mask) => format!("hide {}", String::from_utf8_lossy(&mask.path)),
        })
        .collect()
}

/// Covers the case: the steps go from a parent to its children with one overlay per file system mount.
#[test]
fn the_steps_go_from_a_parent_to_its_children() {
    let plan = plan_of(SERVER, &settings());
    let points = points(&plan);
    let root = points.iter().position(|point| point == "/").unwrap();
    let volume = points.iter().position(|point| point == "/danaco-nexus").unwrap();
    let nested = points
        .iter()
        .position(|point| point == "/danaco-nexus/danaco-vm/windows")
        .unwrap();
    assert!(root < volume && volume < nested, "{points:?}");
    assert_eq!(plan.overlaid(), 6, "{points:?}");
    let MountStep::OverlayAt { k, fs_type, .. } = &plan.steps[root] else {
        panic!("the root is an overlay");
    };
    assert_eq!((*k, fs_type.as_str()), (0, "ext4"));
}

/// Covers the case: a bind mount of a part of a volume is a view of the overlay of the volume.
#[test]
fn a_bind_mount_of_a_part_is_a_view_of_the_overlay() {
    let plan = plan_of(SERVER, &settings());
    let volume = plan
        .steps
        .iter()
        .find_map(|step| match step {
            MountStep::OverlayAt { k, mount_point, .. } if mount_point == b"/danaco-nexus" => Some(*k),
            _ => None,
        })
        .unwrap();
    let aliases: Vec<(&[u8], usize, &[u8])> = plan
        .steps
        .iter()
        .filter_map(|step| match step {
            MountStep::BindAlias { of, subpath, mount_point } => {
                Some((mount_point.as_slice(), *of, subpath.as_slice()))
            }
            _ => None,
        })
        .collect();
    assert!(aliases.contains(&(b"/var/tmp".as_slice(), volume, b"danaco-nexus/danaco-cache/var-tmp".as_slice())));
    assert!(aliases.contains(&(b"/root/.cargo".as_slice(), volume, b"danaco-nexus/danaco-cache/root-cargo".as_slice())));
}

/// Covers the case: the kernel file systems are built afresh and the mounts below them are hidden.
#[test]
fn the_kernel_file_systems_are_built_afresh() {
    let plan = plan_of(SERVER, &settings());
    let kernel: Vec<(String, Pseudo)> = plan
        .steps
        .iter()
        .filter_map(|step| match step {
            MountStep::Kernel { mount_point, kind } => {
                Some((String::from_utf8_lossy(mount_point).into_owned(), *kind))
            }
            _ => None,
        })
        .collect();
    assert!(kernel.contains(&("/proc".to_owned(), Pseudo::Proc)));
    assert!(kernel.contains(&("/sys".to_owned(), Pseudo::Sys)));
    assert!(kernel.contains(&("/dev".to_owned(), Pseudo::Dev)));
    let points = points(&plan);
    assert!(!points.contains(&"/sys/fs/cgroup".to_owned()));
    assert!(!points.contains(&"/dev/shm".to_owned()));
}

/// Covers the case: an unsupported file system is read-only by default and hides its children.
#[test]
fn an_unsupported_file_system_is_read_only_and_hides_its_children() {
    let plan = plan_of(SERVER, &settings());
    assert!(plan.steps.contains(&MountStep::BindReadonly {
        mount_point: b"/danaco-nexus/private".to_vec(),
        fs_type: "fuse.ciopfs".to_owned(),
    }));
    assert!(!points(&plan).contains(&"/danaco-nexus/private/inner".to_owned()));
    assert!(plan.notes.contains(&"fs_readonly:/danaco-nexus/private".to_owned()));
    assert_eq!(plan.readonly(), 1);
    assert_eq!(plan.skipped, 3, "cgroup2, /dev/shm and the mount inside FUSE");
}

/// Covers the case: the key sandbox.unsupported_fs chooses a writable view or a refusal.
#[test]
fn the_key_chooses_a_writable_view_or_a_refusal() {
    let mut passthrough = settings();
    passthrough.unsupported_fs = SandboxUnsupportedFs::Passthrough;
    let written = plan_of(SERVER, &passthrough);
    assert!(written.notes.contains(&"fs_passthrough:/danaco-nexus/private".to_owned()));
    let mut fail = settings();
    fail.unsupported_fs = SandboxUnsupportedFs::Fail;
    let error = plan(&MountTable::parse(SERVER).unwrap(), &fail).unwrap_err();
    assert_eq!(error.code(), ErrorCode::Unsupported);
    assert_eq!(error.details["reason"], "unsupported_fs");
    assert_eq!(error.details["fs_type"], "fuse.ciopfs");
}

/// Covers the case: read-only mounts are marked, and spaces of mount points are decoded.
#[test]
fn read_only_mounts_are_marked_and_spaces_are_decoded() {
    let plan = plan_of(SERVER, &settings());
    assert!(plan.steps.iter().any(|step| matches!(
        step,
        MountStep::OverlayAt { mount_point, lower_readonly: true, .. } if mount_point == b"/media/cd"
    )));
    assert!(plan.notes.contains(&"lower_readonly:/media/cd".to_owned()));
    assert!(points(&plan).contains(&"/mnt/My Disk".to_owned()));
}

/// Covers the case: the last mount on a mount point wins and the mounts under the covered one disappear.
#[test]
fn the_last_mount_on_a_mount_point_wins() {
    let text = b"\
1 0 8:1 / / rw - ext4 /dev/sda1 rw
2 1 8:2 / /data rw - ext4 /dev/sda2 rw
3 2 8:3 / /data/inner rw - ext4 /dev/sda3 rw
4 1 0:40 / /data rw - tmpfs tmpfs rw
";
    let plan = plan_of(text, &settings());
    let overlays: Vec<(String, String)> = plan
        .steps
        .iter()
        .filter_map(|step| match step {
            MountStep::OverlayAt { mount_point, fs_type, .. } => {
                Some((String::from_utf8_lossy(mount_point).into_owned(), fs_type.clone()))
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        overlays,
        [("/".to_owned(), "ext4".to_owned()), ("/data".to_owned(), "tmpfs".to_owned())]
    );
    assert_eq!(plan.skipped, 2);
}

/// Covers the case: a bind mount of a whole file system is a view, and the shortest root is the overlay.
#[test]
fn the_mount_with_the_shortest_root_is_the_overlay() {
    let text = b"\
1 0 8:1 / / rw - ext4 /dev/sda1 rw
2 1 8:2 /srv/part /a rw - ext4 /dev/sda2 rw
3 1 8:2 / /b rw - ext4 /dev/sda2 rw
4 1 8:2 / /c rw - ext4 /dev/sda2 rw
";
    let plan = plan_of(text, &settings());
    let views: Vec<(String, usize, String)> = plan
        .steps
        .iter()
        .filter_map(|step| match step {
            MountStep::BindAlias { of, subpath, mount_point } => Some((
                String::from_utf8_lossy(mount_point).into_owned(),
                *of,
                String::from_utf8_lossy(subpath).into_owned(),
            )),
            _ => None,
        })
        .collect();
    assert_eq!(plan.overlaid(), 2, "/ and /b");
    assert_eq!(
        views,
        [
            ("/a".to_owned(), 1, "srv/part".to_owned()),
            ("/c".to_owned(), 1, String::new()),
        ]
    );
}

/// Covers the case: a table without /proc still gets a fresh /proc and /dev, and masks come last.
#[test]
fn a_table_without_proc_gets_one_and_masks_come_last() {
    let text = b"1 0 0:30 / / rw - overlay overlay rw,lowerdir=/l,upperdir=/u,workdir=/w\n";
    let mut with_masks = settings();
    with_masks.masks = vec![
        Mask { path: b"/run/docker.sock".to_vec(), kind: MaskKind::File },
        Mask { path: b"relative".to_vec(), kind: MaskKind::Dir },
    ];
    let plan = plan_of(text, &with_masks);
    assert_eq!(
        points(&plan),
        ["/", "/proc", "/dev", "hide /run/docker.sock"]
    );
    assert_eq!(plan.hidden(), 1);
}

/// Covers the case: the plan survives JSON with a mount point that is no UTF-8.
#[test]
fn the_plan_survives_json_with_raw_mount_points() {
    let text = b"1 0 8:1 / / rw - ext4 /dev/sda1 rw\n2 1 8:2 / /data/\\377x rw - ext4 /dev/sda2 rw\n";
    let plan = plan_of(text, &settings());
    let json = serde_json::to_string(&plan).unwrap();
    assert!(json.contains("\"b64:"), "{json}");
    let back: MountPlan = serde_json::from_str(&json).unwrap();
    assert_eq!(back, plan);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
