// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-correct/src/lexical/rules_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (rules_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use super::*;

#[test]
fn table_entries_are_built_from_their_fields() {
    for info in &RULES {
        let built = rule(
            info.id,
            info.class,
            info.summary,
            info.example_from,
            info.example_to,
        );
        assert_eq!(
            (
                built.id,
                built.class,
                built.summary,
                built.example_from,
                built.example_to
            ),
            (
                info.id,
                info.class,
                info.summary,
                info.example_from,
                info.example_to
            )
        );
    }
}

#[test]
fn rules_are_listed_in_identifier_order() {
    for (index, rule) in Rule::ALL.iter().enumerate() {
        assert_eq!(rule.id(), format!("L{:02}", index + 1));
        assert_eq!(*rule as usize, index);
    }
}

#[test]
fn class_counts_match_the_rule_table() {
    let count = |class| RULES.iter().filter(|info| info.class == class).count();
    assert_eq!(count(Certain), 12);
    assert_eq!(count(Structural), 6);
    assert_eq!(count(Fuzzy), 3);
    assert_eq!(count(Probable), 4);
}

#[test]
fn classes_follow_the_rule_table() {
    let expected = "FFCCFCCPPSSSCSSCCCCCCSCPP";
    let actual: String = Rule::ALL.iter().map(|rule| rule.class().as_str()).collect();
    assert_eq!(actual, expected);
}

#[test]
fn records_are_numbered_in_order() {
    let at = TextPosition {
        line: 1,
        column: 1,
        length: Some(1),
    };
    let mut corrections = vec![
        Rule::L13.record(at, "|", "|>", CorrectionKind::Pipe),
        Rule::L07.record(at, "'a'", "\"a\"", CorrectionKind::Quote),
    ];
    number_corrections(&mut corrections);
    assert_eq!(corrections[0].id, "C1");
    assert_eq!(corrections[1].id, "C2");
    assert_eq!(corrections[1].class, Certain);
    assert_eq!(corrections[0].rule.to_string(), "L13");
    assert!(
        Rule::ALL
            .iter()
            .all(|rule| rule.rule_id().to_string() == rule.id())
    );
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
