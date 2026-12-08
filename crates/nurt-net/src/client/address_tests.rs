// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-net/src/client/address_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (address_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

#[test]
fn normalizes_numeric_ipv4_notations() {
    for input in ["http://2130706433/", "http://0x7f.1/", "http://0177.0.0.1/"] {
        let target = Target::parse(input).unwrap();
        assert_eq!(target.host(), "127.0.0.1", "{input}");
        assert_eq!(target.host_kind(), HostKind::Ipv4);
    }
}

#[test]
fn converts_international_names_to_punycode() {
    let target = Target::parse("https://b\u{fc}cher.example/a?b=1").unwrap();
    let host = target.host();
    assert!(
        host.starts_with("xn--") && host.ends_with(".example"),
        "{host}"
    );
    assert!(host.is_ascii());
    assert_eq!(target.host_kind(), HostKind::Name);
    assert_eq!(target.port(), 443);
}

#[test]
fn keeps_ipv6_without_brackets() {
    let target = Target::parse("http://[::ffff:127.0.0.1]:8080/").unwrap();
    assert_eq!(target.host_kind(), HostKind::Ipv6);
    assert_eq!(target.host(), "::ffff:127.0.0.1");
    assert_eq!(target.authority(), "[::ffff:127.0.0.1]:8080");
}

#[test]
fn assumes_https_without_scheme() {
    let target = Target::parse("localhost:8080/x").unwrap();
    assert!(target.scheme_assumed());
    assert_eq!(target.as_str(), "https://localhost:8080/x");
    assert_eq!(target.port(), 8080);
}

#[test]
fn rejects_control_characters_and_other_schemes() {
    let control = Target::parse("http://a.test/\r\nx").unwrap_err();
    assert_eq!(control.code(), ErrorCode::Arg);
    let ftp = Target::parse("ftp://a.test/").unwrap_err();
    assert_eq!(ftp.code(), ErrorCode::Arg);
    let long = format!("http://a.test/{}", "x".repeat(MAX_URL_CHARS));
    assert_eq!(Target::parse(&long).unwrap_err().code(), ErrorCode::Arg);
}

#[test]
fn reports_and_strips_credentials() {
    let target = Target::parse("http://user:p%40ss@a.test/").unwrap();
    assert!(target.has_userinfo());
    assert_eq!(
        target.credentials(),
        Some(("user".to_owned(), "p@ss".to_owned()))
    );
    assert_eq!(target.without_credentials().as_str(), "http://a.test/");
}

#[test]
fn displayed_address_never_carries_credentials() {
    let target = Target::parse("http://user:p%40ss@a.test:8080/x?y=1#z").unwrap();
    let shown = target.display_url();
    assert_eq!(shown, "http://a.test:8080/x?y=1#z");
    assert!(!shown.contains("user") && !shown.contains("p%40ss"));
    let plain = Target::parse("https://a.test/x").unwrap();
    assert_eq!(plain.display_url(), plain.as_str());
    let joined = target.join("/other").unwrap();
    assert_eq!(joined.display_url(), "http://a.test:8080/other");
    assert!(joined.has_userinfo());
}

#[test]
fn ipv6_literals_and_international_names_are_normalized_for_matching() {
    let target = Target::parse("http://[2001:DB8::1]:80/").unwrap();
    assert_eq!(target.host(), "2001:db8::1");
    assert_eq!(target.port(), 80);
    assert_eq!(target.as_str(), "http://[2001:db8::1]/");
    let upper = Target::parse("https://EXAMPLE.test/a").unwrap();
    assert_eq!(upper.host(), "example.test");
    assert!(
        Target::parse("https://example.test/")
            .unwrap()
            .same_origin(&upper)
    );
    let other_scheme = Target::parse("http://example.test/").unwrap();
    let secure = Target::parse("https://example.test/").unwrap();
    assert!(!other_scheme.same_origin(&secure));
}

#[test]
fn joins_relative_and_rejects_bad_locations() {
    let base = Target::parse("http://a.test/dir/page").unwrap();
    let next = base.join("../other").unwrap();
    assert_eq!(next.as_str(), "http://a.test/other");
    assert!(base.same_origin(&next));
    let error = base.join("mailto:x@a.test").unwrap_err();
    assert_eq!(error.code(), ErrorCode::Network);
    assert_eq!(error.data().problem.as_deref(), Some("bad_location"));
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
