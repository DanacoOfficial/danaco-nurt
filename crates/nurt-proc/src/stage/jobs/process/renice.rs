// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-proc::stage::jobs::process::renice
// Responsibility:   The `renice` command on process records.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-04
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The `renice` command on process records.
//!
//! The priority changes for the process whose start time matches the record,
//! as for `stop`. On Unix systems the call is `setpriority` and, for the input
//! and output priority, `ioprio_set`; on Windows it is `SetPriorityClass`, and
//! an input and output priority fails with `E_OS_ONLY`.

use nurt_contracts::error::Result;
use nurt_contracts::log::MutationTx;
use nurt_contracts::record::{Effect, EffectStatus};
use nurt_contracts::stage::{
    BoundArgs, CheckCtx, EffectOutcome, EffectPlan, EffectStage, ExecCtx, InputKinds, RecordStream,
    StageDescriptor, StageImpl, StageInput, StageOutput, StaticInfo,
};
use nurt_contracts::value::{Record, RecordKind, Value};

use super::{TARGET_PREFIX, Target, input_processes};
use crate::stage::jobs::renice::{RENICE, marker, priorities};

/// `renice` on process records.
pub(crate) struct ProcessRenice;

impl StageImpl for ProcessRenice {
    /// Returns the descriptor of the stage.
    fn descriptor(&self) -> StageDescriptor {
        StageDescriptor {
            command: RENICE.to_owned(),
            source: false,
            input: InputKinds::Only(vec![RecordKind::Process]),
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

impl EffectStage for ProcessRenice {
    /// Plans the priority change for the input.
    fn plan<'a>(
        &'a self,
        args: &'a BoundArgs,
        input: StageInput<'a>,
        _ctx: &'a ExecCtx,
    ) -> Result<EffectPlan> {
        priorities(args)?;
        let mut plan = EffectPlan::new();
        let mut targets = Vec::new();
        for process in input_processes(input)? {
            let target = Target::of(&process)?;
            target.open()?;
            plan.preview.push(Record::from(process));
            plan.irreversible
                .push(marker(&format!("process {}", target.pid)));
            targets.push(target);
        }
        plan.bulk = targets.len() > 1;
        Ok(plan.with_state(targets))
    }

    /// Applies the planned priority change.
    fn apply<'a>(
        &'a self,
        args: &'a BoundArgs,
        mut plan: EffectPlan,
        tx: &mut dyn MutationTx,
        _ctx: &'a ExecCtx,
    ) -> Result<EffectOutcome<'a>> {
        let targets: Vec<Target> = plan.take_state().unwrap_or_default();
        let (priority, io_priority) = priorities(args)?;
        let mut records = Vec::with_capacity(targets.len());
        let mut irreversible = Vec::with_capacity(targets.len());
        for target in &targets {
            let handle = target.open()?;
            let before = handle.condition();
            handle
                .set_priority(priority, io_priority)
                .map_err(|error| {
                    let sent = error.data().effect_applied || !records.is_empty();
                    error.with_effect_applied(sent)
                })?;
            let entry = marker(&format!("process {}", target.pid));
            tx.mark_irreversible(entry.clone());
            irreversible.push(entry.clone());
            records.push(Record::from(Effect {
                status: EffectStatus::Ok,
                kind: RENICE.to_owned(),
                targets: Some(1),
                irreversible: Some(vec![entry]),
                target: Some(format!("{TARGET_PREFIX}{}", target.pid)),
                action: Some(RENICE.to_owned()),
                before: Some(Value::Enum(before.as_str().to_owned())),
                ..Effect::default()
            }));
        }
        let mut outcome =
            EffectOutcome::new(StageOutput::records(RecordStream::from_records(records)));
        outcome.irreversible = irreversible;
        Ok(outcome)
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
