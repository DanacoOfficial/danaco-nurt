// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-contracts::report::tree_note_tests
// Responsibility:   Tests of report.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

/// Covers the case: counts survive a round trip through the notes.
#[test]
fn counts_survive_a_round_trip_through_the_notes() {
    let mut flags = vec!["recursive".to_owned()];
    flags.extend(tree_flags(4, 2));
    assert_eq!(tree_counts(&flags), Some((4, 2)));
    assert!(flags.iter().any(|flag| flag == FLAG_DIRECTORY));
}

/// Covers the case: notes without counts or with damaged counts give none.
#[test]
fn notes_without_counts_or_with_damaged_counts_give_none() {
    assert_eq!(tree_counts(&[]), None);
    assert_eq!(tree_counts(&["recursive".to_owned()]), None);
    let damaged = vec![
        "files_inside=x".to_owned(),
        "directories_inside=1".to_owned(),
    ];
    assert_eq!(tree_counts(&damaged), None);
    assert_eq!(tree_counts(&["files_inside=3".to_owned()]), None);
}

/// Covers the case: zero counts are kept.
#[test]
fn zero_counts_are_kept() {
    assert_eq!(tree_counts(&tree_flags(0, 0)), Some((0, 0)));
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
