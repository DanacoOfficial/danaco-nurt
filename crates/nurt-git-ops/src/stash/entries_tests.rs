// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-git-ops/src/stash/entries_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (entries_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

#[test]
fn branch_is_read_from_both_message_forms() {
    assert_eq!(
        branch_of("WIP on main: 1234567 subject").as_deref(),
        Some("main")
    );
    assert_eq!(branch_of("On topic/x: message").as_deref(), Some("topic/x"));
    assert_eq!(branch_of("WIP on (no branch): 1234567 s"), None);
    assert_eq!(branch_of("something else"), None);
}

#[test]
fn reflog_lines_keep_their_bytes_and_expose_time_and_message() {
    let line = format!(
        "{} {} Zażółć <z> x> 1700000000 +0100\tWIP on main: abc zażółć\n",
        "1".repeat(40),
        "2".repeat(40)
    );
    let entries = parse_reflog(line.as_bytes());
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].seconds(), Some(1_700_000_000));
    assert_eq!(entries[0].message(), "WIP on main: abc zażółć");
    assert_eq!(entries[0].to_line(), line.into_bytes());
}

#[test]
fn reflog_parser_skips_lines_that_are_not_entries() {
    let valid = format!("{} {} A <a> 1 +0000\tm\n", "1".repeat(40), "2".repeat(40));
    let text = format!("garbage\nnot-hex not-hex rest\n{valid}\n");
    assert_eq!(parse_reflog(text.as_bytes()).len(), 1);
    let entry = ReflogEntry {
        old: ObjectId::null(gix::hash::Kind::Sha1),
        new: ObjectId::null(gix::hash::Kind::Sha1),
        rest: BString::default(),
    };
    assert_eq!(entry.message(), "");
    assert_eq!(entry.seconds(), None);
}

#[test]
fn positions_accept_reflog_and_number_forms() {
    assert_eq!(position_of(None), Some(0));
    assert_eq!(position_of(Some("stash@{2}")), Some(2));
    assert_eq!(position_of(Some("3")), Some(3));
    assert_eq!(position_of(Some("main~1")), None);
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
