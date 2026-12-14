// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-trash::seq::tests
// Responsibility:   Tests of the module seq.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

/// Length of the sequence file.
const SEQ_LEN: usize = 12;

use std::sync::Arc;

use nurt_contracts::fs::{FsError, FsWrite};
use nurt_fs::failpoint::{FailAction, FailPlan, FailRule, SeededFailpoints};

use super::*;
use crate::manifest::IndexRow;
use crate::store::test_support::Fixture;

/// Covers the case: sequence file round trips with checksum.
#[test]
fn sequence_file_round_trips_with_checksum() {
    for op in [0, 1, 18, u64::MAX] {
        assert_eq!(decode(&encode(OpId(op))), Some(OpId(op)));
    }
    let mut damaged = encode(OpId(5));
    damaged[0] ^= 1;
    assert_eq!(decode(&damaged), None);
    assert_eq!(decode(&encode(OpId(5))[..11]), None);
}

/// Covers the case: assigns consecutive numbers and replaces the file atomically.
#[test]
fn assigns_consecutive_numbers_and_replaces_the_file_atomically() {
    let fixture = Fixture::new();
    let ctx = fixture.ctx();
    assert_eq!(allocate(&ctx), Ok(OpId(1)));
    assert_eq!(allocate(&ctx), Ok(OpId(2)));
    let bytes = manifest::read_bytes(ctx.fs.as_ref(), &ctx.state.seq().unwrap()).unwrap();
    assert_eq!(decode(&bytes), Some(OpId(2)));
    let log = fixture.fs.log();
    let rename = log.iter().position(|op| op.starts_with("rename ")).unwrap();
    let sync = log
        .iter()
        .position(|op| op.starts_with("sync_file "))
        .unwrap();
    assert!(sync < rename, "{log:?}");
    assert!(log[rename..].iter().any(|op| op.starts_with("sync_dir ")));
}

/// Covers the case: the sequence is replaced when the command log is on another volume.
#[cfg(unix)]
#[test]
fn the_sequence_is_replaced_when_the_command_log_is_on_another_volume() {
    use crate::layout::StateLayout;
    use crate::volumes::testfs::{TestFs, abs, volume_info};
    use nurt_contracts::fs::{SpaceInfo, VolumeKind};

    let space = SpaceInfo {
        total: 1 << 30,
        available: 1 << 29,
        quota_remaining: None,
        quota_limit: None,
        purgeable_system: None,
    };
    let fs = TestFs::new();
    fs.add_volume(
        "/data",
        volume_info(1, "/data", "ext4", VolumeKind::Fixed),
        space,
    );
    fs.add_volume(
        "/var",
        volume_info(2, "/var", "ext4", VolumeKind::Fixed),
        space,
    );
    fs.mkdir_p("/data/state");
    fs.mkdir_p("/var/lib/nurt.log/1000");
    let fixture = Fixture::new();
    let mut ctx = fixture.ctx();
    ctx.fs = Arc::new(fs.clone());
    ctx.state = StateLayout::new(abs("/data/state")).with_log(abs("/var/lib/nurt.log/1000"));
    assert_eq!(allocate(&ctx), Ok(OpId(1)));
    assert_eq!(allocate(&ctx), Ok(OpId(2)));
    let bytes = manifest::read_bytes(ctx.fs.as_ref(), &ctx.state.seq().unwrap()).unwrap();
    assert_eq!(decode(&bytes), Some(OpId(2)));
}

/// Checks that damaged sequence is rebuilt without reusing numbers.
#[test]
fn damaged_sequence_is_rebuilt_without_reusing_numbers() {
    let fixture = Fixture::new();
    let ctx = fixture.ctx();
    let log = &ctx.active_logs()[0];
    let scope = store::scope(OpId(1), ScopePurpose::Maintenance);
    fixture
        .fs
        .create_dir(&scope, &log.tomb_dir().unwrap(), 0o700)
        .unwrap();
    fixture.write(&log.tomb(OpId(41)).unwrap(), b"{}");
    let row = IndexRow {
        op: OpId(39),
        time: nurt_contracts::env::WallTime(0),
        kind: nurt_contracts::log::OpKind::command("remove"),
        session: None,
        bulk: false,
        counts_as_step: true,
        parts: Vec::new(),
    };
    manifest::append_index_row(ctx.fs.as_ref(), &scope, &ctx.state.index().unwrap(), &row)
        .unwrap();
    fixture.write(&ctx.state.seq().unwrap(), b"garbage");
    assert_eq!(allocate(&ctx), Ok(OpId(42)));
    assert_eq!(allocate(&ctx), Ok(OpId(43)));
}

/// Checks that numbers named by a shared trash are never assigned.
#[test]
fn numbers_named_by_a_shared_trash_are_never_assigned() {
    let fixture = Fixture::new();
    let ctx = fixture.ctx();
    assert_eq!(allocate(&ctx), Ok(OpId(1)));
    let log = &ctx.active_logs()[0];
    let scope = store::scope(OpId(1), ScopePurpose::Maintenance);
    fixture
        .fs
        .create_dir(&scope, &log.ops_dir().unwrap(), 0o700)
        .unwrap();
    let foreign = log.entry_tmp(OpId(7)).unwrap();
    fixture.fs.create_dir(&scope, foreign.dir(), 0o700).unwrap();
    assert_eq!(allocate(&ctx), Ok(OpId(8)));
    assert_eq!(allocate(&ctx), Ok(OpId(9)));
}

/// Checks that every kind of trash name raises the recorded sequence.
#[test]
fn every_kind_of_trash_name_raises_the_recorded_sequence() {
    for case in 0..4 {
        let fixture = Fixture::new();
        let ctx = fixture.ctx();
        assert_eq!(allocate(&ctx), Ok(OpId(1)));
        let log = &ctx.active_logs()[0];
        let scope = store::scope(OpId(1), ScopePurpose::Maintenance);
        let (dir, name) = match case {
            0 => (log.pending_dir().unwrap(), "000000000020"),
            1 => (log.reap_dir().unwrap(), "000000000020"),
            2 => (log.tomb_dir().unwrap(), "000000000020.json"),
            _ => (log.ops_dir().unwrap(), "000000000020.tmp"),
        };
        fixture.fs.create_dir(&scope, &dir, 0o700).unwrap();
        fixture.write(&dir.join_name(name).unwrap(), b"x");
        assert_eq!(allocate(&ctx), Ok(OpId(21)), "{name}");
        assert_eq!(allocate(&ctx), Ok(OpId(22)), "{name}");
    }
}

/// Checks that the tested code names that are not entries do not raise the sequence.
#[test]
fn names_that_are_not_entries_do_not_raise_the_sequence() {
    let fixture = Fixture::new();
    let ctx = fixture.ctx();
    assert_eq!(allocate(&ctx), Ok(OpId(1)));
    let log = &ctx.active_logs()[0];
    let scope = store::scope(OpId(1), ScopePurpose::Maintenance);
    let ops = log.ops_dir().unwrap();
    fixture.fs.create_dir(&scope, &ops, 0o700).unwrap();
    for name in ["99", "0000000000900", "00000000090x", "notes.txt"] {
        fixture.write(&ops.join_name(name).unwrap(), b"x");
    }
    assert_eq!(allocate(&ctx), Ok(OpId(2)));
}

/// Covers the case: sequence files of the wrong length or checksum are rejected.
#[test]
fn sequence_files_of_the_wrong_length_or_checksum_are_rejected() {
    assert_eq!(decode(&encode(OpId(0))), Some(OpId(0)));
    assert_eq!(decode(&encode(OpId(u64::MAX))), Some(OpId(u64::MAX)));
    assert_eq!(decode(&[]), None);
    assert_eq!(decode(&[0_u8; SEQ_LEN]), None);
    let mut longer = encode(OpId(7)).to_vec();
    longer.push(0);
    assert_eq!(decode(&longer), None);
    let mut other_checksum = encode(OpId(7));
    other_checksum[SEQ_LEN - 1] ^= 0x80;
    assert_eq!(decode(&other_checksum), None);
}

/// Covers the case: unreadable rebuild sources forbid assignment.
#[test]
fn unreadable_rebuild_sources_forbid_assignment() {
    let fixture = Fixture::new();
    let ctx = fixture.ctx();
    fixture.write(&ctx.state.index().unwrap(), b"not json\n");
    assert!(matches!(allocate(&ctx), Err(Fault::Fs(_))));
    fixture.fs.fail("open_read", "seq", FsErrorKind::Io);
    assert!(matches!(allocate(&ctx), Err(Fault::Fs(_))));
}

/// Covers the case: injected faults stop assignment and keep the previous number.
#[test]
fn injected_faults_stop_assignment_and_keep_the_previous_number() {
    for (point, action) in [
        (FailPoint::SeqBefore, FailAction::Error(FsErrorKind::Io)),
        (
            FailPoint::SeqWritten,
            FailAction::Error(FsErrorKind::NoSpace),
        ),
        (FailPoint::SeqWritten, FailAction::Crash),
    ] {
        let fixture = Fixture::new();
        let mut ctx = fixture.ctx();
        assert_eq!(allocate(&ctx), Ok(OpId(1)));
        ctx.failpoints = Arc::new(SeededFailpoints::new(FailPlan::at(
            0,
            FailRule {
                point,
                n: None,
                occurrence: 0,
                action,
            },
        )));
        let expected = if action == FailAction::Crash {
            Err(Fault::Halt)
        } else {
            Err(Fault::Fs(FsError::new(
                FsErrorKind::Io,
                point.as_str(),
                None,
            )))
        };
        let result = allocate(&ctx);
        if action == FailAction::Crash {
            assert_eq!(result, expected);
        } else {
            assert!(matches!(result, Err(Fault::Fs(_))), "{point:?}");
        }
        ctx.failpoints = Arc::new(nurt_fs::failpoint::NoFailpoints);
        assert_eq!(allocate(&ctx), Ok(OpId(2)), "{point:?}");
    }
}

/// Covers the case: failed replacement removes the temporary file.
#[test]
fn failed_replacement_removes_the_temporary_file() {
    let fixture = Fixture::new();
    let ctx = fixture.ctx();
    fixture.fs.fail("rename", "seq", FsErrorKind::Io);
    assert!(allocate(&ctx).is_err());
    let names = fixture.names(ctx.state.root());
    assert!(
        names.iter().all(|name| !name.starts_with(TEMP_HINT)),
        "{names:?}"
    );
}

/// Covers the case: concurrent assignment yields unique numbers.
#[test]
fn concurrent_assignment_yields_unique_numbers() {
    let fixture = Fixture::new();
    // Eight threads queue for one lock, each holding it for a synced
    // write; the short lock timeout of the fixture is too short for that
    // queue on a loaded machine.
    let context = || {
        let mut ctx = fixture.ctx();
        ctx.settings.lock_timeout = std::time::Duration::from_secs(60);
        Arc::new(ctx)
    };
    let first = context();
    let second = context();
    let mut threads = Vec::new();
    for worker in 0..8 {
        let ctx = if worker % 2 == 0 {
            first.clone()
        } else {
            second.clone()
        };
        threads.push(std::thread::spawn(move || {
            (0..25)
                .map(|_| {
                    let _lock = ctx.lock_account().unwrap();
                    allocate(&ctx).unwrap()
                })
                .collect::<Vec<_>>()
        }));
    }
    let mut numbers: Vec<u64> = threads
        .into_iter()
        .flat_map(|thread| thread.join().unwrap())
        .map(|op| op.0)
        .collect();
    numbers.sort_unstable();
    assert_eq!(numbers, (1..=200).collect::<Vec<_>>());
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
