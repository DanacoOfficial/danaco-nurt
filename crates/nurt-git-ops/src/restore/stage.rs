// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-git-ops::restore::stage
// Responsibility:   Stage implementation of `git.restore`.
// Dependencies:     bstr, nurt_contracts, nurt_git, nurt_testkit
// Author:           Danaco Official
// Version:          0.1.10, 2026-11-27
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Stage implementation of `git.restore`.

use std::path::{Component, Path, PathBuf};

use bstr::BString;
use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::log::MutationTx;
use nurt_contracts::record::{GitEffect, GitEffectState};
use nurt_contracts::stage::{
    BoundArgs, EffectOutcome, EffectPlan, EffectStage, ExecCtx, InputKinds, RecordStream,
    StageDescriptor, StageImpl, StageInput, StageOutput,
};
use nurt_contracts::value::Path as RecordPath;
use nurt_git::apply::{ApplyContext, ApplyPlan, apply_plan};
use nurt_git::repo::GitRepo;

use super::{RestoreRequest, plan_restore};
use crate::reset::args;
use crate::reset::{effect_record, file_changes};
use crate::stash::state_token;
use crate::switch::stage::{
    add_checkpoint, current_branch, notable_entries, planned_paths, record_objects, text,
};

/// Name of the command in the catalog.
const COMMAND: &str = "git.restore";

/// Stage implementation of `git.restore`.
#[derive(Debug, Clone, Copy, Default)]
pub struct RestoreCommand;

struct Planned {
    root: PathBuf,
    common_dir: PathBuf,
    plan: ApplyPlan,
    objects_written: bool,
    staged: bool,
    checkpoint: Option<String>,
}

impl StageImpl for RestoreCommand {
    /// Returns the descriptor of the stage.
    fn descriptor(&self) -> StageDescriptor {
        StageDescriptor {
            command: COMMAND.to_owned(),
            source: true,
            input: InputKinds::None,
        }
    }

    /// Returns the stage as an effect stage.
    fn as_effect(&self) -> Option<&dyn EffectStage> {
        Some(self)
    }
}

impl EffectStage for RestoreCommand {
    /// Plans the restore for the input.
    fn plan<'a>(
        &'a self,
        args: &'a BoundArgs,
        _input: StageInput<'a>,
        ctx: &'a ExecCtx,
    ) -> Result<EffectPlan> {
        let label = args::required_text(args, "repo")?;
        let git = GitRepo::discover(Path::new(&label), ctx)?;
        let root = git.root().to_path_buf();
        if let Some(expected) = args::text(args, "expect_state")? {
            check_state(&root, &expected)?;
        }
        let request = request_of(args, &root)?;
        let apply_ctx = ApplyContext::open(git.gix())?;
        let mut plan = plan_restore(&apply_ctx, &request)?;
        let checkpoint = if args::flag(args, "checkpoint")? {
            Some(add_checkpoint(
                &git,
                &mut plan,
                "before git.restore".to_owned(),
                ctx,
            )?)
        } else {
            None
        };
        let (written, removed) = planned_paths(&plan);
        let mut effect = EffectPlan::new();
        effect.changes = file_changes(&root, &written, &removed);
        effect.notable = notable_entries(&plan.notable);
        effect.bulk = effect.changes.len() > 1;
        Ok(effect.with_state(Planned {
            root,
            common_dir: git.common_dir().to_path_buf(),
            plan,
            objects_written: checkpoint.is_some() || !request.hunks.is_empty(),
            staged: request.staged,
            checkpoint,
        }))
    }

    /// Applies the planned restore.
    fn apply<'a>(
        &'a self,
        _args: &'a BoundArgs,
        mut plan: EffectPlan,
        tx: &mut dyn MutationTx,
        ctx: &'a ExecCtx,
    ) -> Result<EffectOutcome<'a>> {
        let planned = plan.take_state::<Planned>().ok_or_else(|| {
            Error::new(ErrorCode::StageFailed, "the plan of git.restore is missing")
        })?;
        let git = GitRepo::open(&planned.root, ctx)?;
        let apply_ctx = ApplyContext::open(git.gix())?;
        if planned.objects_written {
            record_objects(tx, &planned.common_dir)?;
        }
        let report = apply_plan(tx, &apply_ctx, planned.plan)?;
        let written: Vec<String> = report.written.iter().map(text).collect();
        let removed: Vec<String> = report.removed.iter().map(text).collect();
        let state = if written.is_empty() && removed.is_empty() && !planned.staged {
            GitEffectState::NothingToDo
        } else {
            GitEffectState::Completed
        };
        let changes = file_changes(&planned.root, &written, &removed);
        let notable = notable_entries(&report.notable);
        let head = git.gix().head_id().ok().map(|id| id.to_string());
        let git_effect = GitEffect {
            repo: RecordPath::new(planned.root.display().to_string()),
            state,
            head_before: head.clone(),
            head_after: head,
            branch: current_branch(git.gix()),
            checkpoint_before: planned.checkpoint,
            state_token: Some(state_token(&planned.root)?),
            ..GitEffect::default()
        };
        let record = effect_record(COMMAND, git_effect, &changes, &notable);
        let mut result = EffectOutcome::new(StageOutput::records(RecordStream::once(record)));
        result.changes = changes;
        result.notable = notable;
        Ok(result)
    }
}

/// Builds the restore request from the arguments.
fn request_of(args: &BoundArgs, root: &Path) -> Result<RestoreRequest> {
    let paths = args::list(args, "paths")?
        .iter()
        .map(|path| relative_path(root, path))
        .collect::<Result<Vec<_>>>()?;
    let staged = args::flag(args, "staged")?;
    Ok(RestoreRequest {
        paths,
        source: args::text(args, "source")?,
        staged,
        // As in Git, `staged` alone leaves the working tree untouched.
        worktree: args.bool("worktree")?.unwrap_or(!staged),
        hunks: args::list(args, "hunks")?,
    })
}

/// Pathspec of `path` relative to the working tree root: absolute paths
/// below the root lose the root prefix, other pathspecs are kept as given.
fn relative_path(root: &Path, path: &str) -> Result<BString> {
    let given = Path::new(path);
    if !given.is_absolute() {
        return Ok(BString::from(path));
    }
    let outside = || {
        Error::new(
            ErrorCode::InvalidValue,
            format!(
                "{path} is outside the repository at {}; give paths inside it",
                root.display()
            ),
        )
        .with_problem("outside_repository")
        .with_found(path.to_owned())
    };
    let relative = given.strip_prefix(root).map_err(|_| outside())?;
    let mut parts: Vec<String> = Vec::new();
    for component in relative.components() {
        match component {
            Component::Normal(part) => parts.push(part.to_string_lossy().into_owned()),
            Component::ParentDir if parts.pop().is_none() => return Err(outside()),
            _ => {}
        }
    }
    Ok(if parts.is_empty() {
        BString::from(".")
    } else {
        BString::from(parts.join("/"))
    })
}

/// Checks that the state of the repository matches the expected token.
fn check_state(root: &Path, expected: &str) -> Result<()> {
    if state_token(root)? == expected {
        return Ok(());
    }
    let quoted = serde_json::Value::String(root.display().to_string());
    Err(Error::new(
        ErrorCode::Stale,
        "the repository changed since the state token was read; read the state again",
    )
    .with_problem("state_changed")
    .with_fix(format!("git.status {quoted}")))
}

#[cfg(test)]
#[path = "tests/stage.rs"]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
