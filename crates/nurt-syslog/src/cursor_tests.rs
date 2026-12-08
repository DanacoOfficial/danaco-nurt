// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-syslog/src/cursor_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (cursor_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

fn journal_cursor() -> Cursor {
    Cursor::Journal {
        file_id: Id128::new([0xab; 16]),
        seqnum_id: Id128::new([0x01; 16]),
        seqnum: 42,
        realtime: 1_700_000_000_000_000,
    }
}

#[test]
fn journal_cursor_round_trips_through_text() {
    let cursor = journal_cursor();
    let text = cursor.to_string();
    assert_eq!(
        text,
        "v1:j:abababababababababababababababab:01010101010101010101010101010101:42:1700000000000000"
    );
    assert_eq!(text.parse::<Cursor>().unwrap(), cursor);
}

#[test]
fn event_log_cursor_keeps_channel_with_separators() {
    let cursor = Cursor::EventLog {
        channel: "Microsoft-Windows-Test/Operational".to_owned(),
        record_id: 7,
    };
    let text = cursor.to_string();
    assert_eq!(text, "v1:w:Microsoft-Windows-Test/Operational:7");
    assert_eq!(text.parse::<Cursor>().unwrap(), cursor);
    let colon = "v1:w:a:b:9".parse::<Cursor>().unwrap();
    assert_eq!(
        colon,
        Cursor::EventLog {
            channel: "a:b".to_owned(),
            record_id: 9
        }
    );
}

#[test]
fn unified_cursor_round_trips_with_negative_time() {
    let cursor = Cursor::Unified {
        nanos: -5,
        pid: 1,
        tid: 2,
        digest: 0xdead_beef,
    };
    let text = cursor.to_string();
    assert_eq!(text, "v1:m:-5:1:2:00000000deadbeef");
    assert_eq!(text.parse::<Cursor>().unwrap(), cursor);
    assert_eq!(cursor.time(), Some(Instant::from_unix_nanos(-5)));
}

#[test]
fn unified_cursor_with_a_plus_sign_in_the_time_is_rejected() {
    assert!("v1:m:+1:1:2:00000000deadbeef".parse::<Cursor>().is_err());
    assert!("v1:m:1:1:2:00000000deadbeef".parse::<Cursor>().is_ok());
    assert!("v1:m:-1:1:2:00000000deadbeef".parse::<Cursor>().is_ok());
}

#[test]
fn rejects_malformed_cursors() {
    for text in [
        "",
        "v2:j:x",
        "v1",
        "v1:x:1",
        "v1:j:00:00:1:1",
        "v1:j:abababababababababababababababab:01010101010101010101010101010101:42",
        "v1:j:abababababababababababababababab:01010101010101010101010101010101:42:1:9",
        "v1:j:abababababababababababababababab:01010101010101010101010101010101:-1:1",
        "v1:j:zzababababababababababababababab:01010101010101010101010101010101:1:1",
        "v1:w::5",
        "v1:w:System:",
        "v1:w:System",
        "v1:m:1:2:3",
        "v1:m:1:2:3:xyz",
        "v1:m:x:2:3:00000000deadbeef",
        "v1:m:1:2:3:00000000deadbeef:1",
    ] {
        assert!(text.parse::<Cursor>().is_err(), "accepted {text:?}");
    }
}

#[test]
fn parse_param_reports_invalid_value() {
    let error = Cursor::parse_param("nonsense").unwrap_err();
    assert_eq!(error.code(), ErrorCode::InvalidValue);
    assert!(error.to_string().contains("not a log cursor"));
}

#[test]
fn journal_admission_uses_sequence_numbers_in_same_space() {
    let cursor = journal_cursor();
    let space = Id128::new([0x01; 16]);
    assert_eq!(
        cursor.admits_journal(&space, 41, u64::MAX),
        Some(Resume::Exact)
    );
    assert_eq!(cursor.admits_journal(&space, 42, 0), None);
    assert_eq!(cursor.admits_journal(&space, 43, 0), None);
}

#[test]
fn journal_admission_falls_back_to_time_in_other_space() {
    let cursor = journal_cursor();
    let other = Id128::new([0x02; 16]);
    assert_eq!(
        cursor.admits_journal(&other, 1, 1_699_999_999_999_999),
        Some(Resume::Approximate)
    );
    assert_eq!(
        cursor.admits_journal(&other, 1, 1_700_000_000_000_000),
        None
    );
}

#[test]
fn foreign_cursor_admits_no_journal_entry() {
    let cursor = Cursor::EventLog {
        channel: "System".to_owned(),
        record_id: 1,
    };
    assert_eq!(cursor.admits_journal(&Id128::default(), 0, 0), None);
    assert_eq!(cursor.time(), None);
}

#[test]
fn journal_time_overflow_gives_no_time() {
    let cursor = Cursor::Journal {
        file_id: Id128::default(),
        seqnum_id: Id128::default(),
        seqnum: 1,
        realtime: u64::MAX,
    };
    assert_eq!(cursor.time(), None);
}

#[test]
fn id_rejects_wrong_length_and_digits() {
    assert!("abc".parse::<Id128>().is_err());
    assert!("g0000000000000000000000000000000".parse::<Id128>().is_err());
    assert!(Id128::default().is_zero());
    assert!(!Id128::new([1; 16]).is_zero());
}

#[test]
fn id_accepts_upper_case_digits_and_prints_lower_case() {
    let id: Id128 = "ABCDEF00112233445566778899aabbcc".parse().unwrap();
    assert_eq!(id.to_string(), "abcdef00112233445566778899aabbcc");
    assert!(
        "\u{e9}0000000000000000000000000000000"
            .parse::<Id128>()
            .is_err()
    );
    assert!(" 0000000000000000000000000000000".parse::<Id128>().is_err());
}

#[test]
fn journal_cursor_keeps_the_largest_numbers() {
    let text = format!("v1:j:{0}:{0}:{1}:{1}", "00".repeat(16), u64::MAX);
    let cursor = text.parse::<Cursor>().unwrap();
    assert_eq!(cursor.to_string(), text);
    assert_eq!(cursor.time(), None);
    let over = format!("v1:j:{0}:{0}:{1}0:1", "00".repeat(16), u64::MAX);
    assert!(over.parse::<Cursor>().is_err());
}

#[test]
fn unified_cursor_keeps_the_extreme_times() {
    for nanos in [i64::MIN, i64::MAX] {
        let text = format!("v1:m:{nanos}:0:0:0000000000000000");
        let cursor = text.parse::<Cursor>().unwrap();
        assert_eq!(cursor.to_string(), text);
        assert_eq!(cursor.time(), Some(Instant::from_unix_nanos(nanos)));
    }
    assert!(
        "v1:m:9223372036854775808:0:0:0000000000000000"
            .parse::<Cursor>()
            .is_err()
    );
}

#[test]
fn event_log_cursor_rejects_signs_and_spaces_in_the_record_number() {
    for text in [
        "v1:w:System:+1",
        "v1:w:System:-1",
        "v1:w:System: 1",
        "v1:w:System:1 ",
    ] {
        assert!(text.parse::<Cursor>().is_err(), "accepted {text:?}");
    }
    let channel = "v1:w:Microsoft-Windows-X/Operational:18446744073709551615";
    assert!(channel.parse::<Cursor>().is_ok());
    assert!(
        "v1:w:System:18446744073709551616"
            .parse::<Cursor>()
            .is_err()
    );
}

#[test]
fn parse_param_keeps_the_text_it_was_given() {
    let error = Cursor::parse_param("v1:j:zz").unwrap_err();
    assert_eq!(error.found.as_deref(), Some("v1:j:zz"));
}

#[test]
fn journal_entries_of_another_store_cursor_are_not_admitted() {
    let cursor = Cursor::Unified {
        nanos: 1,
        pid: 1,
        tid: 1,
        digest: 1,
    };
    assert_eq!(cursor.admits_journal(&Id128::default(), 0, 0), None);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
