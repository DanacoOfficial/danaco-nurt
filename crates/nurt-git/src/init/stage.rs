// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-git::init::stage
// Responsibility:   The executor stage of `git.init`.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The executor stage of `git.init`.

use std::path::PathBuf;

use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::log::MutationTx;
use nurt_contracts::record::{ChangeAction, Effect, EffectStatus, GitEffect, GitEffectState};
use nurt_contracts::report::Change;
use nurt_contracts::stage::{
    BoundArgs, EffectOutcome, EffectPlan, EffectStage, ExecCtx, InputKinds, RecordStream,
    StageDescriptor, StageImpl, StageInput, StageOutput,
};
use nurt_contracts::value::{Path as RecordPath, Record};

use super::{COMMAND, InitRequest, check, init};
use crate::checkpoint::args;

/// Implementation of `git.init` for the executor.
///
/// The plan checks the destination and names the initial branch. The
/// application creates the directory, or `.git` in an existing one, as one
/// transaction target and writes the repository into it. The output is one
/// `effect` record.
#[derive(Debug, Clone, Copy, Default)]
pub struct GitInitCommand;

/// State carried from the plan to the application.
struct Planned {
    request: InitRequest,
}

impl StageImpl for GitInitCommand {
    /// Returns the descriptor of the init stage.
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

impl EffectStage for GitInitCommand {
    /// Plans the effect of the stage for the given arguments.
    fn plan<'a>(
        &'a self,
        args: &'a BoundArgs,
        _input: StageInput<'a>,
        ctx: &'a ExecCtx,
    ) -> Result<EffectPlan> {
        let request = request(args)?;
        check(&request, ctx)?;
        Ok(EffectPlan::new().with_state(Planned { request }))
    }

    /// Applies the planned effect of the stage.
    fn apply<'a>(
        &'a self,
        _args: &'a BoundArgs,
        mut plan: EffectPlan,
        tx: &mut dyn MutationTx,
        ctx: &'a ExecCtx,
    ) -> Result<EffectOutcome<'a>> {
        let planned = plan.take_state::<Planned>().ok_or_else(|| {
            Error::new(
                ErrorCode::Internal,
                format!("the plan of `{COMMAND}` was made by another command"),
            )
        })?;
        let outcome = init(&planned.request, tx, ctx)?;
        let change = Change {
            path: RecordPath::new(outcome.created.display().to_string()),
            action: ChangeAction::Create,
            ..Change::default()
        };
        let git = GitEffect {
            repo: RecordPath::new(outcome.git_dir.display().to_string()),
            state: GitEffectState::Completed,
            head_before: None,
            head_after: None,
            branch: Some(outcome.branch),
            branch_before: None,
            detached: Some(false),
            ..GitEffect::default()
        };
        let effect = Effect {
            status: EffectStatus::Ok,
            kind: COMMAND.to_owned(),
            targets: Some(1),
            changes: Some(vec![change.clone()]),
            git: Some(git),
            ..Effect::default()
        };
        let mut result =
            EffectOutcome::new(StageOutput::records(RecordStream::from_records(vec![
                Record::from(effect),
            ])));
        result.changes = vec![change];
        Ok(result)
    }
}

/// Request of the arguments of a call.
fn request(args: &BoundArgs) -> Result<InitRequest> {
    let path = args::text(args, "path")?.ok_or_else(|| {
        Error::new(
            ErrorCode::MissingParam,
            format!("`{COMMAND}` needs a value for `path`"),
        )
    })?;
    let mut request = InitRequest::new(PathBuf::from(path));
    request.initial_branch = args::text(args, "initial_branch")?;
    request.bare = args.bool("bare")?.unwrap_or(false);
    Ok(request)
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
