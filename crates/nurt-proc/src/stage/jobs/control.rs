// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-proc::stage::jobs::control
// Responsibility:   The `stop`, `suspend` and `resume` commands on job records.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `stop`, `suspend` and `resume` commands on job records.
//!
//! Process records are handled by [`super::process`] and service records by
//! the commands of the services in other crates; the registry selects this
//! implementation for job records.

use std::str::FromStr;
use std::time::Duration;

use nurt_contracts::error::{ErrorCode, Result};
use nurt_contracts::log::MutationTx;
use nurt_contracts::record::{Change, ChangeAction, Effect, EffectStatus, Job, JobState, Signal};
use nurt_contracts::report::{Irreversible, IrreversibleEntry};
use nurt_contracts::stage::{
    BoundArgs, CheckCtx, EffectOutcome, EffectPlan, EffectStage, ExecCtx, InputKinds, RecordStream,
    StageDescriptor, StageImpl, StageInput, StageOutput, StaticInfo,
};
use nurt_contracts::value::{Record, RecordKind, Value};

use super::args::{duration, input_jobs, word};
use crate::iface::Components;
use crate::jobs::{Action, JobStore, check_action, is_live};
use crate::signals::SignalSpec;

/// Time between the termination request and killing, by default.
pub(super) const DEFAULT_GRACE: Duration = Duration::from_secs(5);

/// Command implemented by [`Control`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Stop,
    Suspend,
    Resume,
}

impl Kind {
    /// Returns the name of the kind of control.
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Stop => "stop",
            Self::Suspend => "suspend",
            Self::Resume => "resume",
        }
    }

    /// Returns the action of the kind of control.
    fn action(self) -> Action {
        match self {
            Self::Stop => Action::Stop,
            Self::Suspend => Action::Suspend,
            Self::Resume => Action::Resume,
        }
    }

    /// State of the job after the command, when the process obeys.
    fn expected(self) -> JobState {
        match self {
            Self::Stop => JobState::Stopped,
            Self::Suspend => JobState::Suspended,
            Self::Resume => JobState::Running,
        }
    }

    /// Returns the irreversibility of the kind of control.
    pub(super) fn irreversible(self) -> Irreversible {
        match self {
            Self::Stop => Irreversible::ProcessStopped,
            Self::Suspend | Self::Resume => Irreversible::ProcessStateChanged,
        }
    }
}

/// `stop`, `suspend` or `resume` on job records.
pub(crate) struct Control {
    kind: Kind,
    components: Components,
}

impl Control {
    /// Creates the control stage of the kind.
    pub(crate) fn new(kind: Kind, components: Components) -> Self {
        Self { kind, components }
    }

    /// Signal that `stop` sends first: `terminate` without the argument; a
    /// name or a number of the system otherwise.
    ///
    /// # Errors
    ///
    /// Fails with `E_TYPE` for a value that is no name or number and with
    /// `E_INVALID_VALUE` for a signal the system does not have.
    pub(super) fn signal(args: &BoundArgs) -> Result<StopSignal> {
        let spec = match args.value("signal") {
            None | Some(Value::Null) => return Ok(StopSignal::Standard(Signal::Terminate)),
            Some(Value::Int(number)) => SignalSpec::parse(&number.to_string())?,
            Some(_) => {
                let name = word(args, "signal")?.unwrap_or("terminate");
                match Signal::from_str(name) {
                    Ok(
                        signal @ (Signal::Terminate
                        | Signal::Kill
                        | Signal::Interrupt
                        | Signal::Hangup),
                    ) => return Ok(StopSignal::Standard(signal)),
                    _ => SignalSpec::parse(name)?,
                }
            }
        };
        Ok(StopSignal::of(spec))
    }
}

/// Signal that `stop` sends first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum StopSignal {
    /// `terminate`, `kill`, `interrupt` or `hangup`: the signals that end a
    /// process by default and that Windows maps to the end of the process.
    Standard(Signal),
    /// Any other signal. The program may handle it and go on, so `stop` waits
    /// for `grace` and then kills it.
    Other(SignalSpec),
}

impl StopSignal {
    /// Converts the signal specification to a signal.
    fn of(spec: SignalSpec) -> Self {
        let standard = [
            ("TERM", Signal::Terminate),
            ("KILL", Signal::Kill),
            ("INT", Signal::Interrupt),
            ("HUP", Signal::Hangup),
        ];
        standard
            .iter()
            .find(|(name, _)| spec.is_named(name))
            .map_or(Self::Other(spec), |(_, signal)| Self::Standard(*signal))
    }
}

impl StageImpl for Control {
    /// Returns the descriptor of the stage.
    fn descriptor(&self) -> StageDescriptor {
        StageDescriptor {
            command: self.kind.name().to_owned(),
            source: false,
            input: InputKinds::Only(vec![RecordKind::Job]),
        }
    }

    /// Checks the arguments of the stage statically.
    fn check(&self, args: &BoundArgs, _ctx: &CheckCtx<'_>) -> Result<StaticInfo> {
        if self.kind == Kind::Stop {
            Self::signal(args)?;
            duration(args, "grace")?;
        }
        Ok(StaticInfo::default())
    }

    /// Returns the stage as an effect stage.
    fn as_effect(&self) -> Option<&dyn EffectStage> {
        Some(self)
    }
}

impl EffectStage for Control {
    /// Plans the effect of the stage for the input.
    fn plan<'a>(
        &'a self,
        _args: &'a BoundArgs,
        input: StageInput<'a>,
        ctx: &'a ExecCtx,
    ) -> Result<EffectPlan> {
        let store = JobStore::open(ctx, &self.components)?;
        let mut plan = EffectPlan::new();
        let mut ids = Vec::new();
        let session = ctx.options().session.as_deref();
        let mut own = true;
        for job in input_jobs(input)? {
            let file = store.get(&job.id)?;
            own &= file.record.session.as_deref() == session;
            check_action(file.id(), file.record.state, self.kind.action())?;
            plan.preview.push(Record::from(store.record(&file)));
            let mut change = Change::new(format!("job:{}", job.id), ChangeAction::State);
            change.before = Some(file.record.state.as_str().to_owned());
            change.after = Some(self.kind.expected().as_str().to_owned());
            plan.changes.push(change);
            ids.push(job.id);
        }
        plan.irreversible = ids.iter().map(|id| marker(self.kind, id)).collect();
        plan.bulk = ids.len() > 1;
        // The jobs of the own session were started by this session: acting
        // on them reaches no file and needs no approval. A job of another
        // session stays under the rule of the catalog.
        if own {
            plan = plan.confined_to(Vec::<String>::new());
        }
        Ok(plan.with_state(ids))
    }

    /// Applies the planned effect.
    fn apply<'a>(
        &'a self,
        args: &'a BoundArgs,
        mut plan: EffectPlan,
        tx: &mut dyn MutationTx,
        ctx: &'a ExecCtx,
    ) -> Result<EffectOutcome<'a>> {
        let ids: Vec<String> = plan.take_state().unwrap_or_default();
        let store = JobStore::open(ctx, &self.components)?;
        let signal = Self::signal(args)?;
        let grace = duration(args, "grace")?.unwrap_or(DEFAULT_GRACE);
        let mut records = Vec::with_capacity(ids.len());
        let mut changes = Vec::with_capacity(ids.len());
        let mut irreversible = Vec::with_capacity(ids.len());
        for id in &ids {
            let before = store.get(id)?.record.state;
            let acted = match self.kind {
                Kind::Stop => stop_job(ctx, &store, id, signal, grace),
                Kind::Suspend => store.suspend(id),
                Kind::Resume => store.resume(id),
            };
            let job = acted.map_err(|error| {
                let applied = error.data().effect_applied || !records.is_empty();
                error.with_effect_applied(applied)
            })?;
            let entry = marker(self.kind, id);
            tx.mark_irreversible(entry.clone());
            irreversible.push(entry.clone());
            changes.push(state_change(&job, before.as_str()));
            records.push(Record::from(effect(self.kind.name(), job, entry)));
        }
        let mut outcome =
            EffectOutcome::new(StageOutput::records(RecordStream::from_records(records)));
        outcome.changes = changes;
        outcome.irreversible = irreversible;
        Ok(outcome)
    }
}

/// Stops job `id`. The signals that end a process go through the supervisor
/// of the job; any other signal is sent first, and the job that still runs
/// after `grace` is killed.
fn stop_job(
    ctx: &ExecCtx,
    store: &JobStore<'_>,
    id: &str,
    signal: StopSignal,
    grace: Duration,
) -> Result<Job> {
    let spec = match signal {
        StopSignal::Standard(signal) => return store.stop(id, signal, grace),
        StopSignal::Other(spec) => spec,
    };
    store.signal(id, spec)?;
    let deadline = ctx.clock().monotonic().saturating_add(grace);
    loop {
        let file = store.get(id)?;
        if !is_live(file.record.state) {
            return Ok(store.record(&file));
        }
        if file.record.state == JobState::Suspended && !spec.is_named("STOP") {
            store.resume(id).ok();
        }
        let now = ctx.clock().monotonic();
        if now >= deadline {
            break;
        }
        ctx.sleep(JOB_POLL.min(deadline.saturating_sub(now)))?;
    }
    match store.stop(id, Signal::Kill, Duration::ZERO) {
        Err(error) if error.code() == ErrorCode::JobState => {
            let file = store.get(id)?;
            Ok(store.record(&file))
        }
        other => other,
    }
}

/// Interval between two readings of the state of a job that is ending.
const JOB_POLL: Duration = Duration::from_millis(20);

/// Change of the state of a job, which counts the job as a target of the
/// command in the report.
fn state_change(job: &Job, before: &str) -> Change {
    let mut change = Change::new(format!("job:{}", job.id), ChangeAction::State);
    change.before = Some(before.to_owned());
    change.after = Some(job.state.as_str().to_owned());
    change
}

/// Builds the marker of the irreversible change for the job.
fn marker(kind: Kind, id: &str) -> IrreversibleEntry {
    IrreversibleEntry {
        detail: Some(format!("job {id}")),
        ..IrreversibleEntry::new(kind.irreversible())
    }
}

/// Effect record of an action on one job.
pub(crate) fn effect(command: &str, job: Job, entry: IrreversibleEntry) -> Effect {
    Effect {
        status: EffectStatus::Ok,
        kind: command.to_owned(),
        targets: Some(1),
        irreversible: Some(vec![entry]),
        target: Some(format!("job:{}", job.id)),
        action: Some(command.to_owned()),
        job: Some(job),
        ..Effect::default()
    }
}

#[cfg(test)]
#[path = "tests/control.rs"]
mod tests;

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
