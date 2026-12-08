// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-trash/src/pin_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (pin_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use std::time::Duration;

use nurt_contracts::env::WallTime;
use nurt_contracts::error::ErrorCode;
use nurt_contracts::journal::{EntryState, OpId, PinRequest};

use super::{PinSet, pin_with as pin};
use crate::undo::testkit::{TestJournal, volume};

fn request(ids: &[u64], release: bool, until: Option<Duration>) -> PinRequest {
    PinRequest {
        ids: ids.iter().map(|&n| OpId(n)).collect(),
        release,
        until,
    }
}

#[test]
fn pin_file_round_trips_and_detects_damage() {
    let mut pins = PinSet::default();
    pins.pin(OpId(3), WallTime::from_unix_nanos(10));
    pins.pin(OpId(9), WallTime::from_unix_nanos(20));
    let bytes = pins.to_bytes().unwrap();
    assert_eq!(PinSet::parse(&bytes).unwrap(), pins);
    let text = String::from_utf8(bytes).unwrap();
    let tampered = text.replace("\"until\":20", "\"until\":21");
    assert_eq!(
        PinSet::parse(tampered.as_bytes()).unwrap_err().code,
        ErrorCode::Io
    );
    let future = text.replace("\"v\":1", "\"v\":2");
    assert!(PinSet::parse(future.as_bytes()).is_err());
    assert!(PinSet::parse(b"[]").is_err());
}

#[test]
fn pin_set_prunes_ended_pins_and_merges_by_latest_end() {
    let mut first = PinSet::default();
    first.pin(OpId(1), WallTime::from_unix_nanos(5));
    first.pin(OpId(2), WallTime::from_unix_nanos(50));
    let mut second = PinSet::default();
    second.pin(OpId(2), WallTime::from_unix_nanos(80));
    first.merge(&second);
    assert!(first.is_pinned(OpId(2), WallTime::from_unix_nanos(70)));
    first.prune(WallTime::from_unix_nanos(5));
    assert!(!first.is_pinned(OpId(1), WallTime::from_unix_nanos(0)));
}

#[test]
fn pin_writes_pin_files_outside_the_manifest() {
    let journal = TestJournal::new();
    journal.op(None).create("/home/user/a", b"a").commit();
    let manifest = journal.entry(OpId(1)).manifest_hash;
    let seq = journal.seq();
    let outcome = pin(&journal, &request(&[1], false, None)).unwrap();
    assert_eq!(outcome.changed, [OpId(1)]);
    assert!(outcome.not_available.is_empty());
    assert_eq!(journal.entry(OpId(1)).manifest_hash, manifest);
    assert_eq!(journal.seq(), seq);
    assert!(
        journal
            .pins_of(&volume(1))
            .is_pinned(OpId(1), journal.now_time())
    );
}

#[test]
fn pin_uses_requested_duration_or_configured_default() {
    let journal = TestJournal::new();
    journal.op(None).create("/home/user/a", b"a").commit();
    journal.op(None).create("/home/user/b", b"b").commit();
    pin(
        &journal,
        &request(&[1], false, Some(Duration::from_mins(1))),
    )
    .unwrap();
    pin(&journal, &request(&[2], false, None)).unwrap();
    journal.advance(Duration::from_secs(61));
    let pins = journal.pins_of(&volume(1));
    assert!(!pins.is_pinned(OpId(1), journal.now_time()));
    assert!(pins.is_pinned(OpId(2), journal.now_time()));
    journal.advance(Duration::from_hours(24));
    assert!(
        !journal
            .pins_of(&volume(1))
            .is_pinned(OpId(2), journal.now_time())
    );
}

#[test]
fn pin_protects_from_step_limit_until_release_expires_entry() {
    let journal = TestJournal::new();
    journal.op(None).create("/home/user/a", b"a").commit();
    pin(&journal, &request(&[1], false, None)).unwrap();
    for n in 0..3 {
        journal
            .op(None)
            .create(&format!("/home/user/n{n}"), b"n")
            .commit();
    }
    journal.set_step_limit(2);
    journal.sweep();
    assert_eq!(journal.entry(OpId(1)).state, EntryState::Committed);
    let outcome = pin(&journal, &request(&[1], true, None)).unwrap();
    assert_eq!(outcome.changed, [OpId(1)]);
    assert_eq!(outcome.expired, [OpId(1)]);
    assert_eq!(journal.entry(OpId(1)).state, EntryState::Expired);
}

#[test]
fn pin_release_reports_only_released_entries_that_expired() {
    let journal = TestJournal::new();
    journal.op(None).create("/home/user/a", b"a").commit();
    journal.op(None).create("/home/user/b", b"b").commit();
    journal.op(None).create("/home/user/c", b"c").commit();
    pin(&journal, &request(&[1, 3], false, None)).unwrap();
    for n in 0..2 {
        journal
            .op(None)
            .create(&format!("/home/user/n{n}"), b"n")
            .commit();
    }
    journal.set_step_limit(3);
    let outcome = pin(&journal, &request(&[1, 3], true, None)).unwrap();
    assert_eq!(outcome.changed, [OpId(1), OpId(3)]);
    assert_eq!(outcome.expired, [OpId(1)]);
    assert_eq!(journal.entry(OpId(2)).state, EntryState::Expired);
    assert_eq!(journal.entry(OpId(3)).state, EntryState::Committed);
}

#[test]
fn pin_without_release_expires_nothing() {
    let journal = TestJournal::new();
    journal.op(None).create("/home/user/a", b"a").commit();
    journal.op(None).create("/home/user/b", b"b").commit();
    journal.set_step_limit(1);
    let outcome = pin(&journal, &request(&[1], false, None)).unwrap();
    assert!(outcome.expired.is_empty());
    assert_eq!(journal.entry(OpId(1)).state, EntryState::Committed);
}

#[test]
fn pin_reports_unavailable_entries() {
    let journal = TestJournal::new();
    journal.op(None).create("/home/user/a", b"a").commit();
    journal.op(None).create("/home/user/b", b"b").commit();
    journal.op(None).create("/home/user/c", b"c").commit();
    journal.expire(OpId(1));
    journal.set_state(OpId(2), EntryState::Undone);
    let outcome = pin(&journal, &request(&[1, 2, 3, 3, 9], false, None)).unwrap();
    assert_eq!(outcome.changed, [OpId(3)]);
    assert_eq!(outcome.not_available, [OpId(1), OpId(2), OpId(9)]);
}

#[test]
fn pin_marks_every_volume_of_a_multi_volume_entry() {
    let journal = TestJournal::new();
    journal
        .op(None)
        .create("/home/user/a", b"a")
        .on_volumes(&[1, 2])
        .commit();
    pin(&journal, &request(&[1], false, None)).unwrap();
    let now = journal.now_time();
    assert!(journal.pins_of(&volume(1)).is_pinned(OpId(1), now));
    assert!(journal.pins_of(&volume(2)).is_pinned(OpId(1), now));
    pin(&journal, &request(&[1], true, None)).unwrap();
    assert!(!journal.pins_of(&volume(2)).is_pinned(OpId(1), now));
}

#[test]
fn pin_ends_exactly_at_its_end_time() {
    let mut pins = PinSet::default();
    pins.pin(OpId(1), WallTime::from_unix_nanos(10));
    assert!(pins.is_pinned(OpId(1), WallTime::from_unix_nanos(9)));
    assert!(!pins.is_pinned(OpId(1), WallTime::from_unix_nanos(10)));
    assert!(!pins.is_pinned(OpId(2), WallTime::from_unix_nanos(0)));
    pins.prune(WallTime::from_unix_nanos(9));
    assert!(pins.is_pinned(OpId(1), WallTime::from_unix_nanos(9)));
    pins.prune(WallTime::from_unix_nanos(10));
    assert_eq!(pins, PinSet::default());
}

#[test]
fn pinning_again_replaces_the_pin_and_releasing_an_unpinned_entry_changes_nothing() {
    let mut pins = PinSet::default();
    pins.pin(OpId(3), WallTime::from_unix_nanos(100));
    pins.pin(OpId(3), WallTime::from_unix_nanos(50));
    assert!(!pins.is_pinned(OpId(3), WallTime::from_unix_nanos(50)));
    assert!(pins.is_pinned(OpId(3), WallTime::from_unix_nanos(49)));
    pins.release(OpId(9));
    assert!(pins.is_pinned(OpId(3), WallTime::from_unix_nanos(49)));
    pins.release(OpId(3));
    assert_eq!(pins, PinSet::default());
}

#[test]
fn empty_pin_files_round_trip_and_damaged_ones_are_rejected() {
    let empty = PinSet::default();
    assert_eq!(PinSet::parse(&empty.to_bytes().unwrap()).unwrap(), empty);
    for damaged in [
        &b""[..],
        b"\xff\xfe",
        b"{}",
        b"null",
        b"{\"v\":1,\"crc32\":0,\"pins\":[],\"extra\":1}",
        b"{\"v\":1,\"crc32\":0,\"pins\":[{\"op\":1}]}",
        b"{\"v\":-1,\"crc32\":0,\"pins\":[]}",
    ] {
        assert_eq!(
            PinSet::parse(damaged).unwrap_err().code,
            ErrorCode::Io,
            "{damaged:?}"
        );
    }
}

#[test]
fn merge_with_an_empty_set_and_of_disjoint_entries_keeps_every_pin() {
    let mut first = PinSet::default();
    first.pin(OpId(1), WallTime::from_unix_nanos(10));
    let mut second = PinSet::default();
    second.pin(OpId(2), WallTime::from_unix_nanos(20));
    first.merge(&PinSet::default());
    first.merge(&second);
    assert!(first.is_pinned(OpId(1), WallTime::from_unix_nanos(0)));
    assert!(first.is_pinned(OpId(2), WallTime::from_unix_nanos(19)));
    let mut earlier = PinSet::default();
    earlier.pin(OpId(2), WallTime::from_unix_nanos(5));
    first.merge(&earlier);
    assert!(first.is_pinned(OpId(2), WallTime::from_unix_nanos(19)));
}

#[test]
fn pinning_nothing_or_releasing_unknown_entries_changes_and_expires_nothing() {
    let journal = TestJournal::new();
    journal.op(None).create("/home/user/a", b"a").commit();
    let nothing = pin(&journal, &request(&[], false, None)).unwrap();
    assert!(nothing.changed.is_empty());
    assert!(nothing.not_available.is_empty());
    assert!(nothing.expired.is_empty());
    let unknown = pin(&journal, &request(&[9, 9], true, None)).unwrap();
    assert!(unknown.changed.is_empty());
    assert_eq!(unknown.not_available, [OpId(9)]);
    assert!(unknown.expired.is_empty());
}

#[test]
fn releasing_a_pin_stops_the_protection_at_once() {
    let journal = TestJournal::new();
    journal.op(None).create("/home/user/a", b"a").commit();
    pin(&journal, &request(&[1], false, None)).unwrap();
    let outcome = pin(&journal, &request(&[1], true, None)).unwrap();
    assert_eq!(outcome.changed, [OpId(1)]);
    assert!(outcome.expired.is_empty());
    assert!(
        !journal
            .pins_of(&volume(1))
            .is_pinned(OpId(1), journal.now_time())
    );
    let again = pin(&journal, &request(&[1], true, None)).unwrap();
    assert_eq!(again.changed, [OpId(1)]);
}

#[test]
fn pin_results_carry_no_end_of_pin() {
    let journal = TestJournal::new();
    journal.op(None).create("/home/user/a", b"a").commit();
    let outcome = pin(&journal, &request(&[1], false, None)).unwrap();
    let json = serde_json::to_value(&outcome).unwrap();
    let mut fields: Vec<&str> = json
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    fields.sort_unstable();
    assert_eq!(fields, ["changed", "expired", "not_available"]);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
