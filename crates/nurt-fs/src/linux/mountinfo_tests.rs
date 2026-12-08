// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-fs/src/linux/mountinfo_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (mountinfo_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

/// Mount table of a container: overlay root with two lower layers, a
/// network share, a FUSE mount, a 9p share, memory and disk file systems,
/// a btrfs subvolume and a mount point containing a space.
const SAMPLE: &[u8] = b"\
2172 2003 0:186 / / rw,relatime master:1100 - overlay overlay rw,lowerdir=/var/lib/l/1:/var/lib/l/2,upperdir=/var/lib/u/diff,workdir=/var/lib/u/work
2173 2172 0:189 / /proc rw,nosuid,nodev,noexec,relatime - proc proc rw
2174 2172 0:190 / /dev rw,nosuid - tmpfs tmpfs rw,size=65536k,mode=755,inode64
2180 2172 0:52 / /mnt/nfs rw,relatime shared:200 - nfs4 server:/export rw,vers=4.2,rsize=1048576
2181 2172 0:53 / /mnt/share rw,relatime - cifs //server/share rw,vers=3.1.1
2182 2172 0:54 / /mnt/remote rw,nosuid,nodev - fuse.sshfs user@host:/home/user rw,user_id=1000,group_id=1000
2183 2172 0:55 / /mnt/host rw,relatime - 9p hostshare rw,trans=virtio
2184 2172 8:1 / /data rw,relatime - ext4 /dev/sda1 rw,errors=remount-ro
2185 2172 8:2 / /srv ro,relatime - xfs /dev/sda2 ro,attr2,inode64,logbufs=8,noquota
2186 2172 0:60 /@home /home rw,relatime - btrfs /dev/nvme0n1p2 rw,ssd,space_cache=v2,subvolid=257,subvol=/@home
2187 2184 8:1 /photos /data/my\\040photos rw,relatime - ext4 /dev/sda1 rw
2188 2172 0:61 / /dev/shm rw,nosuid,nodev - tmpfs shm rw,size=65536k
";

fn table() -> MountTable {
    MountTable::parse(SAMPLE).expect("sample mount table")
}

#[test]
fn parses_every_line_of_sample_table() {
    let table = table();
    assert_eq!(table.entries().len(), 12);
    let root = &table.entries()[0];
    assert_eq!(root.mount_id, 2172);
    assert_eq!(root.parent_id, 2003);
    assert_eq!((root.major, root.minor), (0, 186));
    assert_eq!(root.root, b"/");
    assert_eq!(root.mount_point, b"/");
    assert_eq!(root.mount_options, ["rw", "relatime"]);
    assert_eq!(root.fs_type, "overlay");
    assert_eq!(root.source, b"overlay");
}

#[test]
fn extracts_overlay_layers() {
    let layers = table().entries()[0]
        .overlay_layers()
        .expect("overlay layers");
    assert_eq!(layers.upper.as_deref(), Some(&b"/var/lib/u/diff"[..]));
    assert_eq!(layers.work.as_deref(), Some(&b"/var/lib/u/work"[..]));
    assert_eq!(
        layers.lower,
        [b"/var/lib/l/1".to_vec(), b"/var/lib/l/2".to_vec()]
    );
}

#[test]
fn returns_no_overlay_layers_for_other_types() {
    assert_eq!(table().entries()[7].overlay_layers(), None);
}

#[test]
fn splits_lower_layers_with_escaped_colon_and_data_layers() {
    let entry = parse_line(
        b"1 0 0:1 / / rw - overlay overlay rw,lowerdir=/a\\:b:/c::/data,lowerdir+=/d,datadir+=/e",
    )
    .expect("line");
    let layers = entry.overlay_layers().expect("overlay layers");
    assert_eq!(layers.upper, None);
    assert_eq!(
        layers.lower,
        [
            b"/a:b".to_vec(),
            b"/c".to_vec(),
            b"/data".to_vec(),
            b"/d".to_vec(),
            b"/e".to_vec()
        ]
    );
}

#[test]
fn unescapes_octal_sequences_in_paths() {
    let table = table();
    let entry = &table.entries()[10];
    assert_eq!(entry.mount_point, b"/data/my photos");
    assert_eq!(entry.root, b"/photos");
    assert_eq!(unescape(b"a\\011b\\012c\\134d\\054e"), b"a\tb\nc\\d,e");
}

#[test]
fn keeps_backslash_without_octal_digits() {
    assert_eq!(unescape(b"a\\x"), b"a\\x");
    assert_eq!(unescape(b"a\\08"), b"a\\08");
    assert_eq!(unescape(b"end\\"), b"end\\");
    assert_eq!(unescape(b"\\777"), b"\\777");
}

#[test]
fn reads_network_and_fuse_sources() {
    let table = table();
    let types: Vec<(&str, &[u8])> = table.entries()[3..7]
        .iter()
        .map(|entry| (entry.fs_type.as_str(), entry.source.as_slice()))
        .collect();
    assert_eq!(
        types,
        [
            ("nfs4", &b"server:/export"[..]),
            ("cifs", &b"//server/share"[..]),
            ("fuse.sshfs", &b"user@host:/home/user"[..]),
            ("9p", &b"hostshare"[..]),
        ]
    );
}

#[test]
fn reads_btrfs_subvolume_options() {
    let table = table();
    let home = &table.entries()[9];
    assert_eq!(home.fs_type, "btrfs");
    assert_eq!(home.root, b"/@home");
    assert_eq!(home.super_option("subvolid"), Some(&b"257"[..]));
    assert_eq!(home.super_option("subvol"), Some(&b"/@home"[..]));
    assert_eq!(home.super_option("ssd"), Some(&b""[..]));
    assert_eq!(home.super_option("space"), None);
    assert!(!home.is_read_only());
}

#[test]
fn detects_read_only_mounts() {
    let table = table();
    assert!(table.entries()[8].is_read_only());
    let super_only = parse_line(b"1 0 8:3 / /ro rw - ext4 /dev/sda3 ro").expect("line");
    assert!(super_only.is_read_only());
}

#[test]
fn finds_mount_containing_path() {
    let table = table();
    let find = |path: &[u8]| {
        table
            .containing(path, None)
            .map(|entry| entry.mount_point.clone())
    };
    assert_eq!(find(b"/"), Some(b"/".to_vec()));
    assert_eq!(find(b"/data"), Some(b"/data".to_vec()));
    assert_eq!(find(b"/data/file"), Some(b"/data".to_vec()));
    assert_eq!(find(b"/datafile"), Some(b"/".to_vec()));
    assert_eq!(
        find(b"/data/my photos/x"),
        Some(b"/data/my photos".to_vec())
    );
    assert_eq!(find(b"/dev/shm/a"), Some(b"/dev/shm".to_vec()));
    assert_eq!(find(b"relative"), None);
}

#[test]
fn prefers_mount_of_matching_device() {
    let table = table();
    let entry = table
        .containing(b"/data/my photos/x", Some((0, 186)))
        .expect("root mount");
    assert_eq!(entry.mount_point, b"/");
    let entry = table
        .containing(b"/data/x", Some((9, 9)))
        .expect("fallback without device match");
    assert_eq!(entry.mount_point, b"/data");
}

#[test]
fn later_mount_shadows_earlier_mount_on_same_point() {
    let text = b"1 0 8:1 / / rw - ext4 /dev/sda1 rw\n\
                     2 1 8:2 / /mnt rw - ext4 /dev/sda2 rw\n\
                     3 1 0:30 / /mnt rw - tmpfs tmpfs rw\n";
    let table = MountTable::parse(text).expect("table");
    let entry = table.containing(b"/mnt/a", None).expect("entry");
    assert_eq!(entry.mount_id, 3);
    assert_eq!(table.by_mount_id(2).map(|entry| entry.minor), Some(2));
    assert_eq!(table.by_mount_id(99), None);
}

#[test]
fn accepts_lines_without_optional_fields_and_empty_lines() {
    let table = MountTable::parse(b"\n1 0 8:1 / / rw - ext4 /dev/sda1 rw\n\n").expect("table");
    assert_eq!(table.entries().len(), 1);
    assert!(MountTable::parse(b"").expect("empty").entries().is_empty());
}

#[test]
fn reports_number_of_malformed_line() {
    let cases: [&[u8]; 6] = [
        b"1 0 8:1 / / rw ext4 /dev/sda1 rw",
        b"1 0 8:1 / / rw - ext4 /dev/sda1",
        b"1 0 8:1 / / rw - ext4 /dev/sda1 rw extra",
        b"x 0 8:1 / / rw - ext4 /dev/sda1 rw",
        b"1 0 81 / / rw - ext4 /dev/sda1 rw",
        b"1 0 8:y / / rw - ext4 /dev/sda1 rw",
    ];
    for case in cases {
        let mut text = b"1 0 8:1 / / rw - ext4 /dev/sda1 rw\n".to_vec();
        text.extend_from_slice(case);
        let error = MountTable::parse(&text).expect_err("malformed line");
        assert_eq!(error, MountinfoError { line: 2 });
        assert_eq!(error.to_string(), "malformed mount table line 2");
    }
}

#[test]
fn encodes_device_numbers_like_the_kernel() {
    assert_eq!(device_number(0, 0), 0);
    assert_eq!(device_number(8, 1), 0x0801);
    assert_eq!(device_number(259, 3), 0x0001_0303);
    assert_eq!(device_number(0x1234, 0x5_6789), 0x0000_1000_5672_3489);
    assert_eq!(table().entries()[7].device(), 0x0801);
}

#[cfg(target_os = "linux")]
#[test]
fn device_encoding_matches_system_makedev() {
    for (major, minor) in [
        (0, 0),
        (8, 1),
        (259, 3),
        (0x1234, 0x5_6789),
        (u32::MAX, u32::MAX),
    ] {
        assert_eq!(
            device_number(major, minor),
            rustix::fs::makedev(major, minor)
        );
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
