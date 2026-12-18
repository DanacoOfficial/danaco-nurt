// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-sys/src/admin/firewall/tests/nftables.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (nftables).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

const RULESET: &str = r#"{"nftables":[
      {"metainfo":{"version":"1.0.9"}},
      {"table":{"family":"inet","name":"nurt","handle":1}},
      {"chain":{"family":"inet","table":"nurt","name":"input","handle":1,"type":"filter","hook":"input","prio":0,"policy":"accept"}},
      {"chain":{"family":"inet","table":"filter","name":"output","handle":2,"type":"filter","hook":"output","prio":0,"policy":"accept"}},
      {"rule":{"family":"inet","table":"nurt","chain":"input","handle":4,"comment":"nurt:allow tcp 22 in any -","expr":[{"match":{"op":"==","left":{"payload":{"protocol":"tcp","field":"dport"}},"right":22}},{"accept":null}]}},
      {"rule":{"family":"inet","table":"filter","chain":"output","handle":7,"expr":[{"match":{"op":"==","left":{"payload":{"protocol":"ip","field":"daddr"}},"right":{"prefix":{"addr":"198.51.100.0","len":24}}}},{"match":{"op":"==","left":{"payload":{"protocol":"udp","field":"dport"}},"right":{"range":[5000,5010]}}},{"drop":null}]}},
      {"rule":{"family":"inet","table":"filter","chain":"output","handle":8,"expr":[{"counter":{"packets":0,"bytes":0}},{"accept":null}]}}
    ]}"#;

#[test]
fn parses_managed_and_foreign_rules() {
    let rules = parse_ruleset(RULESET).unwrap();
    assert_eq!(rules.len(), 3);
    assert!(rules[0].listed.managed);
    assert_eq!(rules[0].handle, 4);
    assert_eq!(
        rules[0].listed.rule.as_ref().unwrap().key(),
        "allow tcp 22 in any -"
    );
    let foreign = rules[1].listed.rule.as_ref().unwrap();
    assert_eq!(foreign.key(), "deny udp 5000-5010 out 198.51.100.0/24 -");
    assert!(!rules[1].listed.managed);
    assert_eq!(rules[2].listed.rule, None);
}

#[test]
fn rules_with_other_conditions_are_not_read_as_plain_rules() {
    let ruleset = r#"{"nftables":[
          {"chain":{"family":"inet","table":"filter","name":"input","handle":1,"hook":"input"}},
          {"rule":{"family":"inet","table":"filter","chain":"input","handle":2,"expr":[{"match":{"op":"!=","left":{"payload":{"protocol":"tcp","field":"dport"}},"right":22}},{"accept":null}]}},
          {"rule":{"family":"inet","table":"filter","chain":"input","handle":3,"expr":[{"match":{"op":"==","left":{"meta":{"key":"iifname"}},"right":"lo"}},{"match":{"op":"==","left":{"payload":{"protocol":"tcp","field":"dport"}},"right":80}},{"accept":null}]}}
        ]}"#;
    let rules = parse_ruleset(ruleset).unwrap();
    assert_eq!(rules.len(), 2);
    assert_eq!(rules[0].listed.rule, None);
    assert_eq!(rules[1].listed.rule, None);
}

/// Covers the case: a table that holds only accepting filter chains is told
/// apart from one with a chain that drops, with a set, or with no chain.
#[test]
fn a_table_of_accepting_chains_is_recognised() {
    assert!(holds_only_accepting_chains(RULESET, "nurt"));
    assert!(holds_only_accepting_chains(RULESET, "filter"));
    assert!(!holds_only_accepting_chains(RULESET, "absent"));
    let dropping = RULESET.replace("\"policy\":\"accept\"", "\"policy\":\"drop\"");
    assert!(!holds_only_accepting_chains(&dropping, "nurt"));
    let with_set = RULESET.replace(
        "{\"metainfo\":{\"version\":\"1.0.9\"}},",
        "{\"set\":{\"family\":\"inet\",\"table\":\"nurt\",\"name\":\"allowed\"}},",
    );
    assert!(!holds_only_accepting_chains(&with_set, "nurt"));
    assert!(!holds_only_accepting_chains("table inet nurt {", "nurt"));
}

#[test]
fn rejects_text_that_is_not_json() {
    assert_eq!(
        parse_ruleset("table inet nurt {").unwrap_err().code(),
        ErrorCode::StageFailed
    );
}

#[test]
fn expression_carries_the_key_as_comment() {
    let rule = Rule::parse_key("deny udp 53 out 2001:db8::/32 -").unwrap();
    assert_eq!(
        Nftables::expression(&rule).join(" "),
        "ip6 daddr 2001:db8::/32 udp dport 53 drop comment \"nurt:deny udp 53 out 2001:db8::/32 -\""
    );
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
