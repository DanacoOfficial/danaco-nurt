// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-proc::stage::jobs::signal
// Responsibility:   The `signal` command on job records and the `signals` command.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `signal` command on job records and the `signals` command.
//!
//! `signal` sends any signal, by name or number, to the process tree of a
//! job; the job keeps running unless the program ends because of the signal.
//! `STOP` of a running job suspends it and `CONT` of a suspended job resumes
//! it, so the state of the job stays true. `signals` lists the signals of the
//! running system with their numbers, default actions and Windows
//! equivalents. Process records are handled by [`super::process`].

use std::sync::Arc;

use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::log::MutationTx;
use nurt_contracts::record::{Change, ChangeAction, Effect, EffectStatus, Job};
use nurt_contracts::report::{Irreversible, IrreversibleEntry};
use nurt_contracts::stage::{
    BoundArgs, CheckCtx, EffectOutcome, EffectPlan, EffectStage, ExecCtx, InputKinds, ReadStage,
    RecordStream, StageDescriptor, StageImpl, StageInput, StageOutput, StaticInfo,
};
use nurt_contracts::value::{Record, RecordKind, Value};

use super::args::{flag, input_jobs};
use crate::iface::Components;
use crate::jobs::{Action, JobStore, check_action};
use crate::signals::{self, SignalSpec};

/// Name of the command that sends a signal.
pub(super) const SIGNAL: &str = "signal";
/// Name of the command that lists the signals.
const SIGNALS: &str = "signals";

/// Signal of the argument `signal`: a name such as `USR1`, `SIGUSR1` or
/// `terminate`, or a number.
///
/// # Errors
///
/// Fails with `E_MISSING_PARAM` without the argument, with `E_TYPE` for another
/// type and with `E_INVALID_VALUE` for a signal the system does not have.
pub(super) fn spec_of(args: &BoundArgs) -> Result<SignalSpec> {
    match args.value("signal") {
        Some(Value::Text(text) | Value::Enum(text)) => SignalSpec::parse(text),
        Some(Value::Int(number)) => SignalSpec::parse(&number.to_string()),
        Some(other) => Err(Error::new(
            ErrorCode::Type,
            format!(
                "`signal` expects a name or a number for `signal`, not {}",
                other.type_name()
            ),
        )),
        None => Err(Error::new(
            ErrorCode::MissingParam,
            "`signal` needs the signal to send; write `signal \"TERM\"`",
        )
        .with_fix("signals")),
    }
}

/// Marker of a signal that may change the state of its target.
pub(super) fn marker(spec: SignalSpec, target: &str) -> IrreversibleEntry {
    IrreversibleEntry {
        detail: Some(format!("signal {} to {target}", spec.name())),
        ..IrreversibleEntry::new(Irreversible::ProcessStateChanged)
    }
}

/// `signal` on job records.
pub(crate) struct JobSignal {
    components: Components,
}

impl JobSignal {
    /// Creates the signal stage.
    pub(crate) fn new(components: Components) -> Self {
        Self { components }
    }
}

impl StageImpl for JobSignal {
    /// Returns the descriptor of the stage.
    fn descriptor(&self) -> StageDescriptor {
        StageDescriptor {
            command: SIGNAL.to_owned(),
            source: false,
            input: InputKinds::Only(vec![RecordKind::Job]),
        }
    }

    /// Checks the arguments of the stage statically.
    fn check(&self, args: &BoundArgs, _ctx: &CheckCtx<'_>) -> Result<StaticInfo> {
        spec_of(args)?;
        flag(args, "group")?;
        Ok(StaticInfo::default())
    }

    /// Returns the stage as an effect stage.
    fn as_effect(&self) -> Option<&dyn EffectStage> {
        Some(self)
    }
}

impl EffectStage for JobSignal {
    /// Plans the sending of the signal for the input.
    fn plan<'a>(
        &'a self,
        args: &'a BoundArgs,
        input: StageInput<'a>,
        ctx: &'a ExecCtx,
    ) -> Result<EffectPlan> {
        let spec = spec_of(args)?;
        let store = JobStore::open(ctx, &self.components)?;
        let mut plan = EffectPlan::new();
        let mut ids = Vec::new();
        let session = ctx.options().session.as_deref();
        let mut own = true;
        for job in input_jobs(input)? {
            let file = store.get(&job.id)?;
            own &= file.record.session.as_deref() == session;
            check_action(file.id(), file.record.state, Action::Signal)?;
            plan.preview.push(Record::from(store.record(&file)));
            let mut change = Change::new(format!("job:{}", job.id), ChangeAction::State);
            change.before = Some(file.record.state.as_str().to_owned());
            change.after = Some(file.record.state.as_str().to_owned());
            plan.changes.push(change);
            plan.irreversible
                .push(marker(spec, &format!("job {}", job.id)));
            ids.push(job.id);
        }
        plan.bulk = ids.len() > 1;
        if own {
            plan = plan.confined_to(Vec::<String>::new());
        }
        Ok(plan.with_state(ids))
    }

    /// Applies the planned sending of the signal.
    fn apply<'a>(
        &'a self,
        args: &'a BoundArgs,
        mut plan: EffectPlan,
        tx: &mut dyn MutationTx,
        ctx: &'a ExecCtx,
    ) -> Result<EffectOutcome<'a>> {
        let ids: Vec<String> = plan.take_state().unwrap_or_default();
        let spec = spec_of(args)?;
        let store = JobStore::open(ctx, &self.components)?;
        let mut records = Vec::with_capacity(ids.len());
        let mut irreversible = Vec::with_capacity(ids.len());
        for id in &ids {
            let before = store.get(id)?.record.state;
            let job = store.signal(id, spec).map_err(|error| {
                let applied = error.data().effect_applied || !records.is_empty();
                error.with_effect_applied(applied)
            })?;
            let entry = marker(spec, &format!("job {id}"));
            tx.mark_irreversible(entry.clone());
            irreversible.push(entry.clone());
            records.push(Record::from(effect(spec, job, before.as_str(), entry)));
        }
        let mut outcome =
            EffectOutcome::new(StageOutput::records(RecordStream::from_records(records)));
        outcome.irreversible = irreversible;
        Ok(outcome)
    }
}

/// Effect record of a signal sent to one job.
fn effect(spec: SignalSpec, job: Job, before: &str, entry: IrreversibleEntry) -> Effect {
    Effect {
        status: EffectStatus::Ok,
        kind: SIGNAL.to_owned(),
        targets: Some(1),
        irreversible: Some(vec![entry]),
        target: Some(format!("job:{}", job.id)),
        action: Some(format!("{SIGNAL} {}", spec.name())),
        before: Some(Value::Enum(before.to_owned())),
        after: Some(Value::Enum(job.state.as_str().to_owned())),
        job: Some(job),
        ..Effect::default()
    }
}

/// The `signals` command.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Signals;

impl StageImpl for Signals {
    /// Returns the descriptor of the signals stage.
    fn descriptor(&self) -> StageDescriptor {
        StageDescriptor {
            command: SIGNALS.to_owned(),
            source: true,
            input: InputKinds::None,
        }
    }

    /// Checks the arguments of the signals stage statically.
    fn check(&self, args: &BoundArgs, _ctx: &CheckCtx<'_>) -> Result<StaticInfo> {
        selected(args)?;
        Ok(StaticInfo::default())
    }

    /// Returns the stage as a read stage.
    fn as_read(&self) -> Option<&dyn ReadStage> {
        Some(self)
    }
}

impl ReadStage for Signals {
    /// Executes the stage and returns the list of signals.
    fn execute<'a>(
        &'a self,
        args: &'a BoundArgs,
        _input: StageInput<'a>,
        _ctx: &'a ExecCtx,
    ) -> Result<StageOutput<'a>> {
        let wanted = selected(args)?;
        let mut records = Vec::new();
        for entry in signals::table() {
            if wanted.is_some_and(|spec| spec != SignalSpec::of(entry)) {
                continue;
            }
            records.push(record(entry));
        }
        if records.is_empty()
            && let Some(spec) = wanted
        {
            return Err(Error::new(
                ErrorCode::NotFound,
                format!("the system has no signal with the number {}", spec.number()),
            )
            .with_fix("signals"));
        }
        Ok(StageOutput::records(RecordStream::from_records(records)))
    }
}

/// Signal selected by the argument `signal` of `signals`.
fn selected(args: &BoundArgs) -> Result<Option<SignalSpec>> {
    match args.value("signal") {
        None | Some(Value::Null) => Ok(None),
        Some(_) => spec_of(args).map(Some),
    }
}

/// Record of one signal: name, number, default action and the equivalent on
/// Windows, which is `null` for a signal that Windows cannot express.
fn record(entry: &signals::Entry) -> Record {
    let windows = signals::delivery(entry.name).map_or(Value::Null, |delivery| {
        Value::Text(delivery.as_str().to_owned())
    });
    let number = i64::from(entry.number);
    Record::new(RecordKind::Map)
        .with("name", Value::Text(entry.name.to_owned()))
        .with("number", Value::Int(number))
        .with("action", Value::Text(entry.action.as_str().to_owned()))
        .with("description", Value::Text(entry.description.to_owned()))
        .with("windows", windows)
}

/// Stages of the commands `signal` and `signals`.
pub(super) fn stages(components: &Components) -> Vec<Arc<dyn StageImpl>> {
    vec![
        Arc::new(JobSignal::new(components.clone())),
        Arc::new(Signals),
    ]
}

#[cfg(test)]
mod tests {
    use nurt_contracts::stage::ArgValue;

    use super::*;

    /// Builds the bound arguments of the stage from the optional value.
    fn bound(value: Option<Value>) -> BoundArgs {
        let mut args = BoundArgs::new(SIGNAL);
        if let Some(value) = value {
            args.insert("signal", ArgValue::Value(value), false);
        }
        args
    }

    /// Covers the case: the signal is read from a name or a number.
    #[test]
    fn the_signal_is_read_from_a_name_or_a_number() {
        let usr1 = SignalSpec::parse("USR1").unwrap();
        assert_eq!(
            spec_of(&bound(Some(Value::Text("usr1".into())))).unwrap(),
            usr1
        );
        assert_eq!(
            spec_of(&bound(Some(Value::Int(i64::from(usr1.number()))))).unwrap(),
            usr1
        );
        assert_eq!(
            spec_of(&bound(Some(Value::Enum("sigusr1".into())))).unwrap(),
            usr1
        );
    }

    /// Covers the case: a missing signal and a wrong type are errors with their codes.
    #[test]
    fn a_missing_signal_and_a_wrong_type_are_errors_with_their_codes() {
        let missing = spec_of(&bound(None)).unwrap_err();
        assert_eq!(missing.code(), ErrorCode::MissingParam);
        let wrong = spec_of(&bound(Some(Value::Bool(true)))).unwrap_err();
        assert_eq!(wrong.code(), ErrorCode::Type);
        let unknown = spec_of(&bound(Some(Value::Text("NOPE".into())))).unwrap_err();
        assert_eq!(unknown.code(), ErrorCode::InvalidValue);
    }

    /// Covers the case: the marker names the signal and its target.
    #[test]
    fn the_marker_names_the_signal_and_its_target() {
        let entry = marker(SignalSpec::parse("HUP").unwrap(), "job j7");
        assert_eq!(entry.detail.as_deref(), Some("signal HUP to job j7"));
        assert_eq!(entry.reason, Irreversible::ProcessStateChanged);
    }

    /// Covers the case: a record of signals has the name the number and the windows equivalent.
    #[test]
    fn a_record_of_signals_has_the_name_the_number_and_the_windows_equivalent() {
        let table = signals::table();
        let term = table.iter().find(|entry| entry.name == "TERM").unwrap();
        let record = record(term);
        assert_eq!(record.get("name"), Some(&Value::Text("TERM".into())));
        assert_eq!(
            record.get("windows"),
            Some(&Value::Text("terminate_process".into()))
        );
        let usr1 = table.iter().find(|entry| entry.name == "USR1").unwrap();
        assert_eq!(record.get("number"), Some(&Value::Int(15)));
        assert_eq!(super::record(usr1).get("windows"), Some(&Value::Null));
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
