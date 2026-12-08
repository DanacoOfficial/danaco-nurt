// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-syslog/src/journald/mapping_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (mapping_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

fn field(name: &str, value: &[u8]) -> Field {
    Field {
        name: name.to_owned(),
        value: value.to_vec(),
        truncated: false,
    }
}

fn entry() -> EntryObject {
    EntryObject {
        offset: 0,
        seqnum: 3,
        realtime: 1_500,
        monotonic: 0,
        boot_id: Id128::new([0xab; 16]),
        xor_hash: 0,
        items: Vec::new(),
    }
}

fn origin() -> Origin {
    Origin {
        file_id: Id128::new([1; 16]),
        seqnum_id: Id128::new([2; 16]),
    }
}

fn map(fields: Vec<Field>) -> LogEvent {
    to_event(origin(), &entry(), fields, &LogLimits::default())
}

#[test]
fn maps_common_fields() {
    let event = map(vec![
        field("MESSAGE", b"started"),
        field("PRIORITY", b"3"),
        field("SYSLOG_IDENTIFIER", b"sshd"),
        field("_SYSTEMD_UNIT", b"ssh.service"),
        field("_PID", b"42"),
        field("TID", b"43"),
        field("_UID", b"0"),
        field("_HOSTNAME", b"host"),
        field("MESSAGE_ID", b"0123456789abcdef0123456789abcdef"),
        field("_TRANSPORT", b"syslog"),
    ]);
    assert_eq!(event.message, "started");
    assert_eq!(event.priority, 3);
    assert_eq!(event.source, "sshd");
    assert_eq!(event.unit.as_deref(), Some("ssh.service"));
    assert_eq!((event.pid, event.tid), (Some(42), Some(43)));
    assert_eq!(event.user.as_deref(), Some("0"));
    assert_eq!(event.host.as_deref(), Some("host"));
    assert_eq!(event.time.as_unix_nanos(), 1_500_000);
    assert_eq!(
        event.boot_id.as_deref(),
        Some("abababababababababababababababab")
    );
    let names: Vec<_> = event.fields.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(
        names,
        [
            "PRIORITY",
            "SYSLOG_IDENTIFIER",
            "_SYSTEMD_UNIT",
            "TID",
            "_UID",
            "_TRANSPORT"
        ]
    );
    assert!(event.cursor.to_string().starts_with("v1:j:0101"));
}

#[test]
fn source_falls_back_in_order() {
    assert_eq!(map(vec![field("_COMM", b"cron")]).source, "cron");
    assert_eq!(map(vec![field("_EXE", b"/usr/sbin/cron")]).source, "cron");
    assert_eq!(map(vec![field("_TRANSPORT", b"kernel")]).source, "kernel");
    assert_eq!(map(Vec::new()).source, "unknown");
}

#[test]
fn an_empty_identifier_stays_the_source_as_journalctl_shows_it() {
    let event = map(vec![
        field("SYSLOG_IDENTIFIER", b""),
        field("_COMM", b"cron"),
    ]);
    assert_eq!(event.source, "");
}

#[test]
fn logs_level_maps_priority() {
    assert_eq!(map(vec![field("PRIORITY", b"0")]).priority, 0);
    assert_eq!(map(vec![field("PRIORITY", b"9")]).priority, 6);
    assert_eq!(map(vec![field("PRIORITY", b"x")]).priority, 6);
    assert_eq!(map(Vec::new()).priority, 6);
}

#[test]
fn unit_prefers_the_unit_an_event_is_about() {
    let manager = map(vec![
        field("_PID", b"1"),
        field("_SYSTEMD_UNIT", b"init.scope"),
        field("UNIT", b"cron.service"),
    ]);
    assert_eq!(manager.unit.as_deref(), Some("cron.service"));
    let user_manager = map(vec![
        field("_SYSTEMD_UNIT", b"user@1000.service"),
        field("USER_UNIT", b"app.service"),
    ]);
    assert_eq!(user_manager.unit.as_deref(), Some("app.service"));
    let user_unit = map(vec![
        field("_SYSTEMD_UNIT", b"user@1000.service"),
        field("_SYSTEMD_USER_UNIT", b"music.service"),
    ]);
    assert_eq!(user_unit.unit.as_deref(), Some("music.service"));
    assert_eq!(map(Vec::new()).unit, None);
}

#[test]
fn binary_message_is_decoded_lossily() {
    let event = map(vec![field("MESSAGE", b"a\xffb")]);
    assert_eq!(event.message, "a\u{fffd}b");
    assert!(event.flags.lossy);
}

#[test]
fn truncated_payload_marks_event() {
    let mut long = field("MESSAGE", b"abc");
    long.truncated = true;
    assert!(map(vec![long]).flags.truncated);
}

#[test]
fn splits_payloads_at_first_equals_sign() {
    let payload = |bytes: &[u8]| Payload {
        bytes: bytes.to_vec(),
        truncated: false,
    };
    let split = Field::split(payload(b"A=b=c")).unwrap();
    assert_eq!(
        (split.name.as_str(), split.value.as_slice()),
        ("A", b"b=c".as_slice())
    );
    assert!(Field::split(payload(b"=x")).is_none());
    assert!(Field::split(payload(b"novalue")).is_none());
}

#[test]
fn normalizes_unit_names_like_journalctl() {
    let normalize = |text: &str| {
        normalize_unit(&NameMatch::parse(text).unwrap())
            .unwrap()
            .as_str()
            .to_owned()
    };
    assert_eq!(normalize("ssh"), "ssh.service");
    assert_eq!(normalize("ssh.socket"), "ssh.socket");
    assert_eq!(normalize("ssh*"), "ssh*");
}

#[test]
fn suggests_similar_names() {
    assert!(similar("sshd.service", "ssh.service"));
    assert!(similar("cron", "crond.service"));
    assert!(!similar("cron", "dbus.service"));
    assert_eq!(exe_name(b"/usr/bin/env"), b"env");
    assert_eq!(exe_name(b"env"), b"env");
}

#[test]
fn names_without_a_prefix_on_a_character_boundary_are_not_similar() {
    assert!(!similar("\u{e9}\u{e9}.service", "\u{e0}\u{e0}.service"));
    assert!(similar("caf\u{e9}", "caf\u{e9}.service"));
    assert!(!similar("ab", "ba"));
    assert!(similar("abcx", "abcd"));
}

#[test]
fn source_of_an_executable_path_ends_at_the_last_separator() {
    assert_eq!(exe_name(b"/usr/bin/"), b"");
    assert_eq!(exe_name(b""), b"");
    assert_eq!(exe_name(b"/"), b"");
}

#[test]
fn priority_outside_zero_to_seven_or_with_signs_gives_info() {
    let values: [&[u8]; 5] = [b"8", b"-1", b"+3x", b"", b"256"];
    for value in values {
        assert_eq!(map(vec![field("PRIORITY", value)]).priority, 6, "{value:?}");
    }
    assert_eq!(map(vec![field("PRIORITY", b"7")]).priority, 7);
}

#[test]
fn pid_that_is_not_a_number_is_absent() {
    let event = map(vec![field("_PID", b"12x"), field("TID", b"-5")]);
    assert_eq!((event.pid, event.tid), (None, None));
}

#[test]
fn fields_keep_their_order_and_repeated_names() {
    let event = map(vec![
        field("A", b"1"),
        field("MESSAGE", b"m"),
        field("A", b"2"),
        field("_BOOT_ID", b"x"),
    ]);
    assert_eq!(
        event.fields,
        [
            ("A".to_owned(), "1".to_owned()),
            ("A".to_owned(), "2".to_owned())
        ]
    );
}

#[test]
fn unit_names_with_a_known_suffix_are_not_extended() {
    for name in ["a.slice", "b.timer", "c.scope", "d.swap"] {
        let unit = normalize_unit(&NameMatch::parse(name).unwrap()).unwrap();
        assert_eq!(unit.as_str(), name);
    }
    let plain = normalize_unit(&NameMatch::parse("a.b").unwrap()).unwrap();
    assert_eq!(plain.as_str(), "a.b.service");
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
