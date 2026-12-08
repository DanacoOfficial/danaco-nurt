// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-testkit/src/clock_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (clock_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use std::time::Duration;

use nurt_contracts::env::{Clock, WallTime};
use nurt_contracts::stage::{CancelReason, CancelToken};

use super::{DEFAULT_BOOT, DEFAULT_START, VirtualClock};

/// Central European rules as a POSIX TZ string: standard time UTC+1,
/// summer time from the last Sunday of March 02:00 to the last Sunday of
/// October 03:00.
const CENTRAL_EUROPE: &str = "CET-1CEST,M3.5.0,M10.5.0/3";

#[test]
fn starts_at_the_default_instant() {
    let clock = VirtualClock::new();
    assert_eq!(clock.now(), DEFAULT_START);
    assert_eq!(clock.monotonic(), Duration::ZERO);
    assert_eq!(clock.stamp().boot.0, DEFAULT_BOOT);
}

#[test]
fn advance_moves_all_readings() {
    let clock = VirtualClock::new();
    clock.advance(Duration::from_millis(1_500));
    let stamp = clock.stamp();
    assert_eq!(
        stamp.wall.saturating_since(DEFAULT_START),
        Duration::from_millis(1_500)
    );
    assert_eq!(stamp.since_boot_with_suspend, Duration::from_millis(1_500));
    assert_eq!(stamp.since_boot_active, Duration::from_millis(1_500));
    assert_eq!(clock.monotonic(), Duration::from_millis(1_500));
}

#[test]
fn wall_time_may_move_backwards_while_monotonic_does_not() {
    let clock = VirtualClock::new();
    clock.advance(Duration::from_secs(10));
    clock.set_wall(WallTime::UNIX_EPOCH);
    assert_eq!(clock.now(), WallTime::UNIX_EPOCH);
    assert_eq!(clock.monotonic(), Duration::from_secs(10));
}

#[test]
fn wall_jumps_leave_monotonic_time_alone() {
    let clock = VirtualClock::new();
    clock.jump_wall_back(Duration::from_secs(3_600));
    assert_eq!(
        DEFAULT_START.saturating_since(clock.now()),
        Duration::from_secs(3_600)
    );
    clock.jump_wall_forward(Duration::from_secs(7_200));
    assert_eq!(
        clock.now().saturating_since(DEFAULT_START),
        Duration::from_secs(3_600)
    );
    assert_eq!(clock.monotonic(), Duration::ZERO);
}

#[test]
fn local_time_follows_daylight_saving_transitions() {
    let clock = VirtualClock::new();
    clock
        .set_local("2026-03-29T01:59:00", CENTRAL_EUROPE)
        .unwrap();
    assert!(
        clock
            .local(CENTRAL_EUROPE)
            .unwrap()
            .starts_with("2026-03-29T01:59:00")
    );
    clock.advance(Duration::from_secs(120));
    assert!(
        clock
            .local(CENTRAL_EUROPE)
            .unwrap()
            .starts_with("2026-03-29T03:01:00")
    );
    assert_eq!(clock.monotonic(), Duration::from_secs(120));
}

#[test]
fn local_time_rejects_unknown_zones_and_bad_times() {
    let clock = VirtualClock::new();
    assert!(clock.local("not a zone").is_err());
    let error = clock.set_local("yesterday", CENTRAL_EUROPE).unwrap_err();
    assert_eq!(error.input, "yesterday");
    assert!(error.to_string().contains("yesterday"));
}

#[test]
fn suspend_skips_the_running_time_reading() {
    let clock = VirtualClock::new();
    clock.advance(Duration::from_secs(1));
    clock.suspend(Duration::from_secs(100));
    let stamp = clock.stamp();
    assert_eq!(stamp.since_boot_with_suspend, Duration::from_secs(101));
    assert_eq!(stamp.since_boot_active, Duration::from_secs(1));
    assert_eq!(clock.monotonic(), Duration::from_secs(101));
}

#[test]
fn reboot_restarts_readings_since_boot() {
    let clock = VirtualClock::new();
    clock.advance(Duration::from_secs(30));
    clock.reboot(Duration::from_secs(5));
    let stamp = clock.stamp();
    assert_eq!(stamp.boot.0, "boot-2");
    assert_eq!(clock.boot().0, "boot-2");
    assert_eq!(stamp.since_boot_with_suspend, Duration::ZERO);
    assert_eq!(stamp.since_boot_active, Duration::ZERO);
    assert_eq!(clock.monotonic(), Duration::from_secs(35));
    assert_eq!(
        stamp.wall.saturating_since(DEFAULT_START),
        Duration::from_secs(35)
    );
}

#[test]
fn sleep_advances_and_records() {
    let clock = VirtualClock::new();
    let cancel = CancelToken::new();
    assert_eq!(clock.sleep(Duration::from_secs(3), &cancel), Ok(()));
    assert_eq!(clock.sleep(Duration::from_secs(4), &cancel), Ok(()));
    assert_eq!(clock.monotonic(), Duration::from_secs(7));
    assert_eq!(
        clock.sleeps(),
        vec![Duration::from_secs(3), Duration::from_secs(4)]
    );
}

#[test]
fn sleep_fails_when_cancelled() {
    let clock = VirtualClock::new();
    let cancel = CancelToken::new();
    cancel.cancel(CancelReason::Timeout);
    assert_eq!(
        clock.sleep(Duration::from_secs(3), &cancel),
        Err(CancelReason::Timeout)
    );
    assert_eq!(clock.monotonic(), Duration::ZERO);
    assert!(clock.sleeps().is_empty());
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
