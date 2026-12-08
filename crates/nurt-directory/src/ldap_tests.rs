// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-directory/src/ldap_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (ldap_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

fn result(rc: u32, text: &str) -> LdapResult {
    LdapResult {
        rc,
        matched: String::new(),
        text: text.to_owned(),
        refs: Vec::new(),
        ctrls: Vec::new(),
    }
}

#[test]
fn result_codes_map_to_error_codes() {
    let cases = [
        (32, ErrorCode::NotFound),
        (49, ErrorCode::Permission),
        (50, ErrorCode::Permission),
        (68, ErrorCode::Exists),
        (66, ErrorCode::InUse),
        (53, ErrorCode::StageFailed),
        (19, ErrorCode::InvalidValue),
        (4, ErrorCode::Limit),
        (81, ErrorCode::Network),
        (2, ErrorCode::StageFailed),
    ];
    for (rc, expected) in cases {
        assert_eq!(result_error(&result(rc, "")).code(), expected, "rc {rc}");
    }
}

#[test]
fn the_text_of_the_server_is_kept_and_bounded() {
    let long = "x".repeat(1_000);
    let message = result_error(&result(53, &long)).to_string();
    assert!(message.contains("LDAP result 53"));
    assert!(message.len() < 700);
    let short = result_error(&result(32, "0000208D: NameErr")).to_string();
    assert!(short.contains("0000208D: NameErr"));
}

#[test]
fn entries_keep_text_and_binary_values() {
    let mut found = SearchEntry {
        dn: "CN=a,DC=b".to_owned(),
        attrs: std::collections::HashMap::new(),
        bin_attrs: std::collections::HashMap::new(),
    };
    found
        .attrs
        .insert("sAMAccountName".to_owned(), vec!["a".to_owned()]);
    found
        .bin_attrs
        .insert("objectGUID".to_owned(), vec![vec![1, 2, 3]]);
    let entry = entry_of(found);
    assert_eq!(entry.text("samaccountname").as_deref(), Some("a"));
    assert_eq!(entry.values("objectGUID").unwrap()[0], [1, 2, 3]);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
