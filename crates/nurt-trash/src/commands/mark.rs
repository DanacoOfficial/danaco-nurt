// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-trash::commands::mark
// Responsibility:   Stage of the `session.mark` command: names a point of the log of the session so that a task can be listed and undone as a unit.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Stage of the `session.mark` command: names a point of the log of the
//! session so that a task can be listed and undone as a unit.
//!
//! A mark records the newest operation number of the account at the time it
//! is set. `session.changes since: "name"`, `session.summary since: "name"`
//! and `undo since: "name"` then mean the operations of the session after
//! that number. Setting a mark takes no operation number and is not an entry
//! of the log; a mark set again under the same name moves to the new
//! point.

use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::log::{MarkRequest, MutationTx, SessionMark};
use nurt_contracts::record::{Effect, EffectStatus};
use nurt_contracts::stage::{
    BoundArgs, CheckCtx, EffectOutcome, EffectPlan, EffectStage, ExecCtx, StageDescriptor,
    StageImpl, StageInput, StaticInfo,
};
use nurt_contracts::value::{Fields, Instant, Record, RecordKind, Value};

use super::{Params, records};

const NAME: &str = "session.mark";

/// Arguments of `session.mark`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct MarkArgs {
    /// Name of the mark; `None` only lists the marks.
    name: Option<String>,
    /// Remove the mark.
    remove: bool,
}

/// Reads the arguments of `session.mark`.
pub(super) fn parse(args: &BoundArgs) -> Result<MarkArgs> {
    let params = Params::new(args);
    let name = params.text("name")?;
    let remove = params.flag("remove")?;
    if remove && name.is_none() {
        return Err(Error::new(
            ErrorCode::MissingParam,
            format!("`{NAME}` needs the name of the mark to remove for `name`"),
        ));
    }
    Ok(MarkArgs { name, remove })
}

/// Converts the session mark into a value.
fn mark_value(mark: &SessionMark) -> Value {
    let mut fields = Fields::new();
    fields.insert("name".to_owned(), Value::Text(mark.name.clone()));
    fields.insert("op".to_owned(), records::number(mark.op.0));
    fields.insert(
        "time".to_owned(),
        Value::Instant(Instant::saturating_from_wall(mark.time)),
    );
    Value::Map(fields)
}

/// Row of a mark: its name, the operation it follows and the time it was set.
/// `state` tells what the call did to the mark: `set` or `removed`; a listed
/// mark has none.
fn mark_row(mark: &SessionMark, state: Option<&str>) -> Record {
    let row = Record::new(RecordKind::Row)
        .with("name", Value::Text(mark.name.clone()))
        .with("op", records::number(mark.op.0))
        .with(
            "time",
            Value::Instant(Instant::saturating_from_wall(mark.time)),
        );
    match state {
        Some(state) => row.with("state", Value::Enum(state.to_owned())),
        None => row,
    }
}

/// Rows of a call: the marks of the session when it only lists them, otherwise
/// the one mark that was set, moved or removed.
fn rows(
    parsed: &MarkArgs,
    marks: &[SessionMark],
    changed: Option<&SessionMark>,
    previous: Option<&SessionMark>,
) -> Vec<Record> {
    match (&parsed.name, parsed.remove) {
        (None, _) => marks.iter().map(|mark| mark_row(mark, None)).collect(),
        (Some(_), true) => previous
            .map(|mark| mark_row(mark, Some("removed")))
            .into_iter()
            .collect(),
        (Some(_), false) => changed
            .map(|mark| mark_row(mark, Some("set")))
            .into_iter()
            .collect(),
    }
}

/// `effect` record of a call: the marks of the session after it, and the mark
/// that was set, moved or removed. The record states no number of targets: a
/// mark is not a selection of targets, so the report does not say that nothing
/// matched.
fn effect(parsed: &MarkArgs, marks: &[SessionMark], changed: Option<&SessionMark>) -> Effect {
    let mut after = Fields::new();
    after.insert(
        "marks".to_owned(),
        Value::List(marks.iter().map(mark_value).collect()),
    );
    if let Some(mark) = changed {
        after.insert("mark".to_owned(), mark_value(mark));
    }
    let action = match (&parsed.name, parsed.remove) {
        (None, _) => "list",
        (Some(_), true) => "remove",
        (Some(_), false) => "set",
    };
    let summary = [("marks", marks.len())]
        .into_iter()
        .map(|(name, len)| (name.to_owned(), records::count(len)))
        .collect();
    Effect {
        summary: Some(summary),
        action: Some(action.to_owned()),
        after: Some(Value::Map(after)),
        ..records::effect(NAME, EffectStatus::Ok)
    }
}

/// Returns the session of the request.
///
/// # Errors
///
/// Returns an invalid-value error when the request has no session.
fn session_of(ctx: &ExecCtx) -> Result<nurt_contracts::log::SessionId> {
    super::session(ctx).ok_or_else(|| {
        Error::new(
            ErrorCode::InvalidValue,
            format!("`{NAME}` belongs to a session; set the request option `session`"),
        )
    })
}

/// The `session.mark` command.
pub(super) struct Mark;

impl StageImpl for Mark {
    /// Returns the descriptor of the mark stage.
    fn descriptor(&self) -> StageDescriptor {
        super::source(NAME)
    }

    /// Checks the arguments statically and returns the static information.
    fn check(&self, args: &BoundArgs, _ctx: &CheckCtx<'_>) -> Result<StaticInfo> {
        parse(args)?;
        Ok(StaticInfo::default())
    }

    /// Returns the stage as an effect stage.
    fn as_effect(&self) -> Option<&dyn EffectStage> {
        Some(self)
    }
}

impl EffectStage for Mark {
    /// Plans the effect of the stage for the given arguments.
    fn plan<'a>(
        &'a self,
        args: &'a BoundArgs,
        _input: StageInput<'a>,
        _ctx: &'a ExecCtx,
    ) -> Result<EffectPlan> {
        parse(args)?;
        let mut plan = EffectPlan::new();
        plan.preview.push(records::planned(NAME));
        Ok(plan)
    }

    /// Sets, moves or removes the mark, then lists the marks of the session.
    fn apply<'a>(
        &'a self,
        args: &'a BoundArgs,
        _plan: EffectPlan,
        _tx: &mut dyn MutationTx,
        ctx: &'a ExecCtx,
    ) -> Result<EffectOutcome<'a>> {
        ctx.checkpoint()?;
        let parsed = parse(args)?;
        let session = session_of(ctx)?;
        let store = super::store(ctx)?;
        let (changed, previous) = match &parsed.name {
            None => (None, None),
            Some(name) => {
                let outcome = store.mark_session(&MarkRequest {
                    session: session.clone(),
                    name: name.clone(),
                    remove: parsed.remove,
                })?;
                (outcome.mark, outcome.previous)
            }
        };
        let marks = store.session_marks(&session)?;
        Ok(records::outcome_with_rows(
            effect(&parsed, &marks, changed.as_ref()),
            Vec::new(),
            rows(&parsed, &marks, changed.as_ref(), previous.as_ref()),
        ))
    }
}

#[cfg(test)]
mod tests {
    use nurt_contracts::error::ErrorCode;
    use nurt_contracts::value::Value;

    use super::super::testing::{Env, apply, call};
    use super::*;

    /// Converts the string into a text value.
    fn text(value: &str) -> Value {
        Value::Text(value.to_owned())
    }

    /// Returns the names and the numbers of the marks of the finished test operation.
    fn marks_of(done: &super::super::testing::Done) -> Vec<(String, i64)> {
        let effect = Effect::try_from(done.records[0].clone()).unwrap();
        let Some(Value::Map(after)) = effect.after else {
            panic!("the record has no `after`");
        };
        let Some(Value::List(marks)) = after.get("marks") else {
            panic!("the record lists no marks");
        };
        marks
            .iter()
            .map(|mark| {
                let Value::Map(fields) = mark else {
                    panic!("a mark is not a map");
                };
                let (Some(Value::Text(name)), Some(Value::Int(op))) =
                    (fields.get("name"), fields.get("op"))
                else {
                    panic!("a mark lacks its name or number");
                };
                (name.clone(), *op)
            })
            .collect()
    }

    /// Covers the case: sets moves lists and removes marks without an entry.
    #[test]
    fn sets_moves_lists_and_removes_marks_without_an_entry() {
        let env = Env::new();
        let a = env.seed("a.txt", b"a");
        env.write(&a, b"A");
        let ctx = env.ctx(NAME);
        let set = apply(&env, &Mark, &call(NAME, &[("name", text("build"))]), &ctx).unwrap();
        assert_eq!(marks_of(&set), [("build".to_owned(), 1)]);
        env.write(&a, b"AA");
        let again = apply(&env, &Mark, &call(NAME, &[("name", text("test"))]), &ctx).unwrap();
        assert_eq!(
            marks_of(&again),
            [("build".to_owned(), 1), ("test".to_owned(), 2)]
        );
        let moved = apply(&env, &Mark, &call(NAME, &[("name", text("build"))]), &ctx).unwrap();
        assert_eq!(
            marks_of(&moved),
            [("build".to_owned(), 2), ("test".to_owned(), 2)]
        );
        let listed = apply(&env, &Mark, &call(NAME, &[]), &ctx).unwrap();
        assert_eq!(marks_of(&listed).len(), 2);
        let args = call(
            NAME,
            &[("name", text("build")), ("remove", Value::Bool(true))],
        );
        let removed = apply(&env, &Mark, &args, &ctx).unwrap();
        assert_eq!(marks_of(&removed), [("test".to_owned(), 2)]);
        assert_eq!(env.available(), 2, "marks are not entries");
    }

    /// Covers the case: the rows say what the call did and the effect states no targets.
    #[test]
    fn the_rows_say_what_the_call_did_and_the_effect_states_no_targets() {
        let env = Env::new();
        let a = env.seed("a.txt", b"a");
        env.write(&a, b"A");
        let ctx = env.ctx(NAME);
        let set = apply(&env, &Mark, &call(NAME, &[("name", text("build"))]), &ctx).unwrap();
        assert_eq!(set.records.len(), 2);
        let effect = Effect::try_from(set.records[0].clone()).unwrap();
        assert_eq!(effect.targets, None, "a mark is not a selection of targets");
        let row = &set.records[1];
        assert_eq!(row.kind, RecordKind::Row);
        assert_eq!(row.get("name"), Some(&text("build")));
        assert_eq!(row.get("op"), Some(&Value::Int(1)));
        assert_eq!(row.get("state"), Some(&Value::Enum("set".to_owned())));

        let listed = apply(&env, &Mark, &call(NAME, &[]), &ctx).unwrap();
        assert_eq!(listed.records.len(), 2);
        assert_eq!(listed.records[1].get("state"), None);

        let args = call(
            NAME,
            &[("name", text("build")), ("remove", Value::Bool(true))],
        );
        let removed = apply(&env, &Mark, &args, &ctx).unwrap();
        assert_eq!(removed.records.len(), 2);
        assert_eq!(removed.records[1].get("name"), Some(&text("build")));
        assert_eq!(
            removed.records[1].get("state"),
            Some(&Value::Enum("removed".to_owned()))
        );
    }

    /// Covers the case: rejects bad names missing marks and a call without a session.
    #[test]
    fn rejects_bad_names_missing_marks_and_a_call_without_a_session() {
        let env = Env::new();
        let ctx = env.ctx(NAME);
        for bad in ["", "  ", "7", "a\nb"] {
            let error = apply(&env, &Mark, &call(NAME, &[("name", text(bad))]), &ctx).unwrap_err();
            assert_eq!(error.code, ErrorCode::InvalidValue, "{bad:?}");
        }
        let args = call(
            NAME,
            &[("name", text("none")), ("remove", Value::Bool(true))],
        );
        assert_eq!(
            apply(&env, &Mark, &args, &ctx).unwrap_err().code,
            ErrorCode::NotFound
        );
        let nameless = call(NAME, &[("remove", Value::Bool(true))]);
        assert_eq!(parse(&nameless).unwrap_err().code, ErrorCode::MissingParam);
        let anonymous = env.ctx_with(NAME, |options| options.session = None);
        let args = call(NAME, &[("name", text("build"))]);
        assert_eq!(
            apply(&env, &Mark, &args, &anonymous).unwrap_err().code,
            ErrorCode::InvalidValue
        );
    }

    /// Covers the case: marks of other sessions are separate.
    #[test]
    fn marks_of_other_sessions_are_separate() {
        let env = Env::new();
        let first = env.ctx(NAME);
        let other = env.ctx_with(NAME, |options| options.session = Some("s2".to_owned()));
        let args = call(NAME, &[("name", text("build"))]);
        apply(&env, &Mark, &args, &first).unwrap();
        let listed = apply(&env, &Mark, &call(NAME, &[]), &other).unwrap();
        assert!(marks_of(&listed).is_empty());
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
