// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-exec/src/tests/approval.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (approval).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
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

/// A refusal names the zone, the reason and the ways to approve.
#[test]
fn the_refusal_names_the_way_to_approve() {
    let verdict = Verdict {
        reasons: vec![Reason::ElevatedRights],
    };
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
        &verdict,
    );
    assert_eq!(error.code(), ErrorCode::ApprovalRequired);
    assert_eq!(error.problem.as_deref(), Some("approval_required"));
    assert!(
        error.message.contains("(zone: approval): elevated rights"),
        "{}",
        error.message
    );
    assert!(error.message.contains("--approve"));
    assert_eq!(error.details["zone"], "approval");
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
        reasons: vec![Reason::Critical("disks.format".to_owned())],
    };
    let error = refusal("disks.format", sizes, limits, &verdict);
    assert!(
        error
            .message
            .contains("; the change cannot be undone; nothing was changed"),
        "{}",
        error.message
    );
    assert_eq!(error.details["irreversible"], true);
    {
        let verdict = Verdict {
            reasons: vec![Reason::ElevatedRights],
        };
        let error = refusal("write", sizes, limits, &verdict);
        assert!(!error.message.contains("cannot be undone"));
        assert_eq!(error.details["irreversible"], false);
    }
}

/// A reached threshold gives an entry `target_count_high` with the sum.
#[test]
fn a_reached_threshold_gives_an_entry_of_the_report() {
    let total = Extent {
        targets: 6000,
        bytes: 20,
    };
    let limits = Limits {
        targets: 5000,
        bytes: 0,
    };
    let entry = threshold_note(total, limits);
    assert_eq!(entry.code, Notable::TargetCountHigh);
    assert_eq!(entry.count, Some(6000));
    let detail = entry.detail.unwrap_or_default();
    assert!(detail.contains("threshold of 5000 targets"), "{detail}");
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
