// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-crashfs::crash::tests
// Responsibility:   Tests of crash.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

use nurt_contracts::fs::{ScopePurpose, TxScope};
use nurt_contracts::log::OpId;

use super::*;

/// Returns the root of the volume used by the tests.
fn root() -> AbsPath {
    AbsPath::new(if cfg!(windows) { "C:\\vol" } else { "/vol" }).unwrap()
}

/// Returns the transaction scope of operation 1 with the maintenance purpose, which the tests of this module use.
#[allow(clippy::disallowed_methods)] // the test builds a transaction scope as the log does
fn scope() -> TxScope {
    TxScope::new_for_log(OpId(1), ScopePurpose::Maintenance)
}

/// Creates a file system with the profile for the tests.
fn new_fs(profile: CrashProfile) -> CrashFs {
    CrashFs::new(profile, 7, vec![VolumeSpec::new(root())]).unwrap()
}

/// Returns the path of the name below the root.
fn at(name: &str) -> AbsPath {
    root().join_name(name).unwrap()
}

/// Returns the content of the file for the tests.
fn content(fs: &CrashFs, path: &AbsPath) -> Vec<u8> {
    fs.open_read(path).unwrap().as_bytes().unwrap().to_vec()
}

/// Creates a pending link operation for the tests.
fn link_op(seq: u64, name: &str, id: NodeId) -> Pending {
    Pending {
        seq,
        op: Op::Link {
            at: Entry {
                dir: ROOT_NODE,
                name: OsString::from(name),
            },
            id,
        },
        unsynced_dirs: vec![ROOT_NODE],
    }
}

/// Creates a pending write operation for the tests.
fn write_op(seq: u64, id: NodeId) -> Pending {
    Pending {
        seq,
        op: Op::Write {
            id,
            offset: 0,
            data: vec![1; 8],
            time: 0,
        },
        unsynced_dirs: Vec::new(),
    }
}

/// Covers the case: a torn write grows the file only by the bytes that became durable.
#[test]
fn a_torn_write_grows_the_file_only_by_the_bytes_that_became_durable() {
    let id = 2;
    let file = Node {
        body: Body::File(Arc::new(vec![7; 4])),
        meta: Meta::new(0o644, 100),
        nlink: 0,
        stamp: 0,
    };
    let inits: NodeMap = [(id, file)].into_iter().collect();
    let write = Pending {
        seq: 1,
        op: Op::Write {
            id,
            offset: 10,
            data: vec![1; 8],
            time: 900,
        },
        unsynced_dirs: Vec::new(),
    };
    let length = |image: &Image| match &image.nodes[&id].body {
        Body::File(data) => data.len(),
        _ => usize::MAX,
    };
    let mut none = Image::new(0);
    none.apply(&write, &inits, Some(0));
    assert_eq!(length(&none), 4);
    assert_eq!(none.nodes[&id].meta.modified_ns, 100);
    let mut part = Image::new(0);
    part.apply(&write, &inits, Some(3));
    assert_eq!(length(&part), 13);
    let mut whole = Image::new(0);
    whole.apply(&write, &inits, None);
    assert_eq!(length(&whole), 18);
}

/// Covers the case: an older metadata snapshot does not move the times of a later write back.
#[test]
fn an_older_metadata_snapshot_does_not_move_the_times_of_a_later_write_back() {
    let id = 2;
    let file = Node {
        body: Body::File(Arc::new(Vec::new())),
        meta: Meta::new(0o644, 100),
        nlink: 0,
        stamp: 0,
    };
    let inits: NodeMap = [(id, file)].into_iter().collect();
    let meta_op = |seq: u64, mode: u32, now: i64| Pending {
        seq,
        op: Op::Meta {
            id,
            meta: Box::new(Meta::new(mode, now)),
        },
        unsynced_dirs: Vec::new(),
    };
    let write = Pending {
        seq: 5,
        op: Op::Write {
            id,
            offset: 0,
            data: vec![1],
            time: 900,
        },
        unsynced_dirs: Vec::new(),
    };
    let mut image = Image::new(0);
    image.apply(&write, &inits, None);
    image.apply(&meta_op(3, 0o600, 100), &inits, None);
    let node = &image.nodes[&id];
    assert_eq!(node.meta.mode, 0o600);
    assert_eq!(node.meta.modified_ns, 900);
    assert_eq!(node.meta.changed_ns, 900);
    image.apply(&meta_op(7, 0o640, 1_000), &inits, None);
    let node = &image.nodes[&id];
    assert_eq!(node.meta.mode, 0o640);
    assert_eq!(node.meta.modified_ns, 1_000);
}

/// Covers the case: ext4 data after the last committed metadata operation is not forced durable.
#[test]
fn ext4_data_after_the_last_committed_metadata_operation_is_not_forced_durable() {
    let rules = CrashProfile::Ext4Ordered.rules();
    let pending = [link_op(0, "a", 2), write_op(1, 2), link_op(2, "b", 3)];
    let mut skipped = false;
    for seed in 0..200 {
        let choices = select(&pending, rules, &mut SplitMix64::new(seed));
        if matches!(choices[0], Choice::Apply(_))
            && matches!(choices[1], Choice::Skip)
            && matches!(choices[2], Choice::Skip)
        {
            skipped = true;
        }
    }
    assert!(skipped);
}

/// Covers the case: ext4 data written before a committed metadata operation is durable.
#[test]
fn ext4_data_written_before_a_committed_metadata_operation_is_durable() {
    let rules = CrashProfile::Ext4Ordered.rules();
    let pending = [write_op(0, 2), link_op(1, "a", 2)];
    for seed in 0..100 {
        let choices = select(&pending, rules, &mut SplitMix64::new(seed));
        if matches!(choices[1], Choice::Apply(_)) {
            assert!(matches!(choices[0], Choice::Apply(_)), "seed {seed}");
        }
    }
}

/// Covers the case: btrfs applies a prefix of all operations.
#[test]
fn btrfs_applies_a_prefix_of_all_operations() {
    let rules = CrashProfile::Btrfs.rules();
    let pending = [link_op(0, "a", 2), write_op(1, 2), link_op(2, "b", 3)];
    for seed in 0..100 {
        let choices = select(&pending, rules, &mut SplitMix64::new(seed));
        let applied = choices
            .iter()
            .take_while(|choice| matches!(choice, Choice::Apply(None)))
            .count();
        assert!(
            choices[applied..]
                .iter()
                .all(|choice| matches!(choice, Choice::Skip)),
            "seed {seed}"
        );
    }
}

/// Covers the case: real path resolves links inside the path.
#[cfg(unix)]
#[test]
fn real_path_resolves_links_inside_the_path() {
    let fs = new_fs(CrashProfile::PosixWorstCase);
    let real = at("real");
    fs.create_dir(&scope(), &real, 0o755).unwrap();
    let file = real.join_name("f").unwrap();
    let mut handle = fs.create_new(&scope(), &file).unwrap();
    handle.write_all(b"x").unwrap();
    drop(handle);
    let link = at("link");
    fs.create_link(&scope(), real.as_path(), &link, LinkKind::SymlinkDirectory)
        .unwrap();
    let through = link.join_name("f").unwrap();
    assert_eq!(fs.real_path(&through).unwrap(), file);
    assert_eq!(fs.real_path(&link).unwrap(), real);
    assert_eq!(fs.real_path(&file).unwrap(), file);
}

/// Covers the case: a rename is durable after the flush of its directory.
#[test]
fn a_rename_is_durable_after_the_flush_of_its_directory() {
    let fs = new_fs(CrashProfile::PosixWorstCase);
    let mut handle = fs.create_new(&scope(), &at("a")).unwrap();
    handle.write_all(b"data").unwrap();
    handle.sync(Durability::Data).unwrap();
    drop(handle);
    fs.sync_dir(&scope(), &root()).unwrap();
    fs.rename(&scope(), &at("a"), &at("b"), RenameMode::Replace)
        .unwrap();
    fs.sync_dir(&scope(), &root()).unwrap();
    fs.crash();
    assert!(fs.metadata(&at("a"), Follow::NoFollow).is_err());
    assert_eq!(content(&fs, &at("b")), b"data");
}

/// Covers the case: a new file without a flush of its directory can vanish in a crash.
#[test]
fn a_new_file_without_a_flush_of_its_directory_can_vanish_in_a_crash() {
    let vanished = (0..64).any(|seed| {
        let volumes = vec![VolumeSpec::new(root())];
        let fs = CrashFs::new(CrashProfile::PosixWorstCase, seed, volumes).unwrap();
        let mut handle = fs.create_new(&scope(), &at("a")).unwrap();
        handle.write_all(b"data").unwrap();
        handle.sync(Durability::Full).unwrap();
        drop(handle);
        fs.crash();
        fs.metadata(&at("a"), Follow::NoFollow).is_err()
    });
    assert!(vanished);
}

/// Covers the case: sync all keeps every operation through a crash.
#[test]
fn sync_all_keeps_every_operation_through_a_crash() {
    let fs = new_fs(CrashProfile::PosixWorstCase);
    fs.create_dir(&scope(), &at("d"), 0o755).unwrap();
    let mut handle = fs
        .create_new(&scope(), &at("d").join_name("f").unwrap())
        .unwrap();
    handle.write_all(b"kept").unwrap();
    drop(handle);
    assert!(fs.pending_count() > 0);
    fs.sync_all();
    assert_eq!(fs.pending_count(), 0);
    let summary = fs.crash();
    assert_eq!(summary.pending, 0);
    assert_eq!(content(&fs, &at("d").join_name("f").unwrap()), b"kept");
}

/// Covers the case: removal frees the space of the file.
#[test]
fn removal_frees_the_space_of_the_file() {
    let fs = new_fs(CrashProfile::PosixWorstCase);
    let volume = fs.volume(&root()).unwrap().id;
    let total = fs.space(&volume).unwrap().available;
    let mut handle = fs.create_new(&scope(), &at("a")).unwrap();
    handle.write_all(&[0; 4096]).unwrap();
    drop(handle);
    assert_eq!(fs.space(&volume).unwrap().available, total - 4096);
    fs.remove_file(&scope(), &at("a")).unwrap();
    assert_eq!(fs.space(&volume).unwrap().available, total);
}

/// Covers the case: directories report their state errors.
#[test]
fn directories_report_their_state_errors() {
    let fs = new_fs(CrashProfile::PosixWorstCase);
    fs.create_dir(&scope(), &at("d"), 0o755).unwrap();
    let again = fs.create_dir(&scope(), &at("d"), 0o755).unwrap_err();
    assert_eq!(again.kind, FsErrorKind::Exists);
    fs.create_new(&scope(), &at("d").join_name("f").unwrap())
        .unwrap();
    let full = fs.remove_dir(&scope(), &at("d")).unwrap_err();
    assert_eq!(full.kind, FsErrorKind::NotEmpty);
    let file = fs.remove_file(&scope(), &at("d")).unwrap_err();
    assert_eq!(file.kind, FsErrorKind::IsADirectory);
}

/// Covers the case: an exclusive lock is released on drop.
#[test]
fn an_exclusive_lock_is_released_on_drop() {
    let fs = new_fs(CrashProfile::PosixWorstCase);
    let first = fs
        .lock_exclusive(&at("lock"), Duration::from_millis(1))
        .unwrap();
    let busy = fs
        .lock_exclusive(&at("lock"), Duration::from_millis(1))
        .err()
        .expect("the lock is held");
    assert_eq!(busy.kind, FsErrorKind::InUse);
    drop(first);
    assert!(
        fs.lock_exclusive(&at("lock"), Duration::from_millis(1))
            .is_ok()
    );
}

/// Covers the case: handles of an earlier generation fail after a crash.
#[test]
fn handles_of_an_earlier_generation_fail_after_a_crash() {
    let fs = new_fs(CrashProfile::PosixWorstCase);
    let mut handle = fs.create_new(&scope(), &at("a")).unwrap();
    fs.crash();
    assert!(handle.write_all(b"late").is_err());
    assert_eq!(
        handle.sync(Durability::Data).unwrap_err().kind,
        FsErrorKind::Io
    );
}

/// Covers the case: a volume set needs distinct mounts.
#[test]
fn a_volume_set_needs_distinct_mounts() {
    assert!(CrashFs::new(CrashProfile::Xfs, 1, Vec::new()).is_err());
    let twice = vec![VolumeSpec::new(root()), VolumeSpec::new(root())];
    assert!(CrashFs::new(CrashProfile::Xfs, 1, twice).is_err());
}

/// Covers the case: seeks stay inside the addressable range.
#[test]
fn seeks_stay_inside_the_addressable_range() {
    assert_eq!(seek_position(5, 10, SeekFrom::End(-10)).unwrap(), 0);
    assert_eq!(seek_position(5, 10, SeekFrom::Current(2)).unwrap(), 7);
    assert!(seek_position(0, 10, SeekFrom::Current(-1)).is_err());
    assert!(seek_position(0, 10, SeekFrom::End(-11)).is_err());
}

/// Covers the case: writes past the end extend the file with zeros.
#[test]
fn writes_past_the_end_extend_the_file_with_zeros() {
    let mut content = vec![1];
    write_at(&mut content, 3, b"ab");
    assert_eq!(content, [1, 0, 0, b'a', b'b']);
    write_at(&mut content, 0, b"");
    assert_eq!(content.len(), 5);
}

/// Covers the case: profile names equal their serialized form.
#[test]
fn profile_names_equal_their_serialized_form() {
    for profile in CrashProfile::ALL {
        assert_eq!(
            serde_json::to_string(&profile).unwrap(),
            format!("\"{}\"", profile.as_str())
        );
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
