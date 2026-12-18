// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-trash::commands::purge
// Responsibility:   Stage of the `trash.purge` command: releases log entries and the space they hold at once.
// Dependencies:     nurt_contracts, nurt_testkit
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Stage of the `trash.purge` command: releases log entries and the
//! space they hold at once.

use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::log::{
    LogScope, MutationTx, OpId, PurgeCandidate, PurgePlan, PurgeRequest, PurgeSelector, SessionId,
};
use nurt_contracts::record::{Effect, EffectStatus};
use nurt_contracts::report::{Irreversible, IrreversibleEntry};
use nurt_contracts::stage::{
    BoundArgs, CheckCtx, EffectOutcome, EffectPlan, EffectStage, ExecCtx, StageDescriptor,
    StageImpl, StageInput, StaticInfo,
};
use nurt_contracts::value::{Fields, Instant, Record, Size, Value};

use super::{Params, records};

const NAME: &str = "trash.purge";

/// Value of `volume` that selects every volume.
const ALL_VOLUMES: &str = "all";

/// Arguments of `trash.purge`.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct PurgeArgs {
    /// Path on the volume; `None` selects every volume.
    volume: Option<String>,
    selector: PurgeSelector,
    /// Whose entries the purge reaches.
    scope: LogScope,
}

/// Reads the arguments of `trash.purge`. The volume, the scope and the
/// selector are read in this order, so the first fault in that order is the
/// one that is reported.
pub(super) fn parse(args: &BoundArgs) -> Result<PurgeArgs> {
    let params = Params::new(args);
    let volume = volume_of(&params)?;
    let scope = scope_of(&params)?;
    let selector = selector_of(&params)?;
    Ok(PurgeArgs {
        volume,
        selector,
        scope,
    })
}

/// The volume that `volume` names; `None` for `all` and for no value.
fn volume_of(params: &Params<'_>) -> Result<Option<String>> {
    match params.value("volume")? {
        None => Ok(None),
        Some(Value::Enum(word) | Value::Text(word)) if word == ALL_VOLUMES => Ok(None),
        Some(Value::Path(path) | Value::Text(path)) => Ok(Some(path.clone())),
        Some(_) => Err(params.type_error("volume", "path or `all`")),
    }
}

/// Whose entries `scope` reaches; the default scope for no value.
fn scope_of(params: &Params<'_>) -> Result<LogScope> {
    match params.value("scope")? {
        None => Ok(LogScope::default()),
        Some(Value::Enum(word) | Value::Text(word)) => LogScope::from_word(word)
            .ok_or_else(|| params.invalid("`scope` is `session`, `account` or `all_accounts`")),
        Some(_) => Err(params.type_error("scope", "session, account or all_accounts")),
    }
}

/// The entries that `up_to` and `id` select; every entry for neither.
fn selector_of(params: &Params<'_>) -> Result<PurgeSelector> {
    let up_to = params.op("up_to")?;
    let ids = params.ops("id")?;
    match (up_to, ids) {
        (Some(_), Some(_)) => Err(params.invalid("give either `up_to` or `id`, not both")),
        (Some(op), None) => Ok(PurgeSelector::UpTo(op)),
        (None, Some(ids)) if ids.is_empty() => {
            Err(params.invalid("`id` lists no entry; give at least one number or remove `id`"))
        }
        (None, Some(ids)) => Ok(PurgeSelector::Ids(ids)),
        (None, None) => Ok(PurgeSelector::All),
    }
}

/// The request of a purge for the call: the scope of the entries and the
/// session that the scope `session` keeps. The scope `all_accounts` reaches
/// the entries that other accounts made on the shared volume, so it needs the
/// privilege `elevated`, in the preview as much as in the release: a call
/// without it learns nothing about the entries of others.
fn request(parsed: &PurgeArgs, ctx: &ExecCtx) -> Result<PurgeRequest> {
    if parsed.scope == LogScope::AllAccounts && !super::is_elevated(ctx) {
        return Err(Error::new(
            ErrorCode::Privilege,
            "`scope: all_accounts` reaches the log entries of other accounts and needs the \
             privilege `elevated`; give `privilege: elevated` in the call, or use `scope: account` \
             for the entries of your account",
        )
        .with_detail("required", serde_json::json!("elevated"))
        .with_detail("scope", serde_json::json!(parsed.scope.word())));
    }
    Ok(PurgeRequest {
        volume: super::resolve_opt(ctx, parsed.volume.as_deref())?,
        selector: parsed.selector.clone(),
        scope: parsed.scope,
        session: super::session(ctx),
    })
}

/// Most entries listed in each sample of a plan.
const SAMPLE: usize = 5;

/// Most operation numbers listed as operations that cannot be undone.
const LISTED_OPS: usize = 200;

/// Whose an entry is, seen from the session that runs the purge.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Owner {
    /// Made by the current session; with no session in the request, every
    /// entry of the account.
    OwnSession,
    /// Made by the same account in another session, or in no recorded one.
    OtherSessions,
    /// Made by another account that shares the log of the volume.
    OtherAccounts,
}

impl Owner {
    const ALL: [Self; 3] = [Self::OwnSession, Self::OtherSessions, Self::OtherAccounts];

    /// Returns the group of the purge candidate relative to the current session.
    fn of(entry: &PurgeCandidate, current: Option<&SessionId>) -> Self {
        if !entry.own {
            Self::OtherAccounts
        } else if current.is_none_or(|session| entry.session.as_ref() == Some(session)) {
            Self::OwnSession
        } else {
            Self::OtherSessions
        }
    }

    /// Returns the key of the group.
    fn key(self) -> &'static str {
        match self {
            Self::OwnSession => "own_session",
            Self::OtherSessions => "other_sessions",
            Self::OtherAccounts => "other_accounts",
        }
    }
}

/// What a purge releases, as the preview and the result report it.
struct Described {
    /// Counters and samples, the `after` of the `effect` record.
    fields: Fields,
    /// The operations that cannot be undone afterwards, ascending.
    ops: Vec<OpId>,
    /// One line for the irreversible marker.
    detail: String,
}

/// Returns the tally of the candidates as a value.
fn tally(entries: &[&PurgeCandidate]) -> Value {
    let mut fields = Fields::new();
    fields.insert(
        "entries".to_owned(),
        records::number(records::count(entries.len())),
    );
    let bytes = entries
        .iter()
        .fold(0_u64, |sum, entry| sum.saturating_add(entry.bytes));
    fields.insert("bytes".to_owned(), Value::Size(Size::from_bytes(bytes)));
    Value::Map(fields)
}

/// Returns the sample of the candidate as a value.
fn sample(entry: &PurgeCandidate, current: Option<&SessionId>) -> Value {
    let mut fields = Fields::new();
    fields.insert("op".to_owned(), records::number(entry.op.0));
    fields.insert(
        "time".to_owned(),
        Value::Instant(Instant::saturating_from_wall(entry.time)),
    );
    fields.insert("files".to_owned(), records::number(entry.files));
    fields.insert(
        "bytes".to_owned(),
        Value::Size(Size::from_bytes(entry.bytes)),
    );
    fields.insert(
        "owner".to_owned(),
        Value::Text(Owner::of(entry, current).key().to_owned()),
    );
    if let Some(session) = &entry.session {
        fields.insert("session".to_owned(), Value::Text(session.0.clone()));
    }
    fields.insert("pinned".to_owned(), Value::Bool(entry.pinned));
    Value::Map(fields)
}

/// Counters of the entries that a purge releases: how many, from which
/// operation number and date to which, the bytes freed, the division into
/// the entries of the current session, of other sessions and of other
/// accounts, per session and per account, and the oldest and the largest
/// entries.
fn describe(entries: &[PurgeCandidate], current: Option<&SessionId>) -> Described {
    let mut fields = Fields::new();
    let bytes = entries
        .iter()
        .fold(0_u64, |sum, entry| sum.saturating_add(entry.bytes));
    fields.insert(
        "entries".to_owned(),
        records::number(records::count(entries.len())),
    );
    fields.insert("bytes".to_owned(), Value::Size(Size::from_bytes(bytes)));
    let ops: Vec<OpId> = entries.iter().map(|entry| entry.op).collect();
    if let (Some(first), Some(last)) = (entries.first(), entries.last()) {
        fields.insert("first_op".to_owned(), records::number(first.op.0));
        fields.insert("last_op".to_owned(), records::number(last.op.0));
    }
    let oldest = entries.iter().map(|entry| entry.time).min();
    let newest = entries.iter().map(|entry| entry.time).max();
    if let (Some(oldest), Some(newest)) = (oldest, newest) {
        fields.insert(
            "oldest".to_owned(),
            Value::Instant(Instant::saturating_from_wall(oldest)),
        );
        fields.insert(
            "newest".to_owned(),
            Value::Instant(Instant::saturating_from_wall(newest)),
        );
    }
    let pinned = entries.iter().filter(|entry| entry.pinned).count();
    fields.insert("pinned".to_owned(), records::number(records::count(pinned)));
    let mut owners = Fields::new();
    for owner in Owner::ALL {
        let group: Vec<&PurgeCandidate> = entries
            .iter()
            .filter(|entry| Owner::of(entry, current) == owner)
            .collect();
        owners.insert(owner.key().to_owned(), tally(&group));
    }
    fields.insert("by_owner".to_owned(), Value::Map(owners));
    let mut sessions: std::collections::BTreeMap<String, Vec<&PurgeCandidate>> =
        std::collections::BTreeMap::new();
    let mut accounts: std::collections::BTreeMap<String, Vec<&PurgeCandidate>> =
        std::collections::BTreeMap::new();
    for entry in entries {
        let session = entry
            .session
            .as_ref()
            .map_or_else(|| "(none)".to_owned(), |session| session.0.clone());
        sessions.entry(session).or_default().push(entry);
        let account = entry
            .account
            .clone()
            .unwrap_or_else(|| "(not recorded)".to_owned());
        accounts.entry(account).or_default().push(entry);
    }
    let grouped = |groups: std::collections::BTreeMap<String, Vec<&PurgeCandidate>>| {
        Value::Map(
            groups
                .into_iter()
                .map(|(name, group)| (name, tally(&group)))
                .collect(),
        )
    };
    fields.insert("by_session".to_owned(), grouped(sessions));
    fields.insert("by_account".to_owned(), grouped(accounts));
    let mut largest: Vec<&PurgeCandidate> = entries.iter().collect();
    largest.sort_by(|a, b| b.bytes.cmp(&a.bytes).then(a.op.cmp(&b.op)));
    fields.insert(
        "oldest_entries".to_owned(),
        Value::List(
            entries
                .iter()
                .take(SAMPLE)
                .map(|entry| sample(entry, current))
                .collect(),
        ),
    );
    fields.insert(
        "largest_entries".to_owned(),
        Value::List(
            largest
                .into_iter()
                .take(SAMPLE)
                .map(|entry| sample(entry, current))
                .collect(),
        ),
    );
    fields.insert(
        "cannot_be_undone".to_owned(),
        records::op_list(ops.get(..LISTED_OPS.min(ops.len())).unwrap_or_default()),
    );
    let count_of = |owner: Owner| {
        entries
            .iter()
            .filter(|entry| Owner::of(entry, current) == owner)
            .count()
    };
    let range = match (entries.first(), entries.last()) {
        (Some(first), Some(last)) if first.op == last.op => format!("operation {}", first.op.0),
        (Some(first), Some(last)) => format!("operations {} to {}", first.op.0, last.op.0),
        _ => String::new(),
    };
    let detail = format!(
        "{range}: {} entries, {bytes} bytes; own session {}, other sessions {}, other accounts {}; \
         the entries are removed for good and these operations can no longer be undone",
        entries.len(),
        count_of(Owner::OwnSession),
        count_of(Owner::OtherSessions),
        count_of(Owner::OtherAccounts),
    );
    Described {
        fields,
        ops,
        detail,
    }
}

/// Returns the irreversible entry that describes the purge.
fn purged(described: &Described) -> Option<IrreversibleEntry> {
    let mut entry = records::marker(Irreversible::Purged, &described.ops)?;
    entry.detail = Some(described.detail.clone());
    Some(entry)
}

/// The `trash.purge` command.
pub(super) struct Purge;

impl StageImpl for Purge {
    /// Returns the descriptor of the purge stage.
    fn descriptor(&self) -> StageDescriptor {
        super::source(NAME)
    }

    /// Checks the arguments statically and returns the static information.
    fn check(&self, args: &BoundArgs, _ctx: &CheckCtx<'_>) -> Result<StaticInfo> {
        Ok(super::static_info(
            parse(args)?.volume.into_iter().collect(),
        ))
    }

    /// Returns the stage as an effect stage.
    fn as_effect(&self) -> Option<&dyn EffectStage> {
        Some(self)
    }
}

impl EffectStage for Purge {
    /// Plans the release; the plan states that the effect is irreversible.
    fn plan<'a>(
        &'a self,
        args: &'a BoundArgs,
        _input: StageInput<'a>,
        ctx: &'a ExecCtx,
    ) -> Result<EffectPlan> {
        let parsed = parse(args)?;
        let request = request(&parsed, ctx)?;
        let candidates = super::store(ctx)?.purge_plan(&request)?.candidates;
        let described = describe(&candidates, super::session(ctx).as_ref());
        // `apply` describes the entries from this plan rather than listing
        // the entries of the volume a second time.
        let mut plan = EffectPlan::new().with_state(PurgePlan {
            candidates: candidates.clone(),
        });
        plan.irreversible.extend(purged(&described));
        let effect = Effect {
            targets: Some(records::count(candidates.len())),
            after: Some(Value::Map(described.fields)),
            ..records::effect(NAME, EffectStatus::Planned)
        };
        plan.preview.push(Record::from(effect));
        Ok(plan)
    }

    /// Applies the planned effect of the stage.
    fn apply<'a>(
        &'a self,
        args: &'a BoundArgs,
        mut plan: EffectPlan,
        _tx: &mut dyn MutationTx,
        ctx: &'a ExecCtx,
    ) -> Result<EffectOutcome<'a>> {
        ctx.checkpoint()?;
        let parsed = parse(args)?;
        let request = request(&parsed, ctx)?;
        let store = super::store(ctx)?;
        // The release takes the entries that the plan described, so an entry
        // committed between the plan and the release, which the preview did
        // not show, is not released without being described.
        let (mut candidates, request) = match plan.take_state::<PurgePlan>() {
            Some(planned) => {
                let ids = planned.candidates.iter().map(|entry| entry.op).collect();
                let planned_request = PurgeRequest {
                    selector: PurgeSelector::Ids(ids),
                    ..request
                };
                (planned.candidates, planned_request)
            }
            None => (store.purge_plan(&request)?.candidates, request),
        };
        let result = store.purge(&request)?;
        candidates.retain(|entry| result.released.contains(&entry.op));
        let described = describe(&candidates, super::session(ctx).as_ref());
        let mut after = described.fields.clone();
        after.insert("released".to_owned(), records::op_list(&result.released));
        after.insert(
            "bytes".to_owned(),
            Value::Size(Size::from_bytes(result.bytes)),
        );
        let summary = [("released".to_owned(), records::count(result.released.len()))]
            .into_iter()
            .collect();
        let effect = nurt_contracts::record::Effect {
            targets: Some(records::count(result.released.len())),
            summary: Some(summary),
            after: Some(Value::Map(after)),
            ..records::effect(NAME, EffectStatus::Ok)
        };
        let irreversible = purged(&Described {
            ops: result.released.clone(),
            ..described
        })
        .into_iter()
        .collect();
        Ok(records::outcome(effect, Vec::new(), irreversible))
    }
}

#[cfg(test)]
mod tests {
    use nurt_contracts::error::ErrorCode;
    use nurt_contracts::log::OpId;
    use nurt_contracts::value::Value;

    use super::super::testing::{Env, apply, apply_planned, call, plan};
    use super::*;

    /// Covers the case: the release takes the entries of the plan; an entry
    /// committed between the plan and the release, which the preview did not
    /// describe, stays available.
    #[test]
    fn the_release_takes_the_entries_of_the_plan_only() {
        let env = Env::new();
        env.three_operations();
        let ctx = env.ctx(NAME);
        let args = call(NAME, &[]);
        let planned = plan(&Purge, &args, &ctx).unwrap();
        let late_file = env.seed("late.txt", b"one");
        let late = env.write(&late_file, b"two");
        let done = apply_planned(&env, &Purge, &args, planned, &ctx).unwrap();
        let after = done.records[0].get("after").unwrap();
        let Some(Value::List(released)) = after.get("released") else {
            panic!("the result lists the released entries: {after:?}");
        };
        assert_eq!(released.len(), 3);
        let late_number = i64::try_from(late.0).unwrap();
        assert!(!released.contains(&Value::Int(late_number)));
        assert_eq!(env.available(), 1);
    }

    /// Covers the case: releases the selected entries.
    #[test]
    fn releases_the_selected_entries() {
        let env = Env::new();
        env.three_operations();
        let ctx = env.ctx(NAME);
        let args = call(NAME, &[("id", Value::List(vec![Value::Int(2)]))]);
        let planned = plan(&Purge, &args, &ctx).unwrap();
        assert_eq!(planned.irreversible[0].reason, Irreversible::Purged);

        let done = apply(&env, &Purge, &args, &ctx).unwrap();
        let after = done.records[0].get("after").unwrap();
        assert_eq!(
            after.get("released"),
            Some(&Value::List(vec![Value::Int(2)]))
        );
        assert_eq!(done.irreversible[0].reason, Irreversible::Purged);
        assert_eq!(done.irreversible[0].count, Some(1));
        assert_eq!(env.available(), 2);
    }

    /// Covers the case: the scope all accounts needs the privilege elevated in the preview too.
    #[test]
    fn the_scope_all_accounts_needs_the_privilege_elevated_in_the_preview_too() {
        let env = Env::new();
        env.three_operations();
        let ctx = env.ctx(NAME);
        let args = call(NAME, &[("scope", Value::Enum("all_accounts".to_owned()))]);
        for error in [
            plan(&Purge, &args, &ctx).unwrap_err(),
            apply(&env, &Purge, &args, &ctx).unwrap_err(),
        ] {
            assert_eq!(error.code(), ErrorCode::Privilege, "{error}");
        }
        assert_eq!(env.available(), 3, "nothing was released");
    }

    /// Covers the case: an unknown scope is an invalid value.
    #[test]
    fn an_unknown_scope_is_an_invalid_value() {
        let env = Env::new();
        env.three_operations();
        let ctx = env.ctx(NAME);
        let args = call(NAME, &[("scope", Value::Enum("everything".to_owned()))]);
        let error = plan(&Purge, &args, &ctx).unwrap_err();
        assert_eq!(error.code(), ErrorCode::InvalidValue);
    }

    /// Returns the integer held by the value, or zero.
    fn int(value: Option<&Value>) -> i64 {
        match value {
            Some(Value::Int(number)) => *number,
            other => panic!("expected an integer, found {other:?}"),
        }
    }

    /// Operations 1 and 2 of the session `s1` and operation 3 of `s2`.
    fn two_sessions(env: &Env) {
        for (session, name) in [("s1", "a.txt"), ("s1", "b.txt"), ("s2", "c.txt")] {
            let target = env.seed(name, name.as_bytes());
            env.write_in(Some(session), &target, b"changed content");
        }
    }

    /// Covers the case: the preview lists what would be released and releases nothing.
    #[test]
    fn the_preview_lists_what_would_be_released_and_releases_nothing() {
        let env = Env::new();
        two_sessions(&env);
        let ctx = env.ctx(NAME);
        let args = call(NAME, &[("scope", Value::Enum("account".to_owned()))]);
        let planned = plan(&Purge, &args, &ctx).unwrap();

        let record = &planned.preview[0];
        assert_eq!(record.get("targets"), Some(&Value::Int(3)), "{record:?}");
        let after = record.get("after").unwrap();
        assert_eq!(int(after.get("entries")), 3);
        assert_eq!(
            (int(after.get("first_op")), int(after.get("last_op"))),
            (1, 3)
        );
        assert!(matches!(after.get("oldest"), Some(Value::Instant(_))));
        assert!(matches!(after.get("bytes"), Some(Value::Size(size)) if size.bytes() > 0));
        assert_eq!(env.available(), 3);
    }

    /// Covers the case: the preview groups the entries by owner and session.
    #[test]
    fn the_preview_groups_the_entries_by_owner_and_session() {
        let env = Env::new();
        two_sessions(&env);
        let ctx = env.ctx(NAME);
        let args = call(NAME, &[("scope", Value::Enum("account".to_owned()))]);
        let planned = plan(&Purge, &args, &ctx).unwrap();

        let after = planned.preview[0].get("after").unwrap();
        let owners = after.get("by_owner").unwrap();
        assert_eq!(int(owners.get("own_session").unwrap().get("entries")), 2);
        assert_eq!(int(owners.get("other_sessions").unwrap().get("entries")), 1);
        assert_eq!(int(owners.get("other_accounts").unwrap().get("entries")), 0);
        let sessions = after.get("by_session").unwrap();
        assert_eq!(int(sessions.get("s1").unwrap().get("entries")), 2);
        assert_eq!(int(sessions.get("s2").unwrap().get("entries")), 1);
    }

    /// Covers the case: the preview names the oldest entries and what cannot be undone.
    #[test]
    fn the_preview_names_the_oldest_entries_and_what_cannot_be_undone() {
        let env = Env::new();
        two_sessions(&env);
        let ctx = env.ctx(NAME);
        let args = call(NAME, &[("scope", Value::Enum("account".to_owned()))]);
        let planned = plan(&Purge, &args, &ctx).unwrap();

        let after = planned.preview[0].get("after").unwrap();
        let oldest = after.get("oldest_entries").unwrap();
        assert!(matches!(oldest, Value::List(items) if items.len() == 3));
        assert_eq!(
            after.get("cannot_be_undone"),
            Some(&Value::List(vec![
                Value::Int(1),
                Value::Int(2),
                Value::Int(3)
            ]))
        );
        assert_eq!(env.available(), 3);
    }

    /// Covers the case: the preview marks the release as irreversible and names what is lost.
    #[test]
    fn the_preview_marks_the_release_as_irreversible_and_names_what_is_lost() {
        let env = Env::new();
        two_sessions(&env);
        let ctx = env.ctx(NAME);
        let args = call(NAME, &[("scope", Value::Enum("account".to_owned()))]);
        let planned = plan(&Purge, &args, &ctx).unwrap();

        let marker = &planned.irreversible[0];
        assert_eq!(marker.reason, Irreversible::Purged);
        assert_eq!(marker.count, Some(3));
        let detail = marker.detail.as_deref().unwrap();
        assert!(detail.contains("operations 1 to 3"), "{detail}");
        assert!(detail.contains("other sessions 1"), "{detail}");
        assert!(detail.contains("can no longer be undone"), "{detail}");
        assert_eq!(env.available(), 3);
    }

    /// Covers the case: the result carries the counters of the preview.
    #[test]
    fn the_result_carries_the_counters_of_the_preview() {
        let env = Env::new();
        two_sessions(&env);
        let ctx = env.ctx(NAME);
        let args = call(
            NAME,
            &[
                ("id", Value::List(vec![Value::Int(2), Value::Int(3)])),
                ("scope", Value::Enum("account".to_owned())),
            ],
        );
        let preview = plan(&Purge, &args, &ctx).unwrap().preview[0]
            .get("after")
            .unwrap()
            .clone();
        let done = apply(&env, &Purge, &args, &ctx).unwrap();
        let after = done.records[0].get("after").unwrap();
        for key in [
            "entries",
            "first_op",
            "last_op",
            "by_owner",
            "by_session",
            "by_account",
        ] {
            assert_eq!(after.get(key), preview.get(key), "{key}");
        }
        assert_eq!(
            after.get("released"),
            Some(&Value::List(vec![Value::Int(2), Value::Int(3)]))
        );
        assert_eq!(done.records[0].get("targets"), Some(&Value::Int(2)));
        assert_eq!(done.irreversible[0].count, Some(2));
        assert!(done.irreversible[0].detail.is_some());
        assert_eq!(env.available(), 1);
    }

    /// Covers the case: a selection without entries gives an empty plan and no irreversible marker.
    #[test]
    fn a_selection_without_entries_gives_an_empty_plan_and_no_irreversible_marker() {
        let env = Env::new();
        two_sessions(&env);
        let ctx = env.ctx(NAME);
        let args = call(NAME, &[("id", Value::List(vec![Value::Int(99)]))]);
        let planned = plan(&Purge, &args, &ctx).unwrap();
        assert_eq!(planned.preview[0].get("targets"), Some(&Value::Int(0)));
        assert!(planned.irreversible.is_empty());
    }

    /// Covers the case: entries of other accounts are a group of their own.
    #[test]
    fn entries_of_other_accounts_are_a_group_of_their_own() {
        use nurt_contracts::env::WallTime;

        let entry = |op: u64, own: bool, session: Option<&str>| PurgeCandidate {
            op: OpId(op),
            session: session.map(|session| SessionId(session.to_owned())),
            account: Some(if own { "me" } else { "them" }.to_owned()),
            own,
            time: WallTime::from_unix_nanos(i128::from(op) * 1_000_000_000),
            files: 1,
            bytes: op * 10,
            pinned: false,
        };
        let entries = [
            entry(1, true, Some("mine")),
            entry(2, true, Some("another")),
            entry(3, false, Some("mine")),
            entry(4, true, None),
        ];
        let current = SessionId("mine".to_owned());
        let owners: Vec<Owner> = entries
            .iter()
            .map(|entry| Owner::of(entry, Some(&current)))
            .collect();
        assert_eq!(
            owners,
            [
                Owner::OwnSession,
                Owner::OtherSessions,
                Owner::OtherAccounts,
                Owner::OtherSessions
            ]
        );
        assert_eq!(Owner::of(&entries[1], None), Owner::OwnSession);
        let described = describe(&entries, Some(&current));
        let largest = described.fields.get("largest_entries").unwrap();
        assert!(
            matches!(largest, Value::List(items) if items[0].get("op") == Some(&Value::Int(4)))
        );
    }

    /// Covers the case: an unknown volume is not found.
    #[test]
    fn an_unknown_volume_is_not_found() {
        let env = Env::new();
        env.three_operations();
        let ctx = env.ctx(NAME);
        let args = call(
            NAME,
            &[("volume", Value::Path(nurt_testkit::paths::abs("/srv")))],
        );
        let error = apply(&env, &Purge, &args, &ctx).err().unwrap();
        assert_eq!(error.code, ErrorCode::NotFound);
        assert_eq!(env.available(), 3);
    }

    /// Covers the case: the word all selects every volume whether given as word or text.
    #[test]
    fn the_word_all_selects_every_volume_whether_given_as_word_or_text() {
        for value in [Value::Enum("all".to_owned()), Value::Text("all".to_owned())] {
            let parsed = parse(&call(NAME, &[("volume", value)])).unwrap();
            assert_eq!(parsed.volume, None);
            assert_eq!(parsed.selector, PurgeSelector::All);
        }
        let path = parse(&call(NAME, &[("volume", Value::Path("all".to_owned()))])).unwrap();
        assert_eq!(path.volume.as_deref(), Some("all"));
        let other = parse(&call(NAME, &[("volume", Value::Text("ALL".to_owned()))])).unwrap();
        assert_eq!(other.volume.as_deref(), Some("ALL"));
    }

    /// Covers the case: rejects volumes of a wrong type and empty or invalid entry lists.
    #[test]
    fn rejects_volumes_of_a_wrong_type_and_empty_or_invalid_entry_lists() {
        let wrong = parse(&call(NAME, &[("volume", Value::Int(1))])).unwrap_err();
        assert_eq!(wrong.code, ErrorCode::Type);
        let empty = call(NAME, &[("id", Value::List(Vec::new()))]);
        assert_eq!(parse(&empty).unwrap_err().code, ErrorCode::InvalidValue);
        for number in [0, -1] {
            let args = call(NAME, &[("up_to", Value::Int(number))]);
            assert_eq!(parse(&args).unwrap_err().code, ErrorCode::InvalidValue);
        }
        let mixed = call(
            NAME,
            &[(
                "id",
                Value::List(vec![Value::Int(1), Value::Text("x".to_owned())]),
            )],
        );
        assert_eq!(parse(&mixed).unwrap_err().code, ErrorCode::Type);
        let single = call(NAME, &[("id", Value::Int(7))]);
        assert_eq!(
            parse(&single).unwrap().selector,
            PurgeSelector::Ids(vec![OpId(7)])
        );
    }

    /// Covers the case: selects one form of release.
    #[test]
    fn selects_one_form_of_release() {
        let all = parse(&call(NAME, &[])).unwrap();
        assert_eq!((all.volume, all.selector), (None, PurgeSelector::All));
        let up_to = parse(&call(NAME, &[("up_to", Value::Int(4))])).unwrap();
        assert_eq!(up_to.selector, PurgeSelector::UpTo(OpId(4)));
        let both = call(
            NAME,
            &[
                ("up_to", Value::Int(4)),
                ("id", Value::List(vec![Value::Int(2)])),
            ],
        );
        assert_eq!(parse(&both).unwrap_err().code, ErrorCode::InvalidValue);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
