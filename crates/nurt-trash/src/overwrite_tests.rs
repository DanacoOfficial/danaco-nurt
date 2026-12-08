// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-trash/src/overwrite_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (overwrite_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use nurt_contracts::fs::{AlternateStream, Follow, Fs, FsErrorKind, ScopePurpose};
use nurt_contracts::journal::OpId;

use super::*;
use crate::store::{scope, test_support::Fixture};

fn features(exchange: bool, backup: bool, hardlink: bool, reflink: bool) -> FsFeatures {
    FsFeatures {
        exchange,
        replace_with_backup: backup,
        hardlink,
        reflink,
        ..FsFeatures::default()
    }
}

#[test]
fn exchange_strategy_prefers_keeping_the_previous_file() {
    let plan = plan(
        OverwriteStrategy::Exchange,
        &features(true, false, true, true),
        1,
    );
    assert_eq!(plan.exchange, vec![Exchange::Names, Exchange::Link]);
    assert_eq!(plan.planned_mode(), PreserveMode::Exchange);
    assert!(!plan.copies_first());
    let windows = super::plan(
        OverwriteStrategy::Exchange,
        &features(false, true, true, false),
        1,
    );
    assert_eq!(windows.planned_mode(), PreserveMode::ReplaceBackup);
    let link = super::plan(
        OverwriteStrategy::Exchange,
        &features(false, false, true, false),
        1,
    );
    assert_eq!(link.planned_mode(), PreserveMode::Hardlink);
}

#[test]
fn several_links_or_clone_or_copy_strategy_copy_first() {
    let shared = plan(
        OverwriteStrategy::Exchange,
        &features(true, true, true, false),
        2,
    );
    assert!(shared.in_place && shared.copies_first());
    assert_eq!(shared.planned_mode(), PreserveMode::Copy);
    let cloning = plan(
        OverwriteStrategy::CloneOrCopy,
        &features(true, true, true, true),
        1,
    );
    assert!(!cloning.in_place && cloning.copies_first());
    assert_eq!(cloning.planned_mode(), PreserveMode::Clone);
    assert_eq!(Exchange::Link.mode(), PreserveMode::Hardlink);
}

#[test]
fn without_any_feature_the_previous_content_is_copied() {
    let bare = plan(
        OverwriteStrategy::Exchange,
        &features(false, false, false, false),
        1,
    );
    assert!(bare.exchange.is_empty());
    assert!(!bare.in_place);
    assert!(bare.copies_first());
    assert_eq!(bare.planned_mode(), PreserveMode::Copy);
}

#[test]
fn link_counts_decide_between_exchange_and_writing_in_place() {
    let every_feature = features(true, true, true, true);
    for links in [0, 1] {
        let single = plan(OverwriteStrategy::Exchange, &every_feature, links);
        assert!(!single.in_place, "{links}");
        assert_eq!(
            single.exchange,
            [Exchange::Names, Exchange::Backup, Exchange::Link]
        );
    }
    for links in [2, 3, u64::MAX] {
        let shared = plan(OverwriteStrategy::Exchange, &every_feature, links);
        assert!(shared.in_place, "{links}");
        assert!(shared.copies_first());
        assert_eq!(shared.planned_mode(), PreserveMode::Clone);
    }
}

#[test]
fn every_variant_records_its_own_preserve_mode() {
    assert_eq!(Exchange::Names.mode(), PreserveMode::Exchange);
    assert_eq!(Exchange::Backup.mode(), PreserveMode::ReplaceBackup);
    assert_eq!(Exchange::Link.mode(), PreserveMode::Hardlink);
}

#[test]
fn the_security_check_ignores_the_order_and_size_of_alternate_streams() {
    let fixture = Fixture::new();
    let path = fixture.fs.path("vol-a/streams.txt");
    fixture.write(&path, b"x");
    let stream = |name: &str, size: u64| AlternateStream {
        name: name.to_owned(),
        size,
    };
    let mut before = fixture
        .fs
        .extended_metadata(&path, Follow::NoFollow)
        .unwrap();
    before.streams = vec![stream("a", 1), stream("b", 2)];
    let mut after = before.clone();
    after.streams = vec![stream("b", 9), stream("a", 8)];
    assert!(security_kept(&before, &after));
    after.streams = vec![stream("a", 1)];
    assert!(!security_kept(&before, &after));
    after.streams = vec![stream("a", 1), stream("c", 2)];
    assert!(!security_kept(&before, &after));
}

#[test]
fn switches_keep_the_previous_file_as_blob() {
    for variant in [Exchange::Names, Exchange::Link, Exchange::Backup] {
        let fixture = Fixture::new();
        let fs = &fixture.fs;
        fs.configure(0, |volume| volume.features.replace_with_backup = true);
        let scope = scope(OpId(1), ScopePurpose::Operation);
        let target = fs.path("vol-a/a.txt");
        let staged = fs.path("vol-a/.nurt-tmp-1-0");
        let blob = fs.path("vol-a/blob");
        fixture.write(&target, b"old");
        fixture.write(&staged, b"new");
        let before = fs.metadata(&target, Follow::NoFollow).unwrap().file_id;
        switch(fs, &scope, variant, &target, &staged, &blob).unwrap();
        assert_eq!(fixture.read(&target), b"new", "{variant:?}");
        assert_eq!(fixture.read(&blob), b"old");
        assert_eq!(
            fs.metadata(&blob, Follow::NoFollow).unwrap().file_id,
            before
        );
        if variant != Exchange::Link {
            revert(fs, &scope, &target, &staged, &blob).unwrap();
            assert_eq!(fixture.read(&target), b"old");
            assert_eq!(fixture.read(&staged), b"new");
        }
        assert_eq!(fs.copied(), 0);
    }
}

#[test]
fn hard_link_is_durable_before_the_target_changes() {
    let fixture = Fixture::new();
    let fs = &fixture.fs;
    let scope = scope(OpId(1), ScopePurpose::Operation);
    let target = fs.path("vol-a/a.txt");
    let staged = fs.path("vol-a/.nurt-tmp-1-0");
    let blobs = fs.path("vol-a/blobs");
    std::fs::create_dir(blobs.as_path()).unwrap();
    let blob = blobs.join_name("b").unwrap();
    fixture.write(&target, b"old");
    fixture.write(&staged, b"new");
    fs.clear_log();
    switch(fs, &scope, Exchange::Link, &target, &staged, &blob).unwrap();
    let log = fs.log();
    let link = log
        .iter()
        .position(|e| e.starts_with("hard_link "))
        .unwrap();
    let rename = log.iter().position(|e| e.starts_with("rename ")).unwrap();
    let flush = format!("sync_dir {blobs}");
    assert!(log[link..rename].contains(&flush), "{log:#?}");
    assert_eq!(fixture.read(&blob), b"old");
}

#[test]
fn failed_switches_report_where_the_previous_content_is() {
    let fixture = Fixture::new();
    let fs = &fixture.fs;
    let scope = scope(OpId(1), ScopePurpose::Operation);
    let target = fs.path("vol-a/a.txt");
    let staged = fs.path("vol-a/.nurt-tmp-1-0");
    let blob = fs.path("vol-a/blob");
    fixture.write(&target, b"old");
    fixture.write(&staged, b"new");
    fs.fail("rename", "blob", FsErrorKind::Io);
    let result = switch(fs, &scope, Exchange::Names, &target, &staged, &blob);
    assert!(matches!(result, Err(Switch::Exchanged(_))));
    assert_eq!(fixture.read(&staged), b"old");
    fs.exchange(&scope, &staged, &target).unwrap();
    fs.fail("rename", "a.txt", FsErrorKind::Io);
    let result = switch(fs, &scope, Exchange::Link, &target, &staged, &blob);
    assert!(matches!(result, Err(Switch::Before(_))));
    assert_eq!(fixture.read(&target), b"old");
    assert!(!fixture.exists(&blob));
    let result = switch(fs, &scope, Exchange::Backup, &target, &staged, &blob);
    assert!(matches!(result, Err(Switch::Before(error)) if error.kind == FsErrorKind::Unsupported));
}

#[test]
fn security_check_compares_account_acl_and_streams() {
    let fixture = Fixture::new();
    let path = fixture.fs.path("vol-a/a.txt");
    fixture.write(&path, b"x");
    let before = fixture
        .fs
        .extended_metadata(&path, Follow::NoFollow)
        .unwrap();
    assert!(security_kept(&before, &before));
    let mut other = before.clone();
    other.account_sid = Some("S-1-5-21-1".to_owned());
    assert!(!security_kept(&before, &other));
    let mut streams = before.clone();
    streams.streams.push(AlternateStream {
        name: "Zone.Identifier".to_owned(),
        size: 1,
    });
    assert!(!security_kept(&before, &streams));
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
