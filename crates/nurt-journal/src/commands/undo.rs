// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-journal::commands::undo
// Responsibility:   Stage of the `undo` command: restores the state that preceded selected journal entries, as a new journal entry.
// Dependencies:     nurt_contracts, nurt_testkit
// Author:           Danaco Official
// Version:          0.1.6, 2026-12-03
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Stage of the `undo` command: restores the state that preceded selected
//! journal entries, as a new journal entry.

use nurt_contracts::env::WallTime;
use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::journal::{
    MutationTx, OnConflict, OpId, Since, TargetPath, UndoRequest, UndoSelector,
};
use nurt_contracts::stage::{
    BoundArgs, CheckCtx, EffectOutcome, EffectPlan, EffectStage, ExecCtx, StageDescriptor,
    StageImpl, StageInput, StaticInfo,
};
use nurt_contracts::value::{self, Value};

use super::{Params, Point, records, resolve_point};

const NAME: &str = "undo";

const ON_CONFLICT: [(&str, OnConflict); 6] = [
    ("report", OnConflict::Report),
    ("force", OnConflict::Force),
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

/// Reads the arguments of `undo`.
pub(super) fn parse(args: &BoundArgs) -> Result<UndoArgs> {
    let params = Params::new(args);
    let id = params.op("id")?;
    let to = params.op("to")?;
    let file = params.path("file")?;
    let since = match params.value("since")? {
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
    };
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
    if matches!(since, Some(SinceArg::Time(_))) && file.is_none() {
        return Err(params.invalid(
            "`since` as a time applies only with `file`; give an operation number or a mark to select the session",
        ));
    }
    if all_sessions && to.is_none() {
        return Err(params
            .invalid("`all_sessions` applies only with `to`; add `to` or remove `all_sessions`"));
    }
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
                    ErrorCode::InvalidValue,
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

/// The `undo` command.
pub(super) struct Undo;

impl StageImpl for Undo {
    fn descriptor(&self) -> StageDescriptor {
        super::source(NAME)
    }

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

    fn as_effect(&self) -> Option<&dyn EffectStage> {
        Some(self)
    }
}

impl EffectStage for Undo {
    /// Plans the undo; for one entry or selected items of an entry the plan
    /// lists the items that the undo restores. In a preview of a range (`to`,
    /// `session`, `since`) the plan lists every effect: the files and the state
    /// they return to, the items that cannot be restored and why, the
    /// differences from the journal and the entries that are left alone.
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
                let preview = store.undo_preview(&request)?;
                plan.changes = records::preview_changes(&preview);
                plan.irreversible = records::preview_irreversible(&preview);
                if previewing || !preview.warnings.is_empty() {
                    plan.preview.push(records::preview_record(NAME, &preview));
                }
            }
            UndoSelector::To { .. } if previewing => {
                let preview = store.undo_preview(&request)?;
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
mod tests {
    use nurt_contracts::error::ErrorCode;
    use nurt_contracts::record::ChangeAction;
    use nurt_contracts::value::Value;

    use super::super::testing::{Env, apply, bare_ctx, call, plan, sample_path};
    use super::*;

    #[test]
    fn undoes_one_operation_as_a_new_entry() {
        let env = Env::new();
        let notes = env.seed("notes.txt", b"draft");
        env.write(&notes, b"final");
        let ctx = env.ctx(NAME);
        let args = call(NAME, &[("id", Value::Int(1))]);

        let planned = plan(&Undo, &args, &ctx).unwrap();
        assert_eq!(planned.changes.len(), 1);
        assert_eq!(planned.changes[0].action, ChangeAction::Modify);
        assert_eq!(env.read(&notes), b"final");

        let done = apply(&env, &Undo, &args, &ctx).unwrap();
        assert_eq!(env.read(&notes), b"draft");
        assert_eq!(done.changes.len(), 1);
        let effect = &done.records[0];
        assert_eq!(effect.get("op"), Some(&Value::Int(2)));
        assert_eq!(effect.get("kind"), Some(&Value::Text("undo".to_owned())));
        let after = effect.get("after").unwrap();
        assert_eq!(after.get("scope"), Some(&Value::Enum("op".to_owned())));
        assert_eq!(
            after.get("sources"),
            Some(&Value::List(vec![Value::Int(1)]))
        );
    }

    #[test]
    fn the_report_of_an_undo_carries_the_difference_of_a_text_file() {
        let env = Env::new();
        let notes = env.seed("notes.txt", b"one\ntwo\nthree\n");
        env.write(&notes, b"one\nTWO\nthree\n");
        let ctx = env.ctx(NAME);
        let args = call(NAME, &[("id", Value::Int(1))]);

        let done = apply(&env, &Undo, &args, &ctx).unwrap();

        let change = &done.changes[0];
        assert_eq!((change.added, change.removed), (Some(1), Some(1)));
        let hunks = change
            .diff
            .as_ref()
            .expect("an undo of a text file has hunks");
        assert_eq!(hunks.len(), 1);
        assert_eq!(hunks[0].lines, [" one", "-TWO", "+two", " three"]);
        assert_eq!(change.flags, None);
    }

    #[test]
    fn the_report_of_an_undo_marks_a_binary_file_instead_of_showing_a_difference() {
        let env = Env::new();
        let image = env.seed("image.bin", b"\0\x01\x02");
        env.write(&image, b"\0\x03\x04");
        let ctx = env.ctx(NAME);
        let args = call(NAME, &[("id", Value::Int(1))]);

        let done = apply(&env, &Undo, &args, &ctx).unwrap();

        let change = &done.changes[0];
        assert_eq!(change.diff, None);
        assert_eq!(change.flags.as_deref(), Some(&["binary".to_owned()][..]));
    }

    #[test]
    fn an_undo_of_a_removal_creates_the_file_again_and_shows_its_content() {
        let env = Env::new();
        let notes = env.seed("notes.txt", b"one\ntwo\n");
        env.remove(&notes);
        let ctx = env.ctx(NAME);
        let args = call(NAME, &[("id", Value::Int(1))]);

        let done = apply(&env, &Undo, &args, &ctx).unwrap();

        let change = &done.changes[0];
        assert_eq!(change.action, ChangeAction::Create);
        let hunks = change.diff.as_ref().expect("a created file has hunks");
        assert_eq!(hunks[0].lines, ["+one", "+two"]);
    }

    #[test]
    fn undoes_the_latest_operation_without_a_selection() {
        let env = Env::new();
        let notes = env.seed("notes.txt", b"draft");
        env.write(&notes, b"final");
        let ctx = env.ctx(NAME);
        let args = call(NAME, &[]);
        let planned = plan(&Undo, &args, &ctx).unwrap();
        assert!(planned.changes.is_empty());
        assert_eq!(planned.preview.len(), 1);
        apply(&env, &Undo, &args, &ctx).unwrap();
        assert_eq!(env.read(&notes), b"draft");
    }

    #[test]
    fn an_unknown_operation_is_reported_before_anything_is_written() {
        let env = Env::new();
        let ctx = env.ctx(NAME);
        let args = call(NAME, &[("id", Value::Int(7))]);
        let error = plan(&Undo, &args, &ctx).unwrap_err();
        assert_eq!(error.code, ErrorCode::JournalNoop);
        let error = apply(&env, &Undo, &args, &ctx).err().unwrap();
        assert_eq!(error.code, ErrorCode::JournalNoop);
    }

    #[test]
    fn needs_the_bound_program_of_the_request() {
        let ctx = bare_ctx(NAME);
        let error = request(&parse(&call(NAME, &[])).unwrap(), &ctx).unwrap_err();
        assert_eq!(error.code, ErrorCode::StageFailed);
        assert!(error.message.contains("bound program"));
    }

    fn instant() -> Value {
        Value::Instant(value::Instant::from_unix_nanos(1_700_000_000_000_000_000))
    }

    #[test]
    fn since_accepts_numbers_instants_and_marks_only() {
        let given = |since: Value| call(NAME, &[("file", sample_path()), ("since", since)]);
        assert!(matches!(
            parse(&given(Value::Int(2))).unwrap().selection,
            Selection::File {
                since: Some(SinceArg::Op(OpId(2))),
                ..
            }
        ));
        assert!(matches!(
            parse(&given(instant())).unwrap().selection,
            Selection::File {
                since: Some(SinceArg::Time(_)),
                ..
            }
        ));
        assert!(matches!(
            parse(&given(Value::Text("task".to_owned()))).unwrap().selection,
            Selection::File {
                since: Some(SinceArg::Mark(name)),
                ..
            } if name == "task"
        ));
        assert_eq!(
            parse(&given(Value::Bool(true))).unwrap_err().code,
            ErrorCode::Type
        );
        for number in [0, -1] {
            let error = parse(&given(Value::Int(number))).unwrap_err();
            assert_eq!(error.code, ErrorCode::InvalidValue);
        }
        let empty = parse(&given(Value::Text(" ".to_owned()))).unwrap_err();
        assert_eq!(empty.code, ErrorCode::InvalidValue);
    }

    fn after_of(done: &super::super::testing::Done) -> Value {
        done.records[0].get("after").cloned().unwrap()
    }

    #[test]
    fn undoes_every_operation_of_the_session_and_none_of_another() {
        let env = Env::new();
        let a = env.seed("a.txt", b"a0");
        let b = env.seed("b.txt", b"b0");
        let c = env.seed("c.txt", b"c0");
        env.write(&a, b"a1");
        env.write_in(Some("s2"), &b, b"b1");
        env.write(&c, b"c1");
        let ctx = env.ctx(NAME);
        let args = call(NAME, &[("session", Value::Bool(true))]);
        let done = apply(&env, &Undo, &args, &ctx).unwrap();
        assert_eq!(env.read(&a), b"a0");
        assert_eq!(
            env.read(&b),
            b"b1",
            "the operation of another session stays"
        );
        assert_eq!(env.read(&c), b"c0");
        let after = after_of(&done);
        assert_eq!(after.get("scope"), Some(&Value::Enum("to".to_owned())));
        assert_eq!(
            after.get("sources"),
            Some(&Value::List(vec![Value::Int(3), Value::Int(1)]))
        );
        let Some(Value::List(skipped)) = after.get("skipped") else {
            panic!("the result lists no skipped operations");
        };
        assert_eq!(skipped.len(), 1);
        assert_eq!(skipped[0].get("op"), Some(&Value::Int(2)));
        let redo = apply(
            &env,
            &super::super::redo::Redo,
            &call("redo", &[]),
            &env.ctx("redo"),
        )
        .unwrap();
        assert_eq!(redo.changes.len(), 2);
        assert_eq!(env.read(&a), b"a1");
        assert_eq!(env.read(&c), b"c1");
    }

    #[test]
    fn undoes_the_operations_after_a_mark_only() {
        let env = Env::new();
        let a = env.seed("a.txt", b"a0");
        let b = env.seed("b.txt", b"b0");
        let c = env.seed("c.txt", b"c0");
        env.write(&a, b"a1");
        env.mark("s1", "task");
        env.write(&b, b"b1");
        env.write(&c, b"c1");
        let ctx = env.ctx(NAME);
        let args = call(NAME, &[("since", Value::Text("task".to_owned()))]);
        let done = apply(&env, &Undo, &args, &ctx).unwrap();
        assert_eq!(env.read(&a), b"a1", "the operation before the mark stays");
        assert_eq!(env.read(&b), b"b0");
        assert_eq!(env.read(&c), b"c0");
        assert_eq!(
            after_of(&done).get("sources"),
            Some(&Value::List(vec![Value::Int(3), Value::Int(2)]))
        );
        let unknown = call(NAME, &[("since", Value::Text("other".to_owned()))]);
        assert_eq!(
            apply(&env, &Undo, &unknown, &ctx).unwrap_err().code,
            ErrorCode::NotFound
        );
    }

    #[test]
    fn a_session_undo_needs_a_session() {
        let env = Env::new();
        let a = env.seed("a.txt", b"a0");
        env.write(&a, b"a1");
        let anonymous = env.ctx_with(NAME, |options| options.session = None);
        let args = call(NAME, &[("session", Value::Bool(true))]);
        let error = plan(&Undo, &args, &anonymous).unwrap_err();
        assert_eq!(error.code, ErrorCode::InvalidValue);
        assert_eq!(env.read(&a), b"a1");
    }

    #[test]
    fn the_preview_of_a_session_undo_lists_every_effect_and_changes_nothing() {
        let env = Env::new();
        let a = env.seed("a.txt", b"a0");
        let b = env.seed("b.txt", b"b0");
        let c = env.path_of("c.txt");
        env.write(&a, b"a1");
        env.write_in(Some("s2"), &b, b"b1");
        env.create(&c, b"new");
        let ctx = env.ctx_with(NAME, |options| options.preview = Some(true));
        let args = call(NAME, &[("session", Value::Bool(true))]);
        let planned = plan(&Undo, &args, &ctx).unwrap();
        assert_eq!(planned.changes.len(), 2);
        let created = planned
            .changes
            .iter()
            .find(|change| change.path.as_str().ends_with("c.txt"))
            .unwrap();
        assert_eq!(created.action, ChangeAction::Delete);
        let modified = planned
            .changes
            .iter()
            .find(|change| change.path.as_str().ends_with("a.txt"))
            .unwrap();
        assert_eq!(modified.action, ChangeAction::Modify);
        assert_eq!(
            modified.size_before,
            Some(nurt_contracts::value::Size::from_bytes(2))
        );
        assert_eq!(
            modified.size_after,
            Some(nurt_contracts::value::Size::from_bytes(2))
        );
        assert_eq!(modified.operations, Some(1));
        assert_eq!(counter(&planned, "operations"), 2);
        assert_eq!(counter(&planned, "items_restored"), 2);
        assert_eq!(counter(&planned, "conflicts"), 0);
        assert_eq!(counter(&planned, "skipped_operations"), 1);
        assert_eq!(env.read(&a), b"a1");
        assert_eq!(env.available(), 3, "a preview records no operation");

        env.change_outside(&a, b"a2");
        let planned = plan(&Undo, &args, &ctx).unwrap();
        assert_eq!(counter(&planned, "conflicts"), 1);
        let apply_error = apply(
            &env,
            &Undo,
            &call(NAME, &[("session", Value::Bool(true))]),
            &env.ctx(NAME),
        );
        assert_eq!(apply_error.unwrap_err().code, ErrorCode::JournalConflict);
    }

    #[test]
    fn a_preview_given_as_the_call_parameter_lists_the_same_effects() {
        let env = Env::new();
        let a = env.seed("a.txt", b"a0");
        env.write(&a, b"a1");
        let ctx = env.ctx(NAME);
        assert_eq!(ctx.options().preview, None, "the request has no preview");
        let mut args = call(NAME, &[("session", Value::Bool(true))]);
        args.insert(
            "preview",
            nurt_contracts::stage::ArgValue::Value(Value::Bool(true)),
            false,
        );
        let planned = plan(&Undo, &args, &ctx).unwrap();
        assert_eq!(planned.changes.len(), 1);
        assert_eq!(counter(&planned, "items_restored"), 1);
        assert_eq!(env.available(), 1, "a preview records no operation");
    }

    /// Counter `name` of the summary of the preview record of a plan.
    fn counter(plan: &nurt_contracts::stage::EffectPlan, name: &str) -> u64 {
        let summary = nurt_contracts::record::Effect::try_from(plan.preview[0].clone())
            .unwrap()
            .summary
            .unwrap();
        summary
            .get(name)
            .copied()
            .unwrap_or_else(|| panic!("no counter {name}"))
    }

    #[test]
    fn the_preview_names_items_that_cannot_be_restored() {
        let env = Env::new();
        let a = env.seed("a.txt", b"a0");
        env.write(&a, b"a1");
        env.release_for_space(1);
        let ctx = env.ctx_with(NAME, |options| options.preview = Some(true));
        let args = call(NAME, &[("session", Value::Bool(true))]);
        let planned = plan(&Undo, &args, &ctx).unwrap();
        assert!(planned.changes.is_empty());
        assert_eq!(planned.irreversible.len(), 1);
        assert_eq!(
            planned.irreversible[0].reason,
            nurt_contracts::report::Irreversible::ReleasedForSpace
        );
        assert_eq!(counter(&planned, "items_unavailable"), 1);
    }

    #[test]
    fn session_and_since_without_file_select_the_session() {
        let session = call(NAME, &[("session", Value::Bool(true))]);
        assert_eq!(
            parse(&session).unwrap().selection,
            Selection::Session { since: None }
        );
        let since = call(NAME, &[("since", Value::Int(4))]);
        assert_eq!(
            parse(&since).unwrap().selection,
            Selection::Session {
                since: Some(SinceArg::Op(OpId(4)))
            }
        );
        let both = call(
            NAME,
            &[
                ("session", Value::Bool(true)),
                ("since", Value::Text("task".to_owned())),
            ],
        );
        assert_eq!(
            parse(&both).unwrap().selection,
            Selection::Session {
                since: Some(SinceArg::Mark("task".to_owned()))
            }
        );
        for other in [
            ("id", Value::Int(1)),
            ("to", Value::Int(1)),
            ("file", sample_path()),
        ] {
            let args = call(NAME, &[("session", Value::Bool(true)), other]);
            assert_eq!(
                parse(&args).unwrap_err().code,
                ErrorCode::InvalidValue,
                "session with another selection"
            );
        }
        let time = call(NAME, &[("since", instant())]);
        assert_eq!(parse(&time).unwrap_err().code, ErrorCode::InvalidValue);
        let with_id = call(NAME, &[("id", Value::Int(1)), ("since", Value::Int(1))]);
        assert_eq!(parse(&with_id).unwrap_err().code, ErrorCode::InvalidValue);
    }

    #[test]
    fn every_conflict_word_selects_its_behaviour_and_unknown_words_are_refused() {
        for (word, expected) in ON_CONFLICT {
            let args = call(NAME, &[("on_conflict", Value::Enum(word.to_owned()))]);
            assert_eq!(parse(&args).unwrap().on_conflict, expected, "{word}");
        }
        assert_eq!(
            parse(&call(NAME, &[])).unwrap().on_conflict,
            OnConflict::default()
        );
        let unknown = call(NAME, &[("on_conflict", Value::Enum("ignore".to_owned()))]);
        assert_eq!(parse(&unknown).unwrap_err().code, ErrorCode::InvalidValue);
    }

    #[test]
    fn a_single_path_text_selects_one_item_of_the_entry() {
        let args = call(
            NAME,
            &[
                ("id", Value::Int(3)),
                (
                    "paths",
                    Value::Text(nurt_testkit::paths::abs("/home/użytkownik/zażółć.txt")),
                ),
            ],
        );
        assert_eq!(
            parse(&args).unwrap().selection,
            Selection::Paths {
                op: OpId(3),
                paths: vec![nurt_testkit::paths::abs("/home/użytkownik/zażółć.txt")],
            }
        );
        let wrong = call(NAME, &[("id", Value::Int(3)), ("paths", Value::Int(1))]);
        assert_eq!(parse(&wrong).unwrap_err().code, ErrorCode::Type);
    }

    #[test]
    fn requests_resolve_relative_paths_and_convert_instants_to_wall_times() {
        use super::super::testing::path;

        let env = Env::new();
        let ctx = env.ctx_with(NAME, |options| {
            options.base = Some(nurt_testkit::paths::abs("/home/user"))
        });
        let args = call(
            NAME,
            &[
                ("file", Value::Path("docs/notes.txt".to_owned())),
                ("since", instant()),
            ],
        );
        let made = request(&parse(&args).unwrap(), &ctx).unwrap();
        assert_eq!(
            made.selector,
            UndoSelector::File {
                path: path("/home/user/docs/notes.txt"),
                since: Some(Since::Time(WallTime::from_unix_nanos(
                    1_700_000_000_000_000_000
                ))),
            }
        );
        let args = call(
            NAME,
            &[
                ("id", Value::Int(3)),
                (
                    "paths",
                    Value::List(vec![
                        Value::Path("a.txt".to_owned()),
                        Value::Text(nurt_testkit::paths::abs("/srv/b.txt")),
                    ]),
                ),
            ],
        );
        let made = request(&parse(&args).unwrap(), &ctx).unwrap();
        assert_eq!(
            made.selector,
            UndoSelector::Paths {
                op: OpId(3),
                paths: vec![
                    TargetPath::Fs(path("/home/user/a.txt")),
                    TargetPath::Fs(path("/srv/b.txt")),
                ],
            }
        );
        let without_base = env.ctx(NAME);
        let error = request(&parse(&args).unwrap(), &without_base)
            .err()
            .unwrap();
        assert_eq!(error.code, ErrorCode::InvalidValue);
    }

    #[test]
    fn selects_exactly_one_form() {
        let selection = |given: &[(&str, Value)]| parse(&call(NAME, given)).map(|a| a.selection);
        assert_eq!(selection(&[]).unwrap(), Selection::Last);
        assert_eq!(
            selection(&[("id", Value::Int(3)), ("paths", sample_path())]).unwrap(),
            Selection::Paths {
                op: OpId(3),
                paths: vec!["/home/user/docs/notes.txt".to_owned()],
            }
        );
        assert_eq!(
            selection(&[("file", sample_path()), ("since", Value::Int(2))]).unwrap(),
            Selection::File {
                path: "/home/user/docs/notes.txt".to_owned(),
                since: Some(SinceArg::Op(OpId(2))),
            }
        );
        assert_eq!(
            selection(&[("since", Value::Int(2))]).unwrap(),
            Selection::Session {
                since: Some(SinceArg::Op(OpId(2)))
            }
        );
        let invalid = [
            vec![("id", Value::Int(1)), ("to", Value::Int(1))],
            vec![("paths", sample_path())],
            vec![("all_sessions", Value::Bool(true))],
            vec![("id", Value::Int(1)), ("paths", Value::List(Vec::new()))],
        ];
        for given in invalid {
            let error = selection(&given).unwrap_err();
            assert_eq!(error.code, ErrorCode::InvalidValue, "{given:?}");
        }
        let force = call(NAME, &[("on_conflict", Value::Enum("force".to_owned()))]);
        assert_eq!(parse(&force).unwrap().on_conflict, OnConflict::Force);
        let restore = call(NAME, &[("on_conflict", Value::Enum("restore".to_owned()))]);
        assert_eq!(parse(&restore).unwrap().on_conflict, OnConflict::Restore);
    }

    const EIGHT_LINES: &[u8] = b"l1\nl2\nl3\nl4\nl5\nl6\nl7\nl8\n";
    const OPERATION_EDIT: &[u8] = b"l1\nl2\nl3\nOP4\nl5\nl6\nl7\nl8\n";
    const LATER_EDITS: &[u8] = b"LATE1\nl2\nl3\nOP4\nl5\nl6\nl7\nLATE8\n";

    fn on_conflict(word: &str) -> BoundArgs {
        call(
            NAME,
            &[
                ("id", Value::Int(1)),
                ("on_conflict", Value::Enum(word.to_owned())),
            ],
        )
    }

    /// File that operation 1 edited at line 4.
    fn edited_file(env: &Env) -> nurt_contracts::fs::AbsPath {
        let notes = env.seed("notes.txt", EIGHT_LINES);
        env.write(&notes, OPERATION_EDIT);
        notes
    }

    fn sha256_text(bytes: &[u8]) -> String {
        use sha2::Digest;
        nurt_contracts::fs::ContentHash(sha2::Sha256::digest(bytes).into()).to_string()
    }

    #[test]
    fn force_keeps_later_changes_of_other_lines() {
        let env = Env::new();
        let notes = edited_file(&env);
        env.change_outside(&notes, LATER_EDITS);
        let ctx = env.ctx(NAME);
        apply(&env, &Undo, &on_conflict("force"), &ctx).unwrap();
        assert_eq!(env.read(&notes), b"LATE1\nl2\nl3\nl4\nl5\nl6\nl7\nLATE8\n");
    }

    #[test]
    fn force_refuses_a_later_change_of_the_lines_the_operation_changed() {
        let env = Env::new();
        let notes = edited_file(&env);
        let later = b"LATE1\nl2\nl3\nOP4 edited\nl5\nl6\nl7\nl8\n";
        env.change_outside(&notes, later);
        let ctx = env.ctx(NAME);
        let error = apply(&env, &Undo, &on_conflict("force"), &ctx)
            .err()
            .unwrap();
        assert_eq!(error.code, ErrorCode::JournalConflict);
        let overlap = &error.details["overlaps"][0];
        assert_eq!(overlap["reason"], "overlap");
        assert_eq!(overlap["lines"], "4");
        assert!(
            error
                .fix
                .iter()
                .any(|fix| fix.contains("on_conflict: restore")),
            "{:?}",
            error.fix
        );
        assert_eq!(env.read(&notes), later, "nothing changed");
    }

    #[test]
    fn restore_returns_the_whole_file_and_the_plan_warns_about_the_lines_it_removes() {
        let env = Env::new();
        let notes = edited_file(&env);
        env.change_outside(&notes, LATER_EDITS);
        let ctx = env.ctx_with(NAME, |options| options.preview = Some(true));
        let planned = plan(&Undo, &on_conflict("restore"), &ctx).unwrap();
        let effect = nurt_contracts::record::Effect::try_from(planned.preview[0].clone()).unwrap();
        let Some(Value::List(warnings)) = effect
            .after
            .as_ref()
            .and_then(|after| after.get("warnings"))
        else {
            panic!("the preview lists no warnings: {effect:?}");
        };
        assert_eq!(warnings.len(), 1);
        let Value::Text(warning) = &warnings[0] else {
            panic!("a warning is text: {warnings:?}");
        };
        assert!(
            warning.contains("restores the whole file; removes later changes: 2 lines"),
            "{warning}"
        );
        assert_eq!(env.read(&notes), LATER_EDITS, "a preview changes nothing");

        apply(&env, &Undo, &on_conflict("restore"), &env.ctx(NAME)).unwrap();
        assert_eq!(env.read(&notes), EIGHT_LINES);
    }

    #[test]
    fn the_plan_shows_the_hash_of_the_file_as_it_is_now() {
        let env = Env::new();
        let notes = edited_file(&env);
        env.change_outside(&notes, LATER_EDITS);
        let ctx = env.ctx(NAME);
        for word in ["force", "restore"] {
            let planned = plan(&Undo, &on_conflict(word), &ctx).unwrap();
            assert_eq!(
                planned.changes[0].hash_before,
                Some(sha256_text(&env.read(&notes))),
                "{word}"
            );
        }
    }

    #[test]
    fn binary_content_is_not_merged() {
        let env = Env::new();
        let data = env.seed("data.bin", b"\0one");
        env.write(&data, b"\0two");
        env.change_outside(&data, b"\0three");
        let ctx = env.ctx(NAME);
        let error = apply(&env, &Undo, &on_conflict("force"), &ctx)
            .err()
            .unwrap();
        assert_eq!(error.code, ErrorCode::JournalConflict);
        assert_eq!(env.read(&data), b"\0three");
        apply(&env, &Undo, &on_conflict("restore"), &ctx).unwrap();
        assert_eq!(env.read(&data), b"\0one");
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
