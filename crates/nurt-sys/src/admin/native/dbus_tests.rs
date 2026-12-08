// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-sys/src/admin/native/dbus_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (dbus_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

fn texts(items: &[&str]) -> Vec<String> {
    items.iter().map(|item| (*item).to_owned()).collect()
}

#[test]
fn servers_are_sent_with_their_family() {
    let wire = servers_to_wire(&texts(&["1.1.1.1", "2606:4700:4700::1111"])).expect("servers");
    assert_eq!(wire[0], (2, vec![1, 1, 1, 1]));
    assert_eq!(wire[1].0, 10);
    assert_eq!(wire[1].1.len(), 16);
    assert_eq!(wire[1].1[0], 0x26);
    assert!(servers_to_wire(&[]).expect("no servers").is_empty());
}

#[test]
fn a_name_is_not_a_server() {
    let reason = servers_to_wire(&texts(&["1.1.1.1", "dns.example"])).expect_err("an error");
    assert!(reason.contains("dns.example"), "{reason}");
}

#[test]
fn a_tilde_marks_a_routing_only_domain() {
    assert_eq!(
        domains_to_wire(&texts(&["example.org", "~corp.example"])),
        vec![
            ("example.org".to_owned(), false),
            ("corp.example".to_owned(), true)
        ]
    );
    assert!(domains_to_wire(&[]).is_empty());
}

#[test]
fn a_server_of_the_property_becomes_text() {
    assert_eq!(server_text(2, &[9, 9, 9, 9]).as_deref(), Some("9.9.9.9"));
    let mut address = vec![0u8; 16];
    address[0] = 0xfd;
    address[15] = 1;
    assert_eq!(server_text(10, &address).as_deref(), Some("fd00::1"));
    assert_eq!(server_text(2, &[1, 2, 3]), None);
    assert_eq!(server_text(0, &[]), None);
}

#[test]
fn a_shutdown_is_scheduled_in_whole_minutes_from_now() {
    let now = UNIX_EPOCH + Duration::from_secs(1_000);
    assert_eq!(schedule_microseconds(now, 0), Some(1_000_000_000));
    assert_eq!(
        schedule_microseconds(now, 5),
        Some(1_000_000_000 + 300_000_000)
    );
    assert_eq!(schedule_microseconds(now, u64::MAX), None);
    assert_eq!(
        schedule_microseconds(UNIX_EPOCH - Duration::from_secs(1), 1),
        None
    );
}

#[test]
fn a_missing_service_is_unavailable_and_a_refusal_is_denied() {
    let absent = classify(
        "org.freedesktop.DBus.Error.ServiceUnknown",
        "",
        "SetLinkDNS",
    );
    assert!(matches!(absent, NativeError::Unavailable(_)), "{absent:?}");
    let unowned = classify("org.freedesktop.DBus.Error.NameHasNoOwner", "", "GetLink");
    assert!(
        matches!(unowned, NativeError::Unavailable(_)),
        "{unowned:?}"
    );
    let refused = classify(
        "org.freedesktop.DBus.Error.InteractiveAuthorizationRequired",
        "Interactive authentication required.",
        "SetNTP",
    );
    match refused {
        NativeError::Denied(message) => assert!(message.contains("SetNTP"), "{message}"),
        other => panic!("unexpected {other:?}"),
    }
}

#[test]
fn another_error_of_the_service_is_a_failure_with_its_message() {
    let other = classify(
        "org.freedesktop.DBus.Error.InvalidArgs",
        "Invalid time zone",
        "SetTimezone",
    );
    match other {
        NativeError::Failed(error) => {
            assert_eq!(error.code(), ErrorCode::StageFailed);
            assert!(error.data().message.contains("Invalid time zone"));
        }
        unexpected => panic!("unexpected {unexpected:?}"),
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
