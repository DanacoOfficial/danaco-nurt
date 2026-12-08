// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-archive/src/zip_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (zip_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

#[test]
fn civil_dates_round_trip() {
    let cases = [
        ((1970, 1, 1), 0),
        ((2000, 2, 29), 11_016),
        ((1980, 1, 1), 3_652),
        ((2107, 12, 31), 50_402),
        ((1969, 12, 31), -1),
    ];
    for ((year, month, day), days) in cases {
        assert_eq!(
            days_from_civil(year, month, day),
            days,
            "{year}-{month}-{day}"
        );
        assert_eq!(civil_from_days(days), (year, month, day));
    }
}

#[test]
fn dos_times_convert_as_utc() {
    let instant = Instant::from_unix_seconds(1_700_000_000).unwrap();
    let dos = instant_to_dos(Some(instant));
    assert_eq!(
        (
            dos.year(),
            dos.month(),
            dos.day(),
            dos.hour(),
            dos.minute(),
            dos.second()
        ),
        (2023, 11, 14, 22, 13, 20)
    );
    assert_eq!(dos_to_instant(dos), Some(instant));
}

#[test]
fn times_outside_dos_range_use_the_earliest_time() {
    let before = Instant::from_unix_seconds(0).unwrap();
    assert_eq!(instant_to_dos(Some(before)), DateTime::default());
    assert_eq!(instant_to_dos(None), DateTime::default());
}

#[test]
fn names_compression_methods() {
    assert_eq!(method_name(CompressionMethod::Stored), "stored");
    assert_eq!(method_name(CompressionMethod::DEFLATE), "deflate");
    assert_eq!(method_name(CompressionMethod::Zstd), "zstd");
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
