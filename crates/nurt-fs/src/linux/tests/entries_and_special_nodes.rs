// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-fs::linux::tests::mod::entries_and_special_nodes
// Responsibility:   Tests of the Linux file system: entries, volumes, links, special nodes, metadata and locks.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

#[test]
pub(super) fn creates_and_removes_entries() {
    let fixture = Fixture::new();
    let dir = fixture.path("dir");
    fixture
        .fs
        .create_dir(&fixture.scope, &dir, 0o700)
        .expect("create directory");
    assert_eq!(fs::metadata(&dir).expect("metadata").mode() & 0o777, 0o700);
    let error = fixture
        .fs
        .create_dir(&fixture.scope, &dir, 0o700)
        .expect_err("exists");
    assert_eq!(error.kind, FsErrorKind::Exists);
    let inner = dir.join_name("inner").expect("name");
    fs::write(&inner, b"x").expect("inner file");
    let error = fixture
        .fs
        .remove_dir(&fixture.scope, &dir)
        .expect_err("not empty");
    assert_eq!(error.kind, FsErrorKind::NotEmpty);
    let error = fixture
        .fs
        .remove_dir(&fixture.scope, &inner)
        .expect_err("not a directory");
    assert_eq!(error.kind, FsErrorKind::NotADirectory);
    let error = fixture
        .fs
        .remove_file(&fixture.scope, &dir)
        .expect_err("directory");
    assert_eq!(error.kind, FsErrorKind::IsADirectory);
    fixture
        .fs
        .remove_file(&fixture.scope, &inner)
        .expect("remove file");
    fixture
        .fs
        .remove_dir(&fixture.scope, &dir)
        .expect("remove directory");

    let link = fixture.path("link");
    fixture
        .fs
        .create_link(
            &fixture.scope,
            Path::new("dangling"),
            &link,
            LinkKind::SymlinkFile,
        )
        .expect("symbolic link");
    assert_eq!(fs::read_link(&link).expect("target"), Path::new("dangling"));
    let error = fixture
        .fs
        .create_link(
            &fixture.scope,
            Path::new("dir"),
            &fixture.path("junction"),
            LinkKind::Junction,
        )
        .expect_err("junction");
    assert_eq!(error.kind, FsErrorKind::Unsupported);
    fixture
        .fs
        .remove_file(&fixture.scope, &link)
        .expect("remove link");
}

#[test]
pub(super) fn refuses_windows_only_operations() {
    let fixture = Fixture::new();
    let file = fixture.file("file", b"x");
    let error = fixture
        .fs
        .open_stream_read(&file, "s")
        .err()
        .expect("stream read");
    assert_eq!(error.kind, FsErrorKind::Unsupported);
    let error = fixture
        .fs
        .open_stream_write(&fixture.scope, &file, "s")
        .err()
        .expect("stream write");
    assert_eq!(error.kind, FsErrorKind::Unsupported);
    let error = fixture
        .fs
        .replace_with_backup(&fixture.scope, &file, &file, &file)
        .expect_err("replace with backup");
    assert_eq!(error.kind, FsErrorKind::Unsupported);
    fixture
        .fs
        .mark_hidden(&fixture.scope, &file)
        .expect("hidden by name");
    let error = fixture
        .fs
        .mark_hidden(&fixture.scope, &fixture.path("missing"))
        .expect_err("missing");
    assert_eq!(error.kind, FsErrorKind::NotFound);
}

#[test]
pub(super) fn hashes_content() {
    let fixture = Fixture::new();
    let file = fixture.file("abc", b"abc");
    assert_eq!(
        fixture.fs.content_hash(&file).expect("hash").to_string(),
        "sha256:ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
}

#[test]
pub(super) fn reports_writable_directories() {
    let fixture = Fixture::new();
    assert!(
        fixture
            .fs
            .can_write_dir(&fixture.root)
            .expect("own directory")
    );
    let file = fixture.file("file", b"x");
    let error = fixture.fs.can_write_dir(&file).expect_err("file");
    assert_eq!(error.kind, FsErrorKind::NotADirectory);
    if !privileged() {
        let locked = fixture.dir("locked");
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o500)).expect("mode");
        assert!(
            !fixture
                .fs
                .can_write_dir(&locked)
                .expect("read-only directory")
        );
        let proc = AbsPath::for_test("/proc");
        assert!(!fixture.fs.can_write_dir(&proc).expect("procfs"));
    }
}

#[test]
pub(super) fn lists_own_process_among_holders() {
    let fixture = Fixture::new();
    let file = fixture.file("held", b"x");
    let other = fixture.file("free", b"x");
    let held = File::open(&file).expect("open");
    let holders = fixture.fs.holders(&file).expect("holders");
    let own = holders
        .iter()
        .find(|holder| holder.pid == std::process::id())
        .expect("own process");
    assert!(!own.name.is_empty());
    let free = fixture
        .fs
        .holders(&other)
        .expect("holders of a closed file");
    assert!(free.iter().all(|holder| holder.pid != std::process::id()));
    drop(held);
    let error = fixture
        .fs
        .holders(&fixture.path("missing"))
        .expect_err("missing");
    assert_eq!(error.kind, FsErrorKind::NotFound);
}

pub(super) fn describe(fs: &LinuxFs, path: &Path) -> Option<nurt_contracts::fs::VolumeInfo> {
    let path = AbsPath::new(path).ok()?;
    let volume = fs.volume(&path).ok()?;
    Some(volume)
}

#[test]
pub(super) fn classifies_volumes_of_the_host() {
    let fixture = Fixture::new();
    let volume = describe(&fixture.fs, fixture.root.as_path()).expect("temporary volume");
    let entry = fixture.fs.mount_entry(&fixture.root).expect("mount entry");
    assert_eq!(volume.fs_type, entry.fs_type);
    assert!(fixture.root.starts_with(&volume.mount));
    let removable = volume.kind == VolumeKind::Removable;
    assert_eq!(
        volume.kind,
        volume_kind(&entry.fs_type, &entry.source, removable)
    );
    let mut expected = features_for(&entry.fs_type, volume.kind, &entry.super_options);
    expected.reflink = volume.features.reflink;
    assert_eq!(volume.features, expected);
    let missing = fixture.path("missing").join_name("deeper").expect("name");
    assert_eq!(
        fixture.fs.volume(&missing).expect("missing path").id,
        volume.id
    );

    if let Some(shm) = describe(&fixture.fs, Path::new(DEV_SHM)) {
        assert_eq!(
            (shm.fs_type.as_str(), shm.kind),
            ("tmpfs", VolumeKind::Memory)
        );
        assert!(!shm.rotational);
    }
    let proc = describe(&fixture.fs, Path::new("/proc")).expect("procfs");
    assert_eq!(proc.kind, VolumeKind::Other);
    if let Some(root) = describe(&fixture.fs, Path::new("/"))
        && root.fs_type == "overlay"
    {
        assert_eq!(root.kind, VolumeKind::Overlay);
        let entry = fixture
            .fs
            .mount_entry(&AbsPath::for_test("/"))
            .expect("root mount");
        let layers = entry.overlay_layers().expect("overlay layers");
        assert!(!layers.lower.is_empty());
    }
    let error = fixture
        .fs
        .volume(&AbsPath::for_test("/proc/self/fd/999999/x"))
        .map(|volume| volume.kind);
    assert_eq!(error.ok(), Some(VolumeKind::Other));
}

#[test]
pub(super) fn reads_own_mount_table() {
    let text = fs::read("/proc/self/mountinfo").expect("mount table");
    let table = MountTable::parse(&text).expect("parse");
    assert!(
        table
            .entries()
            .iter()
            .any(|entry| entry.mount_point == b"/")
    );
    assert!(
        table
            .entries()
            .iter()
            .all(|entry| !entry.fs_type.is_empty())
    );
}

#[test]
pub(super) fn free_space_shrinks_after_written_and_flushed_data() {
    let fixture = Fixture::new();
    let volume = fixture.fs.volume(&fixture.root).expect("volume");
    let mut decreases = Vec::new();
    for attempt in 0..5 {
        let before = fixture.fs.space(&volume.id).expect("space before");
        assert!(before.available <= before.total);
        assert!(before.total > 0);
        let path = fixture.path(&format!("probe{attempt}"));
        let mut file = File::create(&path).expect("probe file");
        // Incompressible data: a file system that compresses blocks (ZFS, btrfs)
        // would otherwise show no decrease for a constant fill.
        let mut state =
            0x9e37_79b9_7f4a_7c15_u64 ^ (num_traits::AsPrimitive::<u64>::as_(attempt) + 1);
        let data: Vec<u8> = (0..SPACE_PROBE)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                state.to_le_bytes()[0]
            })
            .collect();
        file.write_all(&data).expect("probe data");
        file.sync_all().expect("probe flush");
        // A file system that accounts space when a transaction group is
        // written (ZFS) reports the decrease some seconds after the flush.
        let mut decrease = 0;
        for _ in 0..SPACE_POLLS {
            let after = fixture.fs.space(&volume.id).expect("space after");
            decrease = before.available.saturating_sub(after.available);
            if decrease >= SPACE_TOLERANCE {
                return;
            }
            std::thread::sleep(SPACE_POLL_INTERVAL);
        }
        decreases.push(decrease);
    }
    panic!("free space did not shrink by {SPACE_TOLERANCE} bytes: {decreases:?}");
}

#[test]
pub(super) fn space_of_unknown_volume_fails_with_not_found() {
    let fs = LinuxFs::new();
    let id = nurt_contracts::fs::VolumeId {
        dev: u64::MAX,
        uuid: None,
        subvolume: 0,
    };
    assert_eq!(
        fs.space(&id).expect_err("unknown").kind,
        FsErrorKind::NotFound
    );
    let root = AbsPath::for_test("/");
    let volume = LinuxFs::new().volume(&root).expect("volume");
    let space = fs
        .space(&volume.id)
        .expect("volume found through the mount table");
    assert!(space.available <= space.total);
}

#[test]
pub(super) fn reports_no_quota_on_volumes_without_quotas() {
    let fixture = Fixture::new();
    let volume = fixture.fs.volume(&fixture.root).expect("volume");
    let space = fixture.fs.space(&volume.id).expect("space");
    match space.quota_remaining {
        None => assert_eq!(space.purgeable_system, None),
        Some(remaining) => assert!(
            space.available <= remaining,
            "available {} exceeds the remaining quota {remaining}",
            space.available
        ),
    }
}

#[test]
#[ignore = "needs a volume with user quotas named by NURT_TEST_QUOTA_DIR"]
pub(super) fn reports_enforced_user_quota() {
    let Some(dir) = std::env::var_os("NURT_TEST_QUOTA_DIR") else {
        return;
    };
    let fs = LinuxFs::new();
    let path = AbsPath::new(PathBuf::from(dir)).expect("absolute directory");
    let volume = fs.volume(&path).expect("volume");
    let space = fs.space(&volume.id).expect("space");
    let remaining = space.quota_remaining.expect("quota of the account");
    assert!(space.available <= remaining && space.total > 0);
}

#[test]
pub(super) fn lists_sockets_as_special_entries() {
    let fixture = Fixture::new();
    let socket = fixture.path("socket");
    let _listener = std::os::unix::net::UnixListener::bind(&socket).expect("socket");
    let entries: Vec<_> = fixture
        .fs
        .read_dir(&fixture.root)
        .expect("listing")
        .map(|entry| entry.expect("entry"))
        .map(|entry| (entry.name.to_string_lossy().into_owned(), entry.kind))
        .collect();
    assert_eq!(entries, [("socket".to_owned(), Some(FileKind::Special))]);
}

#[test]
pub(super) fn restore_meta_and_lock_report_missing_entries() {
    let fixture = Fixture::new();
    let meta = fixture
        .fs
        .extended_metadata(&fixture.root, Follow::NoFollow)
        .expect("metadata");
    let error = fixture
        .fs
        .restore_meta(&fixture.scope, &fixture.path("missing"), &meta)
        .expect_err("missing entry");
    assert_eq!(error.kind, FsErrorKind::NotFound);
    let lock = fixture.path("missing").join_name("lock").expect("name");
    let error = fixture
        .fs
        .lock_exclusive(&lock, Duration::ZERO)
        .err()
        .expect("missing directory");
    assert_eq!(error.kind, FsErrorKind::NotFound);
}

#[test]
pub(super) fn remove_tree_stops_at_unreadable_subdirectory() {
    if privileged() {
        return;
    }
    let fixture = Fixture::new();
    let tree = fixture.dir("tree");
    let locked = tree.join_name("locked").expect("name");
    fs::create_dir(&locked).expect("locked directory");
    fs::write(locked.join_name("kept").expect("name"), b"x").expect("file");
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).expect("mode");
    let result = fixture.fs.remove_tree(&fixture.scope, &tree, 1);
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o700)).expect("mode");
    let error = result.expect_err("unreadable directory");
    assert_eq!(error.kind, FsErrorKind::PermissionDenied);
    assert_eq!(error.path.as_deref(), Some(locked.as_path()));
    assert!(locked.as_path().join("kept").exists());
}

pub(super) fn make_fifo(path: &AbsPath) {
    rustix::fs::mkfifoat(
        rustix::fs::CWD,
        path.as_path(),
        rustix::fs::Mode::RUSR | rustix::fs::Mode::WUSR,
    )
    .expect("fifo");
}

#[test]
pub(super) fn restore_meta_without_flags_keeps_the_immutable_flag_of_the_target() {
    if !privileged() {
        return;
    }
    let fixture = Fixture::new();
    let path = fixture.file("protected", b"x");
    let file = File::open(&path).expect("open");
    let Ok(flags) = rustix::fs::ioctl_getflags(file.as_fd()) else {
        return;
    };
    if rustix::fs::ioctl_setflags(file.as_fd(), flags | IFlags::IMMUTABLE).is_err() {
        return;
    }
    let mut wanted = fixture
        .fs
        .extended_metadata(&path, Follow::NoFollow)
        .expect("metadata");
    wanted.flags = None;
    let result = fixture.fs.restore_meta(&fixture.scope, &path, &wanted);
    let after = rustix::fs::ioctl_getflags(file.as_fd());
    rustix::fs::ioctl_setflags(file.as_fd(), flags).expect("lift the flag");
    result.expect("restore");
    assert!(after.expect("flags").contains(IFlags::IMMUTABLE));
}

#[test]
pub(super) fn lock_with_the_longest_timeout_is_taken_at_once_when_the_file_is_free() {
    let fixture = Fixture::new();
    let path = fixture.path("lock");
    let lock = fixture
        .fs
        .lock_exclusive(&path, Duration::MAX)
        .expect("lock");
    assert_eq!(lock.path(), &path);
}

#[test]
pub(super) fn lock_with_zero_timeout_fails_at_once_while_it_is_held() {
    let fixture = Fixture::new();
    let path = fixture.path("lock");
    let first = fixture
        .fs
        .lock_exclusive(&path, Duration::ZERO)
        .expect("first lock");
    let error = fixture
        .fs
        .lock_exclusive(&path, Duration::ZERO)
        .err()
        .expect("second lock");
    assert_eq!(error.kind, FsErrorKind::InUse);
    drop(first);
    fixture
        .fs
        .lock_exclusive(&path, Duration::ZERO)
        .expect("lock after release");
}

#[test]
pub(super) fn lock_refuses_a_symbolic_link_at_the_lock_path() {
    let fixture = Fixture::new();
    let target = fixture.path("target");
    let link = fixture.path("lock");
    symlink(&target, &link).expect("link");
    let error = fixture
        .fs
        .lock_exclusive(&link, Duration::ZERO)
        .err()
        .expect("link refused");
    assert_eq!(error.kind, FsErrorKind::Loop);
    assert!(!target.as_path().exists());
}

#[test]
pub(super) fn reading_a_fifo_is_refused_without_waiting_for_a_writer() {
    let fixture = Fixture::new();
    let fifo = fixture.path("fifo");
    make_fifo(&fifo);
    let error = fixture.fs.open_read(&fifo).err().expect("fifo");
    assert_eq!(error.kind, FsErrorKind::Unsupported);
    assert_eq!(error.op, "open_read");
}

#[test]
pub(super) fn a_directory_cannot_be_renamed_into_its_own_subtree() {
    let fixture = Fixture::new();
    let outer = fixture.dir("outer");
    let inner = outer.join_name("inner").expect("name");
    fs::create_dir(&inner).expect("create the inner directory");
    for mode in [RenameMode::NoReplace, RenameMode::Replace] {
        let target = inner.join_name("moved").expect("name");
        let error = fixture
            .fs
            .rename(&fixture.scope, &outer, &target, mode)
            .expect_err("rename into the subtree");
        assert_eq!(error.kind, FsErrorKind::InvalidPath, "{mode:?}");
        assert!(outer.as_path().is_dir());
        assert!(inner.as_path().is_dir());
    }
}

#[test]
pub(super) fn copy_and_clone_refuse_a_fifo_source_without_waiting_for_a_writer() {
    let fixture = Fixture::new();
    let fifo = fixture.path("fifo");
    make_fifo(&fifo);
    let target = fixture.path("target");
    let error = fixture
        .fs
        .copy_file(&fixture.scope, &fifo, &target)
        .expect_err("fifo source");
    assert_eq!(error.kind, FsErrorKind::Unsupported);
    assert!(!target.as_path().exists());
    let error = fixture
        .fs
        .clone_file(&fixture.scope, &fifo, &target)
        .expect_err("fifo source");
    assert_eq!(error.kind, FsErrorKind::Unsupported);
    assert!(!target.as_path().exists());
}

#[test]
pub(super) fn lists_fifos_as_special_entries() {
    let fixture = Fixture::new();
    make_fifo(&fixture.path("fifo"));
    let entries: Vec<_> = fixture
        .fs
        .read_dir(&fixture.root)
        .expect("listing")
        .map(|entry| entry.expect("entry"))
        .map(|entry| (entry.name.to_string_lossy().into_owned(), entry.kind))
        .collect();
    assert_eq!(entries, [("fifo".to_owned(), Some(FileKind::Special))]);
}

#[test]
pub(super) fn remove_tree_of_a_symbolic_link_removes_only_the_link() {
    let fixture = Fixture::new();
    let outside = fixture.dir("outside");
    let kept = outside.join_name("kept").expect("name");
    fs::write(&kept, b"keep").expect("outside file");
    let link = fixture.path("link");
    symlink(&outside, &link).expect("link");
    let stats = fixture
        .fs
        .remove_tree(&fixture.scope, &link, 2)
        .expect("remove link");
    assert_eq!((stats.files, stats.directories), (1, 0));
    assert!(fs::symlink_metadata(&link).is_err());
    assert_eq!(read(&kept), b"keep");
}

#[test]
pub(super) fn remove_tree_does_not_follow_links_that_point_to_their_own_ancestors() {
    let fixture = Fixture::new();
    let tree = fixture.dir("tree");
    let sub = tree.join_name("sub").expect("name");
    fs::create_dir(&sub).expect("subdirectory");
    symlink(&tree, sub.join_name("up").expect("name")).expect("link to the ancestor");
    symlink("self", tree.join_name("self").expect("name")).expect("link to itself");
    let stats = fixture
        .fs
        .remove_tree(&fixture.scope, &tree, 2)
        .expect("remove tree");
    assert_eq!((stats.files, stats.directories), (2, 2));
    assert!(!tree.as_path().exists());
}

#[test]
pub(super) fn remove_file_and_remove_dir_treat_a_link_to_a_directory_as_a_link() {
    let fixture = Fixture::new();
    let outside = fixture.dir("outside");
    let link = fixture.path("link");
    symlink(&outside, &link).expect("link");
    let error = fixture
        .fs
        .remove_dir(&fixture.scope, &link)
        .expect_err("a link is not a directory");
    assert_eq!(error.kind, FsErrorKind::NotADirectory);
    fixture
        .fs
        .remove_file(&fixture.scope, &link)
        .expect("remove link");
    assert!(fs::symlink_metadata(&link).is_err());
    assert!(outside.as_path().is_dir());
}

#[test]
pub(super) fn rename_moves_a_symbolic_link_and_leaves_its_target() {
    let fixture = Fixture::new();
    let target = fixture.file("target", b"data");
    let link = fixture.path("link");
    symlink("target", &link).expect("link");
    let moved = fixture.path("moved");
    fixture
        .fs
        .rename(&fixture.scope, &link, &moved, RenameMode::NoReplace)
        .expect("rename");
    assert_eq!(
        fixture.fs.read_link(&moved).expect("target"),
        Path::new("target")
    );
    assert!(fs::symlink_metadata(&link).is_err());
    assert_eq!(read(&target), b"data");
}

#[test]
pub(super) fn copy_of_a_symbolic_link_source_copies_the_content_of_its_target() {
    let fixture = Fixture::new();
    fixture.file("source", b"payload");
    let link = fixture.path("link");
    symlink("source", &link).expect("link");
    let copy = fixture.path("copy");
    let copied = fixture
        .fs
        .copy_file(&fixture.scope, &link, &copy)
        .expect("copy");
    assert_eq!(copied, 7);
    assert!(
        fs::symlink_metadata(&copy)
            .expect("metadata")
            .file_type()
            .is_file()
    );
    assert_eq!(read(&copy), b"payload");
}

#[test]
pub(super) fn creation_over_a_dangling_link_fails_without_creating_its_target() {
    let fixture = Fixture::new();
    let source = fixture.file("source", b"x");
    let outside = fixture.path("outside");
    let dangling = fixture.path("dangling");
    symlink("outside", &dangling).expect("link");
    let error = fixture
        .fs
        .copy_file(&fixture.scope, &source, &dangling)
        .expect_err("destination exists");
    assert_eq!(error.kind, FsErrorKind::Exists);
    let error = fixture
        .fs
        .create_new(&fixture.scope, &dangling)
        .err()
        .expect("name exists");
    assert_eq!(error.kind, FsErrorKind::Exists);
    assert!(!outside.as_path().exists());
}

#[test]
pub(super) fn copy_drops_set_user_id_and_sticky_bits_of_the_source() {
    let fixture = Fixture::new();
    let source = fixture.file("source", b"x");
    fs::set_permissions(&source, fs::Permissions::from_mode(0o4755)).expect("mode");
    let target = fixture.path("target");
    fixture
        .fs
        .copy_file(&fixture.scope, &source, &target)
        .expect("copy");
    assert_eq!(fs::metadata(&target).expect("metadata").mode() & 0o7000, 0);
}

#[test]
pub(super) fn created_files_receive_no_execute_bits() {
    let fixture = Fixture::new();
    let path = fixture.path("new");
    drop(
        fixture
            .fs
            .create_new(&fixture.scope, &path)
            .expect("create"),
    );
    assert_eq!(fs::metadata(&path).expect("metadata").mode() & 0o7111, 0);
}

#[test]
pub(super) fn set_meta_keeps_the_sticky_bit_of_a_shared_directory() {
    let fixture = Fixture::new();
    let dir = fixture.dir("shared");
    let change = MetaChange {
        mode: Some(0o1777),
        ..MetaChange::default()
    };
    fixture
        .fs
        .set_meta(&fixture.scope, &dir, &change)
        .expect("chmod");
    let meta = fixture.fs.metadata(&dir, Follow::NoFollow).expect("meta");
    assert_eq!(meta.mode, 0o1777);
}

#[test]
pub(super) fn set_meta_changes_the_times_of_a_link_and_not_of_its_target() {
    let fixture = Fixture::new();
    let target = fixture.file("target", b"x");
    let link = fixture.path("link");
    symlink("target", &link).expect("link");
    let before = fixture
        .fs
        .metadata(&target, Follow::NoFollow)
        .expect("target")
        .modified_ns;
    let change = MetaChange {
        modified_ns: Some(1_000_000_000),
        ..MetaChange::default()
    };
    fixture
        .fs
        .set_meta(&fixture.scope, &link, &change)
        .expect("times of the link");
    let link_meta = fixture.fs.metadata(&link, Follow::NoFollow).expect("link");
    assert_eq!(link_meta.modified_ns, 1_000_000_000);
    let after = fixture
        .fs
        .metadata(&target, Follow::NoFollow)
        .expect("target")
        .modified_ns;
    assert_eq!(after, before);
}

#[test]
pub(super) fn operations_keep_names_that_are_not_valid_utf8() {
    let fixture = Fixture::new();
    let named = |name: &[u8]| {
        AbsPath::new(fixture.root.as_path().join(OsStr::from_bytes(name))).expect("path")
    };
    let source = named(b"s\xff\xfe");
    fs::write(&source, b"raw").expect("file");
    let copy = named(b"c\xff");
    assert_eq!(
        fixture
            .fs
            .copy_file(&fixture.scope, &source, &copy)
            .expect("copy"),
        3
    );
    let moved = named(b"m\xfe");
    fixture
        .fs
        .rename(&fixture.scope, &copy, &moved, RenameMode::NoReplace)
        .expect("rename");
    let mut names: Vec<Vec<u8>> = fixture
        .fs
        .read_dir(&fixture.root)
        .expect("listing")
        .map(|entry| entry.expect("entry").name.as_bytes().to_vec())
        .collect();
    names.sort();
    assert_eq!(names, [b"m\xfe".to_vec(), b"s\xff\xfe".to_vec()]);
    assert_eq!(
        fixture.fs.content_hash(&moved).expect("hash"),
        fixture.fs.content_hash(&source).expect("hash")
    );
    let stats = fixture
        .fs
        .remove_tree(&fixture.scope, &moved, 1)
        .expect("remove");
    assert_eq!((stats.files, stats.bytes), (1, 3));
    assert!(!moved.as_path().exists());
}

/// Modification time given to the replaced file: 2021-05-06T00:00:00Z.
pub(super) const OLD_MODIFIED_NS: i64 = 1_620_259_200_000_000_000;
/// One hour in nanoseconds.
pub(super) const HOUR_NS: i64 = 3_600_000_000_000;

/// Replaces `target` by a staged file with new content, as the log does:
/// the content is written, the metadata of `previous` is transferred through
/// the handle (completely when `full`, prepared for a content change
/// otherwise) and the staged file is renamed over the target.
pub(super) fn switch_in(fixture: &Fixture, target: &AbsPath, previous: &ExtendedMeta, full: bool) {
    let mut handle = fixture
        .fs
        .create_temp_in(&fixture.scope, &fixture.root, "target")
        .expect("staged file");
    handle.write_all(b"new line\n").expect("write");
    handle.sync(Durability::Data).expect("data flush");
    let written = fixture
        .fs
        .metadata(handle.path(), Follow::NoFollow)
        .expect("metadata of the written file");
    let wanted = if full {
        previous.clone()
    } else {
        crate::transfer::for_content_change(previous, &written)
    };
    handle.apply_meta(&wanted).expect("apply metadata");
    handle.sync(Durability::Full).expect("flush");
    let staged = handle.path().clone();
    drop(handle);
    fixture
        .fs
        .rename(&fixture.scope, &staged, target, RenameMode::Replace)
        .expect("switch in");
}

pub(super) fn aged_target(fixture: &Fixture) -> (AbsPath, ExtendedMeta, bool) {
    let target = fixture.file("target", b"old");
    fs::set_permissions(&target, fs::Permissions::from_mode(0o640)).expect("mode");
    let attribute = rustix::fs::setxattr(
        target.as_path(),
        "user.origin",
        b"test",
        rustix::fs::XattrFlags::empty(),
    )
    .is_ok();
    let change = MetaChange {
        modified_ns: Some(OLD_MODIFIED_NS),
        ..MetaChange::default()
    };
    fixture
        .fs
        .set_meta(&fixture.scope, &target, &change)
        .expect("age the file");
    let previous = fixture
        .fs
        .extended_metadata(&target, Follow::NoFollow)
        .expect("metadata");
    assert_eq!(previous.basic.modified_ns, OLD_MODIFIED_NS);
    (target, previous, attribute)
}

#[test]
pub(super) fn content_switch_keeps_mode_owner_and_attributes_and_takes_the_write_time() {
    let fixture = Fixture::new();
    let (target, previous, attribute) = aged_target(&fixture);
    switch_in(&fixture, &target, &previous, false);
    assert_eq!(read(&target), b"new line\n");
    let after = fixture
        .fs
        .extended_metadata(&target, Follow::NoFollow)
        .expect("metadata after");
    assert_eq!(after.basic.mode, 0o640);
    assert_eq!(
        (after.basic.uid, after.basic.gid),
        (previous.basic.uid, previous.basic.gid)
    );
    if attribute {
        assert!(
            after
                .xattrs
                .iter()
                .any(|xattr| xattr.name == "user.origin" && xattr.value == b"test")
        );
    }
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("clock");
    let now_ns = i64::try_from(now.as_nanos()).expect("time");
    assert!(after.basic.modified_ns > OLD_MODIFIED_NS);
    assert!(
        (now_ns - after.basic.modified_ns).abs() < HOUR_NS,
        "modification time {} is not the time of the write",
        after.basic.modified_ns
    );
}

#[test]
pub(super) fn full_metadata_transfer_restores_the_old_modification_time() {
    let fixture = Fixture::new();
    let (target, previous, _) = aged_target(&fixture);
    switch_in(&fixture, &target, &previous, true);
    assert_eq!(read(&target), b"new line\n");
    let after = fixture
        .fs
        .metadata(&target, Follow::NoFollow)
        .expect("metadata after");
    assert_eq!(after.modified_ns, OLD_MODIFIED_NS);
    assert_eq!(after.mode, 0o640);
}

#[test]
pub(super) fn staged_file_replaces_the_target_with_one_rename() {
    let fixture = Fixture::new();
    let target = fixture.file("target", b"old");
    let mut handle = fixture
        .fs
        .create_temp_in(&fixture.scope, &fixture.root, "target")
        .expect("staged file");
    handle.write_all(b"new content").expect("write");
    handle.sync(Durability::Full).expect("flush");
    let staged = handle.path().clone();
    let staged_inode = inode_of(&staged);
    drop(handle);
    fixture
        .fs
        .rename(&fixture.scope, &staged, &target, RenameMode::Replace)
        .expect("rename over the target");
    fixture
        .fs
        .sync_dir(&fixture.scope, &fixture.root)
        .expect("directory flush");
    assert_eq!(read(&target), b"new content");
    assert_eq!(inode_of(&target), staged_inode);
    assert!(!staged.as_path().exists());
}

#[test]
pub(super) fn path_keys_are_raw_bytes_on_case_sensitive_volumes() {
    let fixture = Fixture::new();
    let upper = fixture.path("Name");
    let lower = fixture.path("name");
    let key = fixture.fs.path_key(&upper).expect("key");
    assert_eq!(key.0, upper.as_path().as_os_str().as_encoded_bytes());
    assert_ne!(key, fixture.fs.path_key(&lower).expect("key"));
    let non_utf8 = OsStr::from_bytes(b"n\xff");
    let raw = AbsPath::new(fixture.root.as_path().join(non_utf8)).expect("path");
    assert_eq!(
        fixture.fs.path_key(&raw).expect("key").0,
        raw.as_path().as_os_str().as_encoded_bytes()
    );
}

#[test]
pub(super) fn a_fifo_is_created_with_the_requested_mode_and_reported_by_special_node() {
    let fixture = Fixture::new();
    let path = fixture.path("pipe");
    fixture
        .fs
        .create_node(&fixture.scope, &path, SpecialNode::fifo(), Some(0o640))
        .expect("create the fifo");
    let meta = fixture.fs.metadata(&path, Follow::NoFollow).unwrap();
    assert_eq!(meta.kind, FileKind::Special);
    assert_eq!(meta.mode & 0o7777, 0o640);
    assert_eq!(
        fixture.fs.special_node(&path).unwrap(),
        Some(SpecialNode::fifo())
    );
    let again = fixture
        .fs
        .create_node(&fixture.scope, &path, SpecialNode::fifo(), Some(0o640))
        .unwrap_err();
    assert_eq!(again.kind, FsErrorKind::Exists);
    fixture.fs.remove_file(&fixture.scope, &path).unwrap();
    assert!(!path.as_path().exists());
}

#[test]
pub(super) fn special_node_is_empty_for_regular_files_and_directories() {
    let fixture = Fixture::new();
    let file = fixture.file("plain", b"x");
    let dir = fixture.dir("folder");
    assert_eq!(fixture.fs.special_node(&file).unwrap(), None);
    assert_eq!(fixture.fs.special_node(&dir).unwrap(), None);
}

#[test]
pub(super) fn a_device_node_needs_a_privilege() {
    let fixture = Fixture::new();
    if rustix::process::geteuid().is_root() {
        return;
    }
    let path = fixture.path("null2");
    let error = fixture
        .fs
        .create_node(
            &fixture.scope,
            &path,
            SpecialNode::device(SpecialKind::Char, 1, 3),
            None,
        )
        .unwrap_err();
    assert!(
        matches!(
            error.kind,
            FsErrorKind::Privilege | FsErrorKind::PermissionDenied
        ),
        "{error:?}"
    );
    assert!(!path.as_path().exists());
}

#[test]
#[ignore = "needs root to create device nodes: run on the pool machine as root"]
pub(super) fn device_nodes_are_created_with_their_numbers_and_removed() {
    let fixture = Fixture::new();
    for (name, kind, major, minor) in [
        ("char", SpecialKind::Char, 1, 3),
        ("block", SpecialKind::Block, 7, 5),
    ] {
        let path = fixture.path(name);
        let node = SpecialNode::device(kind, major, minor);
        fixture
            .fs
            .create_node(&fixture.scope, &path, node, Some(0o600))
            .expect("create the device node as root");
        let meta = fixture.fs.metadata(&path, Follow::NoFollow).unwrap();
        assert_eq!(meta.kind, FileKind::Special);
        assert_eq!(meta.mode & 0o7777, 0o600);
        assert_eq!(fixture.fs.special_node(&path).unwrap(), Some(node));
        fixture.fs.remove_file(&fixture.scope, &path).unwrap();
        assert!(!path.as_path().exists());
    }
}

#[test]
pub(super) fn a_node_without_mode_follows_the_umask_and_with_mode_is_exact() {
    let fixture = Fixture::new();
    let default = fixture.path("default-pipe");
    let previous = rustix::process::umask(rustix::fs::Mode::from_raw_mode(0o027));
    let created = fixture
        .fs
        .create_node(&fixture.scope, &default, SpecialNode::fifo(), None);
    rustix::process::umask(previous);
    created.unwrap();
    assert_eq!(
        fixture
            .fs
            .metadata(&default, Follow::NoFollow)
            .unwrap()
            .mode
            & 0o7777,
        0o640,
        "0666 reduced by the umask 027"
    );
    let exact = fixture.path("exact-pipe");
    let previous = rustix::process::umask(rustix::fs::Mode::from_raw_mode(0o077));
    let created = fixture
        .fs
        .create_node(&fixture.scope, &exact, SpecialNode::fifo(), Some(0o666));
    rustix::process::umask(previous);
    created.unwrap();
    assert_eq!(
        fixture.fs.metadata(&exact, Follow::NoFollow).unwrap().mode & 0o7777,
        0o666,
        "an explicit mode is not reduced by the umask"
    );
}

#[test]
pub(super) fn a_created_node_is_removed_only_while_it_is_the_same_entry() {
    use std::os::fd::OwnedFd;
    let fixture = Fixture::new();
    let node = fixture.path("pipe");
    fixture
        .fs
        .create_node(&fixture.scope, &node, SpecialNode::fifo(), None)
        .unwrap();
    let dir: OwnedFd = rustix::fs::openat(
        rustix::fs::CWD,
        fixture.root.as_path(),
        rustix::fs::OFlags::PATH | rustix::fs::OFlags::DIRECTORY,
        rustix::fs::Mode::empty(),
    )
    .unwrap();
    let stat = rustix::fs::statat(&dir, "pipe", rustix::fs::AtFlags::SYMLINK_NOFOLLOW).unwrap();
    let identity = (stat.st_dev, stat.st_ino);
    // The entry is replaced by another file, as an attacker could do. The other
    // file is created while the first one still exists and is renamed over it,
    // because a file created after the removal can reuse the inode number.
    let other = fixture.path("other");
    std::fs::write(other.as_path(), b"theirs").unwrap();
    std::fs::rename(other.as_path(), node.as_path()).unwrap();
    remove_created(&dir, std::ffi::OsStr::new("pipe"), identity);
    assert_eq!(std::fs::read(node.as_path()).unwrap(), b"theirs");
    let stat = rustix::fs::statat(&dir, "pipe", rustix::fs::AtFlags::SYMLINK_NOFOLLOW).unwrap();
    remove_created(
        &dir,
        std::ffi::OsStr::new("pipe"),
        (stat.st_dev, stat.st_ino),
    );
    assert!(!node.as_path().exists());
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
