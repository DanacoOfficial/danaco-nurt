// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-trash::commands::undo
// Responsibility:   Stage of the `undo` command: restores the state that preceded selected log entries, as a new log entry.
// Dependencies:     nurt_contracts, nurt_testkit
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-10
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Stage of the `undo` command: restores the state that preceded selected
//! log entries, as a new log entry.

use nurt_contracts::env::WallTime;
use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::log::{
    MutationTx, OnConflict, OpId, Since, TargetPath, UndoPreview, UndoRequest, UndoSelector,
};
use nurt_contracts::stage::{
    BoundArgs, CheckCtx, EffectOutcome, EffectPlan, EffectStage, ExecCtx, StageDescriptor,
    StageImpl, StageInput, StaticInfo,
};
use nurt_contracts::value::{self, Value};

use super::{Params, Point, records, resolve_point};

const NAME: &str = "undo";

const ON_CONFLICT: [(&str, OnConflict); 7] = [
    ("report", OnConflict::Report),
    ("force", OnConflict::Force),
    ("merge", OnConflict::Merge),
    ("restore", OnConflict::Restore),
    ("include_later", OnConflict::IncludeLater),
    ("partial", OnConflict::Partial),
    ("abort", OnConflict::Abort),
];

/// Lower bound of `undo file:` and of the session range.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum SinceArg {
    /// Entries with a greater number.
    Op(OpId),
    /// Entries newer than the point where the mark of the session was set.
    Mark(String),
    /// Entries committed at or after this time.
    Time(value::Instant),
}

/// Entries selected by the arguments of `undo`.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Selection {
    /// The latest available entry of the session.
    Last,
    /// One entry.
    Op(OpId),
    /// The entries newer than `after`.
    To { after: OpId, all_sessions: bool },
    /// The entries of the current session, all of them or those after a
    /// point: an operation number or a mark.
    Session { since: Option<SinceArg> },
    /// The entries that touched one file.
    File {
        path: String,
        since: Option<SinceArg>,
    },
    /// Selected items of one entry.
    Paths { op: OpId, paths: Vec<String> },
}

/// Arguments of `undo`.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct UndoArgs {
    selection: Selection,
    on_conflict: OnConflict,
}

/// Checks the arguments that apply to one form only: `since` as a time needs `file`, and `all_sessions` needs `to`.
///
/// # Errors
///
/// Returns an error when an argument is given without the one that it applies to.
fn check_scopes(
    params: &Params<'_>,
    since: Option<&SinceArg>,
    has_file: bool,
    has_to: bool,
    all_sessions: bool,
) -> Result<()> {
    if matches!(since, Some(SinceArg::Time(_))) && !has_file {
        return Err(params.invalid(
            "`since` as a time applies only with `file`; give an operation number or a mark to select the session",
        ));
    }
    if all_sessions && !has_to {
        return Err(params
            .invalid("`all_sessions` applies only with `to`; add `to` or remove `all_sessions`"));
    }
    Ok(())
}

/// Reads `since`: an operation number, a time or the name of a mark; nothing when it is not given.
///
/// # Errors
///
/// Returns an error when `since` is empty or of another type.
fn since_arg(params: &Params<'_>) -> Result<Option<SinceArg>> {
    Ok(match params.value("since")? {
        None => None,
        Some(Value::Int(number)) => Some(SinceArg::Op(params.op_number(*number)?)),
        Some(Value::Instant(time)) => Some(SinceArg::Time(*time)),
        Some(Value::Text(name)) if !name.trim().is_empty() => Some(SinceArg::Mark(name.clone())),
        Some(Value::Text(_)) => {
            return Err(params.invalid(
                "`since` is empty; give an operation number, a time or the name of a mark",
            ));
        }
        Some(_) => return Err(params.type_error("since", "int, instant or text")),
    })
}

/// Reads the arguments of `undo`.
pub(super) fn parse(args: &BoundArgs) -> Result<UndoArgs> {
    let params = Params::new(args);
    let id = params.op("id")?;
    let to = params.op("to")?;
    let file = params.path("file")?;
    let since = since_arg(&params)?;
    let paths = params.paths("paths")?;
    let all_sessions = params.flag("all_sessions")?;
    let session = params.has("session") && params.flag("session")?;
    let on_conflict = params
        .choice("on_conflict", &ON_CONFLICT)?
        .unwrap_or_default();

    let session_form = session || (since.is_some() && file.is_none());
    let forms = [id.is_some(), to.is_some(), file.is_some(), session_form];
    if forms.iter().filter(|given| **given).count() > 1 {
        return Err(params.invalid(
            "give only one of `id`, `to`, `file` and `session` (`since` without `file` selects the session)",
        ));
    }
    check_scopes(
        &params,
        since.as_ref(),
        file.is_some(),
        to.is_some(),
        all_sessions,
    )?;
    if paths.as_ref().is_some_and(Vec::is_empty) {
        return Err(
            params.invalid("`paths` lists no path; give at least one path or remove `paths`")
        );
    }
    let selection = match (id, to, file, paths) {
        (None, None, None, None) if session_form => Selection::Session { since },
        (Some(op), _, _, None) => Selection::Op(op),
        (Some(op), _, _, Some(paths)) => Selection::Paths { op, paths },
        (None, _, _, Some(_)) => {
            return Err(
                params.invalid("`paths` applies only with `id`; add the number of the operation")
            );
        }
        (None, Some(after), _, None) => Selection::To {
            after,
            all_sessions,
        },
        (None, None, Some(path), None) => Selection::File { path, since },
        (None, None, None, None) => Selection::Last,
    };
    Ok(UndoArgs {
        selection,
        on_conflict,
    })
}

/// Operation number a mark of the session was set at.
fn mark_op(ctx: &ExecCtx, name: &str) -> Result<OpId> {
    resolve_point(
        super::store(ctx)?,
        super::session(ctx).as_ref(),
        &Point::Mark(name.to_owned()),
    )
}

/// Bound of the operations that a `since` of a selection means.
fn since_op(ctx: &ExecCtx, since: &SinceArg) -> Result<Option<OpId>> {
    Ok(match since {
        SinceArg::Op(op) => Some(*op),
        SinceArg::Mark(name) => Some(mark_op(ctx, name)?),
        SinceArg::Time(_) => None,
    })
}

/// Builds the undo request from the parsed arguments.
fn request(parsed: &UndoArgs, ctx: &ExecCtx) -> Result<UndoRequest> {
    let selector = match &parsed.selection {
        Selection::Last => UndoSelector::Last,
        Selection::Op(op) => UndoSelector::Op(*op),
        Selection::To {
            after,
            all_sessions,
        } => UndoSelector::To {
            after: *after,
            all_sessions: *all_sessions,
        },
        Selection::Session { since } => {
            if super::session(ctx).is_none() {
                return Err(Error::new(
                    ErrorCode::MissingParam,
                    "`undo` of a session needs a session; set the request option `session`, or use `to` with an operation number",
                ));
            }
            let after = match since {
                Some(since) => since_op(ctx, since)?.unwrap_or(OpId(0)),
                None => OpId(0),
            };
            UndoSelector::To {
                after,
                all_sessions: false,
            }
        }
        Selection::File { path, since } => UndoSelector::File {
            path: super::resolve(ctx, path)?,
            since: match since {
                None => None,
                Some(SinceArg::Time(time)) => Some(Since::Time(WallTime::from_unix_nanos(
                    i128::from(time.as_unix_nanos()),
                ))),
                Some(other) => since_op(ctx, other)?.map(Since::Op),
            },
        },
        Selection::Paths { op, paths } => UndoSelector::Paths {
            op: *op,
            paths: paths
                .iter()
                .map(|path| super::resolve(ctx, path).map(TargetPath::Fs))
                .collect::<Result<Vec<TargetPath>>>()?,
        },
    };
    Ok(UndoRequest {
        selector,
        on_conflict: parsed.on_conflict,
        session: super::session(ctx),
        program: super::program(ctx)?,
    })
}

/// Adds to the warnings of a preview the scope of `on_conflict: partial` when
/// the preview found items that differ from the log, so that the preview does
/// not suggest that `partial` decides them.
fn note_partial_scope(preview: &mut UndoPreview, mode: OnConflict) {
    if mode == OnConflict::Partial && !preview.conflicts.is_empty() {
        preview.warnings.push(
            "on_conflict: partial applies only to items released for space; items that differ from the log refuse the undo, choose force, restore or include_later"
                .to_owned(),
        );
    }
}

/// The `undo` command.
pub(super) struct Undo;

impl StageImpl for Undo {
    /// Returns the descriptor of the undo stage.
    fn descriptor(&self) -> StageDescriptor {
        super::source(NAME)
    }

    /// Checks the arguments statically and returns the static information.
    fn check(&self, args: &BoundArgs, _ctx: &CheckCtx<'_>) -> Result<StaticInfo> {
        let paths = match parse(args)?.selection {
            Selection::File { path, .. } => vec![path],
            Selection::Paths { paths, .. } => paths,
            Selection::Last
            | Selection::Op(_)
            | Selection::To { .. }
            | Selection::Session { .. } => Vec::new(),
        };
        Ok(super::static_info(paths))
    }

    /// Returns the stage as an effect stage.
    fn as_effect(&self) -> Option<&dyn EffectStage> {
        Some(self)
    }
}

impl EffectStage for Undo {
    /// Plans the undo; for one entry or selected items of an entry the plan
    /// lists the items that the undo restores. In a preview of a range (`to`,
    /// `session`, `since`) the plan lists every effect: the files and the state
    /// they return to, the items that cannot be restored and why, the
    /// differences from the log and the entries that are left alone.
    fn plan<'a>(
        &'a self,
        args: &'a BoundArgs,
        _input: StageInput<'a>,
        ctx: &'a ExecCtx,
    ) -> Result<EffectPlan> {
        let request = request(&parse(args)?, ctx)?;
        let store = super::store(ctx)?;
        let mut plan = EffectPlan::new();
        let previewing = super::previewing(args, ctx);
        match &request.selector {
            UndoSelector::Op(_) | UndoSelector::Paths { .. } => {
                let mut preview = store.undo_preview(&request)?;
                note_partial_scope(&mut preview, request.on_conflict);
                plan.changes = records::preview_changes(&preview);
                plan.irreversible = records::preview_irreversible(&preview);
                if previewing || !preview.warnings.is_empty() {
                    plan.preview.push(records::preview_record(NAME, &preview));
                }
            }
            UndoSelector::To { .. } if previewing => {
                let mut preview = store.undo_preview(&request)?;
                note_partial_scope(&mut preview, request.on_conflict);
                plan.changes = records::preview_changes(&preview);
                plan.irreversible = records::preview_irreversible(&preview);
                plan.preview.push(records::preview_record(NAME, &preview));
                plan.bulk = plan.changes.len() > 1;
                return Ok(plan);
            }
            _ => {}
        }
        plan.bulk = plan.changes.len() > 1;
        if plan.changes.is_empty() {
            plan.preview.push(records::planned(NAME));
        }
        Ok(plan)
    }

    /// Applies the planned effect of the stage.
    fn apply<'a>(
        &'a self,
        args: &'a BoundArgs,
        _plan: EffectPlan,
        _tx: &mut dyn MutationTx,
        ctx: &'a ExecCtx,
    ) -> Result<EffectOutcome<'a>> {
        ctx.checkpoint()?;
        let request = request(&parse(args)?, ctx)?;
        let store = super::store(ctx)?;
        let result = store.undo(&request)?;
        Ok(records::undo_outcome(NAME, result, ctx.fs(), Some(store)))
    }
}

#[cfg(test)]
#[path = "tests/undo.rs"]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
