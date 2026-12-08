// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-ps-cmdlets/src/values_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (values_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::{double_text, has_wildcard, unescape_wildcard, wildcard_match};

#[test]
fn wildcards_match_whole_names_without_case() {
    assert!(wildcard_match("*.txt", "A.TXT"));
    assert!(wildcard_match("[a-c]?.md", "b1.md"));
    assert!(!wildcard_match("[a-c]?.md", "d1.md"));
    assert!(!wildcard_match("*.txt", "a.txt.bak"));
    assert!(wildcard_match("a`*b", "a*b"));
    assert!(!wildcard_match("a`*b", "axb"));
    assert!(wildcard_match("file[0-9]", "file7"));
}

#[test]
fn wildcard_detection_and_unescaping() {
    assert!(has_wildcard("a*"));
    assert!(has_wildcard("a[0]"));
    assert!(!has_wildcard("a`*"));
    assert!(!has_wildcard("plain"));
    assert_eq!(unescape_wildcard("a`*b`[1`]"), "a*b[1]");
}

#[test]
fn doubles_print_as_net_does() {
    assert_eq!(double_text(2.0), "2");
    assert_eq!(double_text(1.5), "1.5");
    assert_eq!(double_text(f64::NAN), "NaN");
    assert_eq!(double_text(f64::INFINITY), "Infinity");
    assert_eq!(double_text(1e15), "1E+15");
    assert_eq!(double_text(0.00001), "1E-05");
    assert_eq!(double_text(-2.5), "-2.5");
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
