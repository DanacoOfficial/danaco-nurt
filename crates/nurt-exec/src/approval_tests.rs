// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-exec/src/approval_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (approval_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use nurt_contracts::record::ChangeAction;
use nurt_contracts::value::Size;

use super::*;

fn change(before: Option<u64>, after: Option<u64>) -> Change {
    let mut change = Change::new("/data/a.txt", ChangeAction::Modify);
    change.size_before = before.map(Size::from_bytes);
    change.size_after = after.map(Size::from_bytes);
    change
}

#[test]
fn the_extent_counts_targets_and_the_larger_size_of_each() {
    let changes = [
        change(Some(10), Some(50)),
        change(Some(70), Some(20)),
        change(None, None),
    ];
    assert_eq!(
        extent(&changes),
        Extent {
            targets: 3,
            bytes: 120
        }
    );
}

#[test]
fn no_changes_have_no_extent() {
    assert_eq!(
        extent(&[]),
        Extent {
            targets: 0,
            bytes: 0
        }
    );
}

#[test]
fn the_policy_reads_true_and_false_values_in_any_case() {
    for text in ["1", "true", "TRUE", " yes "] {
        assert_eq!(ApprovalPolicy::parse(text), Some(ApprovalPolicy::Granted));
    }
    for text in ["0", "false", "No"] {
        assert_eq!(ApprovalPolicy::parse(text), Some(ApprovalPolicy::Required));
    }
    for text in ["", "2", "on", "bulk"] {
        assert_eq!(ApprovalPolicy::parse(text), None, "{text}");
    }
}

#[test]
fn the_refusal_names_the_way_to_approve() {
    let error = refusal(
        "remove",
        Sizes {
            total: Extent {
                targets: 6000,
                bytes: 3 << 30,
            },
            own: Extent {
                targets: 10,
                bytes: 20,
            },
        },
        Limits {
            targets: 5000,
            bytes: 0,
        },
        true,
        None,
    );
    assert_eq!(error.code(), ErrorCode::ApprovalRequired);
    assert_eq!(error.problem.as_deref(), Some("approval_required"));
    assert!(error.message.contains("(zone: free)"), "{}", error.message);
    assert!(
        error
            .message
            .contains("from 5000 targets a change needs approval")
    );
    assert!(error.message.contains("--approve"));
    assert_eq!(error.details["zone"], "free");
    assert_eq!(error.details["approve"]["env"]["NURT_APPROVE"], "1");
    assert_eq!(error.details["approve"]["option"]["approve"], true);
    assert_eq!(error.details["approve"]["flag"], "--approve");
    assert_eq!(error.details["targets"], 6000);
    assert_eq!(error.details["effect_targets"], 10);
    assert_eq!(error.details["irreversible"], false);
    assert!(!error.message.contains("cannot be undone"));
}

#[test]
fn the_refusal_of_an_irreversible_effect_says_that_it_cannot_be_undone() {
    let sizes = Sizes {
        total: Extent {
            targets: 1,
            bytes: 0,
        },
        own: Extent {
            targets: 1,
            bytes: 0,
        },
    };
    let limits = Limits {
        targets: 0,
        bytes: 0,
    };
    let verdict = Verdict {
        reasons: vec![Reason::ExternalEffect, Reason::IrreversibleEffect],
        outside: 0,
    };
    let error = refusal("run", sizes, limits, false, Some(&verdict));
    assert!(
        error
            .message
            .contains("; the change cannot be undone; nothing was changed"),
        "{}",
        error.message
    );
    assert_eq!(error.details["irreversible"], true);
    for reason in [
        Reason::ExternalEffect,
        Reason::ElevatedRights,
        Reason::OutsidePath("/data/x".to_owned()),
    ] {
        let verdict = Verdict {
            reasons: vec![reason],
            outside: 1,
        };
        let error = refusal("write", sizes, limits, false, Some(&verdict));
        assert!(!error.message.contains("cannot be undone"));
        assert_eq!(error.details["irreversible"], false);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
