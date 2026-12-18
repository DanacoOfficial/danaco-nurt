// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-git::resolve::command
// Responsibility:   Executor implementation of `git.resolve`.
// Dependencies:     bstr, nurt_contracts
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Executor implementation of `git.resolve`.

use std::collections::BTreeMap;

use bstr::{BString, ByteSlice};
use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::log::MutationTx;
use nurt_contracts::record::{ChangeAction, GitEffectState};
use nurt_contracts::report::Change;
use nurt_contracts::stage::{
    BoundArgs, EffectOutcome, EffectPlan, EffectStage, ExecCtx, InputKinds, ReadStage,
    RecordStream, StageDescriptor, StageImpl, StageInput, StageOutput,
};
use nurt_contracts::value::{Record, Value};

use super::markers::{Choice, Side};
use super::{COMMAND, ResolvePlan, ResolveRequest, apply_all, describe_left, list, plan};
use crate::branch::command::{effect_record, open_repo, wrong_plan};
use crate::checkpoint::args;
use crate::stage::command::relative_path;

/// Implementation of `git.resolve` for the executor.
///
/// `action: list` runs as a read stage and returns one `git_conflict` record
/// per conflicted path; `action: resolve` runs as an effect stage and returns
/// one `effect` record.
#[derive(Debug, Clone, Copy, Default)]
pub struct GitResolveCommand;

/// Plan carried from [`EffectStage::plan`] to [`EffectStage::apply`]. It
/// holds one plan per path, all made against the same index, and they are
/// applied together as one index write.
struct Planned {
    plans: Vec<ResolvePlan>,
}

impl StageImpl for GitResolveCommand {
    /// Returns the descriptor of the resolve stage.
    fn descriptor(&self) -> StageDescriptor {
        StageDescriptor {
            command: COMMAND.to_owned(),
            source: true,
            input: InputKinds::None,
        }
    }

    /// Returns the stage as a read stage.
    fn as_read(&self) -> Option<&dyn ReadStage> {
        Some(self)
    }

    /// Returns the stage as an effect stage.
    fn as_effect(&self) -> Option<&dyn EffectStage> {
        Some(self)
    }
}

impl ReadStage for GitResolveCommand {
    /// Executes the read operation of the stage and returns its output.
    fn execute<'a>(
        &'a self,
        args: &'a BoundArgs,
        _input: StageInput<'a>,
        ctx: &'a ExecCtx,
    ) -> Result<StageOutput<'a>> {
        let action = args::action(args)?;
        if action != "list" {
            return Err(args::not_a_read(&action));
        }
        let repo = open_repo(args, ctx)?;
        let only = args::texts(args, "path")?;
        let conflicts = if only.is_empty() {
            list(&repo, None, true)?
        } else {
            let mut found = Vec::new();
            for text in &only {
                let path = clean_path(repo.root(), text)?;
                found.extend(list(&repo, Some(path.as_bstr()), true)?);
            }
            found
        };
        let records: Vec<Record> = conflicts.into_iter().map(Record::from).collect();
        Ok(StageOutput::records(RecordStream::from_records(records)))
    }
}

impl EffectStage for GitResolveCommand {
    /// Plans the effect of the stage for the given arguments.
    fn plan<'a>(
        &'a self,
        args: &'a BoundArgs,
        _input: StageInput<'a>,
        ctx: &'a ExecCtx,
    ) -> Result<EffectPlan> {
        let action = args::action(args)?;
        if action != "resolve" {
            return Err(args::not_an_effect(&action));
        }
        let repo = open_repo(args, ctx)?;
        let requests = requests(args, repo.root())?;
        let mut effect = EffectPlan::new();
        let mut plans = Vec::with_capacity(requests.len());
        let mut index_changes = false;
        for request in &requests {
            let planned = plan(&repo, request)?;
            let file = repo
                .root()
                .join(gix::path::from_bstr(planned.path()).map_err(|_| bad_path(planned.path()))?);
            let kind = if planned.removes_file() {
                ChangeAction::Delete
            } else {
                ChangeAction::Modify
            };
            let mut change = Change::new(file.to_string_lossy().into_owned(), kind);
            // A resolved hunk is a block of the file replaced by the chosen
            // side, so it counts as a replacement; the counts of lines belong
            // to the difference of the content.
            change.replacements = Some(planned.hunks_resolved()).filter(|hunks| *hunks > 0);
            effect.changes.push(change);
            index_changes |= planned.resolves_file();
            plans.push(planned);
        }
        if index_changes {
            let index = repo.index_path();
            effect.changes.push(Change::new(
                index.to_string_lossy().into_owned(),
                ChangeAction::Modify,
            ));
        }
        effect.bulk = requests.len() > 1;
        Ok(effect.with_state(Planned { plans }))
    }

    /// Applies the planned effect of the stage.
    fn apply<'a>(
        &'a self,
        args: &'a BoundArgs,
        mut plan: EffectPlan,
        tx: &mut dyn MutationTx,
        ctx: &'a ExecCtx,
    ) -> Result<EffectOutcome<'a>> {
        let changes = std::mem::take(&mut plan.changes);
        let notable = std::mem::take(&mut plan.notable);
        let Planned { plans } = plan
            .take_state::<Planned>()
            .ok_or_else(|| wrong_plan(COMMAND))?;
        let repo = open_repo(args, ctx)?;
        let head = repo.head_id()?;
        apply_all(plans, &repo, tx)?;
        let mut record = effect_record(&repo, GitEffectState::Completed, head)?;
        describe_left(&repo, &mut record)?;
        let mut outcome = EffectOutcome::new(StageOutput::records(RecordStream::once(
            Record::from(record),
        )));
        outcome.changes = changes;
        outcome.notable = notable;
        Ok(outcome)
    }
}

/// Builds the error that reports an invalid path.
fn bad_path(path: &bstr::BStr) -> Error {
    Error::new(
        ErrorCode::Arg,
        format!("{path} is not a path inside the working tree; use a path relative to its root"),
    )
    .with_problem("invalid_path")
}

/// Path of `text` relative to the root of the working tree, `/`-separated,
/// without `.` and `..` components.
fn clean_path(root: &std::path::Path, text: &str) -> Result<BString> {
    let relative = relative_path(root, text)?;
    let trimmed: &[u8] = relative.as_bytes();
    let trimmed = trimmed.strip_prefix(b"./").unwrap_or(trimmed);
    let trimmed = trimmed.strip_suffix(b"/").unwrap_or(trimmed);
    let invalid = trimmed.is_empty()
        || trimmed.starts_with(b"/")
        || trimmed.contains(&b'\\')
        || trimmed.split_str("/").any(|component| {
            component.is_empty()
                || component == b"."
                || component == b".."
                || component.eq_ignore_ascii_case(b".git")
        });
    if invalid {
        return Err(Error::new(
            ErrorCode::Arg,
            format!(
                "{text} is not a file inside the working tree; use a path relative to its root without . or .. components"
            ),
        )
        .with_problem("invalid_path")
        .with_found(text.to_owned()));
    }
    Ok(BString::from(trimmed))
}

/// Parses the text into the side of the conflict.
fn side(text: &str, what: &str) -> Result<Side> {
    Side::named(text).ok_or_else(|| {
        Error::new(
            ErrorCode::InvalidValue,
            format!("`{text}` is not a side for {what}; use `ours`, `theirs`, `both` or `base`"),
        )
        .with_problem("unknown_side")
        .with_found(text.to_owned())
    })
}

/// Returns the text of the scalar value when the value is a scalar.
fn scalar(value: &Value) -> Option<&str> {
    match value {
        Value::Text(text) | Value::Enum(text) => Some(text),
        _ => None,
    }
}

/// Parses the text into a hunk number.
fn hunk_number(text: &str) -> Result<u64> {
    text.trim()
        .parse::<u64>()
        .ok()
        .filter(|number| *number > 0)
        .ok_or_else(|| {
            Error::new(
                ErrorCode::InvalidValue,
                format!(
                    "`{text}` is not a hunk number; use a number from 1, as `action: list` shows"
                ),
            )
            .with_problem("unknown_hunk")
            .with_found(text.to_owned())
        })
}

/// The requests of `action: resolve`, one per path. Hunks and content name
/// parts of one file, so they need a single path; `take` applies to every
/// path.
fn requests(args: &BoundArgs, root: &std::path::Path) -> Result<Vec<ResolveRequest>> {
    let mut paths = args::texts(args, "path")?;
    paths.dedup();
    if paths.is_empty() {
        return Err(Error::new(
            ErrorCode::MissingParam,
            format!("`{COMMAND}` needs a value for `path` with `action: resolve`"),
        ));
    }
    let take = args::text(args, "take")?
        .map(|text| side(&text, "`take`"))
        .transpose()?;
    let mut choices: BTreeMap<u64, Choice> = BTreeMap::new();
    match args.value("hunks") {
        None | Some(Value::Null) => {}
        Some(Value::Map(fields)) => {
            for (key, value) in fields {
                let number = hunk_number(key)?;
                let text = scalar(value).ok_or_else(|| {
                    Error::new(
                        ErrorCode::Type,
                        format!("`{COMMAND}` expects a side for hunk {key}; use `ours`, `theirs`, `both` or `base`"),
                    )
                })?;
                choices.insert(number, Choice::Side(side(text, "`hunks`")?));
            }
        }
        Some(_) => {
            return Err(Error::new(
                ErrorCode::Type,
                format!(
                    "`{COMMAND}` expects a map of hunk numbers to sides for `hunks`, for example {{\"1\": ours}}"
                ),
            ));
        }
    }
    let hunk = args::count(args, "hunk")?;
    let content = args::text(args, "content")?;
    match (hunk, content) {
        (Some(number), Some(text)) => {
            if number == 0 {
                hunk_number("0")?;
            }
            if choices.contains_key(&number) {
                return Err(Error::new(
                    ErrorCode::InvalidValue,
                    format!(
                        "hunk {number} is chosen both in `hunks` and by `content`; choose it once"
                    ),
                )
                .with_problem("duplicate_hunk"));
            }
            choices.insert(number, Choice::Content(text.into_bytes()));
        }
        (None, None) => {}
        _ => {
            return Err(Error::new(
                ErrorCode::MissingParam,
                format!(
                    "`{COMMAND}` replaces a hunk with `content` and needs `hunk` with it; pass both"
                ),
            )
            .with_problem("hunk_and_content"));
        }
    }
    if paths.len() > 1 && !choices.is_empty() {
        return Err(Error::new(
            ErrorCode::InvalidValue,
            "`hunks`, `hunk` and `content` name the parts of one file; give a single `path`, or `take` for several",
        )
        .with_problem("one_path_only"));
    }
    paths
        .iter()
        .map(|path| {
            Ok(ResolveRequest {
                path: clean_path(root, path)?,
                take,
                choices: choices.clone(),
            })
        })
        .collect()
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
