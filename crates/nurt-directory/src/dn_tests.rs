// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-directory/src/dn_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (dn_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

#[test]
fn rdn_values_are_escaped_and_unescaped_symmetrically() {
    for value in [
        "plain",
        "Smith, John",
        "a+b",
        "x;y",
        "<z>",
        "q\"q",
        "back\\slash",
    ] {
        let escaped = escape_rdn_value(value);
        assert_eq!(unescape(&escaped), value, "{escaped}");
    }
    assert_eq!(escape_rdn_value(" lead"), "\\ lead");
    assert_eq!(escape_rdn_value("trail "), "trail\\ ");
    assert_eq!(escape_rdn_value(" "), "\\ ");
}

#[test]
fn filter_values_hide_the_special_characters() {
    assert_eq!(escape_filter_value("*)(uid=*"), "\\2a\\29\\28uid=\\2a");
    assert_eq!(escape_filter_pattern("*)(uid=*"), "*\\29\\28uid=*");
    assert_eq!(escape_filter_value("a\\b"), "a\\5cb");
}

#[test]
fn splitting_respects_escaped_commas() {
    let parts = split("CN=Doe\\, Jane,OU=Staff,DC=corp,DC=example").unwrap();
    assert_eq!(parts.len(), 4);
    assert_eq!(parts[0], "CN=Doe\\, Jane");
    assert!(split("").unwrap().is_empty());
    assert!(split("CN=a,").is_err());
    assert!(split("CN=a\\").is_err());
    assert!(split("=a").is_err());
}

#[test]
fn parent_and_rdn_follow_the_first_part() {
    let dn = "CN=Doe\\, Jane,OU=Staff,DC=corp";
    assert_eq!(parent(dn).unwrap(), "OU=Staff,DC=corp");
    let (attribute, value) = rdn(dn).unwrap();
    assert_eq!(attribute, "CN");
    assert_eq!(unescape(&value), "Doe, Jane");
    assert!(parent("").is_err());
}

#[test]
fn domains_and_bases_convert_both_ways() {
    let base = base_of_domain("corp.example.com.").unwrap();
    assert_eq!(base, "DC=corp,DC=example,DC=com");
    assert_eq!(domain_of(&base).unwrap(), "corp.example.com");
    assert!(base_of_domain("").is_err());
    assert!(base_of_domain("a b.com").is_err());
}

#[test]
fn containment_ignores_case_and_spaces() {
    assert!(is_within("CN=a,OU=b,DC=c", "OU=B, DC=C"));
    assert!(is_within("DC=c", "DC=c"));
    assert!(!is_within("DC=c", "OU=b,DC=c"));
}

#[test]
fn hex_escapes_decode_to_bytes() {
    assert_eq!(unescape("a\\2Cb"), "a,b");
    assert_eq!(unescape("\\c3\\a9"), "\u{e9}");
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
