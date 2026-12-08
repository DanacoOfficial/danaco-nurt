// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-archive/src/extract_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (extract_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

fn limit_of(result: Result<(), ArchiveError>) -> Option<(LimitKind, u64, u64)> {
    match result {
        Err(ArchiveError::Limit {
            limit,
            allowed,
            actual,
        }) => Some((limit, allowed, actual)),
        _ => None,
    }
}

#[test]
fn default_limits_are_those_of_the_documentation() {
    let limits = Limits::default();
    assert_eq!(limits.max_size, 1 << 40);
    assert_eq!(limits.max_ratio, 1_000);
    assert_eq!(limits.ratio_floor, 64 << 20);
}

#[test]
fn a_small_archive_that_expands_to_three_hundred_mebibytes_is_refused() {
    let limits = Limits::default();
    let archive = 300 * 1024;
    let extracted = 300 * 1024 * 1024;
    assert_eq!(
        limit_of(limits.check(extracted, archive)),
        Some((LimitKind::Ratio, 1_000, extracted / archive))
    );
    assert_eq!(limit_of(limits.check(extracted, extracted / 1_000)), None);
}

#[test]
fn the_ratio_is_checked_only_above_the_floor_and_only_when_exceeded() {
    let limits = Limits {
        max_size: 1_000,
        max_ratio: 10,
        ratio_floor: 100,
    };
    assert_eq!(limit_of(limits.check(100, 1)), None);
    assert_eq!(limit_of(limits.check(101, 10)), None);
    assert_eq!(
        limit_of(limits.check(111, 10)),
        Some((LimitKind::Ratio, 10, 11))
    );
    assert_eq!(
        limit_of(limits.check(500, 0)),
        Some((LimitKind::Ratio, 10, 500))
    );
}

#[test]
fn the_size_limit_applies_below_the_ratio_floor_too() {
    let limits = Limits {
        max_size: 1_000,
        max_ratio: 10,
        ratio_floor: 1_000_000,
    };
    assert_eq!(limit_of(limits.check(1_000, 1)), None);
    assert_eq!(
        limit_of(limits.check(1_001, 1_000_000)),
        Some((LimitKind::Size, 1_000, 1_001))
    );
}

#[test]
fn the_default_ratio_floor_lets_a_small_archive_of_repeated_data_pass() {
    let limits = Limits::default();
    assert_eq!(limit_of(limits.check(limits.ratio_floor, 1)), None);
    assert_eq!(
        limit_of(limits.check(limits.ratio_floor + 1, 1)),
        Some((LimitKind::Ratio, 1_000, limits.ratio_floor + 1))
    );
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
