// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-git::tag::command
// Responsibility:   Executor implementation of `git.tag`.
// Dependencies:     bstr, nurt_contracts, nurt_git_transport
// Author:           Danaco Official
// Version:          0.1.5, 2026-11-30
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Executor implementation of `git.tag`.

use std::sync::Arc;

use bstr::ByteSlice;
use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::journal::MutationTx;
use nurt_contracts::record::GitEffectState;
use nurt_contracts::stage::{
    BoundArgs, EffectOutcome, EffectPlan, EffectStage, ExecCtx, InputKinds, ReadStage,
    RecordStream, StageDescriptor, StageImpl, StageInput, StageOutput,
};
use nurt_contracts::value::Record;
use nurt_git_transport::sign::{ProgramSigner, Signer, SigningConfig};

use super::{NewTag, TagPlan, TagSigning, list, plan_create, plan_delete};
use crate::branch::command::{effect_record, open_repo, wrong_plan};
use crate::checkpoint::args;
use crate::checkpoint::support::committer;

/// Name of the command in the catalog.
const COMMAND: &str = "git.tag";

/// Default revision of a new tag.
const DEFAULT_REVISION: &str = "HEAD";

/// Values of the parameter `action`.
const LIST: &str = "list";
const CREATE: &str = "create";
const DELETE: &str = "delete";

/// Implementation of `git.tag` for the executor.
///
/// `action: list`, the default, runs as a read stage and returns `git_tag`
/// records; `action: create` with `name` creates a tag and returns its
/// `git_tag` record, and `action: delete` with `name` returns one `effect`
/// record. Without `action`, the previous forms still select the action:
/// `name` alone creates a tag and `delete` deletes one. Both forms together
/// are accepted when they mean the same and fail with the problem
/// `param_conflict` when they differ.
#[derive(Debug, Clone, Copy, Default)]
pub struct GitTagCommand;

/// Action of a call and the tag it applies to.
enum Request {
    List,
    Create(String),
    Delete(String),
}

fn conflict(message: &str) -> Error {
    Error::new(ErrorCode::Arg, message).with_problem("param_conflict")
}

fn missing_name(action: &str) -> Error {
    Error::new(
        ErrorCode::MissingParam,
        format!("action: {action} needs the tag it applies to; pass name"),
    )
    .with_problem("missing_name")
}

/// Resolves the action of the call from `action`, `name` and the previous
/// form `delete`.
///
/// # Errors
///
/// `E_ARG` with the problem `param_conflict` when the parameters select
/// different actions or name different tags, and `E_MISSING_PARAM` when
/// `action` needs a tag and none is given.
fn request(args: &BoundArgs) -> Result<Request> {
    let name = args::text(args, "name")?;
    let delete = args::text(args, "delete")?;
    let explicit = if args.is_given("action") {
        args::text(args, "action")?
    } else {
        None
    };
    match explicit.as_deref() {
        None => match (name, delete) {
            (Some(_), Some(_)) => Err(conflict(
                "name and delete exclude each other; pass one of them per call",
            )),
            (Some(name), None) => Ok(Request::Create(name)),
            (None, Some(delete)) => Ok(Request::Delete(delete)),
            (None, None) => Ok(Request::List),
        },
        Some(LIST) => {
            if name.is_some() || delete.is_some() {
                return Err(conflict(
                    "action: list takes no tag; pass action: create or delete with name",
                ));
            }
            Ok(Request::List)
        }
        Some(CREATE) => {
            if delete.is_some() {
                return Err(conflict(
                    "action: create conflicts with delete, the previous form of action: delete; pass one of them",
                ));
            }
            name.map(Request::Create)
                .ok_or_else(|| missing_name(CREATE))
        }
        Some(DELETE) => match (name, delete) {
            (Some(name), Some(delete)) if name != delete => Err(conflict(
                "name and delete name different tags; pass one of them",
            )),
            (Some(target), _) | (None, Some(target)) => Ok(Request::Delete(target)),
            (None, None) => Err(missing_name(DELETE)),
        },
        Some(other) => Err(Error::new(
            ErrorCode::InvalidValue,
            format!("`action` must be list, create or delete, not {other}"),
        )),
    }
}

/// Plan carried from [`EffectStage::plan`] to [`EffectStage::apply`].
struct Planned {
    plan: TagPlan,
    head: Option<gix_hash::ObjectId>,
}

impl StageImpl for GitTagCommand {
    fn descriptor(&self) -> StageDescriptor {
        StageDescriptor {
            command: COMMAND.to_owned(),
            source: true,
            input: InputKinds::None,
        }
    }

    fn as_read(&self) -> Option<&dyn ReadStage> {
        Some(self)
    }

    fn as_effect(&self) -> Option<&dyn EffectStage> {
        Some(self)
    }
}

impl ReadStage for GitTagCommand {
    fn execute<'a>(
        &'a self,
        args: &'a BoundArgs,
        _input: StageInput<'a>,
        ctx: &'a ExecCtx,
    ) -> Result<StageOutput<'a>> {
        if let Some(action) = ["name", "delete"].iter().find(|name| args.is_given(name)) {
            return Err(args::not_a_read(action));
        }
        if args.is_given("action") {
            let action = args::text(args, "action")?.unwrap_or_default();
            if action != LIST {
                return Err(args::not_a_read(&action));
            }
        }
        let repo = open_repo(args, ctx)?;
        let records = list(repo.gix())?.into_iter().map(Record::from).collect();
        Ok(StageOutput::records(RecordStream::from_records(records)))
    }
}

impl EffectStage for GitTagCommand {
    fn plan<'a>(
        &'a self,
        args: &'a BoundArgs,
        _input: StageInput<'a>,
        ctx: &'a ExecCtx,
    ) -> Result<EffectPlan> {
        let request = request(args)?;
        let repo = open_repo(args, ctx)?;
        let gix = repo.gix();
        let tagger = committer(gix, ctx);
        let plan = match request {
            Request::List => return Err(args::not_an_effect(LIST)),
            Request::Delete(delete) => plan_delete(gix, &delete, tagger)?,
            Request::Create(name) => {
                let revision =
                    args::text(args, "revision")?.unwrap_or_else(|| DEFAULT_REVISION.to_owned());
                let message = args::text(args, "message")?;
                let identity = format!(
                    "{} <{}>",
                    tagger.name.to_str_lossy(),
                    tagger.email.to_str_lossy()
                );
                let mut new = NewTag {
                    name: &name,
                    revision: &revision,
                    message: message.as_deref(),
                    tagger,
                    sign: args.bool("sign")?,
                    signing: None,
                };
                let config = if new.signs(gix) {
                    let mut config = SigningConfig::resolve(
                        gix.config_snapshot().plumbing(),
                        ctx,
                        Some(&identity),
                    )?;
                    if let Some(workdir) = gix.workdir() {
                        config = config.in_work_dir(workdir);
                    }
                    Some(config)
                } else {
                    None
                };
                let signer: Arc<dyn Signer> = ctx
                    .extensions()
                    .get::<dyn Signer>()
                    .unwrap_or_else(|| Arc::new(ProgramSigner::from_ctx(ctx)));
                new.signing = config.as_ref().map(|config| TagSigning {
                    signer: signer.as_ref(),
                    config,
                });
                if let Some(note) = config
                    .as_ref()
                    .and_then(SigningConfig::ignored_programs_note)
                {
                    ctx.note(note);
                }
                plan_create(gix, new)?
            }
        };
        let mut effect = EffectPlan::new();
        effect.changes = plan.changes();
        Ok(effect.with_state(Planned {
            plan,
            head: repo.head_id()?,
        }))
    }

    fn apply<'a>(
        &'a self,
        args: &'a BoundArgs,
        mut plan: EffectPlan,
        tx: &mut dyn MutationTx,
        ctx: &'a ExecCtx,
    ) -> Result<EffectOutcome<'a>> {
        let changes = std::mem::take(&mut plan.changes);
        let Planned {
            plan: planned,
            head,
        } = plan
            .take_state::<Planned>()
            .ok_or_else(|| wrong_plan(COMMAND))?;
        let repo = open_repo(args, ctx)?;
        let created = planned.record().cloned();
        planned.apply(repo.gix(), tx)?;
        let record = match created {
            Some(tag) => Record::from(tag),
            None => Record::from(effect_record(&repo, GitEffectState::Completed, head)?),
        };
        let mut outcome = EffectOutcome::new(StageOutput::records(RecordStream::once(record)));
        outcome.changes = changes;
        Ok(outcome)
    }
}

#[cfg(test)]
mod tests {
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
        let mut args =
            BoundArgs::new(COMMAND).with("repo", ArgValue::Value(Value::Path(root)), false);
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
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
