// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-proc::stage::jobs::renice
// Responsibility:   The `renice` command on job records and the `disown` command.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-05
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `renice` command on job records and the `disown` command.
//!
//! `renice` changes the scheduling priority and the input and output priority
//! of the whole process tree of a running job, as `renice` and `ionice -p`
//! do for one process. `disown` detaches a job from its session: the job
//! belongs to no session, and every session lists and controls it, so it does
//! not end with the session that started it. Process records are handled by
//! [`super::process`].

use std::sync::Arc;

use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::log::MutationTx;
use nurt_contracts::record::{Change, ChangeAction, Effect, EffectStatus, Job};
use nurt_contracts::report::{Irreversible, IrreversibleEntry};
use nurt_contracts::stage::{
    BoundArgs, CheckCtx, EffectOutcome, EffectPlan, EffectStage, ExecCtx, InputKinds, RecordStream,
    StageDescriptor, StageImpl, StageInput, StageOutput, StaticInfo,
};
use nurt_contracts::value::{Record, RecordKind, Value};

use super::args::{input_jobs, word};
use crate::iface::{Components, IoPriority, Priority};
use crate::jobs::{Action, JobStore, check_action};

/// Name of the command that changes priorities.
pub(super) const RENICE: &str = "renice";
/// Name of the command that detaches jobs.
const DISOWN: &str = "disown";

/// The priorities of the arguments `priority` and `io_priority`.
///
/// # Errors
///
/// Fails with `E_MISSING_PARAM` when neither is given, with `E_TYPE` for a value
/// of another type and `E_INVALID_VALUE` for an unknown name or a niceness
/// outside -20 to 19.
pub(super) fn priorities(args: &BoundArgs) -> Result<(Option<Priority>, Option<IoPriority>)> {
    let priority = match args.value("priority") {
        None | Some(Value::Null) => None,
        Some(Value::Int(number)) => Some(Priority::from_niceness(*number).ok_or_else(|| {
            Error::new(
                ErrorCode::InvalidValue,
                "`renice` needs a niceness from -20 to 19 for `priority`",
            )
            .with_found(number.to_string())
        })?),
        Some(Value::Enum(name) | Value::Text(name)) => {
            Some(Priority::from_name(name).ok_or_else(|| {
                Error::new(
                    ErrorCode::InvalidValue,
                    "`renice` accepts low, normal, high or a niceness for `priority`",
                )
                .with_found(name.as_str())
            })?)
        }
        Some(other) => {
            return Err(Error::new(
                ErrorCode::Type,
                format!(
                    "`renice` expects a name or a number for `priority`, not {}",
                    other.type_name()
                ),
            ));
        }
    };
    let io_priority = match word(args, "io_priority")? {
        None => None,
        Some(name) => Some(IoPriority::from_name(name).ok_or_else(|| {
            Error::new(
                ErrorCode::InvalidValue,
                "`renice` accepts idle, low, normal or high for `io_priority`",
            )
            .with_found(name)
        })?),
    };
    if priority.is_none() && io_priority.is_none() {
        return Err(Error::new(
            ErrorCode::MissingParam,
            "`renice` needs `priority` or `io_priority`; write `renice 10`",
        ));
    }
    Ok((priority, io_priority))
}

/// Marker of a change of priority, which cannot be undone.
pub(super) fn marker(target: &str) -> IrreversibleEntry {
    IrreversibleEntry {
        detail: Some(format!("priority of {target}")),
        ..IrreversibleEntry::new(Irreversible::ProcessStateChanged)
    }
}

/// Marker of the detaching of a job from its session, which cannot be undone.
pub(super) fn disown_marker(target: &str) -> IrreversibleEntry {
    IrreversibleEntry {
        detail: Some(format!("{target} detached from its session")),
        ..IrreversibleEntry::new(Irreversible::ProcessStateChanged)
    }
}

/// `renice` on job records.
pub(crate) struct JobRenice {
    components: Components,
}

impl StageImpl for JobRenice {
    /// Returns the descriptor of the stage.
    fn descriptor(&self) -> StageDescriptor {
        StageDescriptor {
            command: RENICE.to_owned(),
            source: false,
            input: InputKinds::Only(vec![RecordKind::Job]),
        }
    }

    /// Checks the arguments of the stage statically.
    fn check(&self, args: &BoundArgs, _ctx: &CheckCtx<'_>) -> Result<StaticInfo> {
        priorities(args)?;
        Ok(StaticInfo::default())
    }

    /// Returns the stage as an effect stage.
    fn as_effect(&self) -> Option<&dyn EffectStage> {
        Some(self)
    }
}

impl EffectStage for JobRenice {
    /// Plans the priority change for the input.
    fn plan<'a>(
        &'a self,
        args: &'a BoundArgs,
        input: StageInput<'a>,
        ctx: &'a ExecCtx,
    ) -> Result<EffectPlan> {
        priorities(args)?;
        let store = JobStore::open(ctx, &self.components)?;
        let mut plan = EffectPlan::new();
        let mut ids = Vec::new();
        let session = ctx.options().session.as_deref();
        let mut own = true;
        for job in input_jobs(input)? {
            let file = store.get(&job.id)?;
            own &= file.record.session.as_deref() == session;
            check_action(file.id(), file.record.state, Action::SetPriority)?;
            plan.preview.push(Record::from(store.record(&file)));
            let mut change = Change::new(format!("job:{}", job.id), ChangeAction::State);
            change.before = Some(file.record.state.as_str().to_owned());
            change.after = Some(file.record.state.as_str().to_owned());
            plan.changes.push(change);
            plan.irreversible.push(marker(&format!("job {}", job.id)));
            ids.push(job.id);
        }
        plan.bulk = ids.len() > 1;
        if own {
            plan = plan.confined_to(Vec::<String>::new());
        }
        Ok(plan.with_state(ids))
    }

    /// Applies the planned priority change.
    fn apply<'a>(
        &'a self,
        args: &'a BoundArgs,
        mut plan: EffectPlan,
        tx: &mut dyn MutationTx,
        ctx: &'a ExecCtx,
    ) -> Result<EffectOutcome<'a>> {
        let ids: Vec<String> = plan.take_state().unwrap_or_default();
        let (priority, io_priority) = priorities(args)?;
        let store = JobStore::open(ctx, &self.components)?;
        let mut records = Vec::with_capacity(ids.len());
        let mut irreversible = Vec::with_capacity(ids.len());
        for id in &ids {
            let job = store
                .set_priority(id, priority, io_priority)
                .map_err(|error| {
                    let applied = error.data().effect_applied || !records.is_empty();
                    error.with_effect_applied(applied)
                })?;
            let entry = marker(&format!("job {id}"));
            tx.mark_irreversible(entry.clone());
            irreversible.push(entry.clone());
            records.push(Record::from(effect(RENICE, job, entry)));
        }
        let mut outcome =
            EffectOutcome::new(StageOutput::records(RecordStream::from_records(records)));
        outcome.irreversible = irreversible;
        Ok(outcome)
    }
}

/// `disown` on job records.
pub(crate) struct Disown {
    components: Components,
}

impl StageImpl for Disown {
    /// Returns the descriptor of the disown stage.
    fn descriptor(&self) -> StageDescriptor {
        StageDescriptor {
            command: DISOWN.to_owned(),
            source: false,
            input: InputKinds::Only(vec![RecordKind::Job]),
        }
    }

    /// Checks the arguments of the disown stage, which has none.
    fn check(&self, _args: &BoundArgs, _ctx: &CheckCtx<'_>) -> Result<StaticInfo> {
        Ok(StaticInfo::default())
    }

    /// Returns the stage as an effect stage.
    fn as_effect(&self) -> Option<&dyn EffectStage> {
        Some(self)
    }
}

impl EffectStage for Disown {
    /// Plans the release of the jobs for the input.
    fn plan<'a>(
        &'a self,
        _args: &'a BoundArgs,
        input: StageInput<'a>,
        ctx: &'a ExecCtx,
    ) -> Result<EffectPlan> {
        let store = JobStore::open(ctx, &self.components)?;
        let mut plan = EffectPlan::new();
        let mut ids = Vec::new();
        for job in input_jobs(input)? {
            let file = store.get(&job.id)?;
            check_action(file.id(), file.record.state, Action::Disown)?;
            plan.preview.push(Record::from(store.record(&file)));
            let mut change = Change::new(format!("job:{}", job.id), ChangeAction::State);
            change.before = file.record.session.clone();
            change.after = None;
            plan.changes.push(change);
            plan.irreversible
                .push(disown_marker(&format!("job {}", job.id)));
            ids.push(job.id);
        }
        plan.bulk = ids.len() > 1;
        Ok(plan.with_state(ids))
    }

    /// Applies the planned release of the jobs.
    fn apply<'a>(
        &'a self,
        _args: &'a BoundArgs,
        mut plan: EffectPlan,
        tx: &mut dyn MutationTx,
        ctx: &'a ExecCtx,
    ) -> Result<EffectOutcome<'a>> {
        let ids: Vec<String> = plan.take_state().unwrap_or_default();
        let store = JobStore::open(ctx, &self.components)?;
        let mut records = Vec::with_capacity(ids.len());
        let mut irreversible = Vec::with_capacity(ids.len());
        for id in &ids {
            let job = store.disown(id).map_err(|error| {
                let applied = error.data().effect_applied || !records.is_empty();
                error.with_effect_applied(applied)
            })?;
            let entry = disown_marker(&format!("job {id}"));
            tx.mark_irreversible(entry.clone());
            irreversible.push(entry.clone());
            records.push(Record::from(effect(DISOWN, job, entry)));
        }
        let mut outcome =
            EffectOutcome::new(StageOutput::records(RecordStream::from_records(records)));
        outcome.irreversible = irreversible;
        Ok(outcome)
    }
}

/// Effect record of a command on one job.
fn effect(command: &str, job: Job, entry: IrreversibleEntry) -> Effect {
    Effect {
        status: EffectStatus::Ok,
        kind: command.to_owned(),
        targets: Some(1),
        irreversible: Some(vec![entry]),
        target: Some(format!("job:{}", job.id)),
        action: Some(command.to_owned()),
        after: Some(Value::Enum(job.state.as_str().to_owned())),
        job: Some(job),
        ..Effect::default()
    }
}

/// Stages of the commands `renice` and `disown` on job records.
pub(super) fn stages(components: &Components) -> Vec<Arc<dyn StageImpl>> {
    vec![
        Arc::new(JobRenice {
            components: components.clone(),
        }),
        Arc::new(Disown {
            components: components.clone(),
        }),
    ]
}

#[cfg(test)]
mod tests {
    use nurt_contracts::stage::ArgValue;

    use super::*;

    /// Builds the bound arguments of the stage from the items.
    fn bound(items: Vec<(&str, Value)>) -> BoundArgs {
        let mut args = BoundArgs::new(RENICE);
        for (name, value) in items {
            args.insert(name, ArgValue::Value(value), false);
        }
        args
    }

    /// Covers the case: a priority is a name or a niceness.
    #[test]
    fn a_priority_is_a_name_or_a_niceness() {
        let by_name = priorities(&bound(vec![("priority", Value::Enum("low".into()))])).unwrap();
        assert_eq!(by_name, (Some(Priority::Low), None));
        let by_number = priorities(&bound(vec![("priority", Value::Int(10))])).unwrap();
        assert_eq!(by_number, (Some(Priority::Nice(10)), None));
        let negative = priorities(&bound(vec![("priority", Value::Int(-5))])).unwrap();
        assert_eq!(negative, (Some(Priority::Nice(-5)), None));
    }

    /// Covers the case: the input and output priority is read by name.
    #[test]
    fn the_input_and_output_priority_is_read_by_name() {
        let both = priorities(&bound(vec![
            ("priority", Value::Int(1)),
            ("io_priority", Value::Enum("idle".into())),
        ]))
        .unwrap();
        assert_eq!(both, (Some(Priority::Nice(1)), Some(IoPriority::Idle)));
        let only = priorities(&bound(vec![("io_priority", Value::Enum("high".into()))])).unwrap();
        assert_eq!(only, (None, Some(IoPriority::High)));
    }

    /// Covers the case: missing wrong and out of range priorities are errors with their codes.
    #[test]
    fn missing_wrong_and_out_of_range_priorities_are_errors_with_their_codes() {
        let missing = priorities(&bound(Vec::new())).unwrap_err();
        assert_eq!(missing.code(), ErrorCode::MissingParam);
        let range = priorities(&bound(vec![("priority", Value::Int(20))])).unwrap_err();
        assert_eq!(range.code(), ErrorCode::InvalidValue);
        let unknown =
            priorities(&bound(vec![("priority", Value::Enum("urgent".into()))])).unwrap_err();
        assert_eq!(unknown.code(), ErrorCode::InvalidValue);
        let wrong = priorities(&bound(vec![("priority", Value::Bool(true))])).unwrap_err();
        assert_eq!(wrong.code(), ErrorCode::Type);
        let io = priorities(&bound(vec![
            ("priority", Value::Int(1)),
            ("io_priority", Value::Enum("fast".into())),
        ]))
        .unwrap_err();
        assert_eq!(io.code(), ErrorCode::InvalidValue);
    }

    /// Covers the case: the marker names the target.
    #[test]
    fn the_marker_names_the_target() {
        let entry = marker("job j7");
        assert_eq!(entry.detail.as_deref(), Some("priority of job j7"));
        assert_eq!(entry.reason, Irreversible::ProcessStateChanged);
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
