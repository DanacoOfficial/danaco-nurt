// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-net/src/check_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (check_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

fn class(text: &str) -> &'static str {
    classify(text.parse().unwrap()).class
}

#[test]
fn description_of_an_address_with_credentials_does_not_repeat_them() {
    let context = nurt_testkit::ctx::TestContext::new();
    let ctx = context.ctx();
    let facts = RequestFacts {
        stage: 0,
        command: "http.request".to_owned(),
        deferred: false,
        method: "get".to_owned(),
        address: AddressFact::Fixed("https://user:secret@example.test/a".to_owned()),
        follow_redirects: true,
        max_redirects: 10,
        retries: 0,
        proxy: ProxyChoice::None,
        pins: Pins::new(),
        verify_tls: true,
        header_names: Vec::new(),
        body: "none".to_owned(),
        save: None,
        cache: "bypass".to_owned(),
    };
    let described = describe(&facts, ctx.host(), None, None).unwrap();
    assert!(!format!("{:?}", described.entry).contains("secret"));
    let target = described.target.unwrap();
    assert_eq!(target.url.as_deref(), Some("https://example.test/a"));
}

#[test]
fn classifies_ipv4_special_ranges() {
    let cases = [
        ("0.0.0.0", "unspecified"),
        ("0.1.2.3", "reserved"),
        ("10.0.0.5", "private"),
        ("100.64.1.1", "shared"),
        ("127.0.0.1", "loopback"),
        ("169.254.169.254", "link_local"),
        ("172.31.255.255", "private"),
        ("172.32.0.1", "public"),
        ("192.0.0.8", "ietf_protocol"),
        ("192.0.2.1", "documentation"),
        ("192.168.1.1", "private"),
        ("198.19.0.1", "benchmarking"),
        ("224.0.0.1", "multicast"),
        ("250.0.0.1", "reserved"),
        ("255.255.255.255", "broadcast"),
        ("8.8.8.8", "public"),
    ];
    for (ip, expected) in cases {
        assert_eq!(class(ip), expected, "{ip}");
    }
}

#[test]
fn classifies_ipv6_special_ranges() {
    let cases = [
        ("::", "unspecified"),
        ("::1", "loopback"),
        ("100::1", "discard"),
        ("2001:2::1", "benchmarking"),
        ("2001:db8::1", "documentation"),
        ("2001:10::1", "ietf_protocol"),
        ("fd00::1", "unique_local"),
        ("fe80::1", "link_local"),
        ("ff02::1", "multicast"),
        ("fec0::1", "reserved"),
        ("3fff::1", "documentation"),
        ("5f00::1", "reserved"),
        ("2606:4700::1", "public"),
    ];
    for (ip, expected) in cases {
        assert_eq!(class(ip), expected, "{ip}");
    }
}

#[test]
fn classifies_more_ipv4_special_ranges() {
    for ip in ["192.31.196.1", "192.52.193.1", "192.175.48.1"] {
        assert_eq!(class(ip), "ietf_protocol", "{ip}");
    }
}

#[test]
fn reports_the_ipv4_address_of_less_common_ipv6_forms() {
    let cases = [
        (
            "::127.0.0.1",
            "ipv4_compatible",
            Ipv4Addr::LOCALHOST,
            "loopback",
        ),
        (
            "::a00:5",
            "ipv4_compatible",
            Ipv4Addr::new(10, 0, 0, 5),
            "private",
        ),
        (
            "::ffff:0:a9fe:a9fe",
            "ipv4_translated",
            Ipv4Addr::new(169, 254, 169, 254),
            "link_local",
        ),
        (
            "64:ff9b:1:0:0:a:0:0",
            "ipv4_translated",
            Ipv4Addr::new(0, 0, 0, 0),
            "unspecified",
        ),
    ];
    for (text, class, address, address_class) in cases {
        let found = classify(text.parse().unwrap());
        assert_eq!(found.class, class, "{text}");
        assert_eq!(found.embedded, Some((address, address_class)), "{text}");
    }
    // 64:ff9b:1::/48 spreads the IPv4 address over two parts of the
    // address, around the reserved octet.
    let local = classify("64:ff9b:1:c0a8:0:a:0:0".parse().unwrap());
    assert_eq!(local.class, "ipv4_translated");
    assert_eq!(local.embedded.map(|e| e.1), Some("private"));
}

#[test]
fn reports_embedded_ipv4_addresses() {
    let nat64 = classify("64:ff9b::a00:5".parse().unwrap());
    assert_eq!(nat64.class, "ipv4_translated");
    assert_eq!(
        nat64.embedded,
        Some((Ipv4Addr::new(10, 0, 0, 5), "private"))
    );
    let six_to_four = classify("2002:7f00:1::1".parse().unwrap());
    assert_eq!(six_to_four.embedded.map(|e| e.1), Some("loopback"));
    let teredo = classify("2001:0:4136:e378:8000:63bf:3fff:fdd2".parse().unwrap());
    assert_eq!(teredo.class, "teredo");
    assert_eq!(
        teredo.embedded.map(|e| e.0),
        Some(Ipv4Addr::new(192, 0, 2, 45))
    );
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
