// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-git-ops/src/pull/errors_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (errors_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use nurt_contracts::record::GitRefStatus;

use super::*;

fn call() -> PullCall {
    PullCall::new("/work/repo", None, None)
}

#[test]
fn quotes_text_literals() {
    assert_eq!(quote("plain"), "\"plain\"");
    assert_eq!(quote("a\"b\\c\nd\te"), "\"a\\\"b\\\\c\\nd\\te\"");
}

#[test]
fn writes_calls_with_given_parameters_only() {
    assert_eq!(call().text(None), "git.pull \"/work/repo\"");
    let full = PullCall::new("/work/repo", Some("up"), Some("dev"));
    assert_eq!(
        full.text(Some(PullMode::Rebase)),
        "git.pull \"/work/repo\" remote: \"up\" branch: \"dev\" mode: rebase"
    );
}

#[test]
fn offers_merge_and_rebase_for_diverged_histories() {
    let error = diverged(&call());
    assert_eq!(error.code, ErrorCode::GitNonFastForward);
    assert_eq!(error.problem.as_deref(), Some("diverged"));
    assert_eq!(
        error.fix,
        [
            "git.pull \"/work/repo\" mode: merge",
            "git.pull \"/work/repo\" mode: rebase"
        ]
    );
    let refused = not_fast_forward(&call());
    assert_eq!(refused.problem.as_deref(), Some("not_fast_forward"));
    assert_eq!(refused.fix.len(), 2);
}

#[test]
fn suggests_the_branch_of_the_same_name_without_upstream() {
    let error = no_upstream(&call(), "feature", "origin");
    assert_eq!(error.code, ErrorCode::GitRef);
    assert_eq!(error.problem.as_deref(), Some("no_upstream"));
    assert_eq!(
        error.fix,
        ["git.pull \"/work/repo\" remote: \"origin\" branch: \"feature\""]
    );
    let other = no_branch_for_remote(&call(), "other", "main");
    assert_eq!(other.problem.as_deref(), Some("branch_required"));
    assert_eq!(
        other.fix,
        ["git.pull \"/work/repo\" remote: \"other\" branch: \"main\""]
    );
}

#[test]
fn limits_the_path_sample() {
    let paths: Vec<String> = (0..25).map(|index| format!("f{index}.txt")).collect();
    let error = unmerged_files(&call(), &paths);
    assert_eq!(error.sample.len(), SAMPLE_LIMIT);
    assert_eq!(error.details["total"], serde_json::json!(25));
    assert_eq!(error.code, ErrorCode::GitInProgress);
    assert!(!error.next_steps.is_empty());
}

#[test]
fn describes_blocking_changes_before_a_rebase() {
    let staged = uncommitted_changes(&call(), true, &["a.txt".to_owned()]);
    assert_eq!(staged.code, ErrorCode::GitDirty);
    assert_eq!(staged.problem.as_deref(), Some("staged_changes"));
    assert_eq!(staged.details["kind"], serde_json::json!("staged"));
    assert_eq!(staged.fix[0], "git.stash \"/work/repo\" action: push");
    let unstaged = uncommitted_changes(&call(), false, &[]);
    assert_eq!(unstaged.problem.as_deref(), Some("unstaged_changes"));
    assert_eq!(unstaged.stage(), Some(Stage::Plan));
}

#[test]
fn offers_ways_out_of_unfinished_operations() {
    assert_eq!(merge_in_progress(&call()).fix.len(), 2);
    assert_eq!(
        rebase_in_progress(&call()).fix[1],
        "git.rebase \"/work/repo\" action: abort"
    );
    let invalid = invalid_config(&call(), "pull.ff", "maybe", &[PullMode::FastForwardOnly]);
    assert_eq!(invalid.found.as_deref(), Some("maybe"));
    assert_eq!(
        invalid.fix,
        ["git.pull \"/work/repo\" mode: fast_forward_only"]
    );
}

#[test]
fn reports_missing_candidates() {
    let error = no_merge_candidates(&call(), &["dev".to_owned()]);
    assert_eq!(error.sample, ["dev"]);
    assert_eq!(
        upstream_gone(&call(), "refs/heads/rel").found.as_deref(),
        Some("refs/heads/rel")
    );
    assert_eq!(
        detached_head(&call()).problem.as_deref(),
        Some("detached_head")
    );
    assert_eq!(
        multiple_heads(&call(), "rebase onto").problem.as_deref(),
        Some("multiple_heads")
    );
}

#[test]
fn reports_integrations_that_are_not_available() {
    let octopus = octopus_merge(&call());
    assert_eq!(octopus.code, ErrorCode::GitUnsupported);
    assert_eq!(octopus.problem.as_deref(), Some("octopus_merge"));
    let rebase = rebase_unavailable(&call());
    assert_eq!(rebase.problem.as_deref(), Some("rebase_unavailable"));
    assert_eq!(rebase.fix, ["git.pull \"/work/repo\" mode: merge"]);
}

#[test]
fn keeps_the_transfer_in_errors_after_it() {
    let update = GitRefUpdate {
        reference: "refs/remotes/origin/main".to_owned(),
        status: GitRefStatus::Updated,
        remote: "origin".to_owned(),
        old: Some("1".repeat(40)),
        new: Some("2".repeat(40)),
        ..GitRefUpdate::default()
    };
    let error = after_transfer(diverged(&call()), &[update]);
    assert!(error.effect_applied);
    assert_eq!(error.stage(), Some(Stage::Apply));
    assert_eq!(
        error.details["ref_updates"][0]["status"],
        serde_json::json!("updated")
    );
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
