// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           nurt-sys::admin::stage
// Responsibility:   The stage of an administration command: plan, preview and apply.
// Dependencies:     nurt_contracts
// Author:           Danaco Official
// Version:          0.1.10, 2026-12-08
// License:          see the LICENSE file or https://www.danaco-group.pl

//! The stage of an administration command: plan, preview and apply.

use std::sync::Arc;

use nurt_contracts::error::{Error, ErrorCode, Result};
use nurt_contracts::log::{FileOp, MutationTx, TargetPath};
use nurt_contracts::record::{Change, ChangeAction, Effect, EffectStatus};
use nurt_contracts::report::{Irreversible, IrreversibleEntry, Notable, NotableEntry};
use nurt_contracts::stage::{
    BoundArgs, CheckCtx, EffectOutcome, EffectPlan, EffectStage, ExecCtx, InputKinds, RecordStream,
    StageDescriptor, StageImpl, StageInput, StageOutput, StaticInfo,
};
use nurt_contracts::value::{Record, Value};

use super::effects::marker as opening_marker;
use super::sys::{CtxSys, Sys, run_ok};
use super::{COMMANDS, Plan, StateChange, plan};

/// An administration command; see the module documentation for the list.
///
/// # Examples
///
/// ```
/// use nurt_contracts::stage::StageImpl;
///
/// let stages = nurt_sys::admin::stages();
/// assert_eq!(stages[0].descriptor().command, "accounts.create");
/// assert!(stages[0].descriptor().source);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AdminCommand {
    command: &'static str,
}

/// The stages of the administration commands, in catalog order.
#[must_use]
pub(super) fn stages() -> Vec<Arc<dyn StageImpl>> {
    COMMANDS
        .iter()
        .map(|command| Arc::new(AdminCommand { command }) as Arc<dyn StageImpl>)
        .collect()
}

impl AdminCommand {
    /// Name of the command.
    #[must_use]
    pub const fn command(&self) -> &'static str {
        self.command
    }
}

impl StageImpl for AdminCommand {
    /// Returns the descriptor of the stage.
    fn descriptor(&self) -> StageDescriptor {
        StageDescriptor {
            command: self.command.to_owned(),
            source: true,
            input: InputKinds::None,
        }
    }

    /// Checks the arguments of the command and returns its static information.
    fn check(&self, _args: &BoundArgs, _ctx: &CheckCtx<'_>) -> Result<StaticInfo> {
        Ok(StaticInfo::default())
    }

    /// Returns the stage as an effect stage.
    fn as_effect(&self) -> Option<&dyn EffectStage> {
        Some(self)
    }
}

impl EffectStage for AdminCommand {
    /// Plans the effect of the command.
    fn plan<'a>(
        &'a self,
        args: &'a BoundArgs,
        _input: StageInput<'a>,
        ctx: &'a ExecCtx,
    ) -> Result<EffectPlan> {
        let system = CtxSys::new(ctx);
        let planned = plan(&system, args)?;
        Ok(effect_plan(self.command, &planned))
    }

    /// Applies the planned effect of the command.
    fn apply<'a>(
        &'a self,
        _args: &'a BoundArgs,
        mut plan: EffectPlan,
        tx: &mut dyn MutationTx,
        ctx: &'a ExecCtx,
    ) -> Result<EffectOutcome<'a>> {
        let planned = plan.take_state::<Plan>().ok_or_else(|| {
            Error::new(
                ErrorCode::StageFailed,
                "the administration command has no plan",
            )
        })?;
        let system = CtxSys::new(ctx);
        apply_plan(self.command, &system, planned, tx)
    }
}

/// The plan of an effect stage for `planned`: changes, preview records,
/// notes and the marker of an irreversible change.
pub(crate) fn effect_plan(command: &str, planned: &Plan) -> EffectPlan {
    let mut effect = EffectPlan::new();
    effect.bulk = planned.changes.len() + planned.files.len() > 1;
    if let Some(reason) = &planned.unchanged {
        let mut note = NotableEntry::new(Notable::Unchanged);
        note.detail = Some(reason.clone());
        effect.notable.push(note);
        return effect.with_state(Plan {
            calls: Vec::new(),
            files: Vec::new(),
            changes: Vec::new(),
            irreversible: None,
            unchanged: Some(reason.clone()),
            notes: Vec::new(),
        });
    }
    for state in &planned.changes {
        effect.changes.push(state_change(state));
        effect
            .preview
            .push(effect_record(command, state, EffectStatus::Planned).into());
    }
    for file in &planned.files {
        effect.changes.push(file_change(file));
    }
    for line in &planned.notes {
        let mut preview = Effect {
            status: EffectStatus::Planned,
            kind: command.to_owned(),
            ..Effect::default()
        };
        preview.action = Some(line.clone());
        effect.preview.push(preview.into());
    }
    if let Some(reason) = &planned.irreversible {
        effect.irreversible.push(marker(reason));
    }
    effect.with_state(planned.clone())
}

/// Applies `planned`: marks an irreversible change, preserves and edits the
/// files, runs the programs and reports the changes.
///
/// # Errors
///
/// The error of the log or of a program; a program that fails after
/// another has run says that part of the change is applied.
pub(crate) fn apply_plan<'a>(
    command: &str,
    system: &dyn Sys,
    planned: Plan,
    tx: &mut dyn MutationTx,
) -> Result<EffectOutcome<'a>> {
    let mut outcome = EffectOutcome::new(StageOutput::none());
    if planned.unchanged.is_some() {
        return Ok(outcome);
    }
    if let Some(reason) = &planned.irreversible {
        tx.mark_irreversible(marker(reason));
        outcome.irreversible.push(marker(reason));
    } else if let Some(first) = planned.changes.first() {
        // A change of state outside the file system leaves no file for the
        // log to keep, so without a marker the transaction would end
        // without an entry and `undo` would have nothing to name. The marker
        // opens the entry; the engine drops it when it keeps the inverse.
        let entry = opening_marker(command, &first.target);
        tx.mark_irreversible(entry.clone());
        outcome.irreversible.push(entry);
    }
    let preserved = if planned.files.is_empty() {
        Vec::new()
    } else {
        let specs: Vec<_> = planned.files.iter().map(|op| op.target.clone()).collect();
        tx.preserve(&specs)?
    };
    for (done, call) in planned.calls.iter().enumerate() {
        run_ok(system, call).map_err(|error| error.with_effect_applied(done > 0))?;
    }
    for (op, kept) in planned.files.iter().zip(&preserved) {
        tx.apply(kept.index, op.mutation.clone())?;
        outcome.changes.push(file_change(op));
    }
    let mut records: Vec<Record> = Vec::new();
    for state in &planned.changes {
        outcome.changes.push(state_change(state));
        records.push(effect_record(command, state, EffectStatus::Ok).into());
    }
    outcome.output = StageOutput::records(RecordStream::from_records(records));
    Ok(outcome)
}

/// Builds the entry of an effect that cannot be undone.
fn marker(reason: &str) -> IrreversibleEntry {
    let mut entry = IrreversibleEntry::new(Irreversible::ExternalEffect);
    entry.detail = Some(reason.to_owned());
    entry
}

/// Converts the state change to a change.
fn state_change(state: &StateChange) -> Change {
    let mut change = Change::new(state.target.clone(), ChangeAction::State);
    change.before.clone_from(&state.before);
    change.after.clone_from(&state.after);
    change
}

/// Builds the change that stands for the file operation `op`: a create, a delete or otherwise a modification of its path.
fn file_change(op: &FileOp) -> Change {
    let path = match &op.target.path {
        TargetPath::Fs(path) => path.to_language_string(),
        TargetPath::Provider(_) => String::new(),
    };
    let action = match op.target.action {
        nurt_contracts::log::TargetAction::Delete => ChangeAction::Delete,
        nurt_contracts::log::TargetAction::Create => ChangeAction::Create,
        _ => ChangeAction::Modify,
    };
    Change::new(path, action)
}

/// Builds the record of the effect of the command.
fn effect_record(command: &str, state: &StateChange, status: EffectStatus) -> Effect {
    Effect {
        status,
        kind: command.to_owned(),
        target: Some(state.target.clone()),
        action: Some(command.to_owned()),
        before: state.before.clone().map(Value::Text),
        after: state.after.clone().map(Value::Text),
        ..Effect::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::admin::effects::MARKER_PREFIX;
    use crate::admin::testing::{FakeProcess, RecordingTx, ctx};
    use crate::admin::{StateChange, System};

    /// Applies the plan and returns the recording transaction with the outcome for the tests.
    fn applied(planned: Plan) -> (RecordingTx, EffectOutcome<'static>) {
        let process = FakeProcess::new();
        let ctx = ctx(System::Linux, &process);
        let system = CtxSys::new(&ctx);
        let mut tx = RecordingTx::default();
        let outcome = apply_plan("sysctl.set", &system, planned, &mut tx).unwrap();
        (tx, outcome)
    }

    /// Covers the case: a change of state opens the entry with a marker that the engine can drop.
    #[test]
    fn a_change_of_state_opens_the_entry_with_a_marker_that_the_engine_can_drop() {
        let planned = Plan {
            changes: vec![StateChange::new(
                "sysctl:vm.swappiness",
                Some("60".to_owned()),
                Some("7".to_owned()),
            )],
            ..Plan::default()
        };
        let (tx, outcome) = applied(planned);
        assert_eq!(tx.markers.len(), 1);
        assert_eq!(outcome.irreversible, tx.markers);
        let marker = &tx.markers[0];
        assert!(crate::admin::undo::is_marker(marker), "{marker:?}");
        assert_eq!(marker.detail.as_deref(), Some("admin:sysctl.set"));
        assert_eq!(marker.path.as_deref(), Some("sysctl:vm.swappiness"));
        assert!(marker.detail.as_deref().unwrap().starts_with(MARKER_PREFIX));
    }

    /// Covers the case: a change that cannot be undone keeps its own reason and opens no second marker.
    #[test]
    fn a_change_that_cannot_be_undone_keeps_its_own_reason_and_opens_no_second_marker() {
        let planned = Plan {
            changes: vec![StateChange::new(
                "power:now",
                None,
                Some("restart".to_owned()),
            )],
            irreversible: Some("an immediate restart cannot be undone".to_owned()),
            ..Plan::default()
        };
        let (tx, _) = applied(planned);
        assert_eq!(tx.markers.len(), 1);
        assert!(!crate::admin::undo::is_marker(&tx.markers[0]));
    }

    /// Covers the case: nothing to change marks nothing.
    #[test]
    fn nothing_to_change_marks_nothing() {
        let (tx, outcome) = applied(Plan::default());
        assert!(tx.markers.is_empty());
        assert!(outcome.irreversible.is_empty());
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
