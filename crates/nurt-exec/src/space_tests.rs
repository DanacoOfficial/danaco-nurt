// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-exec/src/space_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (space_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use std::sync::Arc;

use nurt_contracts::config::{Config, Percent, SizeSetting};
use nurt_contracts::value::{Path, Size};
use nurt_testkit::ctx::TestContext;
use nurt_testkit::paths::abs;
use nurt_testkit::vfs::{VirtualFs, VolumeConfig, test_path};

use super::*;

/// Context over `fs` with `space.warn_below` set to `warn_below`.
fn context(fs: &Arc<VirtualFs>, warn_below: SizeOrPercent) -> (TestContext, ExecCtx) {
    let test = TestContext::new();
    let mut config = Config::default();
    config.space.warn_below = warn_below;
    let ctx = test
        .builder()
        .fs(fs.clone())
        .config(Arc::new(config))
        .build();
    (test, ctx)
}

/// Volume of 1000 bytes with the directory `/data`.
fn small_volume() -> (TestContext, Arc<VirtualFs>) {
    let test = TestContext::new();
    let config = VolumeConfig {
        capacity: Some(1000),
        ..VolumeConfig::default()
    };
    let fs = Arc::new(VirtualFs::with_root(test.clock().clone(), config));
    fs.create_dir_all(&test_path("/data").unwrap()).unwrap();
    (test, fs)
}

fn bytes(size: u64) -> SizeOrPercent {
    SizeOrPercent::Size(SizeSetting::from_bytes(size))
}

fn create(path: &str, size: u64) -> Change {
    let mut change = Change::new(abs(path), ChangeAction::Create);
    change.size_after = Some(Size::from_bytes(size));
    change
}

fn rename(from: &str, to: &str, size: u64) -> Change {
    let mut change = Change::new(abs(to), ChangeAction::Rename);
    change.from = Some(Path::new(abs(from)));
    change.size_after = Some(Size::from_bytes(size));
    change
}

fn change(action: ChangeAction, before: Option<u64>, after: Option<u64>) -> Change {
    let mut change = Change::new("/data/a.txt", action);
    change.size_before = before.map(Size::from_bytes);
    change.size_after = after.map(Size::from_bytes);
    change
}

fn space(available: u64, quota_remaining: Option<u64>) -> SpaceInfo {
    SpaceInfo {
        total: 1 << 30,
        available,
        quota_remaining,
        quota_limit: None,
        purgeable_system: None,
    }
}

#[test]
fn a_change_adds_the_growth_of_the_file() {
    assert_eq!(growth(&change(ChangeAction::Create, None, Some(100))), 100);
    assert_eq!(
        growth(&change(ChangeAction::Modify, Some(30), Some(100))),
        70
    );
    assert_eq!(
        growth(&change(ChangeAction::Truncate, Some(10), Some(20))),
        10
    );
}

#[test]
fn a_shrinking_change_and_other_actions_add_nothing() {
    assert_eq!(
        growth(&change(ChangeAction::Modify, Some(100), Some(30))),
        0
    );
    assert_eq!(growth(&change(ChangeAction::Delete, Some(100), None)), 0);
    assert_eq!(growth(&change(ChangeAction::Rename, Some(5), Some(500))), 0);
    assert_eq!(growth(&change(ChangeAction::Attributes, None, Some(9))), 0);
}

#[test]
fn a_change_without_a_declared_size_adds_nothing() {
    assert_eq!(growth(&change(ChangeAction::Create, None, None)), 0);
    assert_eq!(growth(&change(ChangeAction::Modify, Some(10), None)), 0);
}

#[test]
fn the_write_fits_up_to_the_free_space() {
    assert_eq!(shortfall_of(100, space(100, None), true), None);
    assert_eq!(shortfall_of(101, space(100, None), true), Some(100));
    assert_eq!(shortfall_of(0, space(0, None), true), None);
}

#[test]
fn the_quota_limits_the_write_when_the_configuration_asks_for_it() {
    assert_eq!(shortfall_of(60, space(100, Some(50)), true), Some(50));
    assert_eq!(shortfall_of(60, space(100, Some(50)), false), None);
    assert_eq!(shortfall_of(60, space(40, Some(500)), true), Some(40));
}

#[test]
fn the_floor_is_a_size_or_a_share_of_the_capacity() {
    assert_eq!(floor_of(bytes(300), 1000), 300);
    assert_eq!(
        floor_of(SizeOrPercent::Percent(Percent::from_percent(25)), 1000),
        250
    );
    assert_eq!(floor_of(bytes(0), 1000), 0);
    assert_eq!(
        floor_of(SizeOrPercent::Percent(Percent::from_percent(0)), 1000),
        0
    );
}

#[test]
fn a_write_that_leaves_little_space_is_noted_and_let_through() {
    let (_test, fs) = small_volume();
    let (test, ctx) = context(&fs, bytes(500));
    check(&ctx, &[create("/data/a.bin", 600)]).unwrap();
    let notes = test.notes(&ctx);
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert_eq!(notes[0].code, Notable::LowSpace);
    assert_eq!(notes[0].severity, nurt_contracts::report::Severity::Warning);
    assert_eq!(notes[0].path.as_deref(), Some(abs("/data/a.bin").as_str()));
    let detail = notes[0].detail.as_deref().unwrap();
    assert!(detail.contains("400 bytes"), "{detail}");
    assert!(detail.contains("500 bytes"), "{detail}");
}

#[test]
fn a_write_that_leaves_enough_space_has_no_note() {
    let (_test, fs) = small_volume();
    let (test, ctx) = context(&fs, bytes(300));
    check(&ctx, &[create("/data/a.bin", 600)]).unwrap();
    assert!(test.notes(&ctx).is_empty());
}

#[test]
fn a_threshold_of_zero_turns_the_note_off() {
    let (_test, fs) = small_volume();
    let (test, ctx) = context(&fs, bytes(0));
    check(&ctx, &[create("/data/a.bin", 990)]).unwrap();
    assert!(test.notes(&ctx).is_empty());
}

#[test]
fn a_percentage_threshold_is_taken_of_the_capacity() {
    let (_test, fs) = small_volume();
    let half = SizeOrPercent::Percent(Percent::from_percent(50));
    let (test, ctx) = context(&fs, half);
    check(&ctx, &[create("/data/a.bin", 600)]).unwrap();
    assert_eq!(test.notes(&ctx).len(), 1);
}

#[test]
fn a_refused_write_records_no_note() {
    let (_test, fs) = small_volume();
    let (test, ctx) = context(&fs, bytes(500));
    let error = check(&ctx, &[create("/data/a.bin", 2000)]).unwrap_err();
    assert_eq!(error.code(), ErrorCode::NoSpace);
    assert!(test.notes(&ctx).is_empty());
}

#[test]
fn a_write_that_adds_nothing_has_no_note() {
    let (_test, fs) = small_volume();
    let (test, ctx) = context(&fs, bytes(5000));
    check(&ctx, &[]).unwrap();
    assert!(test.notes(&ctx).is_empty());
}

#[test]
fn a_rename_between_volumes_needs_the_space_of_the_file() {
    let (_test, fs) = small_volume();
    let config = VolumeConfig {
        capacity: Some(1000),
        ..VolumeConfig::default()
    };
    fs.add_volume(&test_path("/mnt/usb").unwrap(), config)
        .unwrap();
    let (test, ctx) = context(&fs, bytes(0));

    let error = check(&ctx, &[rename("/data/big.bin", "/mnt/usb/big.bin", 2000)]).unwrap_err();
    assert_eq!(error.code(), ErrorCode::NoSpace);
    assert_eq!(error.details["needed"], 2000);
    assert_eq!(error.details["available"], 1000);

    check(
        &ctx,
        &[rename("/data/small.bin", "/mnt/usb/small.bin", 800)],
    )
    .unwrap();
    assert!(test.notes(&ctx).is_empty());
}

#[test]
fn a_rename_inside_a_volume_adds_nothing() {
    let (_test, fs) = small_volume();
    let (_test, ctx) = context(&fs, bytes(0));
    check(&ctx, &[rename("/data/a.bin", "/data/b.bin", 5000)]).unwrap();
}

#[test]
fn sizes_in_a_message_give_the_exact_bytes() {
    assert_eq!(size_text(0), "0 bytes");
    assert_eq!(size_text(1023), "1023 bytes");
    assert_eq!(size_text(1536), "1.5 KiB (1536 bytes)");
    assert_eq!(size_text(3 << 30), "3.0 GiB (3221225472 bytes)");
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
