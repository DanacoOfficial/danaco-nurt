// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-fs::mem::tests
// Responsibility:   Tests of mem.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

use std::time::Instant;

use nurt_contracts::fs::ScopePurpose;
use nurt_contracts::log::OpId;

use super::*;
use crate::conformance::{self, Options, Outcome, Report};

// The log is the only producer of scopes in production; tests of the
// file system layer act as the log.
#[allow(clippy::disallowed_methods, reason = "tests stand in for the log")]
fn scope() -> TxScope {
    TxScope::new_for_log(OpId(1), ScopePurpose::Operation)
}

/// Builds the absolute path for the test from the text.
fn p(text: &str) -> AbsPath {
    AbsPath::for_test(text)
}

/// Reads the whole content of the file.
fn read(fs: &MemFs, path: &str) -> Vec<u8> {
    let mut out = Vec::new();
    fs.open_read(&p(path))
        .expect("open")
        .read_to_end(&mut out)
        .expect("read");
    out
}

/// Writes the content to a new file at the path.
fn write(fs: &MemFs, path: &str, content: &[u8]) {
    let mut handle = fs.create_new(&scope(), &p(path)).expect("create");
    handle.write_all(content).expect("write");
}

/// Returns the error kind of the failed result.
fn kind<T>(result: FsResult<T>) -> FsErrorKind {
    match result {
        Ok(_) => panic!("operation must fail"),
        Err(error) => error.kind,
    }
}

/// Returns the identifiers of the skipped checks.
fn skipped(report: &Report) -> Vec<&'static str> {
    report
        .results
        .iter()
        .filter(|result| matches!(result.outcome, Outcome::Skipped(_)))
        .map(|result| result.id)
        .collect()
}

/// Runs the conformance checks on the file system.
fn conform(fs: &MemFs, other: Option<&str>) -> Report {
    fs.seed_dir(&p("/conformance")).expect("root");
    let options = Options {
        other_volume: other.map(p),
    };
    let report = conformance::run_with(fs, &p("/conformance"), &scope(), &options);
    assert!(report.passed(), "{report}");
    report
}

/// Covers the case: posix case sensitive volume passes conformance.
#[test]
fn posix_case_sensitive_volume_passes_conformance() {
    let fs = MemFs::builder()
        .volume(VolumeSpec::posix(p("/")))
        .volume(VolumeSpec::posix(p("/other")))
        .build()
        .expect("build");
    let report = conform(&fs, Some("/other"));
    assert_eq!(
        skipped(&report),
        ["fs-conf-replace-with-backup", "fs-conf-streams"]
    );
}

/// Covers the case: windows case insensitive volume passes conformance.
#[test]
fn windows_case_insensitive_volume_passes_conformance() {
    let fs = MemFs::builder()
        .os(Os::Windows)
        .volume(VolumeSpec::windows(p("/")))
        .volume(VolumeSpec::windows(p("/other")))
        .build()
        .expect("build");
    let report = conform(&fs, Some("/other"));
    assert_eq!(skipped(&report), ["fs-conf-exchange", "fs-conf-clone-file"]);
}

/// Covers the case: volume without exchange passes conformance.
#[test]
fn volume_without_exchange_passes_conformance() {
    let features = FsFeatures {
        exchange: false,
        rename_noreplace: false,
        hardlink: false,
        reflink: false,
        xattr: false,
        acl: false,
        ..POSIX_FEATURES
    };
    let fs = MemFs::builder()
        .os(Os::Macos)
        .volume(VolumeSpec::posix(p("/")).with_features(features))
        .build()
        .expect("build");
    let report = conform(&fs, None);
    assert_eq!(
        skipped(&report),
        [
            "fs-conf-rename-noreplace",
            "fs-conf-exchange",
            "fs-conf-replace-with-backup",
            "fs-conf-hard-link",
            "fs-conf-clone-file",
            "fs-conf-cross-device",
            "fs-conf-streams",
        ]
    );
}

/// Covers the case: overlay volume passes conformance.
#[test]
fn overlay_volume_passes_conformance() {
    let fs = MemFs::builder()
        .volume(VolumeSpec::overlay(p("/")))
        .build()
        .expect("build");
    conform(&fs, None);
}

/// Covers the case: write through handle opened before exchange changes the block name.
#[test]
fn write_through_handle_opened_before_exchange_changes_the_block_name() {
    let fs = MemFs::new().expect("build");
    fs.seed_file(&p("/w/target"), b"old").expect("seed");
    fs.seed_file(&p("/w/block"), b"new").expect("seed");
    let mut foreign = fs.open_in_place(&scope(), &p("/w/target")).expect("open");
    fs.exchange(&scope(), &p("/w/target"), &p("/w/block"))
        .expect("exchange");
    assert_eq!(read(&fs, "/w/target"), b"new");
    foreign.write_all(b"OLD").expect("write");
    assert_eq!(read(&fs, "/w/block"), b"OLD");
    assert_eq!(read(&fs, "/w/target"), b"new");
}

/// Covers the case: open in place with two links updates both names.
#[test]
fn open_in_place_with_two_links_updates_both_names() {
    let fs = MemFs::new().expect("build");
    fs.seed_file(&p("/w/a"), b"before").expect("seed");
    fs.hard_link(&scope(), &p("/w/a"), &p("/w/b"))
        .expect("link");
    assert_eq!(
        fs.metadata(&p("/w/a"), Follow::NoFollow)
            .expect("meta")
            .links,
        2
    );
    let mut handle = fs.open_in_place(&scope(), &p("/w/b")).expect("open");
    handle.set_length(0).expect("truncate");
    handle.write_all(b"after").expect("write");
    drop(handle);
    assert_eq!(read(&fs, "/w/a"), b"after");
    assert_eq!(read(&fs, "/w/b"), b"after");
    fs.remove_file(&scope(), &p("/w/a")).expect("remove");
    assert_eq!(
        fs.metadata(&p("/w/b"), Follow::NoFollow)
            .expect("meta")
            .links,
        1
    );
}

/// Builds the in-memory file system with a small volume of the given capacity.
fn small_volume(capacity: u64) -> MemFs {
    MemFs::builder()
        .volume(VolumeSpec::posix(p("/")).with_capacity(capacity))
        .build()
        .expect("build")
}

/// Returns the available space of the root volume.
fn available(fs: &MemFs) -> u64 {
    let id = fs.volume(&p("/")).expect("volume").id;
    fs.space(&id).expect("space").available
}

/// Covers the case: writes beyond capacity fail with no space.
#[test]
fn writes_beyond_capacity_fail_with_no_space() {
    let fs = small_volume(100);
    write(&fs, "/a", &[1; 60]);
    assert_eq!(available(&fs), 40);
    let mut handle = fs.create_new(&scope(), &p("/b")).expect("create");
    let error = handle.write_all(&[2; 50]).expect_err("no space");
    assert_eq!(error.kind(), io::ErrorKind::StorageFull);
    drop(handle);
    assert_eq!(available(&fs), 40);
    fs.clone_file(&scope(), &p("/a"), &p("/c")).expect("clone");
    assert_eq!(available(&fs), 40);
    fs.remove_file(&scope(), &p("/a")).expect("remove");
    assert_eq!(available(&fs), 40);
    fs.remove_file(&scope(), &p("/c")).expect("remove");
    assert_eq!(available(&fs), 100);
    assert_eq!(
        kind(fs.copy_file(&scope(), &p("/b"), &p("/b"))),
        FsErrorKind::Exists
    );
}

/// Covers the case: modifying a clone charges its own copy.
#[test]
fn modifying_a_clone_charges_its_own_copy() {
    let fs = small_volume(100);
    write(&fs, "/a", &[1; 40]);
    fs.clone_file(&scope(), &p("/a"), &p("/c")).expect("clone");
    let mut handle = fs.open_in_place(&scope(), &p("/c")).expect("open");
    handle.write_all(b"x").expect("write");
    drop(handle);
    assert_eq!(available(&fs), 20);
    assert_eq!(
        kind(fs.copy_file(&scope(), &p("/a"), &p("/d"))),
        FsErrorKind::NoSpace
    );
    fs.truncate(&scope(), &p("/c"), 10).expect("truncate");
    assert_eq!(available(&fs), 50);
}

/// Covers the case: quota and simulated foreign usage limit writes.
#[test]
fn quota_and_simulated_foreign_usage_limit_writes() {
    let fs = MemFs::builder()
        .volume(
            VolumeSpec::posix(p("/"))
                .with_capacity(1_000)
                .with_quota(50),
        )
        .build()
        .expect("build");
    let id = fs.volume(&p("/")).expect("volume").id;
    write(&fs, "/a", &[0; 30]);
    let space = fs.space(&id).expect("space");
    assert_eq!(space.total, 50);
    assert_eq!(space.quota_remaining, Some(20));
    assert_eq!(space.quota_limit, Some(50));
    assert_eq!(space.available, 20);
    let mut handle = fs.create_new(&scope(), &p("/b")).expect("create");
    let error = handle.write_all(&[0; 30]).expect_err("quota");
    assert_eq!(error.kind(), io::ErrorKind::QuotaExceeded);
    fs.set_available(&p("/"), 5).expect("fill");
    let error = handle.write_all(&[0; 10]).expect_err("full");
    assert_eq!(error.kind(), io::ErrorKind::StorageFull);
    assert_eq!(fs.space(&id).expect("space").available, 5);
}

/// Covers the case: reports no quota limit without quota.
#[test]
fn reports_no_quota_limit_without_quota() {
    let fs = small_volume(1_000);
    let id = fs.volume(&p("/")).expect("volume").id;
    let space = fs.space(&id).expect("space");
    assert_eq!(space.quota_remaining, None);
    assert_eq!(space.quota_limit, None);
}

/// Covers the case: sparse files charge only written bytes.
#[test]
fn sparse_files_charge_only_written_bytes() {
    let fs = small_volume(1_000);
    let mut handle = fs.create_new(&scope(), &p("/sparse")).expect("create");
    handle.set_length(1 << 30).expect("grow");
    handle.write_all(b"head").expect("write");
    drop(handle);
    assert_eq!(available(&fs), 996);
    let meta = fs.metadata(&p("/sparse"), Follow::NoFollow).expect("meta");
    assert_eq!(meta.size, 1 << 30);
    let mut reader = fs.open_read(&p("/sparse")).expect("open");
    reader.seek(SeekFrom::End(-2)).expect("seek");
    let mut tail = Vec::new();
    reader.read_to_end(&mut tail).expect("read");
    assert_eq!(tail, [0, 0]);
}

/// Builds the in-memory file system with an overlay volume.
fn overlay() -> MemFs {
    let fs = MemFs::builder()
        .volume(VolumeSpec::overlay(p("/")).with_capacity(100))
        .build()
        .expect("build");
    fs.seed_file(&p("/image/dir/file"), &[7; 30]).expect("seed");
    fs.seed_lower(&p("/image")).expect("lower");
    fs
}

/// Covers the case: overlay lower directory rename fails cross device and files copy up.
#[test]
fn overlay_lower_directory_rename_fails_cross_device_and_files_copy_up() {
    let fs = overlay();
    assert_eq!(available(&fs), 100);
    assert_eq!(
        kind(fs.rename(
            &scope(),
            &p("/image/dir"),
            &p("/moved"),
            RenameMode::Replace
        )),
        FsErrorKind::CrossDevice
    );
    fs.rename(
        &scope(),
        &p("/image/dir/file"),
        &p("/image/file"),
        RenameMode::Replace,
    )
    .expect("rename of a lower file");
    assert_eq!(fs.counters().copy_ups, 1);
    assert_eq!(available(&fs), 70);
    fs.create_dir(&scope(), &p("/upper"), 0o755).expect("dir");
    fs.rename(&scope(), &p("/upper"), &p("/renamed"), RenameMode::Replace)
        .expect("rename of an upper directory");
}

/// Covers the case: overlay copy up fails without space.
#[test]
fn overlay_copy_up_fails_without_space() {
    let fs = overlay();
    fs.set_available(&p("/"), 10).expect("fill");
    assert_eq!(
        kind(fs.open_in_place(&scope(), &p("/image/dir/file"))),
        FsErrorKind::NoSpace
    );
    assert_eq!(
        kind(fs.clone_file(&scope(), &p("/image/dir/file"), &p("/c"))),
        FsErrorKind::Unsupported
    );
    assert_eq!(kind(fs.seed_lower(&p("/missing"))), FsErrorKind::NotFound);
    assert_eq!(
        kind(MemFs::new().expect("build").seed_lower(&p("/"))),
        FsErrorKind::Unsupported
    );
}

/// Covers the case: renaming a million file tree is one rename without copies.
#[test]
fn renaming_a_million_file_tree_is_one_rename_without_copies() {
    let fs = MemFs::new().expect("build");
    let started = Instant::now();
    for dir in 0..1_000 {
        fs.seed_dir(&p(&format!("/big/d{dir:03}"))).expect("dir");
        for file in 0..1_000 {
            fs.seed_file(&p(&format!("/big/d{dir:03}/f{file:03}")), b"")
                .expect("file");
        }
    }
    let built = started.elapsed();
    assert!(built < Duration::from_secs(120), "tree built in {built:?}");
    fs.reset_counters();
    fs.seed_dir(&p("/log")).expect("log");
    fs.rename(
        &scope(),
        &p("/big"),
        &p("/log/big"),
        RenameMode::NoReplace,
    )
    .expect("rename");
    let counters = fs.counters();
    assert_eq!(counters.renames, 1);
    assert_eq!(counters.bytes_copied, 0);
    assert_eq!(counters.bytes_written, 0);
    let stats = fs
        .remove_tree(&scope(), &p("/log/big"), 4)
        .expect("remove");
    assert_eq!(stats.files, 1_000_000);
    assert_eq!(stats.directories, 1_001);
}

/// Runs the scripted sequence and returns the snapshot, the identifiers, the names and the counters.
fn scripted_run() -> (TreeSnapshot, Vec<FileId>, Vec<OsString>, MemCounters) {
    let fs = MemFs::new().expect("build");
    fs.seed_dir(&p("/run")).expect("dir");
    for name in ["zeta", "alpha", "mid"] {
        write(&fs, &format!("/run/{name}"), name.as_bytes());
    }
    let temp = fs
        .create_temp_in(&scope(), &p("/run"), "stage")
        .expect("temp")
        .path()
        .clone();
    fs.rename(&scope(), &temp, &p("/run/beta"), RenameMode::Replace)
        .expect("rename");
    fs.exchange(&scope(), &p("/run/alpha"), &p("/run/beta"))
        .expect("exchange");
    let names: Vec<OsString> = fs
        .read_dir(&p("/run"))
        .expect("list")
        .map(|entry| entry.expect("entry").name)
        .collect();
    let ids = names
        .iter()
        .map(|name| {
            let path = p("/run").join_name(&name.to_string_lossy()).expect("path");
            fs.metadata(&path, Follow::NoFollow).expect("meta").file_id
        })
        .collect();
    (
        fs.snapshot(&p("/run")).expect("snapshot"),
        ids,
        names,
        fs.counters(),
    )
}

/// Covers the case: identical sequences produce identical state.
#[test]
fn identical_sequences_produce_identical_state() {
    let first = scripted_run();
    let second = scripted_run();
    assert_eq!(first, second);
    assert_eq!(first.2, ["alpha", "beta", "mid", "zeta"]);
    assert_eq!(first.0.diff(&second.0), Vec::<String>::new());
}

/// Covers the case: file identities and times follow the injected clock.
#[test]
fn file_identities_and_times_follow_the_injected_clock() {
    let clock = Arc::new(VirtualClock::default());
    let fs = MemFs::builder()
        .clock(clock.clone())
        .build()
        .expect("build");
    write(&fs, "/a", b"1");
    clock.advance(Duration::from_secs(5));
    let mut handle = fs.open_in_place(&scope(), &p("/a")).expect("open");
    handle.write_all(b"2").expect("write");
    drop(handle);
    let meta = fs.metadata(&p("/a"), Follow::NoFollow).expect("meta");
    assert_eq!(meta.file_id.low, 2);
    assert_eq!(meta.file_id.volume, 1);
    assert_eq!(
        i128::from(meta.modified_ns),
        VirtualClock::DEFAULT_START.unix_nanos() + 5_000_000_000
    );
    assert_eq!(
        i128::from(meta.created_ns.expect("birth")),
        VirtualClock::DEFAULT_START.unix_nanos()
    );
    let root = fs.metadata(&p("/"), Follow::NoFollow).expect("root");
    assert_eq!(root.file_id.low, 1);
}

/// Covers the case: faults apply once or persistently with holders.
#[test]
fn faults_apply_once_or_persistently_with_holders() {
    let fs = MemFs::new().expect("build");
    fs.seed_file(&p("/f"), b"x").expect("seed");
    let holder = Holder {
        pid: 42,
        name: "editor".to_owned(),
    };
    fs.set_holders(&p("/f"), vec![holder.clone()])
        .expect("holders");
    assert_eq!(
        fs.holders(&p("/f")).expect("holders"),
        std::slice::from_ref(&holder)
    );
    fs.inject(MemFault::once(p("/f"), "remove_file", FsErrorKind::InUse))
        .expect("inject");
    let error = fs.remove_file(&scope(), &p("/f")).expect_err("in use");
    assert_eq!(error.kind, FsErrorKind::InUse);
    assert_eq!(error.holders, [holder]);
    fs.inject(MemFault::persistent(
        p("/f"),
        Some("open_read"),
        FsErrorKind::Io,
    ))
    .expect("inject");
    assert_eq!(kind(fs.open_read(&p("/f"))), FsErrorKind::Io);
    assert_eq!(kind(fs.open_read(&p("/f"))), FsErrorKind::Io);
    fs.clear_faults();
    fs.remove_file(&scope(), &p("/f")).expect("remove");
}

/// Covers the case: denied paths refuse access and are not writable.
#[test]
fn denied_paths_refuse_access_and_are_not_writable() {
    let fs = MemFs::new().expect("build");
    fs.seed_dir(&p("/locked")).expect("dir");
    fs.deny_access(&p("/locked")).expect("deny");
    assert!(!fs.can_write_dir(&p("/locked")).expect("query"));
    assert_eq!(
        kind(fs.metadata(&p("/locked"), Follow::NoFollow)),
        FsErrorKind::PermissionDenied
    );
    fs.seed_dir(&p("/open")).expect("dir");
    assert!(fs.can_write_dir(&p("/open")).expect("query"));
}

/// Covers the case: can write dir follows mode bits of the account.
#[test]
fn can_write_dir_follows_mode_bits_of_the_account() {
    let fs = MemFs::builder().account(1000, 100).build().expect("build");
    fs.seed_dir(&p("/d")).expect("dir");
    let set = |mode, uid, gid| MetaChange {
        mode: Some(mode),
        uid,
        gid,
        ..MetaChange::default()
    };
    fs.set_meta(&scope(), &p("/d"), &set(0o555, None, None))
        .expect("chmod");
    assert!(!fs.can_write_dir(&p("/d")).expect("query"));
    assert_eq!(
        kind(fs.set_meta(&scope(), &p("/d"), &set(0o777, Some(7), None))),
        FsErrorKind::Privilege
    );
    let root = MemFs::builder().account(0, 0).build().expect("build");
    root.seed_dir(&p("/d")).expect("dir");
    root.set_meta(&scope(), &p("/d"), &set(0o570, Some(7), Some(100)))
        .expect("chown");
    assert!(root.can_write_dir(&p("/d")).expect("query"));
    let group = MemFs::builder().account(5, 100).build().expect("build");
    group.seed_dir(&p("/d")).expect("dir");
    group
        .set_meta(&scope(), &p("/d"), &set(0o730, None, None))
        .expect("chmod");
    assert!(group.can_write_dir(&p("/d")).expect("query"));
}

/// Covers the case: short reads return at most the configured bytes.
#[test]
fn short_reads_return_at_most_the_configured_bytes() {
    let fs = MemFs::new().expect("build");
    fs.seed_file(&p("/f"), b"abcdef").expect("seed");
    fs.limit_reads(&p("/f"), 2).expect("limit");
    let mut handle = fs.open_read(&p("/f")).expect("open");
    let mut buf = [0_u8; 6];
    assert_eq!(handle.read(&mut buf).expect("read"), 2);
    assert_eq!(handle.meta().expect("meta").size, 6);
    assert_eq!(read(&fs, "/f"), b"abcdef");
}

/// Covers the case: read only volume refuses every mutation.
#[test]
fn read_only_volume_refuses_every_mutation() {
    let fs = MemFs::builder()
        .volume(VolumeSpec::posix(p("/")))
        .volume(VolumeSpec::posix(p("/ro")).with_read_only(true))
        .build()
        .expect("build");
    assert_eq!(
        kind(fs.create_dir(&scope(), &p("/ro/d"), 0o755)),
        FsErrorKind::ReadOnly
    );
    assert_eq!(
        kind(fs.lock_exclusive(&p("/ro/lock"), Duration::ZERO)),
        FsErrorKind::ReadOnly
    );
    assert!(!fs.can_write_dir(&p("/ro")).expect("query"));
    assert_eq!(
        kind(fs.remove_dir(&scope(), &p("/ro"))),
        FsErrorKind::ReadOnly
    );
    fs.create_dir(&scope(), &p("/rw"), 0o755)
        .expect("writable root");
}

/// Covers the case: nested volume mount points are busy.
#[test]
fn nested_volume_mount_points_are_busy() {
    let fs = MemFs::builder()
        .volume(VolumeSpec::posix(p("/")))
        .volume(VolumeSpec::posix(p("/mnt/data")))
        .build()
        .expect("build");
    let outer = fs.volume(&p("/mnt")).expect("outer").id;
    let inner = fs.volume(&p("/mnt/data/x/y")).expect("inner").id;
    assert_ne!(outer, inner);
    assert_eq!(
        kind(fs.remove_tree(&scope(), &p("/mnt"), 1)),
        FsErrorKind::InUse
    );
    assert_eq!(
        kind(fs.rename(&scope(), &p("/mnt/data"), &p("/x"), RenameMode::Replace)),
        FsErrorKind::InUse
    );
    assert_eq!(
        kind(fs.space(&VolumeId {
            dev: 99,
            uuid: None,
            subvolume: 0
        })),
        FsErrorKind::NotFound
    );
    let duplicate = MemFs::builder()
        .volume(VolumeSpec::posix(p("/")))
        .volume(VolumeSpec::posix(p("/")))
        .build();
    assert_eq!(kind(duplicate), FsErrorKind::InvalidPath);
}

/// Covers the case: case insensitive names keep the stored spelling.
#[test]
fn case_insensitive_names_keep_the_stored_spelling() {
    let fs = MemFs::builder()
        .os(Os::Windows)
        .volume(VolumeSpec::windows(p("/")))
        .build()
        .expect("build");
    write(&fs, "/Readme.TXT", b"x");
    assert_eq!(read(&fs, "/README.txt"), b"x");
    assert_eq!(
        kind(fs.create_new(&scope(), &p("/readme.txt"))),
        FsErrorKind::Exists
    );
    fs.rename(
        &scope(),
        &p("/readme.txt"),
        &p("/README.TXT"),
        RenameMode::NoReplace,
    )
    .expect("respell");
    let names: Vec<OsString> = fs
        .read_dir(&p("/"))
        .expect("list")
        .map(|entry| entry.expect("entry").name)
        .collect();
    assert_eq!(names, ["README.TXT"]);
    assert_eq!(
        fs.real_path(&p("/readme.txt")).expect("real"),
        p("/README.TXT")
    );
    let meta = fs
        .metadata(&p("/README.TXT"), Follow::NoFollow)
        .expect("meta");
    assert_eq!(meta.uid, None);
}

/// Covers the case: symbolic link cycles fail with loop.
#[test]
fn symbolic_link_cycles_fail_with_loop() {
    let fs = MemFs::new().expect("build");
    fs.seed_symlink(&p("/a"), Path::new("/b")).expect("link");
    fs.seed_symlink(&p("/b"), Path::new("a")).expect("link");
    assert_eq!(
        kind(fs.metadata(&p("/a"), Follow::Follow)),
        FsErrorKind::Loop
    );
    assert_eq!(
        fs.metadata(&p("/a"), Follow::NoFollow).expect("link").kind,
        FileKind::Symlink
    );
    fs.seed_symlink(&p("/up"), Path::new("../.."))
        .expect("link");
    assert_eq!(
        kind(fs.metadata(&p("/up/x"), Follow::Follow)),
        FsErrorKind::NotFound
    );
}

/// Covers the case: rename rejects moves into own subtree and kind mismatches.
#[test]
fn rename_rejects_moves_into_own_subtree_and_kind_mismatches() {
    let fs = MemFs::new().expect("build");
    fs.seed_dir(&p("/d/sub")).expect("dir");
    fs.seed_file(&p("/f"), b"x").expect("file");
    fs.seed_file(&p("/d/sub/g"), b"y").expect("file");
    let s = scope();
    assert_eq!(
        kind(fs.rename(&s, &p("/d"), &p("/d/sub/inner"), RenameMode::Replace)),
        FsErrorKind::InvalidPath
    );
    assert_eq!(
        kind(fs.rename(&s, &p("/d"), &p("/f"), RenameMode::Replace)),
        FsErrorKind::NotADirectory
    );
    assert_eq!(
        kind(fs.rename(&s, &p("/f"), &p("/d"), RenameMode::Replace)),
        FsErrorKind::IsADirectory
    );
    fs.seed_dir(&p("/e")).expect("dir");
    assert_eq!(
        kind(fs.rename(&s, &p("/e"), &p("/d"), RenameMode::Replace)),
        FsErrorKind::NotEmpty
    );
    fs.rename(&s, &p("/d/sub"), &p("/e"), RenameMode::Replace)
        .expect("replace empty directory");
    assert_eq!(read(&fs, "/e/g"), b"y");
    fs.hard_link(&s, &p("/f"), &p("/f2")).expect("link");
    fs.rename(&s, &p("/f"), &p("/f2"), RenameMode::Replace)
        .expect("rename onto own hard link");
    assert_eq!(
        kind(fs.exchange(&s, &p("/e"), &p("/e/g"))),
        FsErrorKind::InvalidPath
    );
    assert_eq!(
        kind(fs.hard_link(&s, &p("/e"), &p("/e3"))),
        FsErrorKind::PermissionDenied
    );
}

/// Covers the case: replace with backup transfers windows metadata.
#[test]
fn replace_with_backup_transfers_windows_metadata() {
    let fs = MemFs::builder()
        .os(Os::Windows)
        .volume(VolumeSpec::windows(p("/")))
        .build()
        .expect("build");
    let s = scope();
    write(&fs, "/target", b"old");
    let mut stream = fs
        .open_stream_write(&s, &p("/target"), "Zone")
        .expect("stream");
    stream.write_all(b"3").expect("write");
    drop(stream);
    fs.set_meta(
        &s,
        &p("/target"),
        &MetaChange {
            created_ns: Some(7),
            acl: Some(b"D:P".to_vec()),
            set_windows_attributes: FILE_ATTRIBUTE_HIDDEN,
            ..MetaChange::default()
        },
    )
    .expect("meta");
    write(&fs, "/new", b"new");
    write(&fs, "/backup", b"stale");
    fs.replace_with_backup(&s, &p("/target"), &p("/new"), &p("/backup"))
        .expect("replace");
    let meta = fs
        .extended_metadata(&p("/target"), Follow::NoFollow)
        .expect("meta");
    assert_eq!(meta.basic.created_ns, Some(7));
    assert_eq!(meta.acl.as_deref(), Some(&b"D:P"[..]));
    assert_eq!(meta.basic.windows_attributes, FILE_ATTRIBUTE_HIDDEN);
    assert_eq!(meta.streams.len(), 1);
    assert_eq!(read(&fs, "/backup"), b"old");
    fs.mark_hidden(&s, &p("/backup")).expect("hide");
    let hidden = fs.metadata(&p("/backup"), Follow::NoFollow).expect("meta");
    assert_ne!(hidden.windows_attributes & FILE_ATTRIBUTE_SYSTEM, 0);
    fs.create_link(&s, p("/").as_path(), &p("/junction"), LinkKind::Junction)
        .expect("junction");
    assert_eq!(
        kind(fs.create_link(&s, Path::new("rel"), &p("/j2"), LinkKind::Junction)),
        FsErrorKind::InvalidPath
    );
}

/// Covers the case: restore meta reports elements the system cannot set.
#[test]
fn restore_meta_reports_elements_the_system_cannot_set() {
    let fs = MemFs::builder()
        .volume(VolumeSpec::posix(p("/")).with_features(FsFeatures {
            xattr: false,
            acl: false,
            ..POSIX_FEATURES
        }))
        .build()
        .expect("build");
    fs.seed_file(&p("/f"), b"x").expect("seed");
    let mut wanted = fs
        .extended_metadata(&p("/f"), Follow::NoFollow)
        .expect("meta");
    wanted.basic.uid = Some(0);
    wanted.basic.created_ns = Some(1);
    wanted.basic.windows_attributes = FILE_ATTRIBUTE_HIDDEN;
    wanted.xattrs = vec![Xattr {
        name: "user.a".into(),
        value: Vec::new(),
    }];
    wanted.acl = Some(Vec::new());
    wanted.account_sid = Some("S-1-5-18".to_owned());
    wanted.streams = vec![AlternateStream {
        name: "s".to_owned(),
        size: 1,
    }];
    let report = fs
        .restore_meta(&scope(), &p("/f"), &wanted)
        .expect("restore");
    assert_eq!(
        report.not_transferred,
        [
            "account",
            "created",
            "xattr:user.a",
            "acl",
            "account_sid",
            "windows_attributes",
            "stream:s"
        ]
    );
    assert_eq!(
        kind(fs.set_meta(
            &scope(),
            &p("/f"),
            &MetaChange {
                created_ns: Some(1),
                ..MetaChange::default()
            }
        )),
        FsErrorKind::Unsupported
    );
}

/// Covers the case: snapshot detects content and metadata changes.
#[test]
fn snapshot_detects_content_and_metadata_changes() {
    let fs = MemFs::new().expect("build");
    fs.seed_file(&p("/t/a"), b"1").expect("seed");
    fs.seed_symlink(&p("/t/l"), Path::new("a")).expect("link");
    let before = fs.snapshot(&p("/t")).expect("snapshot");
    assert_eq!(before.entries.len(), 3);
    fs.set_meta(
        &scope(),
        &p("/t/a"),
        &MetaChange {
            mode: Some(0o600),
            ..MetaChange::default()
        },
    )
    .expect("chmod");
    write(&fs, "/t/b", b"2");
    let after = fs.snapshot(&p("/t")).expect("snapshot");
    assert_eq!(before.diff(&after), ["a", "b"]);
}

/// Covers the case: seek positions handles relative to start current and end.
#[test]
fn seek_positions_handles_relative_to_start_current_and_end() {
    let fs = MemFs::new().expect("build");
    let mut handle = fs.create_new(&scope(), &p("/f")).expect("create");
    handle.write_all(b"0123456789").expect("write");
    assert_eq!(handle.seek(SeekFrom::Current(-4)).expect("seek"), 6);
    handle.write_all(b"X").expect("write");
    assert_eq!(handle.seek(SeekFrom::End(0)).expect("seek"), 10);
    assert!(handle.seek(SeekFrom::Current(-11)).is_err());
    handle.flush().expect("flush");
    drop(handle);
    let mut reader = fs.open_read(&p("/f")).expect("open");
    reader.seek(SeekFrom::Start(6)).expect("seek");
    let mut rest = String::new();
    reader.read_to_string(&mut rest).expect("read");
    assert_eq!(rest, "X789");
    assert!(reader.as_bytes().is_none());
}

/// Covers the case: lock is released when dropped and waiters proceed.
#[test]
fn lock_is_released_when_dropped_and_waiters_proceed() {
    let fs = MemFs::new().expect("build");
    let held = fs
        .lock_exclusive(&p("/lock"), Duration::ZERO)
        .expect("lock");
    let other = fs.clone();
    let waiter = std::thread::spawn(move || {
        other
            .lock_exclusive(&p("/lock"), Duration::from_secs(10))
            .map(|lock| lock.path().clone())
    });
    std::thread::sleep(Duration::from_millis(20));
    drop(held);
    assert_eq!(waiter.join().expect("join").expect("lock"), p("/lock"));
    fs.seed_dir(&p("/dir")).expect("dir");
    assert_eq!(
        kind(fs.lock_exclusive(&p("/dir"), Duration::ZERO)),
        FsErrorKind::IsADirectory
    );
}

/// Covers the case: handles keep removed files alive until closed.
#[test]
fn handles_keep_removed_files_alive_until_closed() {
    let fs = small_volume(100);
    write(&fs, "/f", &[1; 10]);
    let reader = fs.open_read(&p("/f")).expect("open");
    fs.remove_file(&scope(), &p("/f")).expect("remove");
    assert_eq!(available(&fs), 90);
    assert_eq!(reader.meta().expect("meta").links, 0);
    drop(reader);
    assert_eq!(available(&fs), 100);
}

/// Covers the case: stream operations require the feature and valid names.
#[test]
fn stream_operations_require_the_feature_and_valid_names() {
    let fs = MemFs::new().expect("build");
    fs.seed_file(&p("/f"), b"x").expect("seed");
    assert_eq!(
        kind(fs.open_stream_write(&scope(), &p("/f"), "s")),
        FsErrorKind::Unsupported
    );
    assert_eq!(
        kind(fs.open_stream_read(&p("/f"), "s")),
        FsErrorKind::Unsupported
    );
    let windows = MemFs::builder()
        .os(Os::Windows)
        .volume(VolumeSpec::windows(p("/")))
        .build()
        .expect("build");
    windows.seed_file(&p("/f"), b"x").expect("seed");
    assert_eq!(
        kind(windows.open_stream_write(&scope(), &p("/f"), "a:b")),
        FsErrorKind::InvalidPath
    );
    assert_eq!(
        kind(windows.create_temp_in(&scope(), &p("/"), "a/b")),
        FsErrorKind::InvalidPath
    );
}

/// Covers the case: macos hidden marker sets the hidden flag.
#[test]
fn macos_hidden_marker_sets_the_hidden_flag() {
    let fs = MemFs::builder().os(Os::Macos).build().expect("build");
    fs.seed_dir(&p("/j")).expect("dir");
    fs.mark_hidden(&scope(), &p("/j")).expect("hide");
    let meta = fs
        .extended_metadata(&p("/j"), Follow::NoFollow)
        .expect("meta");
    assert_eq!(meta.flags, Some(MACOS_UF_HIDDEN));
    assert_eq!(fs.counters().metadata_changes, 1);
}

/// Covers the case: remove tree of a link removes the link and keeps its target.
#[test]
fn remove_tree_of_a_link_removes_the_link_and_keeps_its_target() {
    let fs = MemFs::new().expect("build");
    fs.seed_file(&p("/outside/kept"), b"keep").expect("seed");
    fs.seed_symlink(&p("/link"), Path::new("/outside"))
        .expect("link");
    let stats = fs.remove_tree(&scope(), &p("/link"), 1).expect("remove");
    assert_eq!((stats.files, stats.directories), (1, 0));
    assert_eq!(read(&fs, "/outside/kept"), b"keep");
    assert_eq!(
        kind(fs.metadata(&p("/link"), Follow::NoFollow)),
        FsErrorKind::NotFound
    );
}

/// Covers the case: remove tree does not follow a link to its own ancestor.
#[test]
fn remove_tree_does_not_follow_a_link_to_its_own_ancestor() {
    let fs = MemFs::new().expect("build");
    fs.seed_dir(&p("/tree/sub")).expect("seed");
    fs.seed_symlink(&p("/tree/sub/up"), Path::new("/tree"))
        .expect("link");
    let stats = fs.remove_tree(&scope(), &p("/tree"), 1).expect("remove");
    assert_eq!((stats.files, stats.directories), (1, 2));
    assert_eq!(
        kind(fs.metadata(&p("/tree"), Follow::NoFollow)),
        FsErrorKind::NotFound
    );
}

/// Covers the case: rename moves a link and leaves its target.
#[test]
fn rename_moves_a_link_and_leaves_its_target() {
    let fs = MemFs::new().expect("build");
    fs.seed_file(&p("/target"), b"data").expect("seed");
    fs.seed_symlink(&p("/link"), Path::new("target"))
        .expect("link");
    fs.rename(&scope(), &p("/link"), &p("/moved"), RenameMode::NoReplace)
        .expect("rename");
    assert_eq!(
        fs.read_link(&p("/moved")).expect("target"),
        PathBuf::from("target")
    );
    assert_eq!(
        kind(fs.metadata(&p("/link"), Follow::NoFollow)),
        FsErrorKind::NotFound
    );
    assert_eq!(read(&fs, "/target"), b"data");
}

/// Covers the case: copy of a link source copies the content of its target.
#[test]
fn copy_of_a_link_source_copies_the_content_of_its_target() {
    let fs = MemFs::new().expect("build");
    fs.seed_file(&p("/source"), b"payload").expect("seed");
    fs.seed_symlink(&p("/link"), Path::new("/source"))
        .expect("link");
    let copied = fs
        .copy_file(&scope(), &p("/link"), &p("/copy"))
        .expect("copy");
    assert_eq!(copied, 7);
    assert_eq!(read(&fs, "/copy"), b"payload");
    assert_eq!(
        fs.metadata(&p("/copy"), Follow::NoFollow)
            .expect("meta")
            .kind,
        FileKind::File
    );
}

/// Covers the case: lock with the longest timeout is taken when the file is free.
#[test]
fn lock_with_the_longest_timeout_is_taken_when_the_file_is_free() {
    let fs = MemFs::new().expect("build");
    let lock = fs.lock_exclusive(&p("/lock"), Duration::MAX).expect("lock");
    assert_eq!(lock.path(), &p("/lock"));
}

/// Covers the case: names that are not valid utf8 stay distinct and sorted by bytes.
#[cfg(unix)]
#[test]
fn names_that_are_not_valid_utf8_stay_distinct_and_sorted_by_bytes() {
    use std::os::unix::ffi::OsStrExt;
    let fs = MemFs::new().expect("build");
    let named = |name: &[u8]| {
        AbsPath::new(Path::new("/d").join(OsStr::from_bytes(name))).expect("path")
    };
    let (first, second) = (named(b"a\xff"), named(b"a\xfe"));
    fs.seed_file(&first, b"1").expect("seed");
    fs.seed_file(&second, b"2").expect("seed");
    let names: Vec<Vec<u8>> = fs
        .read_dir(&p("/d"))
        .expect("listing")
        .map(|entry| entry.expect("entry").name.as_bytes().to_vec())
        .collect();
    assert_eq!(names, [b"a\xfe".to_vec(), b"a\xff".to_vec()]);
    let mut content = Vec::new();
    fs.open_read(&first)
        .expect("open")
        .read_to_end(&mut content)
        .expect("read");
    assert_eq!(content, b"1");
}

/// Covers the case: volume presets and options are reported.
#[test]
fn volume_presets_and_options_are_reported() {
    let spec = VolumeSpec::posix(p("/"))
        .with_kind(VolumeKind::Removable)
        .with_fs_type("ext4")
        .with_uuid("0000-1111")
        .with_rotational(true);
    let fs = MemFs::builder().volume(spec).build().expect("build");
    let info = fs.volume(&p("/missing/deeper")).expect("volume");
    assert_eq!(info.kind, VolumeKind::Removable);
    assert_eq!(info.fs_type, "ext4");
    assert_eq!(info.id.uuid.as_deref(), Some("0000-1111"));
    assert!(info.rotational);
    assert!(format!("{fs:?}").starts_with("MemFs"));
    assert!(format!("{:?}", MemFs::builder()).starts_with("MemFsBuilder"));
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
