// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           crates/nurt-git/src/tag/command_tests.rs
// Responsibility:   Holds the unit tests of the module next to it, so that the source file stays short (command_tests).
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.8, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

use nurt_contracts::record::{GitEffect, GitTag, GitTagKind};
use nurt_contracts::stage::{ArgValue, StageData};
use nurt_contracts::value::Value;

use super::*;
use crate::branch::test_repo::TestRepo;
use crate::testutil::test_ctx;

fn args(repo: &TestRepo, pairs: &[(&str, &str)]) -> BoundArgs {
    let root = repo
        .git_dir()
        .parent()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    let mut args = BoundArgs::new(COMMAND).with("repo", ArgValue::Value(Value::Path(root)), false);
    for (name, value) in pairs {
        args.insert(
            *name,
            ArgValue::Value(Value::Text((*value).to_owned())),
            false,
        );
    }
    args
}

fn records(output: StageOutput<'_>) -> Vec<Record> {
    match output.data {
        StageData::Records(stream) => stream.map(|record| record.unwrap()).collect(),
        other => panic!("expected records, got {other:?}"),
    }
}

fn run(repo: &TestRepo, bound: &BoundArgs) -> Record {
    let ctx = test_ctx();
    repo.apply(|tx| {
        let effect = GitTagCommand.plan(bound, StageInput::none(), &ctx)?;
        Ok(records(GitTagCommand.apply(bound, effect, tx, &ctx)?.output).remove(0))
    })
    .unwrap()
}

#[test]
fn create_list_and_delete_through_the_stage() {
    let repo = TestRepo::new();
    let head = repo.commit("first");
    let created = run(&repo, &args(&repo, &[("name", "v1"), ("message", "one")]));
    let created = GitTag::try_from(created).unwrap();
    assert_eq!(created.kind, GitTagKind::Annotated);
    let ctx = test_ctx();
    let plain = args(&repo, &[]);
    let listed = GitTagCommand
        .execute(&plain, StageInput::none(), &ctx)
        .unwrap();
    let mut listed = records(listed);
    assert_eq!(listed.len(), 1);
    let listed = GitTag::try_from(listed.remove(0)).unwrap();
    assert_eq!(listed.target, head.to_string());
    let deleted = run(&repo, &args(&repo, &[("delete", "v1")]));
    let deleted = GitEffect::try_from(deleted).unwrap();
    assert_eq!(deleted.state, GitEffectState::Completed);
    assert!(!repo.path("refs/tags/v1").exists());
}

#[test]
fn name_and_delete_are_exclusive_and_reads_reject_changes() {
    let repo = TestRepo::new();
    repo.commit("first");
    let ctx = test_ctx();
    let both = args(&repo, &[("name", "a"), ("delete", "b")]);
    let error = GitTagCommand
        .plan(&both, StageInput::none(), &ctx)
        .unwrap_err();
    assert_eq!(error.problem.as_deref(), Some("param_conflict"));
    let error = GitTagCommand
        .execute(&both, StageInput::none(), &ctx)
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::StageFailed);
    let error = GitTagCommand
        .plan(&args(&repo, &[]), StageInput::none(), &ctx)
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::StageFailed);
}

#[test]
fn action_selects_create_and_delete_with_name() {
    let repo = TestRepo::new();
    repo.commit("first");
    let created = run(
        &repo,
        &args(
            &repo,
            &[("action", "create"), ("name", "v1"), ("message", "one")],
        ),
    );
    assert_eq!(
        GitTag::try_from(created).unwrap().kind,
        GitTagKind::Annotated
    );
    assert!(repo.path("refs/tags/v1").exists());
    let deleted = run(&repo, &args(&repo, &[("action", "delete"), ("name", "v1")]));
    let deleted = GitEffect::try_from(deleted).unwrap();
    assert_eq!(deleted.state, GitEffectState::Completed);
    assert!(!repo.path("refs/tags/v1").exists());
}

fn resolve(repo: &TestRepo, pairs: &[(&str, &str)]) -> Result<Request> {
    request(&args(repo, pairs))
}

#[test]
fn new_and_previous_forms_of_a_create_resolve_to_the_same_request() {
    let repo = TestRepo::new();
    assert!(matches!(resolve(&repo, &[]), Ok(Request::List)));
    assert!(matches!(
        resolve(&repo, &[("action", "list")]),
        Ok(Request::List)
    ));
    for pairs in [
        &[("name", "a")][..],
        &[("action", "create"), ("name", "a")][..],
    ] {
        assert!(matches!(
            resolve(&repo, pairs),
            Ok(Request::Create(name)) if name == "a"
        ));
    }
}

#[test]
fn new_and_previous_forms_of_a_delete_resolve_to_the_same_request() {
    let repo = TestRepo::new();
    let resolve = |pairs: &[(&str, &str)]| resolve(&repo, pairs);
    assert!(matches!(
        resolve(&[("delete", "a")]),
        Ok(Request::Delete(name)) if name == "a"
    ));
    for pairs in [
        &[("action", "delete"), ("name", "a")][..],
        &[("action", "delete"), ("delete", "a")][..],
        &[("action", "delete"), ("name", "a"), ("delete", "a")][..],
    ] {
        assert!(matches!(
            resolve(pairs),
            Ok(Request::Delete(name)) if name == "a"
        ));
    }
}

#[test]
fn contradicting_forms_are_a_conflict() {
    let repo = TestRepo::new();
    repo.commit("first");
    let ctx = test_ctx();
    for pairs in [
        &[("action", "create"), ("name", "a"), ("delete", "b")][..],
        &[("action", "delete"), ("name", "a"), ("delete", "b")][..],
        &[("action", "list"), ("name", "a")][..],
        &[("action", "list"), ("delete", "a")][..],
    ] {
        let error = GitTagCommand
            .plan(&args(&repo, pairs), StageInput::none(), &ctx)
            .unwrap_err();
        assert_eq!(error.problem.as_deref(), Some("param_conflict"));
    }
    for action in ["create", "delete"] {
        let error = GitTagCommand
            .plan(
                &args(&repo, &[("action", action)]),
                StageInput::none(),
                &ctx,
            )
            .unwrap_err();
        assert_eq!(error.code, ErrorCode::MissingParam);
        assert_eq!(error.problem.as_deref(), Some("missing_name"));
    }
    let error = GitTagCommand
        .execute(
            &args(&repo, &[("action", "delete"), ("name", "a")]),
            StageInput::none(),
            &ctx,
        )
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::StageFailed);
}

#[test]
fn sign_without_a_message_is_rejected() {
    let repo = TestRepo::new();
    repo.commit("first");
    let ctx = test_ctx();
    let mut bound = args(&repo, &[("name", "s1")]);
    bound.insert("sign", ArgValue::Value(Value::Bool(true)), false);
    let error = GitTagCommand
        .plan(&bound, StageInput::none(), &ctx)
        .unwrap_err();
    assert_eq!(error.problem.as_deref(), Some("missing_message"));
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
