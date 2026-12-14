// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-trash/src/tests/blob.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (blob).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.11, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use nurt_contracts::fs::{Fs, ScopePurpose};
use nurt_contracts::log::OpId;

use super::*;
use crate::store::scope;
use crate::store::test_support::{Fixture, unflushed};

fn id(low: u64) -> FileId {
    FileId {
        volume: 1,
        low,
        high: 0,
    }
}

#[test]
fn bytes_held_follow_the_counting_rules() {
    let mut held = HeldBytes::default();
    assert_eq!(
        held.count(PreserveMode::Exchange, 100, Some(id(1)), false),
        100
    );
    assert_eq!(held.count(PreserveMode::Moved, 100, Some(id(1)), false), 0);
    assert_eq!(held.count(PreserveMode::Moved, 50, Some(id(2)), true), 0);
    assert_eq!(held.count(PreserveMode::Clone, 70, None, false), 70);
    assert_eq!(held.count(PreserveMode::Copy, 70, None, false), 70);
    assert_eq!(held.count(PreserveMode::Hardlink, 9, Some(id(3)), false), 9);
    for mode in [
        PreserveMode::None,
        PreserveMode::Created,
        PreserveMode::Meta,
        PreserveMode::Append,
        PreserveMode::Rename,
        PreserveMode::Value,
    ] {
        assert_eq!(held.count(mode, 10, None, false), 0, "{mode:?}");
    }
}

#[test]
fn shared_content_is_not_remembered_by_identity_and_copies_count_every_time() {
    let mut held = HeldBytes::default();
    assert_eq!(held.count(PreserveMode::Moved, 50, Some(id(2)), true), 0);
    assert_eq!(held.count(PreserveMode::Moved, 50, Some(id(2)), false), 50);
    assert_eq!(
        held.count(PreserveMode::Exchange, 50, Some(id(2)), false),
        0
    );
    assert_eq!(
        held.count(PreserveMode::ReplaceBackup, 8, Some(id(3)), false),
        8
    );
    assert_eq!(held.count(PreserveMode::Copy, 4, None, false), 4);
    assert_eq!(held.count(PreserveMode::Copy, 4, None, false), 4);
    assert_eq!(held.count(PreserveMode::Clone, 0, None, false), 0);
    assert_eq!(held.count(PreserveMode::Copy, u64::MAX, None, true), 0);
    assert_eq!(
        held.count(PreserveMode::Copy, u64::MAX, None, false),
        u64::MAX
    );
}

#[test]
fn parent_directories_are_flushed_once() {
    let fixture = Fixture::new();
    let fs = &fixture.fs;
    let scope = scope(OpId(1), ScopePurpose::Maintenance);
    let first = fs.path("vol-a/one.txt");
    let second = fs.path("vol-a/two.txt");
    fixture.write(&first, b"1");
    fixture.write(&second, b"2");
    fs.clear_log();
    sync_parents(fs, &scope, &[&first, &second, &first]).unwrap();
    let flushes = fs
        .log()
        .iter()
        .filter(|entry| entry.starts_with("sync_dir "))
        .count();
    assert_eq!(flushes, 1);
    sync_parents(fs, &scope, &[]).unwrap();
}

#[test]
fn streams_of_empty_and_multibyte_content_are_copied_and_hashed() {
    use sha2::Digest;

    let fixture = Fixture::new();
    let fs = &fixture.fs;
    let scope = scope(OpId(1), ScopePurpose::Maintenance);
    let contents = [Vec::new(), "zażółć gęślą jaźń\r\n".as_bytes().to_vec()];
    for (n, content) in contents.into_iter().enumerate() {
        let source = fs.path(&format!("vol-a/s{n}.bin"));
        fixture.write(&source, &content);
        let target = fs.path(&format!("vol-a/d{n}.bin"));
        let mut dest = fs.create_new(&scope, &target).unwrap();
        let mut hasher = sha2::Sha256::default();
        let copied = stream_copy(fs, &source, dest.as_mut(), Some(&mut hasher)).unwrap();
        assert_eq!(copied, u64::try_from(content.len()).unwrap());
        let digest: [u8; 32] = hasher.finalize().into();
        assert_eq!(fs.content_hash(&source).unwrap().0, digest);
        assert_eq!(fixture.read(&target), content);
    }
}

#[test]
fn removing_a_missing_entry_or_leftover_is_not_an_error() {
    let fixture = Fixture::new();
    let fs = &fixture.fs;
    let scope = scope(OpId(1), ScopePurpose::Maintenance);
    let missing = fs.path("vol-a/missing");
    assert_eq!(remove_entry(fs, &scope, &missing), Ok(()));
    assert_eq!(discard(fs, &scope, &missing), Ok(()));
    let file = fs.path("vol-a/leftover.txt");
    fixture.write(&file, b"x");
    assert_eq!(discard(fs, &scope, &file), Ok(()));
    assert!(!fixture.exists(&file));
}

/// A pack file of a repository has the mode `0444`: its copy is flushed
/// through a temporary write bit and keeps the mode of the source.
#[test]
#[cfg(unix)]
fn a_read_only_file_is_preserved_with_its_mode() {
    use std::os::unix::fs::PermissionsExt;

    let fixture = Fixture::new();
    let fs = &fixture.fs;
    let scope = scope(OpId(1), ScopePurpose::Maintenance);
    let source = fs.path("vol-a/pack.pack");
    fixture.write(&source, b"pack data");
    std::fs::set_permissions(source.as_path(), std::fs::Permissions::from_mode(0o444)).unwrap();
    let tmp = fs.path("vol-a/tmp");
    let blobs = fs.path("vol-a/blobs");
    std::fs::create_dir(tmp.as_path()).unwrap();
    std::fs::create_dir(blobs.as_path()).unwrap();
    let blob = blobs.join_name("0.blob").unwrap();
    assert_eq!(
        preserve_copy(fs, &scope, &source, &tmp, &blob, false),
        Ok(PreserveMode::Copy)
    );
    assert_eq!(fixture.read(&blob), b"pack data");
    let mode = std::fs::metadata(blob.as_path())
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o444);
    assert!(fixture.names(&tmp).is_empty());
}

#[test]
fn copies_become_visible_only_when_complete() {
    let fixture = Fixture::new();
    let fs = &fixture.fs;
    let scope = scope(OpId(1), ScopePurpose::Maintenance);
    let source = fs.path("vol-a/a.txt");
    fixture.write(&source, b"old");
    let tmp = fs.path("vol-a/tmp");
    let blobs = fs.path("vol-a/blobs");
    std::fs::create_dir(tmp.as_path()).unwrap();
    std::fs::create_dir(blobs.as_path()).unwrap();
    let blob = blobs.join_name("0.blob").unwrap();
    assert_eq!(
        preserve_copy(fs, &scope, &source, &tmp, &blob, true),
        Ok(PreserveMode::Copy)
    );
    assert_eq!(fixture.read(&blob), b"old");
    assert!(fixture.names(&tmp).is_empty());
    let log = fs.log();
    let sync = log.iter().position(|e| e.starts_with("sync_file")).unwrap();
    let rename = log.iter().position(|e| e.starts_with("rename")).unwrap();
    assert!(sync < rename);
    assert!(unflushed(&log, log.len()).is_empty(), "{log:#?}");

    fs.configure(0, |volume| volume.features.reflink = true);
    let cloned = blobs.join_name("1.blob").unwrap();
    assert_eq!(
        preserve_copy(fs, &scope, &source, &tmp, &cloned, true),
        Ok(PreserveMode::Clone)
    );
    assert_eq!(fs.cloned(), 3);

    fs.fail("copy_file", "a.txt", FsErrorKind::NoSpace);
    let failed = blobs.join_name("2.blob").unwrap();
    let error = preserve_copy(fs, &scope, &source, &tmp, &failed, false).unwrap_err();
    assert_eq!(error.kind, FsErrorKind::NoSpace);
    assert!(!fixture.exists(&failed));
    fs.fail("rename", "3.blob", FsErrorKind::Io);
    let unrenamed = blobs.join_name("3.blob").unwrap();
    assert!(preserve_copy(fs, &scope, &source, &tmp, &unrenamed, false).is_err());
    assert!(fixture.names(&tmp).is_empty());
    fs.fail("clone_file", "a.txt", FsErrorKind::Io);
    let refused = blobs.join_name("4.blob").unwrap();
    assert!(preserve_copy(fs, &scope, &source, &tmp, &refused, true).is_err());
}

#[cfg(unix)]
#[test]
fn copy_of_a_tree_with_a_socket_is_refused_before_anything_is_written() {
    let fixture = Fixture::new();
    let fs = &fixture.fs;
    let scope = scope(OpId(1), ScopePurpose::Operation);
    let tree = fs.path("vol-a/tree");
    std::fs::create_dir_all(tree.as_path().join("sub")).unwrap();
    std::fs::write(tree.as_path().join("a"), b"12345").unwrap();
    let _listener =
        std::os::unix::net::UnixListener::bind(tree.as_path().join("sub/socket")).unwrap();
    let copy = fs.path("vol-b/tree");
    let error = copy_entry(fs, &scope, &tree, &copy).unwrap_err();
    assert_eq!(error.kind, FsErrorKind::Unsupported);
    assert!(!fixture.exists(&copy));
}

#[test]
fn copies_and_removes_trees_with_links() {
    let fixture = Fixture::new();
    let fs = &fixture.fs;
    let scope = scope(OpId(1), ScopePurpose::Operation);
    let tree = fs.path("vol-a/tree");
    std::fs::create_dir_all(tree.as_path().join("sub")).unwrap();
    std::fs::write(tree.as_path().join("sub/f"), b"12345").unwrap();
    crate::store::test_support::symlink("sub/f", tree.as_path().join("link")).unwrap();
    let copy = fs.path("vol-b/tree");
    assert_eq!(copy_entry(fs, &scope, &tree, &copy), Ok(5));
    assert_eq!(
        std::fs::read(copy.as_path().join("sub/f")).unwrap(),
        b"12345"
    );
    assert!(fs.read_link(&copy.join_name("link").unwrap()).is_ok());
    remove_entry(fs, &scope, &copy).unwrap();
    assert!(!fixture.exists(&copy));
    assert_eq!(remove_entry(fs, &scope, &copy), Ok(()));
    let file = tree.join_name("link").unwrap();
    remove_entry(fs, &scope, &file).unwrap();
    assert_eq!(discard(fs, &scope, &file), Ok(()));
    fs.fail("remove_file", "sub", FsErrorKind::Io);
    assert!(discard(fs, &scope, &fs.path("vol-a/tree/sub/f")).is_err());
}

/// Two names of one file inside a tree stay two names of one file in the
/// copy, as a rename keeps them; undo of a removed tree brings back the link.
#[cfg(unix)]
#[test]
fn hard_links_inside_a_tree_stay_one_file_in_the_copy() {
    use std::os::unix::fs::MetadataExt;

    let fixture = Fixture::new();
    let fs = &fixture.fs;
    let scope = scope(OpId(1), ScopePurpose::Operation);
    let tree = fs.path("vol-a/linked");
    std::fs::create_dir_all(tree.as_path()).unwrap();
    std::fs::write(tree.as_path().join("file"), b"12345").unwrap();
    std::fs::hard_link(tree.as_path().join("file"), tree.as_path().join("hard")).unwrap();
    let copy = fs.path("vol-b/linked");
    assert_eq!(copy_entry(fs, &scope, &tree, &copy), Ok(5));
    let file = std::fs::metadata(copy.as_path().join("file")).unwrap();
    let hard = std::fs::metadata(copy.as_path().join("hard")).unwrap();
    assert_eq!(file.ino(), hard.ino());
    assert_eq!(file.nlink(), 2);
    assert_eq!(
        std::fs::read(copy.as_path().join("hard")).unwrap(),
        b"12345"
    );
}

/// The pack files of a repository have the mode `0444`: a tree that holds
/// them is copied, and the copies keep their mode.
#[cfg(unix)]
#[test]
fn a_tree_with_read_only_files_is_copied_with_their_mode() {
    use std::os::unix::fs::PermissionsExt;

    let fixture = Fixture::new();
    let fs = &fixture.fs;
    let scope = scope(OpId(1), ScopePurpose::Operation);
    let tree = fs.path("vol-a/repo");
    std::fs::create_dir_all(tree.as_path().join("pack")).unwrap();
    let file = tree.as_path().join("pack/p.pack");
    std::fs::write(&file, b"12345").unwrap();
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o444)).unwrap();
    let copy = fs.path("vol-b/repo");
    assert_eq!(copy_entry(fs, &scope, &tree, &copy), Ok(5));
    let copied = copy.as_path().join("pack/p.pack");
    assert_eq!(std::fs::read(&copied).unwrap(), b"12345");
    let mode = std::fs::metadata(&copied).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o444);
}

#[cfg(unix)]
#[test]
fn a_read_only_directory_is_copied_with_its_entries_and_keeps_its_mode() {
    use std::os::unix::fs::PermissionsExt;

    let fixture = Fixture::new();
    let fs = &fixture.fs;
    let scope = scope(OpId(1), ScopePurpose::Operation);
    let tree = fs.path("vol-a/locked");
    std::fs::create_dir_all(tree.as_path().join("sub")).unwrap();
    std::fs::write(tree.as_path().join("sub/f"), b"12345").unwrap();
    for dir in [tree.as_path().join("sub"), tree.as_path().to_path_buf()] {
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o555)).unwrap();
    }
    let copy = fs.path("vol-b/locked");
    let result = copy_entry(fs, &scope, &tree, &copy);
    for dir in [tree.as_path().to_path_buf(), tree.as_path().join("sub")] {
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    assert_eq!(result, Ok(5));
    let mode =
        |path: &std::path::Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(copy.as_path()), 0o555);
    assert_eq!(mode(&copy.as_path().join("sub")), 0o555);
    std::fs::set_permissions(
        copy.as_path().join("sub"),
        std::fs::Permissions::from_mode(0o755),
    )
    .unwrap();
    std::fs::set_permissions(copy.as_path(), std::fs::Permissions::from_mode(0o755)).unwrap();
}

#[test]
fn metadata_and_streams_are_written_completely() {
    let fixture = Fixture::new();
    let fs = &fixture.fs;
    let scope = scope(OpId(1), ScopePurpose::Maintenance);
    let source = fs.path("vol-a/a.txt");
    fixture.write(&source, &vec![7_u8; COPY_BUFFER + 3]);
    let meta = fs.extended_metadata(&source, Follow::NoFollow).unwrap();
    let path = fs.path("vol-a/a.meta");
    write_meta(fs, &scope, &fs.mount(0), &path, &meta).unwrap();
    assert_eq!(manifest::read_meta(fs, &path).unwrap(), meta);
    let mut dest = fs.create_new(&scope, &fs.path("vol-a/b.txt")).unwrap();
    let mut hasher = sha2::Sha256::default();
    let copied = stream_copy(fs, &source, dest.as_mut(), Some(&mut hasher)).unwrap();
    assert_eq!(copied, (COPY_BUFFER + 3) as u64);
    use sha2::Digest;
    let digest: [u8; 32] = hasher.finalize().into();
    assert_eq!(fs.content_hash(&source).unwrap().0, digest);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
