// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-shcompat/src/runtime/builtins/tests/mod.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::{
    is_array_assignment, is_special, lookup, names, parse_flags, split_assignment, split_reference,
};
use crate::dialect::Dialect;

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| (*s).to_owned()).collect()
}

#[test]
fn finds_builtins_by_dialect() {
    assert!(lookup("echo", Dialect::Sh).is_some());
    assert!(lookup("declare", Dialect::Sh).is_none());
    assert!(lookup("declare", Dialect::Bash).is_some());
    assert!(lookup("nonesuch", Dialect::Bash).is_none());
    assert!(is_special("exit", Dialect::Sh));
    assert!(!is_special("echo", Dialect::Sh));
    assert!(names(Dialect::Bash).len() > names(Dialect::Sh).len());
}

#[test]
fn parses_option_letters() {
    let args = strings(&["-ab", "-c", "word", "-d"]);
    let (flags, rest) = parse_flags(&args, "abc").unwrap();
    assert_eq!(flags, ['a', 'b', 'c']);
    assert_eq!(rest, ["word", "-d"]);
    let args = strings(&["--", "-a"]);
    let (flags, rest) = parse_flags(&args, "a").unwrap();
    assert!(flags.is_empty());
    assert_eq!(rest, ["-a"]);
    assert_eq!(parse_flags(&strings(&["-z"]), "ab"), Err('z'));
    let args = strings(&["-"]);
    assert_eq!(parse_flags(&args, "a").unwrap().1, ["-"]);
}

#[test]
fn splits_assignments_and_references() {
    assert_eq!(split_assignment("a=1"), ("a", false, Some("1")));
    assert_eq!(split_assignment("a+=1"), ("a", true, Some("1")));
    assert_eq!(split_assignment("a"), ("a", false, None));
    assert_eq!(split_assignment("a=b=c"), ("a", false, Some("b=c")));
    assert_eq!(split_reference("a[1]"), ("a", Some("1")));
    assert_eq!(split_reference("a"), ("a", None));
    assert!(is_array_assignment("a=(1 2)"));
    assert!(!is_array_assignment("a=1"));
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
