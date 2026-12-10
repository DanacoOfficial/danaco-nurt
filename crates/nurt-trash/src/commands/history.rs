// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-trash::commands::history
// Responsibility:   Stage of the `history` command: log entries as `operation` records, latest first.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Stage of the `history` command: log entries as `operation` records,
//! latest first.

use nurt_contracts::error::Result;
use nurt_contracts::log::{
    HistoryQuery, ItemDetail, LogStore, OpId, OpState, OperationRecord, SessionId, TargetAction,
};
use nurt_contracts::record::OperationItem;
use nurt_contracts::stage::{
    BoundArgs, CheckCtx, ExecCtx, OrderKey, ReadStage, RecordStream, StageDescriptor, StageImpl,
    StageInput, StageOutput, StaticInfo, StreamOrder,
};
use nurt_contracts::value::{Path, Record};

use crate::conflict::display_path;

use super::Params;
use super::records::target_raw;

const NAME: &str = "history";

/// Number of operations listed without `limit`.
const DEFAULT_LIMIT: u32 = 20;

const STATES: [(&str, Option<OpState>); 5] = [
    ("any", None),
    ("available", Some(OpState::Available)),
    ("partial", Some(OpState::Partial)),
    ("expired", Some(OpState::Expired)),
    ("undone", Some(OpState::Undone)),
];

/// Arguments of `history`.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct HistoryArgs {
    id: Option<OpId>,
    limit: u32,
    state: Option<OpState>,
    before: Option<OpId>,
    since: Option<OpId>,
    path: Option<String>,
    deleted: bool,
    details: bool,
    session: Option<String>,
    all_sessions: bool,
}

/// Reads the arguments of `history`.
pub(super) fn parse(args: &BoundArgs) -> Result<HistoryArgs> {
    let params = Params::new(args);
    let id = params.op("id")?;
    let limit = match params.int("limit")? {
        None => DEFAULT_LIMIT,
        Some(number) => u32::try_from(number)
            .ok()
            .filter(|limit| *limit > 0)
            .ok_or_else(|| {
                params.invalid(format!(
                    "`limit` {number} is out of range; give a number from 1 to {}",
                    u32::MAX
                ))
            })?,
    };
    let session = if params.has("agent") {
        params.text("agent")?
    } else {
        None
    };
    let all_sessions = params.has("all_sessions") && params.flag("all_sessions")?;
    if session.is_some() && all_sessions {
        return Err(params.invalid(
            "`agent` selects one session and `all_sessions` selects every session; give only one of them",
        ));
    }
    Ok(HistoryArgs {
        id,
        limit,
        state: params.choice("state", &STATES)?.flatten(),
        before: params.op("before")?,
        since: params.op("since")?,
        path: params.path("path")?,
        deleted: params.flag("deleted")?,
        details: params.flag("details")?,
        session,
        all_sessions,
    })
}

/// Session whose operations are listed.
///
/// An explicit `agent` always selects its session. Otherwise the operations of
/// the current session are listed, unless `all_sessions` asks for every
/// session, `id` names one operation, or the request carries no session; those
/// cases list without a session filter.
fn session_filter(parsed: &HistoryArgs, current: Option<SessionId>) -> Option<SessionId> {
    if let Some(agent) = &parsed.session {
        return Some(SessionId(agent.clone()));
    }
    if parsed.all_sessions || parsed.id.is_some() {
        return None;
    }
    current
}

/// Items of an operation for `details: true`; an expired operation keeps none.
fn items_of(store: &dyn LogStore, operation: &OperationRecord) -> Result<Vec<OperationItem>> {
    if operation.state == OpState::Expired {
        return Ok(Vec::new());
    }
    let details = store.details(OpId(operation.id))?;
    Ok(details.items.iter().map(operation_item).collect())
}

/// Converts the item detail into an operation item.
fn operation_item(detail: &ItemDetail) -> OperationItem {
    OperationItem {
        path: Path::from(display_path(&detail.path)),
        raw_path: target_raw(&detail.path),
        action: action_name(&detail.action),
        mode: detail.mode.as_str().to_owned(),
        before_hash: detail.before_hash.map(|hash| hash.to_string()),
        after_hash: detail.after_hash.map(|hash| hash.to_string()),
        undone: detail.undone,
        released: detail.released,
    }
}

/// Returns the name of the target action.
fn action_name(action: &TargetAction) -> String {
    serde_json::to_value(action)
        .ok()
        .and_then(|value| value.get("action")?.as_str().map(str::to_owned))
        .unwrap_or_default()
}

/// The `history` command.
pub(super) struct History;

impl StageImpl for History {
    /// Returns the descriptor of the history stage.
    fn descriptor(&self) -> StageDescriptor {
        super::source(NAME)
    }

    /// Checks the arguments statically and returns the static information.
    fn check(&self, args: &BoundArgs, _ctx: &CheckCtx<'_>) -> Result<StaticInfo> {
        let parsed = parse(args)?;
        Ok(super::static_info(parsed.path.into_iter().collect()))
    }

    /// Returns the stage as a read stage.
    fn as_read(&self) -> Option<&dyn ReadStage> {
        Some(self)
    }
}

impl ReadStage for History {
    /// Executes the read operation of the stage and returns its output.
    fn execute<'a>(
        &'a self,
        args: &'a BoundArgs,
        _input: StageInput<'a>,
        ctx: &'a ExecCtx,
    ) -> Result<StageOutput<'a>> {
        let parsed = parse(args)?;
        let store = super::store(ctx)?;
        let query = HistoryQuery {
            id: parsed.id,
            limit: Some(parsed.limit),
            state: parsed.state,
            before: parsed.before,
            since: parsed.since,
            path: super::resolve_opt(ctx, parsed.path.as_deref())?,
            deleted_only: parsed.deleted,
            session: session_filter(&parsed, super::session(ctx)),
        };
        let operations = store.history(&query)?;
        if parsed.details
            && operations.is_empty()
            && let Some(id) = parsed.id
        {
            store.details(id)?;
        }
        let mut listed = Vec::with_capacity(operations.len());
        for mut operation in operations {
            ctx.checkpoint()?;
            if parsed.details {
                operation.items = Some(items_of(store, &operation)?);
            }
            listed.push(Record::from(operation));
        }
        let order = StreamOrder {
            keys: vec![OrderKey {
                field: "id".to_owned(),
                descending: true,
            }],
        };
        Ok(StageOutput::records(RecordStream::from_records(listed)).with_order(order))
    }
}

#[cfg(test)]
#[path = "tests/history.rs"]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
