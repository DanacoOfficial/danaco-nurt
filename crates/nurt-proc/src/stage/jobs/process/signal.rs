// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-proc::stage::jobs::process::signal
// Responsibility:   The `signal` command on process records.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `signal` command on process records.
//!
//! The signal reaches the process whose start time matches the record, as
//! `stop` does, and leaves it running unless the process ends because of the
//! signal. With `group: true` it reaches every process of the process group of
//! the process on Unix systems.

use nurt_contracts::error::Result;
use nurt_contracts::log::MutationTx;
use nurt_contracts::record::{Effect, EffectStatus};
use nurt_contracts::report::IrreversibleEntry;
use nurt_contracts::stage::{
    BoundArgs, CheckCtx, EffectOutcome, EffectPlan, EffectStage, ExecCtx, InputKinds, RecordStream,
    StageDescriptor, StageImpl, StageInput, StageOutput, StaticInfo,
};
use nurt_contracts::value::{Record, RecordKind, Value};

use super::{TARGET_PREFIX, Target, input_processes};
use crate::signals::SignalSpec;
use crate::stage::jobs::args::flag;
use crate::stage::jobs::signal::{SIGNAL, marker, spec_of};

/// `signal` on process records.
pub(crate) struct ProcessSignal;

impl StageImpl for ProcessSignal {
    /// Returns the descriptor of the stage.
    fn descriptor(&self) -> StageDescriptor {
        StageDescriptor {
            command: SIGNAL.to_owned(),
            source: false,
            input: InputKinds::Only(vec![RecordKind::Process]),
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

impl EffectStage for ProcessSignal {
    /// Plans the sending of the signal for the input.
    fn plan<'a>(
        &'a self,
        args: &'a BoundArgs,
        input: StageInput<'a>,
        _ctx: &'a ExecCtx,
    ) -> Result<EffectPlan> {
        let spec = spec_of(args)?;
        let mut plan = EffectPlan::new();
        let mut targets = Vec::new();
        for process in input_processes(input)? {
            let target = Target::of(&process)?;
            target.open()?;
            plan.preview.push(Record::from(process));
            if !spec.is_probe() {
                plan.irreversible.push(entry(spec, &target));
            }
            targets.push(target);
        }
        plan.bulk = targets.len() > 1;
        Ok(plan.with_state(targets))
    }

    /// Applies the planned sending of the signal.
    fn apply<'a>(
        &'a self,
        args: &'a BoundArgs,
        mut plan: EffectPlan,
        tx: &mut dyn MutationTx,
        _ctx: &'a ExecCtx,
    ) -> Result<EffectOutcome<'a>> {
        let targets: Vec<Target> = plan.take_state().unwrap_or_default();
        let spec = spec_of(args)?;
        let group = flag(args, "group")?;
        let mut records = Vec::with_capacity(targets.len());
        let mut irreversible = Vec::new();
        for target in &targets {
            let handle = target.open()?;
            let before = handle.condition();
            handle.send_spec(spec, group).map_err(|error| {
                let sent = error.data().effect_applied || !records.is_empty();
                error.with_effect_applied(sent)
            })?;
            let marked = (!spec.is_probe()).then(|| entry(spec, target));
            if let Some(marked) = &marked {
                tx.mark_irreversible(marked.clone());
                irreversible.push(marked.clone());
            }
            records.push(Record::from(effect(spec, target, before.as_str(), marked)));
        }
        let mut outcome =
            EffectOutcome::new(StageOutput::records(RecordStream::from_records(records)));
        outcome.irreversible = irreversible;
        Ok(outcome)
    }
}

/// Builds the marker of the irreversible change for the signal and the target.
fn entry(spec: SignalSpec, target: &Target) -> IrreversibleEntry {
    marker(spec, &format!("process {}", target.pid))
}

/// Effect record of a signal sent to one process; `before` is the state of
/// the process when the signal was sent.
fn effect(
    spec: SignalSpec,
    target: &Target,
    before: &str,
    entry: Option<IrreversibleEntry>,
) -> Effect {
    Effect {
        status: EffectStatus::Ok,
        kind: SIGNAL.to_owned(),
        targets: Some(1),
        irreversible: entry.map(|entry| vec![entry]),
        target: Some(format!("{TARGET_PREFIX}{}", target.pid)),
        action: Some(format!("{SIGNAL} {}", spec.name())),
        before: Some(Value::Enum(before.to_owned())),
        ..Effect::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Builds the target process for the tests.
    fn target() -> Target {
        Target {
            pid: 4132,
            started: 0,
            name: "worker".to_owned(),
        }
    }

    /// Covers the case: the effect names the process the signal and the state before.
    #[test]
    fn the_effect_names_the_process_the_signal_and_the_state_before() {
        let spec = SignalSpec::parse("HUP").unwrap();
        let record = effect(spec, &target(), "running", Some(entry(spec, &target())));
        assert_eq!(record.target.as_deref(), Some("process:4132"));
        assert_eq!(record.action.as_deref(), Some("signal HUP"));
        assert_eq!(record.before, Some(Value::Enum("running".to_owned())));
        assert_eq!(record.irreversible.map(|entries| entries.len()), Some(1));
    }

    /// Covers the case: the probe leaves no irreversible marker.
    #[test]
    fn the_probe_leaves_no_irreversible_marker() {
        let record = effect(SignalSpec::PROBE, &target(), "running", None);
        assert!(record.irreversible.is_none());
        assert_eq!(record.action.as_deref(), Some("signal 0"));
    }

    /// Covers the case: the descriptor accepts only process records.
    #[test]
    fn the_descriptor_accepts_only_process_records() {
        let descriptor = ProcessSignal.descriptor();
        assert_eq!(descriptor.command, "signal");
        assert_eq!(
            descriptor.input,
            InputKinds::Only(vec![RecordKind::Process])
        );
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
