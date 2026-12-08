// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-sys/src/admin/firewall/model_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (model_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

fn rule() -> Rule {
    Rule {
        verdict: Verdict::Allow,
        protocol: Protocol::Tcp,
        from: 8000,
        to: 8100,
        source: Some("10.0.0.0/8".to_owned()),
        direction: Direction::In,
        zone: Some("public".to_owned()),
    }
}

#[test]
fn key_round_trips() {
    let rule = rule();
    assert_eq!(rule.key(), "allow tcp 8000-8100 in 10.0.0.0/8 public");
    assert_eq!(Rule::parse_key(&rule.key()), Some(rule.clone()));
    assert_eq!(Rule::parse_key(&label_of(&rule)), Some(rule));
}

#[test]
fn key_without_optional_fields() {
    let rule = Rule {
        source: None,
        zone: None,
        from: 22,
        to: 22,
        ..rule()
    };
    assert_eq!(rule.key(), "allow tcp 22 in any -");
    assert_eq!(Rule::parse_key("allow tcp 22 in any -"), Some(rule));
}

#[test]
fn rejects_malformed_keys() {
    for key in [
        "",
        "allow tcp 22 in any",
        "allow icmp 22 in any -",
        "allow tcp 0 in any -",
        "allow tcp 9-1 in any -",
        "allow tcp 22 in 10.0.0.0/33 -",
        "allow tcp 22 in any - extra",
        "permit tcp 22 in any -",
    ] {
        assert_eq!(Rule::parse_key(key), None, "{key}");
    }
}

#[test]
fn ports_are_validated() {
    assert_eq!(parse_ports("22").unwrap(), (22, 22));
    assert_eq!(parse_ports("1-65535").unwrap(), (1, 65535));
    for text in ["0", "65536", "9-1", "a", "", "1-", "-1", "1-2-3"] {
        assert!(parse_ports(text).is_err(), "{text}");
    }
}

#[test]
fn sources_and_zones_are_validated() {
    assert!(valid_source("192.168.1.0/24"));
    assert!(valid_source("fe80::1"));
    assert!(valid_source("2001:db8::/32"));
    assert!(!valid_source("10.0.0.0/33"));
    assert!(!valid_source("example.org"));
    assert!(!valid_source("198.51.100.1; reboot"));
    assert!(valid_zone("public"));
    assert!(!valid_zone("pub lic"));
    assert!(!valid_zone("a\"b"));
}

#[test]
fn program_of_a_rule_names_every_field() {
    assert_eq!(
        rule().program("remove", Some("ufw"), None),
        "firewall.remove \"8000-8100\" protocol: tcp direction: inbound source: \"10.0.0.0/8\" zone: \"public\" action: allow backend: ufw"
    );
    assert!(
        rule()
            .program("allow", Some("nftables"), Some("nurt"))
            .ends_with("backend: nftables table: \"nurt\"")
    );
    assert_eq!(
        Rule {
            source: None,
            zone: None,
            verdict: Verdict::Deny,
            from: 22,
            to: 22,
            ..rule()
        }
        .program("deny", None, None),
        "firewall.deny \"22\" protocol: tcp direction: inbound"
    );
}

#[test]
fn selection_ignores_verdict_on_request() {
    let allow = rule();
    let deny = Rule {
        verdict: Verdict::Deny,
        ..rule()
    };
    assert!(!allow.selects(&deny, false));
    assert!(allow.selects(&deny, true));
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
