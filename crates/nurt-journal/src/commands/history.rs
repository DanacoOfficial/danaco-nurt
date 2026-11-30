// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-journal::commands::history
// Responsibility:   Stage of the `history` command: journal entries as `operation` records, latest first.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.1, 2026-11-27
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Stage of the `history` command: journal entries as `operation` records,
//! latest first.

use nurt_contracts::error::Result;
use nurt_contracts::journal::{
    HistoryQuery, ItemDetail, JournalStore, OpId, OpState, OperationRecord, SessionId, TargetAction,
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
fn items_of(store: &dyn JournalStore, operation: &OperationRecord) -> Result<Vec<OperationItem>> {
    if operation.state == OpState::Expired {
        return Ok(Vec::new());
    }
    let details = store.details(OpId(operation.id))?;
    Ok(details.items.iter().map(operation_item).collect())
}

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

fn action_name(action: &TargetAction) -> String {
    serde_json::to_value(action)
        .ok()
        .and_then(|value| value.get("action")?.as_str().map(str::to_owned))
        .unwrap_or_default()
}

/// The `history` command.
pub(super) struct History;

impl StageImpl for History {
    fn descriptor(&self) -> StageDescriptor {
        super::source(NAME)
    }

    fn check(&self, args: &BoundArgs, _ctx: &CheckCtx<'_>) -> Result<StaticInfo> {
        let parsed = parse(args)?;
        Ok(super::static_info(parsed.path.into_iter().collect()))
    }

    fn as_read(&self) -> Option<&dyn ReadStage> {
        Some(self)
    }
}

impl ReadStage for History {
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
mod tests {
    use nurt_contracts::error::ErrorCode;
    use nurt_contracts::record::Operation;
    use nurt_contracts::value::Value;

    use super::super::testing::{Env, SESSION, call, read};
    use super::*;

    #[test]
    fn lists_operations_latest_first() {
        let env = Env::new();
        let a = env.seed("a.txt", b"a");
        let b = env.seed("b.txt", b"b");
        env.write(&a, b"A");
        env.write(&b, b"B");
        let ctx = env.ctx(NAME);
        let listed = read(&History, &call(NAME, &[]), &ctx).unwrap();
        let ids: Vec<_> = listed.iter().map(|record| record.get("id")).collect();
        assert_eq!(ids, [Some(&Value::Int(2)), Some(&Value::Int(1))]);
        assert!(listed[0].get("items").is_none());

        let only = call(NAME, &[("path", Value::Path(a.to_string()))]);
        let listed = read(&History, &only, &ctx).unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].get("id"), Some(&Value::Int(1)));
    }

    #[test]
    fn details_fill_items_of_operation_records() {
        let env = Env::new();
        let a = env.seed("a.txt", b"a");
        let b = env.seed("b.txt", b"b");
        env.write(&a, b"A");
        env.write(&b, b"B");
        let ctx = env.ctx(NAME);
        let plain = read(&History, &call(NAME, &[]), &ctx).unwrap();
        let detailed = read(
            &History,
            &call(NAME, &[("details", Value::Bool(true))]),
            &ctx,
        )
        .unwrap();
        let one = read(
            &History,
            &call(
                NAME,
                &[("id", Value::Int(1)), ("details", Value::Bool(true))],
            ),
            &ctx,
        )
        .unwrap();
        assert_eq!(plain.len(), 2);
        assert_eq!(one.len(), 1);
        for record in plain.iter().chain(&detailed).chain(&one) {
            let typed = Operation::try_from(record.clone()).unwrap();
            assert_eq!(Record::from(typed), *record);
        }
        for record in &plain {
            assert!(Operation::try_from(record.clone()).unwrap().items.is_none());
        }
        for record in detailed.iter().chain(&one) {
            let items = Operation::try_from(record.clone()).unwrap().items.unwrap();
            assert_eq!(items.len(), 1);
            assert!(!items[0].undone && !items[0].released);
        }
        let first = Operation::try_from(one[0].clone()).unwrap().items.unwrap();
        assert_eq!(first[0].path, Path::from(a.to_language_string()));
    }

    #[test]
    fn details_of_an_unknown_operation_fail() {
        let env = Env::new();
        let ctx = env.ctx(NAME);
        let args = call(
            NAME,
            &[("id", Value::Int(9)), ("details", Value::Bool(true))],
        );
        let error = read(&History, &args, &ctx).unwrap_err();
        assert_eq!(error.code, ErrorCode::JournalNoop);
        let listed = read(&History, &call(NAME, &[("id", Value::Int(9))]), &ctx).unwrap();
        assert!(listed.is_empty());
    }

    #[test]
    fn accepts_the_largest_limit_and_rejects_values_out_of_range() {
        let largest = call(NAME, &[("limit", Value::Int(i64::from(u32::MAX)))]);
        assert_eq!(parse(&largest).unwrap().limit, u32::MAX);
        let one = call(NAME, &[("limit", Value::Int(1))]);
        assert_eq!(parse(&one).unwrap().limit, 1);
        for limit in [-1, 0, i64::from(u32::MAX) + 1, i64::MIN, i64::MAX] {
            let args = call(NAME, &[("limit", Value::Int(limit))]);
            assert_eq!(
                parse(&args).unwrap_err().code,
                ErrorCode::InvalidValue,
                "{limit}"
            );
        }
        let wrong = call(NAME, &[("limit", Value::Text("5".to_owned()))]);
        assert_eq!(parse(&wrong).unwrap_err().code, ErrorCode::Type);
    }

    #[test]
    fn rejects_operation_numbers_below_one_and_unknown_states() {
        for name in ["id", "before", "since"] {
            for number in [0, -1] {
                let args = call(NAME, &[(name, Value::Int(number))]);
                assert_eq!(
                    parse(&args).unwrap_err().code,
                    ErrorCode::InvalidValue,
                    "{name} {number}"
                );
            }
            let parsed = parse(&call(NAME, &[(name, Value::Int(1))])).unwrap();
            assert!(parsed.id.is_some() || parsed.before.is_some() || parsed.since.is_some());
        }
        let bogus = call(NAME, &[("state", Value::Enum("bogus".to_owned()))]);
        assert_eq!(parse(&bogus).unwrap_err().code, ErrorCode::InvalidValue);
        let wrong = call(NAME, &[("state", Value::Int(1))]);
        assert_eq!(parse(&wrong).unwrap_err().code, ErrorCode::Type);
    }

    #[test]
    fn reads_every_state_filter_path_and_flag() {
        for (word, state) in [
            ("any", None),
            ("available", Some(OpState::Available)),
            ("partial", Some(OpState::Partial)),
            ("expired", Some(OpState::Expired)),
            ("undone", Some(OpState::Undone)),
        ] {
            let args = call(NAME, &[("state", Value::Enum(word.to_owned()))]);
            assert_eq!(parse(&args).unwrap().state, state, "{word}");
        }
        let args = call(
            NAME,
            &[
                (
                    "path",
                    Value::Text("/home/użytkownik/zażółć.txt".to_owned()),
                ),
                ("deleted", Value::Bool(true)),
                ("details", Value::Bool(true)),
            ],
        );
        let parsed = parse(&args).unwrap();
        assert_eq!(parsed.path.as_deref(), Some("/home/użytkownik/zażółć.txt"));
        assert!(parsed.deleted && parsed.details);
        let plain = parse(&call(NAME, &[])).unwrap();
        assert!(!plain.deleted && !plain.details && plain.path.is_none());
    }

    #[test]
    fn lists_only_operations_that_match_the_filters() {
        let env = Env::new();
        let a = env.seed("a.txt", b"a");
        let b = env.seed("b.txt", b"b");
        env.write(&a, b"A");
        env.write(&b, b"B");
        let ctx = env.ctx(NAME);
        let ids = |given: &[(&str, Value)]| -> Vec<Value> {
            read(&History, &call(NAME, given), &ctx)
                .unwrap()
                .iter()
                .map(|record| record.get("id").cloned().unwrap())
                .collect()
        };
        assert_eq!(ids(&[("limit", Value::Int(1))]), [Value::Int(2)]);
        assert_eq!(ids(&[("before", Value::Int(2))]), [Value::Int(1)]);
        assert_eq!(ids(&[("since", Value::Int(1))]), [Value::Int(2)]);
        assert!(ids(&[("deleted", Value::Bool(true))]).is_empty());
        assert!(ids(&[("state", Value::Enum("undone".to_owned()))]).is_empty());
        assert_eq!(
            ids(&[("state", Value::Enum("available".to_owned()))]),
            [Value::Int(2), Value::Int(1)]
        );
    }

    #[test]
    fn reads_the_catalog_defaults() {
        let parsed = parse(&call(NAME, &[])).unwrap();
        assert_eq!(parsed.limit, DEFAULT_LIMIT);
        assert_eq!(parsed.state, None);
        let error = parse(&call(NAME, &[("limit", Value::Int(0))])).unwrap_err();
        assert_eq!(error.code, ErrorCode::InvalidValue);
        let available = call(NAME, &[("state", Value::Enum("available".to_owned()))]);
        assert_eq!(parse(&available).unwrap().state, Some(OpState::Available));
        assert!(!parsed.all_sessions && parsed.session.is_none());
    }

    /// Two operations of the session `s1` around one of `other` and one
    /// without a session.
    fn mixed_sessions(env: &Env) {
        let a = env.seed("a.txt", b"a");
        env.write_in(Some(SESSION), &a, b"1");
        env.write_in(Some("other"), &a, b"2");
        env.write_in(None, &a, b"3");
        env.write_in(Some(SESSION), &a, b"4");
    }

    fn listed_ids(ctx: &ExecCtx, given: &[(&str, Value)]) -> Vec<i64> {
        read(&History, &call(NAME, given), ctx)
            .unwrap()
            .iter()
            .map(|record| match record.get("id") {
                Some(Value::Int(id)) => *id,
                other => panic!("unexpected id {other:?}"),
            })
            .collect()
    }

    #[test]
    fn lists_the_current_session_by_default() {
        let env = Env::new();
        mixed_sessions(&env);
        let ctx = env.ctx(NAME);
        assert_eq!(listed_ids(&ctx, &[]), [4, 1]);
        let listed = read(&History, &call(NAME, &[]), &ctx).unwrap();
        assert!(
            listed
                .iter()
                .all(|record| record.get("session") == Some(&Value::Text("s1".to_owned())))
        );
    }

    #[test]
    fn all_sessions_lists_every_operation_latest_first() {
        let env = Env::new();
        mixed_sessions(&env);
        let ctx = env.ctx(NAME);
        let all = [("all_sessions", Value::Bool(true))];
        assert_eq!(listed_ids(&ctx, &all), [4, 3, 2, 1]);
        let off = [("all_sessions", Value::Bool(false))];
        assert_eq!(listed_ids(&ctx, &off), [4, 1]);
    }

    #[test]
    fn agent_selects_its_session_whatever_the_current_one() {
        let env = Env::new();
        mixed_sessions(&env);
        let ctx = env.ctx(NAME);
        let other = [("agent", Value::Text("other".to_owned()))];
        assert_eq!(listed_ids(&ctx, &other), [2]);
        let own = [("agent", Value::Text("s1".to_owned()))];
        assert_eq!(listed_ids(&ctx, &own), [4, 1]);
        let missing = [("agent", Value::Text("nobody".to_owned()))];
        assert!(listed_ids(&ctx, &missing).is_empty());
    }

    #[test]
    fn agent_and_all_sessions_exclude_each_other() {
        let args = call(
            NAME,
            &[
                ("agent", Value::Text("other".to_owned())),
                ("all_sessions", Value::Bool(true)),
            ],
        );
        assert_eq!(parse(&args).unwrap_err().code, ErrorCode::InvalidValue);
    }

    #[test]
    fn an_explicit_id_is_not_narrowed_to_the_current_session() {
        let env = Env::new();
        mixed_sessions(&env);
        let ctx = env.ctx(NAME);
        assert_eq!(listed_ids(&ctx, &[("id", Value::Int(2))]), [2]);
        let narrowed = [
            ("id", Value::Int(2)),
            ("agent", Value::Text("s1".to_owned())),
        ];
        assert!(listed_ids(&ctx, &narrowed).is_empty());
    }

    #[test]
    fn without_a_session_every_operation_is_listed() {
        let env = Env::new();
        mixed_sessions(&env);
        let ctx = env.ctx_with(NAME, |options| options.session = None);
        assert_eq!(listed_ids(&ctx, &[]), [4, 3, 2, 1]);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
