// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-core/tests/engine_volumes.rs
// Responsibility:   Programs and volumes that the session skips because they did not answer.
// Dependencies:     nurt_contracts, nurt_space, nurt_testkit, support
// Author:           Danaco Official
// Version:          0.1.9, 2026-11-30
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Programs and volumes that the session skips because they did not answer.
//! A program that changes a path on a skipped volume fails at once with the
//! problem `volume_unavailable`; every other program runs as usual.

// Tests stop at the first unexpected value by unwrapping or panicking.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use std::sync::Arc;
use std::time::Duration;

use nurt_contracts::config::SpaceConfig;
use nurt_contracts::error::ErrorCode;
use nurt_contracts::fs::{FsError, FsErrorKind};
use nurt_contracts::report::ReportStatus;
use nurt_space::probe::{SkipReason, SkippedVolume, VolumeProbe};
use nurt_testkit::vfs::test_path;
use support::{World, exists, run, standard_programs, world_probing};

fn probe_skipping(mount: &str) -> Arc<VolumeProbe> {
    let lookup = |path: &nurt_contracts::fs::AbsPath| {
        Err(FsError::new(
            FsErrorKind::Io,
            "volume",
            Some(path.as_path()),
        ))
    };
    let skipped = SkippedVolume::new(
        test_path(mount).unwrap(),
        SkipReason::NoAnswer {
            limit: Duration::from_millis(1500),
        },
    );
    Arc::new(
        VolumeProbe::with_lookup(Arc::new(lookup), &SpaceConfig::default())
            .with_skipped(vec![skipped]),
    )
}

fn world_skipping(mount: &str) -> World {
    world_probing(standard_programs(), Some(probe_skipping(mount)))
}

#[test]
fn change_on_a_skipped_volume_fails_with_a_hint_and_changes_nothing() {
    let world = world_skipping("/data");
    let response = run(&world, "find /data |> remove", false);
    let report = &response.report;
    assert_eq!(report.status, ReportStatus::Failed);
    let error = report.error.as_ref().unwrap();
    assert_eq!(error.code, ErrorCode::Timeout);
    assert_eq!(error.problem.as_deref(), Some("volume_unavailable"));
    assert!(error.message.contains("Mount it"));
    assert!(exists(&world, "/data/a.log"));
    assert!(exists(&world, "/data/b.log"));
    assert!(exists(&world, "/data/c.log"));
}

#[test]
fn reading_a_skipped_volume_is_not_refused_by_the_journal_rule() {
    let world = world_skipping("/data");
    let response = run(&world, "find /data", false);
    assert_eq!(response.report.status, ReportStatus::Ok);
}

#[test]
fn change_on_an_available_volume_runs_while_another_volume_is_skipped() {
    let world = world_skipping("/mnt/silent");
    let response = run(&world, "find /data |> remove", false);
    assert_eq!(
        response.report.status,
        ReportStatus::Ok,
        "{:?}",
        response.report.error
    );
    assert!(!exists(&world, "/data/a.log"));
}

#[test]
fn engine_reports_one_note_about_the_skipped_volumes() {
    let world = world_skipping("/mnt/silent");
    let note = world.engine.volume_note().unwrap();
    assert!(note.contains("silent"));
    let plain = support::world();
    assert!(plain.engine.volume_note().is_none());
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
